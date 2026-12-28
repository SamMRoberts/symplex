use symplex_core::{ByteSpan, SpanError};
use tree_sitter::Node;

use crate::checked_span;

/// Grammar facts for local checks from the same tree as the symbol records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalFacts {
    pub additional: crate::additional::Facts,
    /// Requested only for repository duplication scans.
    pub duplicates: Option<crate::DuplicateFacts>,
    pub literals: Option<Vec<crate::Literal>>,
    pub macro_arguments: Vec<ByteSpan>,
    pub empty_handlers: Vec<crate::Site>,
    pub mutable_globals: Vec<crate::Site>,
    pub private_bindings: Vec<crate::Site>,
    pub sequences: Vec<crate::Sequence>,

    /// Rust dot invocations without arguments, in call order.
    pub empty_methods: Vec<RustMethod>,
    /// Predefined TypeScript types within explicit annotations.
    pub annotated_types: Vec<AnnotatedType>,
    /// Rust functions and methods with a macro as their sole expression.
    pub macro_bodies: Vec<MacroBody>,
}

/// A zero-argument Rust method invocation, without type information.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RustMethod {
    /// Index in the accompanying [`crate::SyntaxFacts::calls`].
    pub call_index: usize,
    /// Enclosing callable or declaration, including a constant initializer.
    pub owner: Option<ByteSpan>,
    /// Within an explicit test item or test-only scope.
    pub in_test: bool,
}

/// A predefined type and the nearest enclosing TypeScript annotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnnotatedType {
    pub span: ByteSpan,
    pub annotation: ByteSpan,
    /// Innermost declaration or anonymous callable.
    pub owner: Option<ByteSpan>,
}

/// One macro invocation occupying the entire Rust function body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MacroBody {
    pub owner: ByteSpan,
    /// Invocation excluding any trailing semicolon.
    pub span: ByteSpan,
    /// Written macro path before the exclamation mark.
    pub name: ByteSpan,
    pub in_test: bool,
}

pub(crate) fn empty_method(node: Node<'_>) -> bool {
    node.child_by_field_name("function")
        .is_some_and(|f| f.kind() == "field_expression")
        && node
            .child_by_field_name("arguments")
            .is_some_and(|args| args.named_children(&mut args.walk()).all(|n| n.is_extra()))
}

pub(crate) fn test_scope(node: Node<'_>, source: &str) -> Result<bool, SpanError> {
    if matches!(node.kind(), "source_file" | "declaration_list" | "block") {
        for item in node
            .named_children(&mut node.walk())
            .filter(|n| !n.is_extra())
        {
            if item.kind() != "inner_attribute_item" {
                break;
            }
            if test_attribute(item, source)? {
                return Ok(true);
            }
        }
    } else if matches!(node.kind(), "let_declaration" | "expression_statement")
        || (node.kind().ends_with("_item")
            && !matches!(node.kind(), "attribute_item" | "inner_attribute_item"))
    {
        let previous =
            std::iter::successors(node.prev_named_sibling(), |item| item.prev_named_sibling());
        for item in previous
            .filter(|n| !n.is_extra())
            .take_while(|n| n.kind() == "attribute_item")
        {
            if test_attribute(item, source)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn test_attribute(item: Node<'_>, source: &str) -> Result<bool, SpanError> {
    let Some(attr) = item
        .named_children(&mut item.walk())
        .find(|n| n.kind() == "attribute")
    else {
        return Ok(false);
    };
    let Some(path) = attr.named_child(0) else {
        return Ok(false);
    };
    if item.has_error() || attr.child_by_field_name("value").is_some() {
        return Ok(false);
    }
    let name = path.child_by_field_name("name").unwrap_or(path);
    if checked_span(name, source)?.slice(source)? == "test" {
        return Ok(true);
    }
    let Some(args) = attr.child_by_field_name("arguments") else {
        return Ok(false);
    };
    if checked_span(path, source)?.slice(source)? != "cfg" {
        return Ok(false);
    }
    let mut cursor = args.walk();
    let mut tokens = args.named_children(&mut cursor).filter(|n| !n.is_extra());
    let Some(flag) = tokens.next() else {
        return Ok(false);
    };
    Ok(tokens.next().is_none() && checked_span(flag, source)?.slice(source)? == "test")
}

pub(crate) fn macro_body(
    node: Node<'_>,
    owner: ByteSpan,
    in_test: bool,
    source: &str,
) -> Result<Option<MacroBody>, SpanError> {
    let Some(body) = node.child_by_field_name("body") else {
        return Ok(None);
    };
    let mut cursor = body.walk();
    let mut items = body.named_children(&mut cursor).filter(|n| !n.is_extra());
    let Some(item) = items.next() else {
        return Ok(None);
    };
    if items.next().is_some() {
        return Ok(None);
    }
    let invocation = if item.kind() == "expression_statement" {
        item.named_child(0).unwrap_or(item)
    } else {
        item
    };
    if invocation.kind() != "macro_invocation" {
        return Ok(None);
    }
    let Some(name) = invocation.child_by_field_name("macro") else {
        return Ok(None);
    };
    Ok(Some(MacroBody {
        owner,
        span: checked_span(invocation, source)?,
        name: checked_span(name, source)?,
        in_test,
    }))
}
