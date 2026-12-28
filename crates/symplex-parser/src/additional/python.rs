//! Python evidence from intact syntax, captured in the normal symbol traversal.
use super::{Binding, Scope, bare, items, site, span};
use crate::{LocalFacts, Site, symbols::python::parameter_name};
use symplex_core::{ByteSpan, SpanError};
use tree_sitter::Node;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PythonFacts {
    pub tuple_assertions: Vec<Site>,
    pub bare_handlers: Vec<Site>,
    pub raised_names: Vec<Site>,
    pub identity_literals: Vec<Site>,
    pub none_equalities: Vec<Site>,
    pub collection_defaults: Vec<Site>,
    pub call_defaults: Vec<(Site, Option<ByteSpan>)>,
}

impl LocalFacts {
    pub(crate) fn observe_python(
        &mut self,
        n: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        if n.has_error() || scope.damaged {
            return Ok(());
        }
        match n.kind() {
            "dictionary" => self.additional.python_keys(n, text, scope)?,
            "assignment" => self.python_assignment(n, text, scope)?,
            "except_clause" => self.python_handler(n, text, scope)?,
            "parameters" | "lambda_parameters" => {
                if let Some(d) = &mut self.duplicates {
                    for name in items(n).filter_map(parameter_name) {
                        d.bindings.push(span(name, text)?)
                    }
                }
            }
            "class_definition" | "module" => self.additional.python_members(n, text, scope)?,
            _ => self.additional.python.expression(n, text, scope)?,
        }
        Ok(())
    }

    fn python_handler(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let Some(body) = items(n).find(|v| v.kind() == "block") else {
            return Ok(());
        };
        if items(body).all(|v| v.kind() == "pass_statement") {
            self.empty_handlers.push(site(body, text, scope)?);
        }
        match n.child_by_field_name("value") {
            None => self
                .additional
                .python
                .bare_handlers
                .push(site(n, text, scope)?),
            Some(e)
                if matches!(
                    text[e.byte_range()].split_whitespace().next(),
                    Some("Exception" | "BaseException")
                ) =>
            {
                self.additional.unfiltered.push(site(n, text, scope)?);
            }
            _ => {}
        }
        Ok(())
    }

    fn python_assignment(
        &mut self,
        n: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        let Some(name) = n
            .child_by_field_name("left")
            .filter(|v| v.kind() == "identifier")
        else {
            return Ok(());
        };
        let binding = site(name, text, scope)?;
        let rhs = n.child_by_field_name("right").map(bare);
        if let Some(block) = scope.owner {
            self.private_bindings.push(binding);
            self.additional.bindings.push(Binding {
                site: binding,
                block,
                parameter: false,
                boolean: false,
                string: rhs.is_some_and(|v| v.kind() == "string"),
            });
            if let Some(d) = &mut self.duplicates {
                d.bindings.push(binding.span);
            }
        } else if n
            .parent()
            .and_then(|p| p.parent())
            .is_some_and(|p| p.kind() == "module")
            && rhs.is_some_and(collection)
        {
            self.mutable_globals.push(binding)
        }
        Ok(())
    }
}

fn collection(n: Node<'_>) -> bool {
    matches!(
        n.kind(),
        "list"
            | "dictionary"
            | "set"
            | "list_comprehension"
            | "dictionary_comprehension"
            | "set_comprehension"
    )
}

impl PythonFacts {
    fn expression(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let Some(first) = items(n).next().map(bare) else {
            return Ok(());
        };
        match n.kind() {
            "default_parameter" | "typed_default_parameter" => {
                self.default_value(n, text, scope)?
            }
            "comparison_operator" => self.comparison(n, text, scope)?,
            "assert_statement"
                if first.kind() == "tuple" && items(first).any(|v| v.kind() != "list_splat") =>
            {
                self.tuple_assertions.push(site(first, text, scope)?)
            }
            "raise_statement" if first.kind() == "identifier" => {
                self.raised_names.push(site(first, text, scope)?)
            }
            _ => {}
        }
        Ok(())
    }

    fn default_value(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let Some(v) = n.child_by_field_name("value").map(bare) else {
            return Ok(());
        };
        if collection(v) {
            self.collection_defaults.push(site(v, text, scope)?);
        } else if v.kind() == "call" {
            let id = v
                .child_by_field_name("function")
                .filter(|f| f.kind() == "identifier")
                .map(|f| span(f, text))
                .transpose()?;
            self.call_defaults.push((site(v, text, scope)?, id));
        }
        Ok(())
    }

    fn comparison(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let Some(op) = n.child_by_field_name("operators") else {
            return Ok(());
        };
        let mut operands = items(n).map(bare);
        let (Some(a), Some(b), None) = (operands.next(), operands.next(), operands.next()) else {
            return Ok(());
        };
        match op.kind() {
            "is" | "is not"
                if [a, b].iter().any(|x| {
                    matches!(
                        x.kind(),
                        "string" | "integer" | "float" | "list" | "dictionary" | "set"
                    )
                }) =>
            {
                self.identity_literals.push(site(n, text, scope)?)
            }
            "==" | "!=" if a.kind() == "none" || b.kind() == "none" => {
                self.none_equalities.push(site(n, text, scope)?)
            }
            _ => {}
        }
        Ok(())
    }
}

impl super::Facts {
    fn python_members(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let body = n.child_by_field_name("body").unwrap_or(n);
        let public = items(body)
            .filter_map(|member| {
                let decl = member.child_by_field_name("definition").unwrap_or(member);
                if !matches!(decl.kind(), "class_definition" | "function_definition") {
                    return None;
                }
                decl.child_by_field_name("name")
                    .filter(|name| !text[name.byte_range()].starts_with('_'))
            })
            .count();
        if n.kind() == "class_definition" {
            self.fields
                .push((site(n, text, scope)?, instance_fields(body, text)));
        }
        let entry = (site(n, text, scope)?, public as u64);
        self.public.push(entry);
        Ok(())
    }
}

// Count distinct direct self attributes initialized by the constructor.
// Exclude local classes, nested functions and computed attribute names.
fn instance_fields(body: Node<'_>, text: &str) -> u64 {
    let mut fields = std::collections::BTreeSet::new();
    for init in items(body).filter(|m| {
        m.kind() == "function_definition"
            && m.child_by_field_name("name")
                .is_some_and(|name| &text[name.byte_range()] == "__init__")
    }) {
        let Some(block) = init.child_by_field_name("body") else {
            continue;
        };
        for target in items(block)
            .filter_map(|s| s.named_child(0))
            .filter(|a| a.kind() == "assignment")
            .filter_map(|a| a.child_by_field_name("left"))
        {
            if target.kind() == "attribute"
                && target
                    .child_by_field_name("object")
                    .is_some_and(|v| &text[v.byte_range()] == "self")
                && let Some(attr) = target.child_by_field_name("attribute")
            {
                fields.insert(&text[attr.byte_range()]);
            }
        }
    }
    fields.len() as u64
}

impl super::Facts {
    fn python_keys(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let mut keys = Vec::new();
        for key in items(n).filter_map(|pair| pair.child_by_field_name("key")) {
            let raw = &text[key.byte_range()];
            if key.kind() == "string" && raw.starts_with(['\'', '"']) && !raw.contains('\\') {
                keys.push(span(key, text)?);
            }
        }
        if keys.len() > 1 {
            self.keys.push((site(n, text, scope)?, keys));
        }
        Ok(())
    }
}
