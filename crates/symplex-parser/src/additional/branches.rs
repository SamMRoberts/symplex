use super::*;
use crate::patterns::{always_exits, executable};

fn empty(node: Node<'_>) -> bool {
    node.kind() == "empty_statement"
        || matches!(node.kind(), "statement_block" | "block") && !items(node).any(executable)
}

// Compare intact syntax, preserving operators, identifiers and literal contents.
// Limit work per comparison on deeply nested or generated branches.
fn identical<'a>(left: Node<'a>, right: Node<'a>, text: &str) -> bool {
    const MAX_PAIRS: usize = 4096;
    let mut pending = vec![(left, right)];
    for _ in 0..MAX_PAIRS {
        let Some((a, b)) = pending.pop() else {
            return true;
        };
        if a.kind() != b.kind() {
            return false;
        }
        if a.child_count() == 0
            || matches!(
                a.kind(),
                "string" | "string_literal" | "raw_string_literal" | "template_string"
            )
        {
            if text.get(a.byte_range()) != text.get(b.byte_range()) {
                return false;
            }
            continue;
        }
        if a.child_count().max(b.child_count()) as usize > MAX_PAIRS - pending.len() {
            return false;
        }
        let children = |node: Node<'a>| {
            node.children(&mut node.walk())
                .filter(|v| !v.is_extra())
                .collect::<Vec<_>>()
        };
        let (x, y) = (children(a), children(b));
        if x.len() != y.len() {
            return false;
        }
        pending.extend(x.into_iter().zip(y));
    }
    false
}

