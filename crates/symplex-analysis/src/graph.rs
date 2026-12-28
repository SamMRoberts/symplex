mod architecture;
mod csharp;
mod go;
mod metrics;
mod project;
mod python;
mod resolve;

pub use architecture::{
    ArchitectureFinding, ArchitecturePolicy, ArchitectureRule, ForbiddenImport,
};
pub use metrics::{DependencyMetrics, GRAPH_VERSION, GraphMetrics};

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};
use symplex_parser::{ParsedInput, SyntaxFacts, Token};

use resolve::{Paths, Resolution};

use crate::{ByteSpan, Coverage, DuplicateInput, LogicalPath, ParseError, SourceLocation};

/// A static source occurrence. Spans belong to the importing file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DependencySite {
    pub span: ByteSpan,
    pub owner: Option<ByteSpan>,
}

/// One confirmed importer-to-dependency pair, retaining all distinct sites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DependencyEdge {
    pub from: LogicalPath,
    pub to: LogicalPath,
    pub sites: Vec<DependencySite>,
}

/// Why an observed link could not establish a unique internal target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnresolvedReason {
    Missing,
    Ambiguous,
    Unsupported,
}

/// An unresolved import or module declaration, without source text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnresolvedDependency {
    pub source: SourceLocation,
    pub reason: UnresolvedReason,
}

/// All paths in coverage are nodes, including isolated and failed inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DependencyGraph {
    generated: BTreeSet<LogicalPath>,
    coverage: Coverage,
    metrics: GraphMetrics,
    edges: Vec<DependencyEdge>,
    external: Vec<SourceLocation>,
    unresolved: Vec<UnresolvedDependency>,
}

impl DependencyGraph {
    /// Versioned scores on confirmed edges only.
    pub fn metrics(&self) -> &GraphMetrics {
        &self.metrics
    }

    /// One outcome per node in logical path order, including parse diagnostics.
    pub fn coverage(&self) -> &Coverage {
        &self.coverage
    }

    /// Confirmed pairs in importer then target order. Each has at least one site.
    pub fn edges(&self) -> &[DependencyEdge] {
        &self.edges
    }

    /// Recognized external package sites in source order within each path.
    pub fn external(&self) -> &[SourceLocation] {
        &self.external
    }

    /// Unsupported, ambiguous or missing links ordered by path and byte range.
    pub fn unresolved(&self) -> &[UnresolvedDependency] {
        &self.unresolved
    }
}

/// Input contract errors or path-specific parser errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GraphError {
    Duplicate(DuplicateInput),
    Parse(ParseError),
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(error) => error.fmt(f),
            Self::Parse(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for GraphError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Duplicate(error) => Some(error),
            Self::Parse(error) => Some(error),
        }
    }
}

/// Build a graph over exactly the supplied logical files, without I/O.
/// Only unique internal paths establish edges. Check coverage and unresolved
/// records before interpreting an absent edge.
///
/// ```
/// use symplex_analysis::{ArchitecturePolicy, ForbiddenImport, LogicalPath, dependency_graph};
///
/// let app = LogicalPath::new("ui/card.tsx")?;
/// let store = LogicalPath::new("db/store.ts")?;
/// let graph = dependency_graph([
///     (app.clone(), &b"import '../db/store';"[..]),
///     (store.clone(), b""),
/// ])?;
/// assert!(graph.coverage().is_complete());
/// assert_eq!(graph.metrics().files[&app].depth, 1);
/// let policy = ArchitecturePolicy {
///     forbidden: vec![ForbiddenImport { from: LogicalPath::new("ui")?, to: LogicalPath::new("db")? }],
///     cycles: true,
/// };
/// let findings = graph.check_architecture(&policy);
/// assert_eq!(findings[0].primary.path, app);
/// assert_eq!(findings[0].edge.to, store);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
/// Duplicate paths or a parser error prevent constructing the graph. Recoverable
/// syntax errors and invalid UTF-8 remain visible in the returned coverage.
pub fn dependency_graph<'a>(
    inputs: impl IntoIterator<Item = (LogicalPath, &'a [u8])>,
) -> Result<DependencyGraph, GraphError> {
    let inputs = ordered(inputs).map_err(GraphError::Duplicate)?;
    let mut builder = Builder::new(inputs.iter().map(|(path, _)| path));
    let mut records = Vec::with_capacity(inputs.len());
    for (path, bytes) in &inputs {
        let (parsed, facts, tokens) = extract(path, bytes).map_err(GraphError::Parse)?;
        if let Ok(text) = str::from_utf8(bytes) {
            builder
                .observe(&parsed, text, &facts, &tokens)
                .map_err(GraphError::Parse)?;
        }
        records.push(parsed.coverage);
    }
    Ok(builder.finish(Coverage::new(records).map_err(GraphError::Duplicate)?))
}

