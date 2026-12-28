use std::sync::Arc;

use crate::ByteSpan;

/// Evidence within one input. A binding identifies a spelling in lexical scope,
/// without resolving an imported module or inferring a runtime value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Unknown,
    /// Name span of the declaration, parameter, local or import binding.
    Binding(ByteSpan),
    /// Possible name spans in source order, never confirmed targets.
    Candidates(Arc<[ByteSpan]>),
}

/// One written use. All ranges belong to the accompanying input coverage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub name: ByteSpan,
    /// Expression before a member or path separator.
    pub receiver: Option<ByteSpan>,
    /// Enclosing declaration or anonymous callable span, absent at file scope.
    pub caller: Option<ByteSpan>,
    pub target: Target,
}

/// How the callee is written, without assuming its runtime type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallKind {
    Direct,
    Member,
    Constructor,
    Dynamic,
}

/// One invocation, including its arguments. The callee of a dynamic call
/// can be an entire expression with an unknown target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub kind: CallKind,
    pub span: ByteSpan,
    pub callee: Reference,
    pub branch: Option<crate::Branch>,
    pub hook: Option<crate::HookEvidence>,
}

/// Syntax of a single imported binding or a side-effect-only import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportKind {
    Named,
    Default,
    Namespace,
    Wildcard,
    SideEffect,
}

/// One import per specifier. Rust use trees share the full argument range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Import {
    pub kind: ImportKind,
    pub span: ByteSpan,
    /// Module specifier, namespace or Rust use argument.
    pub source: ByteSpan,
    pub name: Option<ByteSpan>,
    pub alias: Option<ByteSpan>,
    pub type_only: bool,
    pub caller: Option<ByteSpan>,
}

impl Import {
    /// Name introduced into local scope, when present.
    pub fn local_name(&self) -> Option<ByteSpan> {
        self.alias.or(self.name)
    }
}

/// Direct export, export specifier or re-export. A wildcard may lack a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Export {
    pub span: ByteSpan,
    pub name: Option<ByteSpan>,
    pub alias: Option<ByteSpan>,
    pub source: Option<ByteSpan>,
    pub caller: Option<ByteSpan>,
}
