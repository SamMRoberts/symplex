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
    go: bool,
    owner: Option<usize>,
    condition: Option<ByteSpan>,
}

impl MetricFacts {
    pub(super) fn collect(
        &mut self,
        root: Node<'_>,
        source: &str,
        language: crate::Language,
    ) -> Result<(), SpanError> {
        // Traverse iteratively, restoring both owner and condition at siblings.
        let mut cursor = root.walk();
        let mut parents = Vec::new();
        let mut context = Context {
            go: language == crate::Language::Go,
            ..Default::default()
        };
        let entry = top_level(root, source)?;
        let has_entry = entry.is_some();
        self.callables.extend(entry);
        loop {
            let node = cursor.node();
            if usable(node) {
                let mut current = context;
                if has_entry && node.kind() == "global_statement" {
                    current.owner = Some(0);
                }
                let child = self.visit(node, cursor.field_name(), source, current)?;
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
        if is_condition(node, field, context.go) {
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
        if is_case(node) {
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

fn is_case(node: Node<'_>) -> bool {
    go_case(node)
        || node.kind() == "switch_case"
        || tested_pattern(node)
        || csharp_case(node)
        || python_case(node)
}

pub(crate) fn go_case(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "expression_case" | "type_case" | "communication_case"
    )
}

fn is_condition(node: Node<'_>, field: Option<&str>, go: bool) -> bool {
    field == Some("condition")
        || (go && go_loop_condition(node))
        || matches!(
            node.kind(),
            "if_clause" | "when_clause" | "catch_filter_clause"
        )
}

// In Go a single for condition has no named field, unlike a three-part clause.
fn go_loop_condition(node: Node<'_>) -> bool {
    node.is_named()
        && !matches!(node.kind(), "block" | "for_clause" | "range_clause")
        && node.parent().is_some_and(|p| p.kind() == "for_statement")
}

fn tested_pattern(node: Node<'_>) -> bool {
    node.kind() == "match_pattern"
        && !node
            .children(&mut node.walk())
            .any(|child| child.kind() == "_")
}

fn boolean(node: Node<'_>) -> Option<BooleanOperator> {
    let operator = match node.kind() {
        "and" | "&&" => BooleanOperator::And,
        "or" | "||" => BooleanOperator::Or,
        _ => return None,
    };
    matches!(
        node.parent()?.kind(),
        "boolean_operator" | "binary_expression" | "let_chain"
    )
    .then_some(operator)
}

// A damaged body has no reliable owner. Descending into it would silently
// charge its decisions to the surrounding scope.
fn usable(node: Node<'_>) -> bool {
    if crate::symbols::python::missing_body(node) {
        return false;
    }
    if node.is_error() || node.is_missing() {
        return false;
    }
    !node.has_error() || !(is_callable(node) || bound_callable(node).is_some())
}

pub(crate) fn is_callable(node: Node<'_>) -> bool {
    if matches!(node.kind(), "property_declaration" | "indexer_declaration") {
        return node
            .child_by_field_name("value")
            .is_some_and(|c| c.kind() == "arrow_expression_clause");
    }
    if node.kind() == "anonymous_method_expression" {
        return true;
    }
    matches!(
        node.kind(),
        "func_literal"
            | "function_definition"
            | "lambda"
            | "method_declaration"
            | "constructor_declaration"
            | "destructor_declaration"
            | "operator_declaration"
            | "conversion_operator_declaration"
            | "accessor_declaration"
            | "local_function_statement"
            | "lambda_expression"
            | "function_item"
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
    let parameters = parameters(node, source);
    Ok(CallableSyntax {
        span: checked_span(declaration, source)?,
        first_row: declaration.start_position().row,
        last_row: declaration.end_position().row,
        parameters,
        flow: Flow::default(),
    })
}

fn parameters(node: Node<'_>, source: &str) -> Vec<ParameterKind> {
    let Some(list) = node.child_by_field_name("parameters") else {
        return node
            .child_by_field_name("parameter")
            .map(|_| ParameterKind::Value)
            .into_iter()
            .collect();
    };
    if list.kind() == "implicit_parameter" {
        return vec![ParameterKind::Value];
    }
    let mut result = Vec::new();
    for param in list.named_children(&mut list.walk()) {
        if param.is_extra()
            || matches!(
                param.kind(),
                "attribute_item" | "positional_separator" | "keyword_separator"
            )
        {
            continue;
        }
        if param.kind() == "parameter_declaration" {
            let count = param
                .children_by_field_name("name", &mut param.walk())
                .count();
            result.extend(std::iter::repeat_n(ParameterKind::Value, count.max(1)));
        } else if result.is_empty()
            && crate::symbols::python::method(node)
            && crate::symbols::python::parameter_name(param)
                .is_some_and(|id| matches!(&source[id.byte_range()], "self" | "cls"))
        {
            result.push(ParameterKind::Receiver);
        } else {
            result.push(parameter(param));
        }
    }
    result
}

fn parameter(node: Node<'_>) -> ParameterKind {
    let pattern = node.child_by_field_name("pattern").unwrap_or(node);
    match pattern.kind() {
        "self_parameter" | "self" => ParameterKind::Receiver,
        "this" => ParameterKind::TypeOnlyThis,
        _ => ParameterKind::Value,
    }
}

fn conditional_kind(node: Node<'_>) -> ControlKind {
    if node.parent().is_some_and(|p| {
        p.kind() == "else_clause" || p.child_by_field_name("alternative") == Some(node)
    }) {
        ControlKind::ElseIf
    } else {
        ControlKind::If
    }
}

fn control(node: Node<'_>) -> Option<ControlKind> {
    use ControlKind::*;
    Some(match node.kind() {
        "elif_clause" => ElseIf,
        "if_expression" | "if_statement" => conditional_kind(node),
        "for_expression" | "while_expression" | "loop_expression" | "for_statement"
        | "for_in_statement" | "while_statement" | "do_statement" | "foreach_statement"
        | "for_in_clause" => Loop,
        "match_statement" | "match_expression" => Match,
        "expression_switch_statement"
        | "type_switch_statement"
        | "select_statement"
        | "switch_expression"
        | "switch_statement" => Switch,
        "if_clause" | "when_clause" | "catch_filter_clause" => Guard,
        "except_clause" | "catch_clause" => Catch,
        "conditional_expression" | "ternary_expression" => Ternary,
        _ => return None,
    })
}

pub(crate) fn python_case(node: Node<'_>) -> bool {
    node.kind() == "case_clause"
        && (node.child_by_field_name("guard").is_some()
            || node
                .named_child(0)
                .and_then(|p| p.child(0))
                .is_some_and(|p| p.kind() != "_"))
}

pub(crate) fn csharp_case(node: Node<'_>) -> bool {
    match node.kind() {
        "switch_section" => node.child(0).is_some_and(|c| c.kind() == "case"),
        "switch_expression_arm" => {
            node.named_child(0).is_some_and(|c| c.kind() != "discard")
                || node
                    .named_child(1)
                    .is_some_and(|c| c.kind() == "when_clause")
        }
        _ => false,
    }
}

fn top_level(root: Node<'_>, text: &str) -> Result<Option<CallableSyntax>, SpanError> {
    if root.kind() != "compilation_unit" {
        return Ok(None);
    }
    let mut cursor = root.walk();
    let mut globals = root
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "global_statement");
    let Some(first) = globals.next() else {
        return Ok(None);
    };
    let mut last = first;
    for n in globals {
        if n.has_error() {
            return Ok(None);
        }
        last = n;
    }
    if first.has_error() {
        return Ok(None);
    }
    Ok(Some(CallableSyntax {
        span: ByteSpan::new(text, first.start_byte(), last.end_byte())?,
        first_row: first.start_position().row,
        last_row: last.end_position().row,
        parameters: vec![],
        flow: Flow::default(),
    }))
}
