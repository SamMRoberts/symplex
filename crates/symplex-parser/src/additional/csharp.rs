//! Local C# evidence. Keep all identifiers, expressions and type names as spans.
use super::{Scope, bare, items, site, token};
use crate::{Site, checked_span as span};
use std::collections::{BTreeMap, BTreeSet};
use symplex_core::{ByteSpan, SpanError};
use tree_sitter::Node;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CSharpFacts {
    pub async_void: Vec<(Site, Vec<ByteSpan>)>,
    pub subscriptions: Vec<ByteSpan>,
    pub throws: Vec<(Site, ByteSpan, ByteSpan)>,
    pub writes: BTreeSet<ByteSpan>,
    pub locks: Vec<Site>,
    pub null_access: Vec<(Site, ByteSpan, ByteSpan)>,
    pub chains: Vec<Site>,
    pub types: BTreeMap<ByteSpan, ByteSpan>,
    pub members: Vec<Member>,
    pub resources: Vec<Resource>,
    pub returns: Vec<(Site, ByteSpan)>,
    pub constructions: Vec<(Site, ByteSpan)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub site: Site,
    pub receiver: ByteSpan,
    pub name: ByteSpan,
    pub asynchronous: bool,
    pub invoked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resource {
    pub variable: Site,
    pub factory: ByteSpan,
    pub construction: bool,
    pub managed: bool,
}

fn modifier(node: Node<'_>, text: &str, word: &str) -> bool {
    items(node).any(|c| c.kind() == "modifier" && &text[c.byte_range()] == word)
}

impl CSharpFacts {
    pub(super) fn observe(
        &mut self,
        n: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        if n.has_error() || scope.damaged {
            return Ok(());
        }
        match n.kind() {
            "method_declaration" | "local_function_statement" => {
                self.async_method(n, text, scope)?
            }
            "assignment_expression" | "argument" => self.write(n, text)?,
            "throw_statement" | "return_statement" => self.exit_value(n, text, scope)?,
            "variable_declarator" | "parameter" => self.binding(n, text, scope)?,
            "if_statement" => self.null_branch(n, text, scope)?,
            "member_access_expression" => self.member(n, text, scope)?,
            _ => self.lock_or_allocation(n, text, scope)?,
        }
        Ok(())
    }

    fn async_method(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let field = |s| n.child_by_field_name(s);
        if !scope.asynchronous
            || !field("returns").is_some_and(|t| &text[t.byte_range()] == "void")
            || modifier(n, text, "override")
        {
            return Ok(());
        }
        if let Some(name) = field("name") {
            let params = field("parameters")
                .into_iter()
                .flat_map(items)
                .filter_map(|p| p.child_by_field_name("type"))
                .map(|t| span(t, text))
                .collect::<Result<_, _>>()?;
            self.async_void.push((site(name, text, scope)?, params));
        }

        Ok(())
    }

    fn write(&mut self, n: Node<'_>, text: &str) -> Result<(), SpanError> {
        let field = |s| n.child_by_field_name(s);
        match n.kind() {
            "assignment_expression" => {
                if let Some(left) = field("left") {
                    self.writes.insert(span(left, text)?);
                }
                if token(n, "+=")
                    && let Some(right) = field("right")
                {
                    self.subscriptions.push(span(
                        right.child_by_field_name("name").unwrap_or(right),
                        text,
                    )?);
                }
            }
            "argument" if token(n, "ref") || token(n, "out") => {
                if let Some(id) = items(n).last() {
                    self.writes.insert(span(id, text)?);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn lock_or_allocation(
        &mut self,
        n: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        let field = |s| n.child_by_field_name(s);
        match n.kind() {
            "lock_statement" => {
                if let Some(target) = n.children(&mut n.walk()).find(|c| {
                    matches!(
                        c.kind(),
                        "this"
                            | "typeof_expression"
                            | "string_literal"
                            | "verbatim_string_literal"
                            | "raw_string_literal"
                    )
                }) {
                    self.locks.push(site(target, text, scope)?);
                }
            }
            "object_creation_expression"
                if scope.loops > 0
                    && field("arguments").is_some_and(|a| items(a).next().is_none()) =>
            {
                if let Some(t) = field("type") {
                    self.constructions
                        .push((site(n, text, scope)?, span(t, text)?));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn member(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let (Some(receiver), Some(name)) = (
            n.child_by_field_name("expression"),
            n.child_by_field_name("name"),
        ) else {
            return Ok(());
        };
        if receiver.kind() == "parenthesized_expression"
            && bare(receiver).kind() == "conditional_access_expression"
        {
            self.chains.push(site(n, text, scope)?);
        }
        let invocation = n.parent().filter(|p| {
            p.kind() == "invocation_expression" && p.child_by_field_name("function") == Some(n)
        });
        self.members.push(Member {
            site: site(invocation.unwrap_or(n), text, scope)?,
            receiver: span(receiver, text)?,
            name: span(name, text)?,
            asynchronous: scope.asynchronous,
            invoked: invocation.is_some(),
        });
        Ok(())
    }

    fn binding(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let Some(name) = n.child_by_field_name("name") else {
            return Ok(());
        };
        let Some(decl) = n.parent() else {
            return Ok(());
        };
        if n.kind() == "variable_declarator"
            && !decl.parent().is_some_and(|s| {
                matches!(s.kind(), "local_declaration_statement" | "using_statement")
            })
        {
            return Ok(());
        }
        if let Some(ty) = n
            .child_by_field_name("type")
            .or_else(|| decl.child_by_field_name("type"))
        {
            self.types.insert(span(name, text)?, span(ty, text)?);
        }
        let Some(stmt) = decl
            .parent()
            .filter(|s| matches!(s.kind(), "local_declaration_statement" | "using_statement"))
        else {
            return Ok(());
        };
        let Some(rhs) = items(n).last() else {
            return Ok(());
        };
        let factory = match rhs.kind() {
            "object_creation_expression" => rhs.child_by_field_name("type"),
            "invocation_expression" => rhs.child_by_field_name("function"),
            _ => None,
        };
        if let Some(f) = factory {
            self.resources.push(Resource {
                variable: site(name, text, scope)?,
                factory: span(f, text)?,
                construction: rhs.kind() == "object_creation_expression",
                managed: token(stmt, "using") || stmt.kind() == "using_statement",
            });
        }
        Ok(())
    }

    fn exit_value(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let Some(value) = items(n)
            .next()
            .map(bare)
            .filter(|v| v.kind() == "identifier")
        else {
            return Ok(());
        };
        if n.kind() == "return_statement" {
            self.returns
                .push((site(n, text, scope)?, span(value, text)?));
            return Ok(());
        }
        let handler = std::iter::successors(n.parent(), |x| x.parent())
            .take(64)
            .take_while(|x| !crate::metrics::is_callable(*x))
            .find(|p| p.kind() == "catch_clause");
        if let Some(caught) = handler
            .and_then(|p| items(p).find(|c| c.kind() == "catch_declaration"))
            .and_then(|d| d.child_by_field_name("name"))
        {
            self.throws.push((
                site(n, text, scope)?,
                span(value, text)?,
                span(caught, text)?,
            ));
        }
        Ok(())
    }

    fn null_branch(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let Some(test) = n
            .child_by_field_name("condition")
            .map(bare)
            .filter(|c| c.kind() == "is_pattern_expression")
        else {
            return Ok(());
        };
        let Some(id) = test
            .child_by_field_name("expression")
            .filter(|c| c.kind() == "identifier")
        else {
            return Ok(());
        };
        if !test
            .child_by_field_name("pattern")
            .is_some_and(|c| &text[c.byte_range()] == "null")
        {
            return Ok(());
        }
        if let Some((body, obj)) = first_access(n) {
            self.null_access
                .push((site(body, text, scope)?, span(id, text)?, span(obj, text)?));
        }
        Ok(())
    }
}

// Only a direct first access. Do not reason through calls, guards or writes.
fn first_access(n: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let mut body = n.child_by_field_name("consequence")?;
    for _ in 0..5 {
        body = match body.kind() {
            "block" | "return_statement" | "expression_statement" => items(body).next()?,
            // An invoked member may be a null-tolerant extension method.
            "member_access_expression" => {
                let obj = body
                    .child_by_field_name("expression")
                    .filter(|c| c.kind() == "identifier")?;
                return Some((body, obj));
            }
            _ => return None,
        }
    }
    None
}
