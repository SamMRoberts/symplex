use crate::ByteSpan;

/// Structural declaration forms, independent of the selected grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclarationKind {
    Module,
    Struct,
    Enum,
    Union,
    Trait,
    Implementation,
    TypeAlias,
    Constant,
    Static,
    Function,
    Method,
    Interface,
    Class,
    ArrowFunction,
    Variable,
}

/// A named declaration in the logical path of its input coverage.
/// All ranges are half-open UTF-8 byte spans in that input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub kind: DeclarationKind,
    /// Written name, or the implemented type for a Rust impl block.
    pub name: ByteSpan,
    /// Entire declaration, including the body.
    pub span: ByteSpan,
    /// Parent declaration's span. Follow these links for the qualified scope.
    pub scope: Option<ByteSpan>,
    /// Header before the body, or the whole declaration for bodyless items.
    pub signature: Option<ByteSpan>,
    /// Explicit visibility modifier only.
    pub visibility: Option<ByteSpan>,
    /// Enclosing direct TypeScript export statement, including its modifiers.
    pub export: Option<ByteSpan>,
}
