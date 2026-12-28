//! Parse one logical source buffer at a time without filesystem access.
//!
//! ```
//! use symplex_core::{InputStatus, LogicalPath};
//! use symplex_parser::parse;
//!
//! let source = "fn hello() {}";
//! let parsed = parse(LogicalPath::new("src/lib.rs")?, source.as_bytes())?;
//! assert_eq!(parsed.coverage.status, InputStatus::Complete);
//! assert_eq!(parsed.identifiers[0].slice(source)?, "hello");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub mod additional;
mod local;
mod patterns;
pub use patterns::{Block, DuplicateFacts, Literal, Sequence, Site, Statement};
mod metrics;
mod symbols;

pub use local::{AnnotatedType, LocalFacts, MacroBody, RustMethod};

pub use metrics::{
    Boolean, BooleanOperator, CallableSyntax, Control, ControlKind, Flow, MetricFacts,
    ParameterKind, Token, TokenKind,
};
pub use symbols::{JsxTag, SyntaxFacts};

use std::{fmt, path::Path};

use symplex_core::{
    ByteSpan, Diagnostic, DiagnosticCode, InputCoverage, InputStatus, LogicalPath, SpanError,
};
use tree_sitter::{Node, Parser, Query, QueryCursor, StreamingIterator};

/// Grammar selected for an explicit input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Language {
    Rust,
    TypeScript,
    Tsx,
    JavaScript,
    Jsx,
    CSharp,
    Python,
    Go,
}

impl Language {
    /// Languages that support React hook analysis.
    pub fn supports_react(self) -> bool {
        matches!(
            self,
            Self::JavaScript | Self::Jsx | Self::TypeScript | Self::Tsx
        )
    }

    fn for_input(path: &LogicalPath, byte_len: usize) -> Result<Self, ParseError> {
        // Tree-sitter narrows the read callback's byte count to u32.
        if byte_len > u32::MAX as usize {
            return Err(ParseError::InputTooLarge(path.clone()));
        }
        Self::from_path(path.as_str()).ok_or_else(|| ParseError::UnsupportedExtension(path.clone()))
    }

    /// Select a source language by exact extension without opening the file.
    pub fn from_path(path: &str) -> Option<Self> {
        match Path::new(path).extension().and_then(|s| s.to_str()) {
            Some("py" | "pyi") => Some(Self::Python),
            Some("go") => Some(Self::Go),
            Some("cs") => Some(Self::CSharp),
            Some("rs") => Some(Self::Rust),
            Some("ts") => Some(Self::TypeScript),
            Some("tsx") => Some(Self::Tsx),
            Some("js" | "cjs" | "mjs") => Some(Self::JavaScript),
            Some("jsx") => Some(Self::Jsx),
            _ => None,
        }
    }

    fn grammar(self) -> tree_sitter::Language {
        match self {
            Self::JavaScript | Self::Jsx => tree_sitter_javascript::LANGUAGE.into(),
            Self::Go => tree_sitter_go::LANGUAGE.into(),
            Self::Python => tree_sitter_python::LANGUAGE.into(),
            Self::CSharp => tree_sitter_c_sharp::LANGUAGE.into(),
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
        }
    }
}

/// Owned facts from one parse. No source text or syntax handles are retained.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedInput {
    /// Grammar selected from the logical path.
    pub language: Language,
    /// Check this even when identifiers are present. Recovered syntax can be partial.
    pub coverage: InputCoverage,
    /// Non-missing `identifier` nodes as half-open UTF-8 byte spans in source order.
    /// These are syntactic occurrences without symbol classification or resolution.
    pub identifiers: Vec<ByteSpan>,
}

/// File-level failures that prevent producing syntax facts. Each includes the
/// logical path and, once selected, the affected grammar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    UnsupportedExtension(LogicalPath),
    InputTooLarge(LogicalPath),
    Grammar(LogicalPath, Language),
    NoTree(LogicalPath, Language),
    Query(LogicalPath, Language),
    InvalidSpan(LogicalPath, Language, SpanError),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge(path) => {
                write!(
                    f,
                    "{:?}: source exceeds Tree-sitter's 32-bit byte range",
                    path.as_str()
                )
            }
            Self::UnsupportedExtension(path) => {
                write!(
                    f,
                    "{:?}: expected .rs, .ts, .tsx, .js, .jsx, .mjs, .cjs, .cs, .py or .pyi",
                    path.as_str()
                )
            }
            Self::Grammar(path, lang) => {
                write!(f, "{:?}: cannot load {lang:?} grammar", path.as_str())
            }
            Self::NoTree(path, lang) => {
                write!(f, "{:?}: {lang:?} parser returned no tree", path.as_str())
            }
            Self::Query(path, lang) => {
                write!(f, "{:?}: invalid {lang:?} identifier query", path.as_str())
            }
            Self::InvalidSpan(path, lang, error) => {
                write!(f, "{:?}: invalid {lang:?} range: {error}", path.as_str())
            }
        }
    }
}

