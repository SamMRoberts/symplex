//! Shared source locations, diagnostics, and analysis contracts.
//!
//! A location keeps byte offsets. Supply the matching text to slice or display it.
//!
//! ```
//! use symplex_core::{ByteSpan, LogicalPath, Position, SourceLocation};
//!
//! let source = "aé\nx";
//! let location = SourceLocation {
//!     path: LogicalPath::new("src/example.rs")?,
//!     span: ByteSpan::new(source, 1, 3)?,
//! };
//! assert_eq!(location.span.slice(source)?, "é");
//! assert_eq!(location.positions(source)?.end, Position { line: 1, column: 3 });
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod coverage;
mod findings;
mod location;
mod react;
mod relationships;
mod span;
mod symbols;

pub use coverage::{
    Coverage, Diagnostic, DiagnosticCode, DuplicateInput, InputCoverage, InputStatus,
};
pub use findings::{Confidence, Direction, Evidence, Finding, RuleId, Severity};
pub use location::{InvalidPath, LogicalPath, Position, SourceLocation};
pub use react::{Branch, BranchKind, HookEvidence, JsxKind, JsxUse};
pub use relationships::{Call, CallKind, Export, Import, ImportKind, Reference, Target};
pub use span::{ByteSpan, SpanError};
pub use symbols::{Declaration, DeclarationKind};
