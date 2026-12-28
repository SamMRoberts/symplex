//! Analyze a repository with [`scan`] or single buffers with [`check`].
//! Use [`dependency_graph`]
//! for cross-file links, graph metrics and architecture checks.
//!
//! ```
//! use symplex_analysis::{InputStatus, LogicalPath, Target, analyze};
//!
//! let source = "import { load as read } from './store'; export const run = () => read();";
//! let result = analyze(LogicalPath::new("src/view.ts")?, source.as_bytes())?;
//! assert_eq!(result.coverage.status, InputStatus::Complete);
//! let run = result.declarations[0];
//! assert_eq!(run.name.slice(source)?, "run");
//! let callee = &result.calls[0].callee;
//! assert_eq!(callee.caller, Some(run.span));
//! assert_eq!(callee.target, Target::Binding(result.imports[0].alias.unwrap()));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod bindings;
mod duplication;
mod gates;
mod graph;
mod identity;
mod metrics;
mod react;
mod report;
mod rules;

pub use gates::*;
pub use graph::{
    ArchitectureFinding, ArchitecturePolicy, ArchitectureRule, DependencyEdge, DependencyGraph,
    DependencyMetrics, DependencySite, ForbiddenImport, GRAPH_VERSION, GraphError, GraphMetrics,
    UnresolvedDependency, UnresolvedReason, dependency_graph,
};
pub use metrics::{
    CallableMetrics, FileMetrics, Halstead, LineCounts, MEASUREMENT_VERSION, Measurement, Metrics,
    Unavailable,
};
pub use report::*;
pub use rules::registry::{
    Rule, RuleCategory, RuleMetadata, RuleSetting, RuleSettingMut, builtin_rule, builtin_rules,
};
pub use rules::{CheckedAnalysis, ClassLimits, Limits, RuleDiagnostic, RuleOptions, check};
pub use symplex_core::*;
pub use symplex_parser::{Language, ParseError};

/// Owned facts in source order. All spans share the path in `coverage`.
/// Supply the same UTF-8 source revision to [`ByteSpan::slice`] to read names,
/// signatures or receiver expressions. Bindings are local syntax evidence only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analysis {
    pub language: Language,
    pub coverage: InputCoverage,
    pub declarations: Vec<Declaration>,
    pub imports: Vec<Import>,
    pub exports: Vec<Export>,
    pub references: Vec<Reference>,
    pub calls: Vec<Call>,
    /// Function and arrow candidates with JSX return evidence.
    pub components: Vec<Declaration>,
    pub jsx: Vec<JsxUse>,
}

/// Analyze one buffer without I/O or cross-file resolution. Invalid UTF-8
/// returns failed coverage and empty facts. Recovered trees return incomplete
/// coverage with diagnostics and usable facts from undamaged regions.
///
/// # Errors
/// Returns the parser's path-specific [`ParseError`] if parsing cannot start
/// or the grammar produces an invalid source range.
pub fn analyze(path: LogicalPath, source: &[u8]) -> Result<Analysis, ParseError> {
    let (parsed, facts) = symplex_parser::extract(path, source)?;
    assemble(parsed, facts, str::from_utf8(source).ok())
}

fn assemble(
    parsed: symplex_parser::ParsedInput,
    mut facts: symplex_parser::SyntaxFacts,
    source: Option<&str>,
) -> Result<Analysis, ParseError> {
    let mut react = react::ReactFacts::default();
    if let Some(text) = source {
        let invalid =
            |error| ParseError::InvalidSpan(parsed.coverage.path.clone(), parsed.language, error);
        let bindings = bindings::resolve(&mut facts, text).map_err(invalid)?;
        if parsed.language.supports_react() {
            react = react::classify(&mut facts, &bindings, text).map_err(invalid)?;
        }
    }
    Ok(Analysis {
        language: parsed.language,
        coverage: parsed.coverage,
        declarations: facts.declarations,
        imports: facts.imports,
        exports: facts.exports,
        references: facts.references,
        calls: facts.calls,
        components: react.components,
        jsx: react.jsx,
    })
}

/// Structural facts and measurements of the same source revision.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasuredAnalysis {
    pub analysis: Analysis,
    pub metrics: Metrics,
}

