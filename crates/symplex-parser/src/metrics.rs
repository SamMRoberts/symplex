//! Syntax for measurement. Keep policy and arithmetic in analysis.
mod tokens;
pub use tokens::{Token, TokenKind};

use symplex_core::{ByteSpan, SpanError};
use tree_sitter::Node;

use crate::{checked_span, symbols::bound_callable};

/// Syntax in source order, omitting damaged callables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MetricFacts {
    pub callables: Vec<CallableSyntax>,
    pub top_level: Flow,
    pub tokens: Vec<Token>,
}

/// One body-bearing callable. Rows are zero-based and inclusive.
/// Nested callables get independent control lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallableSyntax {
    pub span: ByteSpan,
    pub first_row: usize,
    pub last_row: usize,
    pub parameters: Vec<ParameterKind>,
    pub flow: Flow,
}

/// Independent syntax at file level or within one callable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flow {
    pub controls: Vec<Control>,
    /// Non-default cases and match patterns other than a bare wildcard.
    pub cases: Vec<ByteSpan>,
    pub booleans: Vec<Boolean>,
}

/// A short-circuit operator in source order. A condition is absent for
/// ordinary expressions such as JSX children or return values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boolean {
    pub operator: BooleanOperator,
    pub condition: Option<ByteSpan>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BooleanOperator {
    And,
    Or,
}

/// One entry per declared parameter, regardless of pattern width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterKind {
    Value,
    Receiver,
    TypeOnlyThis,
}

/// A syntactic control structure including all of its alternatives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Control {
    pub span: ByteSpan,
    pub kind: ControlKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    If,
    ElseIf,
    Loop,
    Match,
    Guard,
    Switch,
    Catch,
    Ternary,
}

#[derive(Clone, Copy, Default)]
struct Context {
    owner: Option<usize>,
    condition: Option<ByteSpan>,
}

impl MetricFacts {
    pub(super) fn collect(&mut self, root: Node<'_>, source: &str) -> Result<(), SpanError> {
        // Traverse iteratively, restoring both owner and condition at siblings.
        let mut cursor = root.walk();
        let mut parents = Vec::new();
        let mut context = Context::default();
        loop {
            let node = cursor.node();
            if usable(node) {
                let child = self.visit(node, cursor.field_name(), source, context)?;
                if let Some(token) = tokens::token(node, source)? {
                    self.tokens.push(token);
                } else if cursor.goto_first_child() {
                    parents.push(context);
                    context = child;
                    continue;
                }
            }
            while !cursor.goto_next_sibling() {
                let Some(parent) = parents.pop() else {
                    return Ok(());
                };
                cursor.goto_parent();
                context = parent;
            }
        }
    }

    fn visit(
        &mut self,
        node: Node<'_>,
        field: Option<&str>,
        source: &str,
        mut context: Context,
    ) -> Result<Context, SpanError> {
        if is_callable(node) {
            context.owner = Some(self.callables.len());
            context.condition = None;
            self.callables.push(callable(node, source)?);
        }
        let flow = match context.owner {
            Some(index) => &mut self.callables[index].flow,
            None => &mut self.top_level,
        };
        if field == Some("condition") {
            let span = checked_span(node, source)?;
            context.condition = Some(span);
            if node.parent().is_some_and(|p| p.kind() == "match_pattern") {
                flow.controls.push(Control {
                    span,
                    kind: ControlKind::Guard,
                });
            }
        }
        if let Some(kind) = control(node) {
            flow.controls.push(Control {
                span: checked_span(node, source)?,
                kind,
            });
        }
        if node.kind() == "switch_case" || tested_pattern(node) {
            flow.cases.push(checked_span(node, source)?);
        }
        if let Some(operator) = boolean(node) {
            flow.booleans.push(Boolean {
                operator,
                condition: context.condition,
            });
        }
        Ok(context)
    }
}

fn tested_pattern(node: Node<'_>) -> bool {
    node.kind() == "match_pattern"
        && !node
            .children(&mut node.walk())
            .any(|child| child.kind() == "_")
}

fn boolean(node: Node<'_>) -> Option<BooleanOperator> {
    let operator = match node.kind() {
        "&&" => BooleanOperator::And,
        "||" => BooleanOperator::Or,
        _ => return None,
    };
    matches!(node.parent()?.kind(), "binary_expression" | "let_chain").then_some(operator)
}

// A damaged body has no reliable owner. Descending into it would silently
// charge its decisions to the surrounding scope.
fn usable(node: Node<'_>) -> bool {
    if node.is_error() || node.is_missing() {
        return false;
    }
    !node.has_error() || !(is_callable(node) || bound_callable(node).is_some())
}

pub(crate) fn is_callable(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "function_item"
            | "closure_expression"
            | "function_declaration"
            | "generator_function_declaration"
            | "method_definition"
            | "arrow_function"
            | "function_expression"
            | "generator_function"
    ) && node.child_by_field_name("body").is_some()
}

fn callable(node: Node<'_>, source: &str) -> Result<CallableSyntax, SpanError> {
    let declaration = node
        .parent()
        .filter(|p| bound_callable(*p) == Some(node))
        .unwrap_or(node);
    let mut parameters = Vec::new();
    if let Some(list) = node.child_by_field_name("parameters") {
        for param in list.named_children(&mut list.walk()) {
            if !param.is_extra() && param.kind() != "attribute_item" {
                parameters.push(parameter(param));
            }
        }
    } else if node.child_by_field_name("parameter").is_some() {
        parameters.push(ParameterKind::Value);
    }
    Ok(CallableSyntax {
        span: checked_span(declaration, source)?,
        first_row: declaration.start_position().row,
        last_row: declaration.end_position().row,
        parameters,
        flow: Flow::default(),
    })
}

fn parameter(node: Node<'_>) -> ParameterKind {
    let pattern = node.child_by_field_name("pattern").unwrap_or(node);
    match pattern.kind() {
        "self_parameter" | "self" => ParameterKind::Receiver,
        "this" => ParameterKind::TypeOnlyThis,
        _ => ParameterKind::Value,
    }
}

fn control(node: Node<'_>) -> Option<ControlKind> {
    use ControlKind::*;
    Some(match node.kind() {
        "if_expression" | "if_statement"
            if node.parent().is_some_and(|p| p.kind() == "else_clause") =>
        {
            ElseIf
        }
        "if_expression" | "if_statement" => If,
        "for_expression" | "while_expression" | "loop_expression" | "for_statement"
        | "for_in_statement" | "while_statement" | "do_statement" => Loop,
        "match_expression" => Match,
        "switch_statement" => Switch,
        "catch_clause" => Catch,
        "ternary_expression" => Ternary,
        _ => return None,
    })
}
