use std::collections::BTreeSet;

use symplex_core::SpanError;
use symplex_parser::{MetricFacts, Token, TokenKind};

/// Reason a measurement is mathematically undefined or lacks complete input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    IncompleteInput,
    EmptyVocabulary,
    NoOperands,
    NoCommentLines,
    NoCodeLines,
    ZeroVolume,
}

/// Unrounded measurement or an explicit reason for its absence.
pub type Measurement = Result<f64, Unavailable>;

/// Counts of operator and operand spellings, and derived Halstead measures.
#[derive(Clone, Debug, PartialEq)]
pub struct Halstead {
    pub distinct_operators: usize,
    pub distinct_operands: usize,
    pub operators: usize,
    pub operands: usize,
    pub volume: Measurement,
    pub difficulty: Measurement,
    pub effort: Measurement,
}

impl Halstead {
    pub fn vocabulary(&self) -> usize {
        self.distinct_operators + self.distinct_operands
    }
    pub fn length(&self) -> usize {
        self.operators + self.operands
    }
}

/// Nonblank physical lines. Mixed code and comments count as code only.
#[derive(Clone, Debug, PartialEq)]
pub struct LineCounts {
    pub code: usize,
    pub comment_only: usize,
    pub code_to_comment: Measurement,
}

#[derive(Default)]
pub(super) struct Counts<'a> {
    operators: BTreeSet<&'a str>,
    operands: BTreeSet<&'a str>,
    operator_count: usize,
    operand_count: usize,
    lines: Lines,
}

/// Sweep sorted, nested callable spans once. Charge a token to the whole
/// file and only the innermost callable, including a bound arrow's name.
pub(super) fn count<'a>(
    syntax: &MetricFacts,
    source: &'a str,
) -> Result<(Counts<'a>, Vec<Counts<'a>>), SpanError> {
    let mut file = Counts::default();
    let mut counts: Vec<_> = syntax.callables.iter().map(|_| Counts::default()).collect();
    let mut starts = syntax.callables.iter().enumerate().peekable();
    let mut owners = Vec::new();
    for &token in &syntax.tokens {
        let offset = token.span.start();
        while let Some((index, c)) = starts.next_if(|(_, c)| c.span.start() <= offset) {
            owners.push((index, c.span.end()));
        }
        while owners.last().is_some_and(|(_, end)| *end <= offset) {
            owners.pop();
        }
        let text = token.span.slice(source)?;
        file.add(token, text);
        if let Some(&(index, _)) = owners.last() {
            counts[index].add(token, text);
        }
    }
    Ok((file, counts))
}

impl<'a> Counts<'a> {
    fn add(&mut self, token: Token, raw: &'a str) {
        for (offset, line) in raw.split('\n').enumerate() {
            if !line.trim().is_empty() {
                self.lines
                    .mark(token.row + offset, token.kind == TokenKind::Comment);
            }
        }
        let text = raw.trim();
        match token.kind {
            TokenKind::Comment => {}
            _ if text.is_empty() => {}
            TokenKind::Literal | TokenKind::Name => {
                self.operand_count += 1;
                self.operands.insert(text);
            }
            TokenKind::Symbol
                if matches!(text, "(" | ")" | "[" | "]" | "{" | "}" | "," | ";" | "`") => {}
            TokenKind::Symbol => {
                self.operator_count += 1;
                self.operators.insert(text);
            }
        }
    }

    pub(super) fn finish(self) -> (Halstead, LineCounts) {
        let n1 = self.operators.len();
        let n2 = self.operands.len();
        let vocabulary = n1 + n2;
        let length = self.operator_count + self.operand_count;
        let volume = if vocabulary == 0 {
            Err(Unavailable::EmptyVocabulary)
        } else {
            Ok(length as f64 * (vocabulary as f64).log2())
        };
        let difficulty = if n2 == 0 {
            Err(Unavailable::NoOperands)
        } else {
            Ok((n1 as f64 / 2.0) * (self.operand_count as f64 / n2 as f64))
        };
        let effort = volume.and_then(|v| difficulty.map(|d| d * v));
        let halstead = Halstead {
            distinct_operators: n1,
            distinct_operands: n2,
            operators: self.operator_count,
            operands: self.operand_count,
            volume,
            difficulty,
            effort,
        };
        (halstead, self.lines.finish())
    }
}

#[derive(Default)]
struct Lines {
    code: usize,
    comments: usize,
    last_code: Option<usize>,
    last_comment: Option<usize>,
}

impl Lines {
    fn mark(&mut self, row: usize, comment: bool) {
        if self.last_code == Some(row) {
            return;
        }
        if comment {
            if self.last_comment.replace(row) != Some(row) {
                self.comments += 1;
            }
        } else {
            // A later code token upgrades an initially comment-only line.
            if self.last_comment == Some(row) {
                self.comments -= 1;
            }
            self.last_code = Some(row);
            self.code += 1;
        }
    }

    fn finish(self) -> LineCounts {
        let code_to_comment = if self.comments == 0 {
            Err(Unavailable::NoCommentLines)
        } else {
            Ok(self.code as f64 / self.comments as f64)
        };
        LineCounts {
            code: self.code,
            comment_only: self.comments,
            code_to_comment,
        }
    }
}