/// Analyze and measure one input with the same coverage and errors as [`analyze`].
/// Incomplete inputs retain reliable callable scores and omit whole-file totals.
/// All reported floating-point values are finite and unrounded.
///
/// ```
/// use symplex_analysis::{analyze_with_metrics, LogicalPath, MEASUREMENT_VERSION};
///
/// let source = "fn run() { if a && b { if c { work() } } }";
/// let result = analyze_with_metrics(LogicalPath::new("lib.rs")?, source.as_bytes())?;
/// assert_eq!(result.metrics.version, MEASUREMENT_VERSION);
/// let run = &result.metrics.callables[0];
/// assert_eq!(run.span, result.analysis.declarations[0].span);
/// assert_eq!((run.cyclomatic, run.cognitive), (4, 4));
/// assert_eq!((run.max_nesting, run.max_logical_operators), (2, 1));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn analyze_with_metrics(
    path: LogicalPath,
    source: &[u8],
) -> Result<MeasuredAnalysis, ParseError> {
    let (parsed, facts, syntax) = symplex_parser::extract_with_metrics(path, source)?;
    measure_input(parsed, facts, syntax, str::from_utf8(source).ok())
}

fn measure_input(
    parsed: symplex_parser::ParsedInput,
    facts: symplex_parser::SyntaxFacts,
    syntax: symplex_parser::MetricFacts,
    text: Option<&str>,
) -> Result<MeasuredAnalysis, ParseError> {
    let analysis = assemble(parsed, facts, text)?;
    let metrics = metrics::measure(syntax, text, analysis.coverage.status).map_err(|error| {
        ParseError::InvalidSpan(analysis.coverage.path.clone(), analysis.language, error)
    })?;
    Ok(MeasuredAnalysis { analysis, metrics })
}

fn generated(path: &LogicalPath, text: &str) -> bool {
    let path = path.as_str();
    match Language::from_path(path) {
        Some(Language::Go) => generated_go(text),
        Some(Language::Python) => path.ends_with(".pyi") || generated_python(path, text),
        Some(Language::JavaScript | Language::Jsx) => {
            path.rsplit_once('.')
                .is_some_and(|(stem, _)| stem.ends_with(".generated"))
                || generated_header(text, generated_marker)
        }
        Some(Language::CSharp) => {
            let lower = path.to_ascii_lowercase();
            [".designer.cs", ".g.cs", ".g.i.cs", ".generated.cs"]
                .iter()
                .any(|suffix| lower.ends_with(suffix))
                || generated_header(text, |line| line.contains("<auto-generated"))
        }
        _ => false,
    }
}

fn generated_go(text: &str) -> bool {
    let mut prefix = text.trim_start_matches('\u{feff}').trim_start();
    while !prefix.is_empty() {
        if prefix.starts_with("//") {
            let (line, rest) = prefix.split_once('\n').unwrap_or((prefix, ""));
            if line.starts_with("// Code generated ")
                && line.trim_end_matches('\r').ends_with(" DO NOT EDIT.")
            {
                return true;
            }
            prefix = rest.trim_start();
        } else if let Some(block) = prefix.strip_prefix("/*") {
            let Some((_, rest)) = block.split_once("*/") else {
                return false;
            };
            prefix = rest.trim_start();
        } else {
            break;
        }
    }
    false
}

fn generated_header(text: &str, matches: impl Fn(&str) -> bool) -> bool {
    let end = text
        .match_indices('\n')
        .nth(15)
        .map_or(text.len(), |(i, _)| i);
    let mut prefix = text[..end].trim_start_matches('\u{feff}').trim_start();
    loop {
        let (comment, rest) = if let Some(line) = prefix.strip_prefix("//") {
            line.split_once('\n').unwrap_or((line, ""))
        } else if let Some(block) = prefix.strip_prefix("/*") {
            block.split_once("*/").unwrap_or((block, ""))
        } else {
            return false;
        };
        if matches(&comment.to_ascii_lowercase()) {
            return true;
        }
        prefix = rest.trim_start();
    }
}

fn generated_python(path: &str, text: &str) -> bool {
    if ["_pb2.py", "_pb2_grpc.py", ".generated.py"]
        .iter()
        .any(|s| path.ends_with(s))
    {
        return true;
    }
    text.trim_start_matches('\u{feff}')
        .lines()
        .take(16)
        .map(str::trim)
        .take_while(|line| line.is_empty() || line.starts_with('#'))
        .any(|line| generated_marker(&line.to_ascii_lowercase()))
}

fn generated_marker(comment: &str) -> bool {
    comment.contains("<auto-generated")
        || comment.contains("@generated")
        || (comment.contains("generated") && comment.contains("do not edit"))
}
