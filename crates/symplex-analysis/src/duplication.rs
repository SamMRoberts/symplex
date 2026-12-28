//! Bounded repository index. Prefix hashes select candidates only. Verify every
//! token and sibling boundary, including a fresh bijection for each comparison.
use crate::{
    Analysis, ByteSpan, Language, LogicalPath, Rule, ScanEvidence, ScanFinding, SourceLocation,
    Target, identity, rules::registry::Duplication,
};
use sha2::{Digest, Sha256};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    num::NonZeroU64,
    ops::Range,
};
use symplex_parser::{DuplicateFacts, Token, TokenKind};

const MAX_TOKENS: usize = 1_000_000;
const MAX_WORK: usize = 16_000_000;
const MAX_PAIRS: usize = 100_000;

pub(crate) struct Index<'a> {
    minimum: usize,
    files: Vec<File<'a>>,
    tokens_left: usize,
    work: usize,
    exhausted: Option<LogicalPath>,
}

struct File<'a> {
    path: LogicalPath,
    language: Language,
    source: &'a str,
    tokens: Vec<Atom<'a>>,
    blocks: Vec<Run>,
    scopes: BTreeMap<ByteSpan, [u8; 32]>,
}

struct Run {
    owner: ByteSpan,
    statements: Vec<Range<usize>>,
}

struct Atom<'a> {
    span: ByteSpan,
    value: Value<'a>,
}

#[derive(Clone, Copy)]
enum Value<'a> {
    Local(ByteSpan),
    Fixed(&'a str),
}

impl<'a> File<'a> {
    fn classify(
        analysis: &Analysis,
        source: &'a str,
        tokens: Vec<Token>,
        bindings: Vec<ByteSpan>,
        fixed: Vec<ByteSpan>,
    ) -> Vec<Atom<'a>> {
        let mut locals: BTreeMap<_, _> = bindings.into_iter().map(|name| (name, name)).collect();
        for usage in &analysis.references {
            if let Target::Binding(name) = usage.target
                && locals.contains_key(&name)
            {
                locals.insert(usage.name, name);
            }
        }
        for span in fixed {
            locals.remove(&span);
        }
        tokens
            .into_iter()
            .filter(|t| t.kind != TokenKind::Comment)
            .map(|t| {
                let span = t.span;
                let value = match locals.get(&span) {
                    Some(name) => Value::Local(*name),
                    None => Value::Fixed(&source[span.start()..span.end()]),
                };
                Atom { span, value }
            })
            .collect()
    }

    fn new(
        analysis: &Analysis,
        source: &'a str,
        tokens: Vec<Token>,
        syntax: DuplicateFacts,
    ) -> Self {
        let tokens = Self::classify(analysis, source, tokens, syntax.bindings, syntax.fixed);
        let blocks = syntax
            .blocks
            .into_iter()
            .map(|block| {
                let statements = block
                    .statements
                    .into_iter()
                    .map(|span| {
                        let start = tokens.partition_point(|t| t.span.start() < span.start());
                        let end = tokens.partition_point(|t| t.span.end() <= span.end());
                        start..end
                    })
                    .filter(|r| !r.is_empty())
                    .collect();
                Run {
                    owner: block.owner,
                    statements,
                }
            })
            .collect();
        Self {
            path: analysis.coverage.path.clone(),
            language: match analysis.language {
                Language::Tsx | Language::JavaScript | Language::Jsx => Language::TypeScript,
                language => language,
            },
            source,
            tokens,
            blocks,
            scopes: identity::scopes(analysis, source),
        }
    }
}

// A start is always a statement boundary. Nested blocks share the token buffer.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Start {
    file: usize,
    block: usize,
    statement: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Pair {
    length: Reverse<usize>,
    a: Start,
    b: Start,
}

impl<'a> Index<'a> {
    pub fn new(minimum: NonZeroU64) -> Self {
        Self {
            minimum: usize::try_from(minimum.get()).unwrap_or(usize::MAX),
            files: vec![],
            tokens_left: MAX_TOKENS,
            work: MAX_WORK,
            exhausted: None,
        }
    }

    pub fn active(&self) -> bool {
        self.exhausted.is_none()
    }

    pub fn observe(
        &mut self,
        analysis: &Analysis,
        text: &'a str,
        tokens: Vec<Token>,
        facts: DuplicateFacts,
    ) {
        if facts.blocks.is_empty() {
            return;
        }
        let Some(left) = self.tokens_left.checked_sub(tokens.len()) else {
            self.exhausted = Some(analysis.coverage.path.clone());
            return;
        };
        self.tokens_left = left;
        self.files.push(File::new(analysis, text, tokens, facts));
    }

    pub fn finish(self) -> Result<Vec<ScanFinding>, LogicalPath> {
        if let Some(path) = self.exhausted {
            return Err(path);
        }
        let mut work = self.work;
        let pairs = self
            .candidates(&mut work)
            .map_err(|i| self.files[i].path.clone())?;
        Ok(self.select(pairs))
    }

