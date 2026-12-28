//! Local structure collected during the ordinary symbol walk. All names and
//! literals remain spans in the input revision.
mod branches;
mod csharp;
mod go;
pub use go::GoFacts;
mod python;
pub use csharp::CSharpFacts;
pub use python::PythonFacts;
mod members;
mod values;
use crate::{Site, checked_span as span, metrics::is_callable, symbols::bound_callable};
use symplex_core::{ByteSpan, SpanError};
use tree_sitter::Node;
pub use values::{Binding, Invocation, LiteralValue, Write};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub csharp: CSharpFacts,
    pub go: GoFacts,
    pub python: PythonFacts,
    pub functions: Vec<Function>,
    pub cases: Vec<(Site, u64)>,
    pub fields: Vec<(Site, u64)>,
    pub public: Vec<(Site, u64)>,
    pub conditions: Vec<Site>,
    pub empty: Vec<Site>,
    pub identical: Vec<Site>,
    pub after_exit: Vec<Site>,
    pub ternaries: Vec<Site>,
    pub bindings: Vec<Binding>,
    pub writes: Vec<Write>,
    pub keys: Vec<(Site, Vec<ByteSpan>)>,
    pub literals: Vec<LiteralValue>,
    pub invocations: Vec<Invocation>,
    pub unfiltered: Vec<Site>,
    pub sentinels: Vec<Site>,
    pub finally_returns: Vec<Site>,
    pub finally_throws: Vec<Site>,
    pub polling: Vec<Site>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub span: ByteSpan,
    pub returns: u64,
    pub depth: u64,
    /// A branch, short circuit, loop or early exit could avoid a call.
    pub alternate_path: bool,
}

// Restored by the symbol walker at each sibling.
#[derive(Default, Clone, Copy)]
pub(crate) struct Scope {
    function: Option<usize>,
    owner: Option<ByteSpan>,
    loops: u64,
    loop_span: Option<ByteSpan>,
    ternary: bool,
    cleanup: bool,
    caught: bool,
    damaged: bool,
    asynchronous: bool,
}

fn items(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    (0..node.named_child_count())
        .filter_map(move |i| node.named_child(i as _))
        .filter(|v| !v.is_extra())
}

fn token(node: Node<'_>, kind: &str) -> bool {
    node.children(&mut node.walk()).any(|c| c.kind() == kind)
}

fn site(node: Node<'_>, text: &str, scope: &Scope) -> Result<Site, SpanError> {
    Ok(Site {
        span: span(node, text)?,
        owner: scope.owner,
    })
}

fn bare(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        let Some(child) = items(node).next() else {
            break;
        };
        node = child;
    }
    node
}

impl Facts {
    pub(crate) fn observe_csharp(
        &mut self,
        node: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        self.csharp.observe(node, text, scope)
    }
    pub(crate) fn observe(
        &mut self,
        node: Node<'_>,
        text: &str,
        scope: &mut Scope,
        in_test: bool,
    ) -> Result<(), SpanError> {
        if is_callable(node) {
            if node.has_error() {
                scope.damaged = true;
                return Ok(());
            }
            let decl = node
                .parent()
                .filter(|p| bound_callable(*p) == Some(node))
                .unwrap_or(node);
            let owner = span(decl, text)?;
            let asynchronous = token(node, "async")
                || items(node).any(|c| {
                    matches!(c.kind(), "function_modifiers" | "modifier") && token(c, "async")
                });
            *scope = Scope {
                function: Some(self.functions.len()),
                owner: Some(owner),
                asynchronous,
                ..Default::default()
            };
            self.functions.push(Function {
                span: owner,
                returns: 0,
                depth: 0,
                alternate_path: false,
            });
            self.parameters(node, text, scope)?;
        }
        if node.has_error() || scope.damaged {
            return Ok(());
        }
        self.control(node, text, scope)?;
        self.values(node, text, scope, in_test)?;
        self.members(node, text, scope)
    }

    fn control(&mut self, node: Node<'_>, text: &str, scope: &mut Scope) -> Result<(), SpanError> {
        match node.kind() {
            "if_statement" | "if_expression" => self.conditional(node, text, scope)?,
            "conditional_expression" | "ternary_expression" => {
                self.ternary(node, text, scope)?;
                if scope.ternary {
                    self.ternaries.push(site(node, text, scope)?);
                }
                scope.ternary = true;
                self.condition(node, text, scope)?;
            }
            "expression_switch_statement" | "type_switch_statement" | "select_statement" => {
                let count = items(node).filter(|c| crate::metrics::go_case(*c)).count();
                self.cases.push((site(node, text, scope)?, count as u64));
            }
            "switch_expression" => {
                let count = items(node)
                    .filter(|n| crate::metrics::csharp_case(*n))
                    .count();
                self.cases.push((site(node, text, scope)?, count as u64));
            }
            "match_expression" | "match_statement" | "switch_statement" => {
                if let Some(body) = node.child_by_field_name("body") {
                    let count = items(body)
                        .filter(|c| {
                            matches!(c.kind(), "switch_case" | "match_arm")
                                || crate::metrics::csharp_case(*c)
                                || crate::metrics::python_case(*c)
                        })
                        .count();
                    self.cases.push((site(node, text, scope)?, count as u64));
                }
            }
            "while_statement" | "while_expression" | "do_statement" | "for_statement"
            | "foreach_statement" | "for_in_statement" | "for_expression" | "loop_expression" => {
                self.condition(node, text, scope)?;
                scope.loops += 1;
                scope.loop_span = Some(span(node, text)?);
                self.poll(node, text, scope)?;
            }
            "async_block" => scope.asynchronous = true,
            _ => self.exceptions(node, text, scope)?,
        }
        self.record_flow(node, scope);
        Ok(())
    }

    fn record_flow(&mut self, node: Node<'_>, scope: &Scope) {
        if let Some(index) = scope.function {
            let f = &mut self.functions[index];
            f.depth = f.depth.max(scope.loops);
            if matches!(node.kind(), "return_expression" | "return_statement") {
                f.returns += 1;
                f.alternate_path |= node.next_named_sibling().is_some()
                    || node.parent().is_some_and(|p| {
                        p.kind() == "expression_statement" && p.next_named_sibling().is_some()
                    });
            }
            f.alternate_path |= scope.loops > 0
                || matches!(
                    node.kind(),
                    "if_statement"
                        | "if_expression"
                        | "ternary_expression"
                        | "type_switch_statement"
                        | "expression_switch_statement"
                        | "select_statement"
                        | "switch_statement"
                        | "match_expression"
                        | "match_statement"
                        | "boolean_operator"
                        | "conditional_expression"
                        | "raise_statement"
                        | "try_expression"
                        | "throw_statement"
                        | "try_statement"
                )
                || (node.kind() == "binary_expression"
                    && ["&&", "||", "??"].iter().any(|op| token(node, op)));
        }
    }
}
