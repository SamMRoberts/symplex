use symplex_core::{ByteSpan, SpanError};
use tree_sitter::Node;

use crate::checked_span;

/// An indivisible lexical range and its zero-based start row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub span: ByteSpan,
    pub row: usize,
    pub kind: TokenKind,
}

/// Syntax classes for analysis. Strings and comments can have grammar
/// children but are emitted only once. Template substitutions stay traversable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Name,
    Literal,
    Comment,
    Symbol,
}

pub(super) fn token(node: Node<'_>, source: &str) -> Result<Option<Token>, SpanError> {
    use TokenKind::*;
    let kind = match node.kind() {
        "line_comment" | "block_comment" | "comment" | "html_comment" | "shebang"
        | "hash_bang_line" => Comment,
        "package_identifier"
        | "label_name"
        | "identifier"
        | "type_identifier"
        | "property_identifier"
        | "private_property_identifier"
        | "field_identifier"
        | "shorthand_field_identifier"
        | "shorthand_property_identifier"
        | "shorthand_property_identifier_pattern"
        | "statement_identifier"
        | "metavariable"
        | "self"
        | "this"
        | "this_type"
        | "super"
        | "crate"
        | "primitive_type"
        | "predefined_type" => Name,
        "int_literal"
        | "imaginary_literal"
        | "rune_literal"
        | "interpreted_string_literal"
        | "nil"
        | "iota"
        | "integer"
        | "float"
        | "none"
        | "integer_literal"
        | "real_literal"
        | "null_literal"
        | "verbatim_string_literal"
        | "float_literal"
        | "boolean_literal"
        | "char_literal"
        | "string_literal"
        | "raw_string_literal"
        | "string"
        | "number"
        | "regex"
        | "true"
        | "false"
        | "null"
        | "undefined"
        | "jsx_text"
        | "html_character_reference"
        | "string_fragment"
        | "escape_sequence" => Literal,
        _ if node.child_count() == 0 => Symbol,
        _ => return Ok(None),
    };
    Ok(Some(Token {
        span: checked_span(node, source)?,
        row: node.start_position().row,
        kind,
    }))
}