    fn starts(&self) -> impl Iterator<Item = Start> + '_ {
        self.files.iter().enumerate().flat_map(move |(file, doc)| {
            doc.blocks.iter().enumerate().flat_map(move |(block, run)| {
                let end = run.statements.last().map_or(0, |r| r.end);
                run.statements
                    .iter()
                    .take_while(move |range| end - range.start >= self.minimum)
                    .enumerate()
                    .map(move |(statement, _)| Start {
                        file,
                        block,
                        statement,
                    })
            })
        })
    }

    fn candidates(&self, work: &mut usize) -> Result<Vec<Pair>, usize> {
        let mut index = BTreeMap::<_, Vec<Start>>::new();
        let mut pairs = vec![];
        for b in self.starts() {
            *work = work.checked_sub(self.minimum).ok_or(b.file)?;
            let prefix = self.tokens(b, self.minimum);
            let key = (self.files[b.file].language, digest(prefix, None));
            let peers = index.entry(key).or_default();
            for &a in peers.iter() {
                let n = self.verify(a, b, work)?;
                if n < self.minimum {
                    continue;
                }
                if pairs.len() >= MAX_PAIRS {
                    return Err(b.file);
                }
                pairs.push(Pair {
                    a,
                    b,
                    length: Reverse(n),
                });
            }
            peers.push(b);
        }
        pairs.sort_unstable();
        Ok(pairs)
    }

    fn ranges(&self, s: Start) -> &[Range<usize>] {
        &self.files[s.file].blocks[s.block].statements[s.statement..]
    }

    fn verify(&self, a: Start, b: Start, work: &mut usize) -> Result<usize, usize> {
        let (left, right) = (self.ranges(a), self.ranges(b));
        let distance = if a.file == b.file {
            left[0].start.abs_diff(right[0].start)
        } else {
            usize::MAX
        };
        let mut bindings = Bindings::default();
        let mut matched = 0;
        for (x, y) in left.iter().zip(right) {
            *work = work.checked_sub(1).ok_or(b.file)?;
            if x.len() != y.len() || matched + x.len() > distance {
                break;
            }
            *work = work.checked_sub(x.len()).ok_or(b.file)?;
            let xs = &self.files[a.file].tokens[x.clone()];
            let ys = &self.files[b.file].tokens[y.clone()];
            if !xs
                .iter()
                .zip(ys)
                .all(|(x, y)| bindings.matches(x.value, y.value))
            {
                break;
            }
            matched += x.len();
        }
        Ok(matched)
    }

    // Longest first. Reuse an exact group member as a peer, never emit a
    // second row for it or a shorter, overlapping submatch.
    fn select(&self, pairs: Vec<Pair>) -> Vec<ScanFinding> {
        let mut taken = BTreeMap::new();
        let mut findings = vec![];
        for Pair {
            a,
            b,
            length: Reverse(n),
        } in pairs
        {
            let left = (a.file, self.ranges(a)[0].start);
            let right = (b.file, self.ranges(b)[0].start);
            if overlaps(&taken, left, n) || overlaps(&taken, right, n) {
                continue;
            }
            for (key, site, peer) in [(left, a, b), (right, b, a)] {
                if taken.insert(key, n).is_none() {
                    findings.push(self.finding(site, peer, n));
                }
            }
        }
        findings
    }

    fn tokens(&self, site: Start, n: usize) -> &[Atom<'_>] {
        let start = self.ranges(site)[0].start;
        &self.files[site.file].tokens[start..start + n]
    }

    fn location(&self, site: Start, n: usize) -> SourceLocation {
        let file = &self.files[site.file];
        let tokens = self.tokens(site, n);
        let span = ByteSpan::new(
            file.source,
            tokens[0].span.start(),
            tokens[n - 1].span.end(),
        )
        .expect("ordered and checked token boundaries");
        SourceLocation {
            path: file.path.clone(),
            span,
        }
    }

    fn finding(&self, site: Start, peer: Start, n: usize) -> ScanFinding {
        let file = &self.files[site.file];
        let owner = file.blocks[site.block].owner;
        let meta = Duplication.metadata();
        ScanFinding {
            fingerprint: Some(digest(self.tokens(site, n), file.scopes.get(&owner))),
            rule: Duplication.id(),
            primary: self.location(site, n),
            owner: Some(owner),
            severity: meta.severity,
            confidence: meta.confidence,
            message: meta.message,
            evidence: ScanEvidence::Duplicate {
                tokens: n,
                peer: self.location(peer, n),
            },
        }
    }
}

fn overlaps(taken: &BTreeMap<(usize, usize), usize>, key: (usize, usize), n: usize) -> bool {
    let (file, start) = key;
    taken
        .range((file, 0)..(file, start + n))
        .next_back()
        .is_some_and(|(&(f, pos), &length)| {
            (f, pos, length) != (file, start, n) && pos + length > start
        })
}

#[derive(Default)]
struct Bindings {
    forward: BTreeMap<ByteSpan, ByteSpan>,
    used: BTreeSet<ByteSpan>,
}
impl Bindings {
    fn matches(&mut self, x: Value<'_>, y: Value<'_>) -> bool {
        match (x, y) {
            (Value::Fixed(a), Value::Fixed(b)) => a == b,
            (Value::Local(a), Value::Local(b)) => {
                if let Some(&mapped) = self.forward.get(&a) {
                    return mapped == b;
                }
                self.forward.insert(a, b);
                self.used.insert(b)
            }
            _ => false,
        }
    }
}

fn digest(tokens: &[Atom<'_>], owner: Option<&[u8; 32]>) -> [u8; 32] {
    let mut hash = Sha256::new();
    if let Some(scope) = owner {
        hash.update(scope);
    }
    let mut names = BTreeMap::new();
    for atom in tokens {
        match atom.value {
            Value::Local(name) => {
                let next = names.len() as u64;
                hash.update([0]);
                hash.update(names.entry(name).or_insert(next).to_le_bytes());
            }
            Value::Fixed(text) => {
                hash.update([1]);
                hash.update((text.len() as u64).to_le_bytes());
                hash.update(text);
            }
        }
    }
    hash.finalize().into()
}