pub(crate) fn ordered<T>(
    inputs: impl IntoIterator<Item = (LogicalPath, T)>,
) -> Result<Vec<(LogicalPath, T)>, DuplicateInput> {
    let mut inputs: Vec<_> = inputs.into_iter().collect();
    inputs.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    if let Some(pair) = inputs.windows(2).find(|pair| pair[0].0 == pair[1].0) {
        return Err(DuplicateInput(pair[0].0.clone()));
    }
    Ok(inputs)
}

pub(crate) struct Builder<'a> {
    pub(crate) go: go::Repository,
    pub(crate) python: python::Projects,
    pub(crate) csharp: csharp::Repository,
    paths: Paths<'a>,
    pending: BTreeMap<LogicalPath, Vec<(DependencySite, Resolution)>>,
    blocked: BTreeSet<String>,
    generated: BTreeSet<LogicalPath>,
}

impl<'a> Builder<'a> {
    pub(crate) fn new(paths: impl Iterator<Item = &'a LogicalPath>) -> Self {
        Self {
            paths: Paths::new(paths),
            go: Default::default(),
            python: Default::default(),
            csharp: Default::default(),
            pending: BTreeMap::new(),
            blocked: BTreeSet::new(),
            generated: BTreeSet::new(),
        }
    }

    pub(crate) fn observe(
        &mut self,
        parsed: &ParsedInput,
        text: &str,
        facts: &SyntaxFacts,
        tokens: &[Token],
    ) -> Result<(), ParseError> {
        let path = &parsed.coverage.path;
        if crate::generated(path, text) {
            self.generated.insert(path.clone());
        }
        if parsed.language == crate::Language::Go {
            self.go.observe(path, text, facts);
            return Ok(());
        }
        if parsed.language == crate::Language::Python {
            self.pending.insert(
                path.clone(),
                self.python
                    .references(&self.paths, path, text, &facts.imports),
            );
            return Ok(());
        }
        if parsed.language == crate::Language::CSharp {
            self.csharp.observe(path, text, facts);
            return Ok(());
        }
        let observed =
            resolve::references(&self.paths, path, text, facts, tokens, &mut self.blocked)
                .map_err(|e| ParseError::InvalidSpan(path.clone(), parsed.language, e))?;
        self.pending.insert(path.clone(), observed);
        Ok(())
    }

    pub(crate) fn finish(mut self, coverage: Coverage) -> DependencyGraph {
        // A Rust declaration later in path order can invalidate an earlier use.
        let mut links = Links::default();
        self.pending.extend(self.csharp.resolve());
        self.pending.extend(self.go.resolve());
        for (path, observed) in self.pending {
            links.add(&path, observed, &self.blocked);
        }
        let metrics = metrics::measure(&coverage, &links.edges, &links.unresolved);
        DependencyGraph {
            generated: self.generated,
            coverage,
            metrics,
            edges: links.edges,
            external: links.external,
            unresolved: links.unresolved,
        }
    }
}

fn extract(
    path: &LogicalPath,
    bytes: &[u8],
) -> Result<(ParsedInput, SyntaxFacts, Vec<Token>), ParseError> {
    // Rust tokens distinguish a path override from the same spelling in a comment.
    if path.as_str().ends_with(".rs") {
        let (parsed, symbols, syntax) = symplex_parser::extract_with_metrics(path.clone(), bytes)?;
        Ok((parsed, symbols, syntax.tokens))
    } else {
        let (parsed, symbols) = symplex_parser::extract(path.clone(), bytes)?;
        Ok((parsed, symbols, Vec::new()))
    }
}

#[derive(Default)]
struct Links {
    edges: Vec<DependencyEdge>,
    external: Vec<SourceLocation>,
    unresolved: Vec<UnresolvedDependency>,
}

impl Links {
    fn add(
        &mut self,
        from: &LogicalPath,
        observed: Vec<(DependencySite, Resolution)>,
        blocked: &BTreeSet<String>,
    ) {
        let mut targets = BTreeMap::<_, Vec<_>>::new();
        for (site, resolution) in observed {
            let source = || SourceLocation {
                path: from.clone(),
                span: site.span,
            };
            match resolution {
                Resolution::Internal(to) if blocked.contains(to.as_str()) => {
                    self.unresolved.push(UnresolvedDependency {
                        source: source(),
                        reason: UnresolvedReason::Unsupported,
                    })
                }
                Resolution::Internal(to) => targets.entry(to).or_default().push(site),
                Resolution::External => self.external.push(source()),
                Resolution::Unresolved(reason) => self.unresolved.push(UnresolvedDependency {
                    source: source(),
                    reason,
                }),
            }
        }
        self.edges
            .extend(targets.into_iter().map(|(to, sites)| DependencyEdge {
                from: from.clone(),
                to,
                sites,
            }));
    }
}
