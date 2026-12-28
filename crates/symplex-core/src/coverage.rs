use std::fmt;

use crate::{ByteSpan, LogicalPath};

/// Source-independent reasons for a diagnostic, ordered by code name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiagnosticCode {
    /// Repository duplication work or storage limit exceeded.
    DuplicationLimit,
    /// Grammar initialization failed.
    Grammar,
    /// The parser produced an invalid source range.
    InvalidSpan,
    /// Source bytes could not be decoded as UTF-8.
    InvalidUtf8,
    /// A required token was absent.
    MissingToken,
    /// Parsing stopped before producing a syntax tree.
    NoTree,
    /// Query initialization failed.
    Query,
    /// Input exceeded a discovery budget or parser size limit.
    TooLarge,
    /// The input contained unexpected syntax.
    UnexpectedSyntax,
    /// The input could not be read.
    Unreadable,
    /// A skipped hook check, independent of parser coverage.
    UnresolvedStateBinding,
    /// No grammar is registered for this path.
    UnsupportedExtension,
}

/// A problem scoped to its owning [`InputCoverage`]. Carries no source text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Diagnostic {
    /// Affected bytes, or `None` for a file-level problem.
    pub span: Option<ByteSpan>,
    /// Operation or condition that produced this diagnostic.
    pub code: DiagnosticCode,
}

/// Processing outcome for a single logical input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputStatus {
    /// All required processing finished.
    Complete,
    /// Intentionally outside the requested scope.
    Excluded,
    /// Some facts may be usable, but processing was incomplete.
    Incomplete,
    /// Processing failed without usable results.
    Failed,
}

/// One input's outcome, including problems that have no source coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputCoverage {
    /// Identity shared by all diagnostics in this record.
    pub path: LogicalPath,
    /// Explicit outcome, independent of the number of diagnostics.
    pub status: InputStatus,
    /// All problems observed for this input.
    pub diagnostics: Vec<Diagnostic>,
}

/// More than one outcome was supplied for the same logical path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateInput(pub LogicalPath);

impl fmt::Display for DuplicateInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "duplicate coverage for {:?}", self.0.as_str())
    }
}

impl std::error::Error for DuplicateInput {}

/// Deterministically ordered outcomes for one collection of inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coverage(Vec<InputCoverage>);

impl Coverage {
    /// Orders inputs by path and diagnostics by span and code.
    /// Returns [`DuplicateInput`] if a path has multiple outcomes.
    pub fn new(inputs: impl IntoIterator<Item = InputCoverage>) -> Result<Self, DuplicateInput> {
        let mut inputs: Vec<_> = inputs.into_iter().collect();
        inputs.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        if let Some(pair) = inputs.windows(2).find(|pair| pair[0].path == pair[1].path) {
            return Err(DuplicateInput(pair[0].path.clone()));
        }
        for input in &mut inputs {
            input.diagnostics.sort_unstable();
        }
        Ok(Self(inputs))
    }

    /// Every supplied outcome, including exclusions and failures, in path order.
    pub fn inputs(&self) -> &[InputCoverage] {
        &self.0
    }

    /// True if all in-scope inputs completed. Exclusions do not reduce coverage.
    pub fn is_complete(&self) -> bool {
        self.0
            .iter()
            .all(|input| matches!(input.status, InputStatus::Complete | InputStatus::Excluded))
    }

    /// Problems ordered by path, optional byte range (file-level first), then code.
    pub fn diagnostics(&self) -> impl Iterator<Item = (&LogicalPath, &Diagnostic)> {
        self.0
            .iter()
            .flat_map(|input| input.diagnostics.iter().map(|d| (&input.path, d)))
    }
}