impl std::error::Error for ParseError {}

/// Select a grammar by exact extension (`.rs`, `.ts`, `.tsx`, `.js`, `.jsx`, `.mjs`, `.cjs`, `.cs`, `.py` or `.pyi`) and parse once.
/// Invalid UTF-8 yields [`InputStatus::Failed`] without spans. Recovered syntax
/// yields [`InputStatus::Incomplete`] with diagnostics and available identifiers.
///
/// # Errors
/// Returns [`ParseError`] for unsupported paths, lengths above `u32::MAX`,
/// grammar or query initialization failures, absent trees or invalid byte ranges.
pub fn parse(path: LogicalPath, source: &[u8]) -> Result<ParsedInput, ParseError> {
    parse_with_query(path, source, IDENTIFIERS, |_, _, _| Ok(()))
}

const IDENTIFIERS: &str = "(identifier) @identifier";

/// Parse once and collect structural facts from the same tree as the identifiers.
/// The coverage and [`ParseError`] contract is identical to [`parse`].
pub fn extract(path: LogicalPath, source: &[u8]) -> Result<(ParsedInput, SyntaxFacts), ParseError> {
    let mut facts = SyntaxFacts::default();
    let parsed = parse_with_query(path, source, IDENTIFIERS, |root, text, language| {
        facts.collect(root, text, language, None)
    })?;
    Ok((parsed, facts))
}

/// Like [`extract`], with measurement facts from the same tree.
/// Preserves the coverage and [`ParseError`] contract of [`parse`].
pub fn extract_with_metrics(
    path: LogicalPath,
    source: &[u8],
) -> Result<(ParsedInput, SyntaxFacts, MetricFacts), ParseError> {
    collect_metrics(path, source, None)
}

fn collect_metrics(
    path: LogicalPath,
    source: &[u8],
    local: Option<&mut LocalFacts>,
) -> Result<(ParsedInput, SyntaxFacts, MetricFacts), ParseError> {
    let mut facts = SyntaxFacts::default();
    let mut metrics = MetricFacts::default();
    let parsed = parse_with_query(path, source, IDENTIFIERS, |root, text, language| {
        facts.collect(root, text, language, local)?;
        metrics.collect(root, text, language)
    })?;
    Ok((parsed, facts, metrics))
}

/// Like [`extract_with_metrics`], including extra syntax for local checks.
/// Preserves the coverage and [`ParseError`] contract of [`parse`].
pub fn extract_for_checks(
    path: LogicalPath,
    source: &[u8],
) -> Result<(ParsedInput, SyntaxFacts, MetricFacts, LocalFacts), ParseError> {
    extract_selected(path, source, false, true)
}

/// Collect local facts and optionally the additional block and binding roles
/// needed to compare statement runs across a repository.
pub fn extract_selected(
    path: LogicalPath,
    source: &[u8],
    duplication: bool,
    literals: bool,
) -> Result<(ParsedInput, SyntaxFacts, MetricFacts, LocalFacts), ParseError> {
    let mut local = LocalFacts {
        duplicates: duplication.then(DuplicateFacts::default),
        literals: literals.then(Vec::new),
        ..LocalFacts::default()
    };
    let (parsed, facts, metrics) = collect_metrics(path, source, Some(&mut local))?;

    Ok((parsed, facts, metrics, local))
}

fn parse_with_query(
    path: LogicalPath,
    source: &[u8],
    pattern: &str,
    collect: impl FnOnce(Node<'_>, &str, Language) -> Result<(), SpanError>,
) -> Result<ParsedInput, ParseError> {
    let language = Language::for_input(&path, source.len())?;
    let Ok(source) = str::from_utf8(source) else {
        return Ok(ParsedInput {
            language,
            identifiers: Vec::new(),
            coverage: InputCoverage {
                path,
                status: InputStatus::Failed,
                diagnostics: vec![Diagnostic {
                    code: DiagnosticCode::InvalidUtf8,
                    span: None,
                }],
            },
        });
    };
    let grammar = language.grammar();
    let mut parser = Parser::new();
    parser
        .set_language(&grammar)
        .map_err(|_| ParseError::Grammar(path.clone(), language))?;
    let query =
        Query::new(&grammar, pattern).map_err(|_| ParseError::Query(path.clone(), language))?;
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| ParseError::NoTree(path.clone(), language))?;
    let root = tree.root_node();
    let invalid_span = |error| ParseError::InvalidSpan(path.clone(), language, error);
    let mut diagnostics = recovery_diagnostics(root, source).map_err(invalid_span)?;
    if language == Language::Go && diagnostics.is_empty() {
        diagnostics.extend(go_file_issue(root, source).map_err(invalid_span)?);
    }
    let identifiers = capture_identifiers(&query, root, source).map_err(invalid_span)?;
    collect(root, source, language).map_err(invalid_span)?;
    let status = if root.has_error() || !diagnostics.is_empty() {
        InputStatus::Incomplete
    } else {
        InputStatus::Complete
    };
    Ok(ParsedInput {
        language,
        identifiers,
        coverage: InputCoverage {
            path,
            status,
            diagnostics,
        },
    })
}

