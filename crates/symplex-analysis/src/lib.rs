//! Structural analysis of a single caller-supplied source buffer.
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
mod react;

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
    let (parsed, mut facts) = symplex_parser::extract(path, source)?;
    let mut react = react::ReactFacts::default();
    if let Ok(text) = str::from_utf8(source) {
        let invalid =
            |error| ParseError::InvalidSpan(parsed.coverage.path.clone(), parsed.language, error);
        let bindings = bindings::resolve(&mut facts, text).map_err(invalid)?;
        if parsed.language != Language::Rust {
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
