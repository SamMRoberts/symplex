use crate::{ByteSpan, Target};

/// Nearest enclosing conditional region within the same callable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Branch {
    pub kind: BranchKind,
    /// Branch body or conditionally evaluated expression.
    pub span: ByteSpan,
}

/// Syntactic context only, without control-flow analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BranchKind {
    Consequence,
    Alternative,
    ShortCircuit,
    SwitchCase,
    LoopBody,
}

/// Evidence for a hook-shaped call. No rule decision is implied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookEvidence {
    /// A runtime import from React. The original hook spelling is preserved
    /// even if the local binding is an alias or namespace.
    ReactImport { binding: ByteSpan, hook: ByteSpan },
    /// The written name alone suggests a hook.
    Tentative,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsxKind {
    Intrinsic,
    ComponentReference,
}

/// One opening or self-closing tag, excluding nameless fragments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsxUse {
    pub span: ByteSpan,
    pub name: ByteSpan,
    pub kind: JsxKind,
    /// Immediate callable, including any nested callback.
    pub caller: Option<ByteSpan>,
    /// Enclosing component candidate's declaration span, if present.
    pub component: Option<ByteSpan>,
    /// Lexical binding of the tag's root identifier, never proof of rendering.
    pub target: Target,
}
