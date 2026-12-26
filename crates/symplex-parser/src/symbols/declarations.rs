use super::{Language, checked_span};
use symplex_core::{ByteSpan, Declaration, DeclarationKind, SpanError};
use tree_sitter::Node;

pub(super) fn kind(node: Node<'_>, language: Language) -> Option<DeclarationKind> {
    match language {
        Language::Rust => rust_kind(node),
        Language::TypeScript | Language::Tsx => typescript_kind(node),
    }
}

// A damaged member need not invalidate the enclosing type or module header.
pub(super) fn reliable_header(node: Node<'_>, kind: DeclarationKind) -> bool {
    use DeclarationKind::*;
    if !matches!(kind, Module | Implementation | Class | Interface | Trait) {
        return false;
    }
    let Some(body) = node.child_by_field_name("body") else {
        return false;
    };
    !body.is_missing()
        && node
            .children(&mut node.walk())
            .all(|child| child == body || !child.has_error())
}

pub(super) fn declaration(
    node: Node<'_>,
    source: &str,
    kind: DeclarationKind,
    scope: Option<ByteSpan>,
) -> Result<Option<Declaration>, SpanError> {
    let field = if kind == DeclarationKind::Implementation {
        "type"
    } else {
        "name"
    };
    let Some(name) = node.child_by_field_name(field) else {
        return Ok(None);
    };
    let span = checked_span(node, source)?;
    let callable = bound_callable(node).unwrap_or(node);
    let end = callable
        .child_by_field_name("body")
        .map_or(span.end(), |body| body.start_byte());
    let header = ByteSpan::new(source, span.start(), end)?
        .slice(source)?
        .trim_end();
    let visibility = node
        .named_children(&mut node.walk())
        .find(|n| matches!(n.kind(), "visibility_modifier" | "accessibility_modifier"))
        .map(|n| checked_span(n, source))
        .transpose()?;
    Ok(Some(Declaration {
        kind,
        name: checked_span(name, source)?,
        span,
        scope,
        signature: Some(ByteSpan::new(
            source,
            span.start(),
            span.start() + header.len(),
        )?),
        visibility,
        export: direct_export(node)
            .map(|n| checked_span(n, source))
            .transpose()?,
    }))
}

fn rust_kind(node: Node<'_>) -> Option<DeclarationKind> {
    use DeclarationKind::*;
    Some(match node.kind() {
        "mod_item" => Module,
        "struct_item" => Struct,
        "enum_item" => Enum,
        "union_item" => Union,
        "trait_item" => Trait,
        "impl_item" => Implementation,
        "type_item" => TypeAlias,
        "const_item" => Constant,
        "static_item" => Static,
        "function_item" | "function_signature_item" => {
            let owner = node.parent().and_then(|p| p.parent());
            if owner.is_some_and(|n| matches!(n.kind(), "impl_item" | "trait_item")) {
                Method
            } else {
                Function
            }
        }
        _ => return None,
    })
}

fn typescript_kind(node: Node<'_>) -> Option<DeclarationKind> {
    use DeclarationKind::*;
    Some(match node.kind() {
        "internal_module" | "module" => Module,
        "class_declaration" | "abstract_class_declaration" => Class,
        "interface_declaration" => Interface,
        "enum_declaration" => Enum,
        "type_alias_declaration" => TypeAlias,
        "function_declaration" | "generator_function_declaration" | "function_signature" => {
            Function
        }
        "method_definition" | "method_signature" | "abstract_method_signature" => Method,
        "variable_declarator" if node.child_by_field_name("name")?.kind() == "identifier" => {
            match bound_callable(node).map(|n| n.kind()) {
                Some("arrow_function") => ArrowFunction,
                Some(_) => Function,
                None => Variable,
            }
        }
        _ => return None,
    })
}

pub(super) fn bound_callable(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() != "variable_declarator" {
        return None;
    }
    node.child_by_field_name("value").filter(|n| {
        matches!(
            n.kind(),
            "arrow_function" | "function_expression" | "generator_function"
        )
    })
}

fn direct_export(node: Node<'_>) -> Option<Node<'_>> {
    let mut parent = node.parent()?;
    if matches!(
        parent.kind(),
        "lexical_declaration" | "variable_declaration"
    ) {
        parent = parent.parent()?;
    }
    (parent.kind() == "export_statement").then_some(parent)
}
