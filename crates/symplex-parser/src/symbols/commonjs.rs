//! Collect literal CommonJS sites during traversal. Delay confirmation until
//! all bindings are known, including declarations later in the same scope.
use super::{SyntaxFacts, checked_span as span};
use symplex_core::{ByteSpan, Export, Import, ImportKind, SpanError};
use tree_sitter::Node;

#[derive(Default)]
pub(super) struct CommonJs {
    imports: Vec<Import>,
    exports: Vec<(&'static str, Export)>,
}

impl CommonJs {
    pub(super) fn observe(
        &mut self,
        node: Node<'_>,
        text: &str,
        caller: Option<ByteSpan>,
    ) -> Result<(), SpanError> {
        if node.has_error() {
            return Ok(());
        }
        match node.kind() {
            "call_expression" => self.require(node, text, caller)?,
            "assignment_expression" => self.export(node, text, caller)?,
            _ => {}
        }
        Ok(())
    }

    fn require(
        &mut self,
        call: Node<'_>,
        text: &str,
        caller: Option<ByteSpan>,
    ) -> Result<(), SpanError> {
        let Some(arg) = literal_argument(call, text) else {
            return Ok(());
        };
        let base = Import {
            span: span(call, text)?,
            source: span(arg, text)?,
            kind: ImportKind::SideEffect,
            name: None,
            alias: None,
            type_only: false,
            caller,
        };
        let name = call
            .parent()
            .filter(|p| {
                p.kind() == "variable_declarator" && p.child_by_field_name("value") == Some(call)
            })
            .and_then(|p| p.child_by_field_name("name"));
        let start = self.imports.len();
        if let Some(name) = name {
            match name.kind() {
                "identifier" => self.imports.push(Import {
                    kind: ImportKind::Namespace,
                    alias: Some(span(name, text)?),
                    ..base
                }),
                "object_pattern" => self.destructured(name, text, base)?,
                _ => {}
            }
        }
        if self.imports.len() == start {
            self.imports.push(base)
        }
        Ok(())
    }

    fn destructured(
        &mut self,
        pattern: Node<'_>,
        text: &str,
        base: Import,
    ) -> Result<(), SpanError> {
        for field in pattern.named_children(&mut pattern.walk()) {
            let (name, alias) = match field.kind() {
                "shorthand_property_identifier_pattern" => (field, None),
                "pair_pattern" => {
                    let (Some(key), Some(value)) = (
                        field.child_by_field_name("key"),
                        field.child_by_field_name("value"),
                    ) else {
                        continue;
                    };
                    if key.kind() != "property_identifier" || value.kind() != "identifier" {
                        continue;
                    }
                    (key, Some(span(value, text)?))
                }
                _ => continue,
            };
            self.imports.push(Import {
                kind: ImportKind::Named,
                name: Some(span(name, text)?),
                alias,
                ..base
            });
        }
        Ok(())
    }

    fn export(
        &mut self,
        node: Node<'_>,
        text: &str,
        caller: Option<ByteSpan>,
    ) -> Result<(), SpanError> {
        let Some(left) = node
            .child_by_field_name("left")
            .filter(|v| v.kind() == "member_expression")
        else {
            return Ok(());
        };
        let (Some(obj), Some(prop)) = (
            left.child_by_field_name("object"),
            left.child_by_field_name("property"),
        ) else {
            return Ok(());
        };
        let (root, name) = match &text[obj.byte_range()] {
            "exports" => ("exports", Some(prop)),
            "module.exports" => ("module", Some(prop)),
            "module" if &text[prop.byte_range()] == "exports" => (
                "module",
                node.child_by_field_name("right")
                    .filter(|v| v.kind() == "identifier"),
            ),
            _ => return Ok(()),
        };
        self.exports.push((
            root,
            Export {
                span: span(node, text)?,
                name: name.map(|n| span(n, text)).transpose()?,
                alias: None,
                source: None,
                caller,
            },
        ));
        Ok(())
    }

    pub(super) fn finish(self, facts: &mut SyntaxFacts, text: &str) -> Result<(), SpanError> {
        if self.imports.is_empty() && self.exports.is_empty() {
            return Ok(());
        }
        let require = shadowed(facts, text, "require")?;
        let module = shadowed(facts, text, "module")?;
        let exports = shadowed(facts, text, "exports")?;
        facts
            .imports
            .extend(self.imports.into_iter().filter(|i| !require(i.span)));
        for (root, entry) in self.exports {
            let local = if root == "module" {
                module(entry.span)
            } else {
                exports(entry.span)
            };
            if !local {
                facts.exports.push(entry)
            }
        }
        facts.imports.sort_by_key(|i| i.span);
        facts.exports.sort_by_key(|e| e.span);
        Ok(())
    }
}

fn literal_argument<'a>(call: Node<'a>, text: &str) -> Option<Node<'a>> {
    let callee = call.child_by_field_name("function")?;
    if callee.kind() != "identifier"
        || &text[callee.byte_range()] != "require"
        || call.child_by_field_name("optional_chain").is_some()
    {
        return None;
    }
    let args = call.child_by_field_name("arguments")?;
    let mut cursor = args.walk();
    let mut values = args.named_children(&mut cursor).filter(|v| !v.is_extra());
    let value = values.next()?;
    (value.kind() == "string" && values.next().is_none()).then_some(value)
}

// Lexical extents are nested or disjoint. Keep only outermost shadowing
// scopes so membership costs one binary search per candidate.
fn shadowed(
    facts: &SyntaxFacts,
    text: &str,
    name: &str,
) -> Result<impl Fn(ByteSpan) -> bool + use<>, SpanError> {
    let mut scopes = Vec::new();
    for &(id, scope) in &facts.bindings {
        if id.slice(text)? == name {
            scopes.push(scope)
        }
    }
    scopes.sort_unstable_by_key(|s| (s.start(), std::cmp::Reverse(s.end())));
    let mut end = 0;
    scopes.retain(|s| {
        if s.start() < end {
            return false;
        }
        end = s.end();
        true
    });
    Ok(move |site: ByteSpan| {
        let i = scopes.partition_point(|s| s.end() <= site.start());
        scopes.get(i).is_some_and(|s| s.start() <= site.start())
    })
}