// The Go grammar also accepts standalone statements for documentation snippets.
fn go_file_issue(root: Node<'_>, text: &str) -> Result<Option<Diagnostic>, SpanError> {
    let mut cursor = root.walk();
    let mut nodes = root.named_children(&mut cursor).filter(|n| !n.is_extra());
    if !nodes.next().is_some_and(|n| n.kind() == "package_clause") {
        return Ok(Some(Diagnostic {
            code: DiagnosticCode::MissingToken,
            span: Some(ByteSpan::new(text, 0, 0)?),
        }));
    }
    for node in nodes {
        if !matches!(
            node.kind(),
            "import_declaration"
                | "function_declaration"
                | "method_declaration"
                | "type_declaration"
                | "const_declaration"
                | "var_declaration"
        ) {
            return Ok(Some(Diagnostic {
                code: DiagnosticCode::UnexpectedSyntax,
                span: Some(checked_span(node, text)?),
            }));
        }
    }
    Ok(None)
}

fn capture_identifiers(
    query: &Query,
    root: Node<'_>,
    source: &str,
) -> Result<Vec<ByteSpan>, SpanError> {
    let mut cursor = QueryCursor::new();
    let mut captures = cursor.captures(query, root, source.as_bytes());
    let mut identifiers = Vec::new();
    while let Some((matched, index)) = captures.next() {
        let node = matched.captures()[*index].node;
        if !node.is_missing() {
            identifiers.push(checked_span(node, source)?);
        }
    }
    Ok(identifiers)
}

fn checked_span(node: Node<'_>, source: &str) -> Result<ByteSpan, SpanError> {
    ByteSpan::new(source, node.start_byte(), node.end_byte())
}

fn syntax_issue(node: Node<'_>, python: bool) -> Option<DiagnosticCode> {
    if node.is_missing() || (python && symbols::python::empty_suite(node)) {
        return Some(DiagnosticCode::MissingToken);
    }
    node.is_error().then_some(DiagnosticCode::UnexpectedSyntax)
}

fn recovery_diagnostics(root: Node<'_>, source: &str) -> Result<Vec<Diagnostic>, SpanError> {
    let mut diagnostics = Vec::new();
    // Python can have empty suites without an ERROR or MISSING node.
    // Other grammars only require walking damaged subtrees.
    let python = root.kind() == "module";
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        if let Some(code) = syntax_issue(node, python) {
            diagnostics.push(Diagnostic {
                code,
                span: Some(checked_span(node, source)?),
            });
        }
        if (python || node.has_error()) && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                diagnostics.sort_unstable();
                return Ok(diagnostics);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn reject_input_lengths_that_would_wrap_tree_sitter_offsets() {
        let path = LogicalPath::new("large.rs").unwrap();
        let max = u32::MAX as usize;
        assert_eq!(Language::for_input(&path, max), Ok(Language::Rust));
        assert_eq!(
            Language::for_input(&path, max + 1),
            Err(ParseError::InputTooLarge(path))
        );
    }

    #[test]
    fn invalid_query_reports_the_path_and_grammar_even_for_empty_input() {
        for (file, language) in [
            ("empty.rs", Language::Rust),
            ("empty.ts", Language::TypeScript),
            ("empty.tsx", Language::Tsx),
            ("empty.js", Language::JavaScript),
            ("empty.jsx", Language::Jsx),
            ("empty.py", Language::Python),
            ("empty.go", Language::Go),
        ] {
            let path = LogicalPath::new(file).unwrap();
            let error =
                parse_with_query(
                    path.clone(),
                    b"",
                    "(nonexistent_node) @id",
                    |_, _, _| Ok(()),
                )
                .unwrap_err();
            assert_eq!(error, ParseError::Query(path, language));
        }
    }
}