impl Facts {
    pub(super) fn condition(
        &mut self,
        node: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        if let Some(c) = node.child_by_field_name("condition") {
            // Follow logical operands, never arguments passed to another function.
            let mut pending = vec![c];
            while let Some(expr) = pending.pop() {
                match expr.kind() {
                    "identifier" => self.conditions.push(site(expr, text, scope)?),
                    "boolean_operator"
                    | "not_operator"
                    | "parenthesized_expression"
                    | "unary_expression"
                    | "binary_expression" => pending.extend(items(expr)),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    pub(super) fn ternary(
        &mut self,
        node: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        if let (Some(yes), Some(no)) = (
            node.child_by_field_name("consequence"),
            node.child_by_field_name("alternative"),
        ) && identical(yes, no, text)
        {
            self.identical.push(site(node, text, scope)?);
        }
        Ok(())
    }

    pub(super) fn conditional(
        &mut self,
        node: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        self.condition(node, text, scope)?;
        let Some(yes) = node.child_by_field_name("consequence") else {
            return Ok(());
        };
        if empty(yes) {
            self.empty.push(site(yes, text, scope)?)
        }
        let Some(alt) = node.child_by_field_name("alternative") else {
            return Ok(());
        };
        if alt.kind() == "elif_clause" {
            return Ok(());
        }
        let Some(no) = items(alt).next() else {
            return Ok(());
        };
        if empty(no) {
            self.empty.push(site(no, text, scope)?)
        } else if identical(yes, no, text) {
            self.identical.push(site(node, text, scope)?)
        }
        let statement = node.kind() == "if_statement"
            || node.parent().is_some_and(|p| {
                p.kind() == "expression_statement" && p.next_named_sibling().is_some()
            });
        if statement && always_exits(yes, false) {
            self.after_exit.push(site(alt, text, scope)?)
        }
        Ok(())
    }

    pub(super) fn exceptions(
        &mut self,
        node: Node<'_>,
        text: &str,
        scope: &mut Scope,
    ) -> Result<(), SpanError> {
        match node.kind() {
            "finally_clause" => {
                scope.cleanup = true;
                scope.caught = false;
            }
            "block" | "statement_block" if scope.cleanup => {
                scope.caught |= node.parent().is_some_and(|p| protected_body(p, node));
            }
            "catch_clause" => self.handler(node, text, scope)?,
            _ if scope.cleanup => self.cleanup_exit(node, text, scope)?,
            _ => {}
        }
        Ok(())
    }

    fn cleanup_exit(&mut self, node: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        match node.kind() {
            "return_statement" => self.finally_returns.push(site(node, text, scope)?),
            "raise_statement" | "throw_statement" if !scope.caught => {
                self.finally_throws.push(site(node, text, scope)?)
            }
            _ => {}
        }
        Ok(())
    }

    fn handler(&mut self, node: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let Some(body) = node.child_by_field_name("body") else {
            return Ok(());
        };
        if items(node).any(|n| matches!(n.kind(), "catch_declaration" | "catch_filter_clause")) {
            return Ok(());
        }
        if !items(body).any(executable) {
            return Ok(());
        }
        let Some(nodes) = descendants(body) else {
            return Ok(());
        };
        if !nodes.iter().copied().any(filters_or_propagates) {
            self.unfiltered.push(site(node, text, scope)?);
        }
        let Some(param) = node
            .child_by_field_name("parameter")
            .filter(|p| p.kind() == "identifier")
        else {
            return Ok(());
        };
        let Some(block) = node.parent().and_then(|p| p.child_by_field_name("body")) else {
            return Ok(());
        };
        let Some(inside) = descendants(block) else {
            return Ok(());
        };
        let tested = sentinels(nodes, param, text);
        for throw in inside.into_iter().filter(|v| v.kind() == "throw_statement") {
            if let Some(value) = items(throw).next()
                && tested.contains(&text[value.byte_range()])
            {
                self.sentinels.push(site(throw, text, scope)?);
            }
        }
        Ok(())
    }

    pub(super) fn poll(
        &mut self,
        node: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        if matches!(node.kind(), "for_expression" | "for_in_statement") {
            return Ok(());
        }
        let Some(body) = node.child_by_field_name("body") else {
            return Ok(());
        };
        let condition = node.child_by_field_name("condition").map(bare);
        let infinite =
            condition.is_none_or(|c| matches!(&text[c.byte_range()], "true" | "1" | ";"));
        let simple = condition.is_some_and(|c| {
            matches!(
                c.kind(),
                "identifier" | "unary_expression" | "member_expression" | "binary_expression"
            )
        });
        if !infinite && !simple {
            return Ok(());
        }
        if node.kind() == "for_statement" && node.child_by_field_name("increment").is_some() {
            return Ok(());
        }
        if !empty(body) && !spin_hint(body, text) {
            return Ok(());
        }
        if let Some(c) = condition
            && !descendants(c).is_some_and(|ns| {
                ns.iter().all(|node| {
                    !matches!(
                        node.kind(),
                        "call_expression"
                            | "await_expression"
                            | "update_expression"
                            | "assignment_expression"
                    )
                })
            })
        {
            return Ok(());
        }
        self.polling.push(site(node, text, scope)?);
        Ok(())
    }
}

fn spin_hint(body: Node<'_>, text: &str) -> bool {
    let mut statements = items(body);
    let Some(stmt) = statements.next() else {
        return false;
    };
    if statements.next().is_some() {
        return false;
    }
    matches!(
        text[stmt.byte_range()].trim_end_matches(';'),
        "std::hint::spin_loop()" | "core::hint::spin_loop()" | "continue"
    )
}

fn descendants(root: Node<'_>) -> Option<Vec<Node<'_>>> {
    let mut pending = vec![root];
    let mut nodes = vec![];
    while let Some(node) = pending.pop() {
        if is_callable(node) || node.kind() == "try_statement" {
            continue;
        }
        if nodes.len() + pending.len() + node.named_child_count() > 512 {
            return None;
        }
        nodes.push(node);
        pending.extend(items(node));
    }
    Some(nodes)
}

fn protected_body(statement: Node<'_>, block: Node<'_>) -> bool {
    statement.kind() == "try_statement"
        && (statement.child_by_field_name("handler").is_some()
            || items(statement).any(|c| matches!(c.kind(), "catch_clause" | "except_clause")))
        && statement.child_by_field_name("body") == Some(block)
}

fn sentinels<'a>(
    nodes: Vec<Node<'_>>,
    param: Node<'_>,
    text: &'a str,
) -> std::collections::BTreeSet<&'a str> {
    let mut tested = std::collections::BTreeSet::new();
    for cmp in nodes.into_iter().filter(|c| c.kind() == "if_statement") {
        let Some(cmp) = cmp
            .child_by_field_name("condition")
            .map(bare)
            .filter(|node| node.kind() == "binary_expression" && token(*node, "==="))
        else {
            continue;
        };
        if let (Some(left), Some(right)) = (
            cmp.child_by_field_name("left"),
            cmp.child_by_field_name("right"),
        ) && text[left.byte_range()] == text[param.byte_range()]
            && matches!(right.kind(), "string" | "number")
        {
            tested.insert(&text[right.byte_range()]);
        }
    }
    tested
}

fn filters_or_propagates(node: Node<'_>) -> bool {
    match node.kind() {
        "throw_statement" | "if_statement" | "switch_statement" | "ternary_expression"
        | "binary_expression" => true,
        // A returned call or reference might pass the exception on.
        "return_statement" => items(node)
            .next()
            .is_some_and(|v| !matches!(v.kind(), "null" | "true" | "false" | "number" | "string")),
        _ => false,
    }
}
