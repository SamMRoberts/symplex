use super::{Context, SyntaxFacts, checked_span};
use symplex_core::{ByteSpan, Call, CallKind, Reference, SpanError, Target};
use tree_sitter::Node;

impl SyntaxFacts {
    pub(super) fn occurrence(
        &mut self,
        node: Node<'_>,
        source: &str,
        context: Context,
    ) -> Result<(), SpanError> {
        let Some(parent) = node.parent() else {
            return Ok(());
        };
        let name = checked_span(node, source)?;
        if context.non_reference == Some(name) {
            return Ok(());
        }
        if let Some(scope) = binding_scope(node, context.lexical, source)? {
            self.bindings.push((name, scope));
            return Ok(());
        }
        if matches!(
            parent.kind(),
            "type_parameter"
                | "field_declaration"
                | "property_signature"
                | "pair"
                | "field_definition"
                | "public_field_definition"
                | "jsx_attribute"
                | "pair_pattern"
        ) && parent.named_child(0) == Some(node)
        {
            return Ok(());
        }
        let receiver = member(parent)
            .filter(|(field, _)| *field == node)
            .map(|(_, object)| object);
        self.references
            .push(reference(node, receiver, source, context)?);
        Ok(())
    }

    pub(super) fn call(
        &mut self,
        node: Node<'_>,
        source: &str,
        context: Context,
    ) -> Result<(), SpanError> {
        let Some(mut function) = node
            .child_by_field_name("function")
            .or_else(|| node.child_by_field_name("constructor"))
            .or_else(|| node.child_by_field_name("type"))
        else {
            return Ok(());
        };
        if function.kind() == "generic_function" {
            function = function.child_by_field_name("function").unwrap_or(function);
        }
        let (name, receiver) = match member(function) {
            Some((field, object)) => (field, Some(object)),
            None => (function, None),
        };
        let kind = match (node.kind(), receiver, function.kind()) {
            ("new_expression" | "object_creation_expression", _, _) => CallKind::Constructor,
            (_, Some(_), _) => CallKind::Member,
            (_, _, "identifier") => CallKind::Direct,
            _ => CallKind::Dynamic,
        };
        self.calls.push(Call {
            kind,
            span: checked_span(node, source)?,
            callee: reference(name, receiver, source, context)?,
            branch: context.branch,
            hook: None,
        });
        Ok(())
    }
}

fn reference(
    name: Node<'_>,
    receiver: Option<Node<'_>>,
    source: &str,
    context: Context,
) -> Result<Reference, SpanError> {
    Ok(Reference {
        name: checked_span(name, source)?,
        receiver: receiver.map(|n| checked_span(n, source)).transpose()?,
        caller: context.caller,
        target: Target::Unknown,
    })
}

fn member(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let (field, receiver) = match node.kind() {
        "selector_expression" => ("field", "operand"),
        "attribute" => ("attribute", "object"),
        "field_expression" => ("field", "value"),
        "member_access_expression" => ("name", "expression"),
        "member_expression" => ("property", "object"),
        "scoped_identifier" => ("name", "path"),
        _ => return None,
    };
    Some((
        node.child_by_field_name(field)?,
        node.child_by_field_name(receiver)?,
    ))
}

fn binding_scope(
    node: Node<'_>,
    scope: ByteSpan,
    source: &str,
) -> Result<Option<ByteSpan>, SpanError> {
    let node = pattern_root(node);
    let Some(parent) = node.parent() else {
        return Ok(None);
    };
    let field = |key| parent.child_by_field_name(key) == Some(node);
    match parent.kind() {
        "let_declaration" if field("pattern") => {
            ByteSpan::new(source, parent.end_byte(), scope.end()).map(Some)
        }
        "closure_parameters" | "formal_parameters" => Ok(Some(scope)),
        "catch_declaration" | "required_parameter" | "optional_parameter" | "parameter"
            if field("pattern") || field("name") =>
        {
            Ok(Some(scope))
        }
        "arrow_function" | "catch_clause" if field("parameter") => Ok(Some(scope)),
        "variable_declarator" | "function_expression" if field("name") => Ok(Some(scope)),
        "for_in_statement" if field("left") && parent.child_by_field_name("kind").is_some() => {
            Ok(Some(scope))
        }
        _ => Ok(None),
    }
}

// Follow only the binding side of patterns. Default values remain references.
fn pattern_root(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node.parent() {
        let field = |key| parent.child_by_field_name(key) == Some(node);
        match parent.kind() {
            "pair_pattern" if field("value") => {}
            "assignment_pattern" | "object_assignment_pattern" if field("left") => {}
            "object_pattern" | "array_pattern" | "rest_pattern" | "tuple_pattern"
            | "mut_pattern" | "ref_pattern" => {}
            _ => break,
        }
        node = parent;
    }
    node
}
