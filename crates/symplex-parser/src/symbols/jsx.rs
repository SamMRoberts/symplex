use super::{Context, SyntaxFacts, checked_span};
use symplex_core::{Branch, BranchKind, ByteSpan, SpanError};
use tree_sitter::Node;

/// Opening tag before component and binding analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JsxTag {
    pub span: ByteSpan,
    pub name: ByteSpan,
    /// First identifier in a possibly qualified tag.
    pub root: ByteSpan,
    /// Simple lowercase and hyphenated JSX names are intrinsic elements.
    pub intrinsic: bool,
    pub caller: Option<ByteSpan>,
}

impl SyntaxFacts {
    pub(super) fn jsx(
        &mut self,
        node: Node<'_>,
        source: &str,
        context: &mut Context,
    ) -> Result<(), SpanError> {
        if let Some(caller) = context.caller
            && returned(node)
        {
            self.jsx_returns.push(caller);
        }
        let tag = node.child_by_field_name("open_tag").unwrap_or(node);
        if let Some(name) = tag.child_by_field_name("name") {
            let mut root = name;
            while let Some(object) = root.child_by_field_name("object") {
                root = object;
            }
            let name = checked_span(name, source)?;
            let root = checked_span(root, source)?;
            let text = name.slice(source)?;
            let intrinsic =
                name == root && (text.starts_with(char::is_lowercase) || text.contains('-'));
            if intrinsic {
                context.non_reference = Some(name);
            }
            self.tags.push(JsxTag {
                span: checked_span(tag, source)?,
                name,
                root,
                intrinsic,
                caller: context.caller,
            });
        }
        Ok(())
    }
}

fn returned(mut node: Node<'_>) -> bool {
    while let Some(parent) = node.parent() {
        match parent.kind() {
            "return_statement" => return true,
            "arrow_function" => return parent.child_by_field_name("body") == Some(node),
            "parenthesized_expression" | "as_expression" | "satisfies_expression" => {}
            "ternary_expression" if parent.child_by_field_name("condition") != Some(node) => {}
            "binary_expression" if short_circuit(parent, node) => {}
            _ => break,
        }
        node = parent;
    }
    false
}

fn short_circuit(parent: Node<'_>, node: Node<'_>) -> bool {
    parent.child_by_field_name("right") == Some(node)
        && parent
            .child_by_field_name("operator")
            .is_some_and(|op| matches!(op.kind(), "&&" | "||" | "??"))
}

pub(super) fn branch(node: Node<'_>, source: &str) -> Result<Option<Branch>, SpanError> {
    let Some(parent) = node.parent() else {
        return Ok(None);
    };
    let field = |key| parent.child_by_field_name(key) == Some(node);
    let kind = match parent.kind() {
        "if_statement" | "ternary_expression" if field("consequence") => BranchKind::Consequence,
        "if_statement" | "ternary_expression" if field("alternative") => BranchKind::Alternative,
        "binary_expression" if short_circuit(parent, node) => BranchKind::ShortCircuit,
        "switch_body" if matches!(node.kind(), "switch_case" | "switch_default") => {
            BranchKind::SwitchCase
        }
        "for_statement" | "for_in_statement" | "while_statement" | "do_statement"
            if field("body") =>
        {
            BranchKind::LoopBody
        }
        _ => return Ok(None),
    };
    Ok(Some(Branch {
        kind,
        span: checked_span(node, source)?,
    }))
}
