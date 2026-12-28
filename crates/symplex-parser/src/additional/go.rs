use super::*;
use crate::LocalFacts;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GoFacts {
    pub loop_defers: Vec<Site>,
    pub negative_bounds: Vec<Site>,
    pub negative_channels: Vec<(Site, ByteSpan)>,
    pub deferred_since: Vec<(Site, ByteSpan)>,
    pub unitless_sleep: Vec<(Site, ByteSpan)>,
}

fn nonzero_integer(n: Node<'_>, text: &str) -> bool {
    if n.kind() != "int_literal" {
        return false;
    }
    let raw = &text[n.byte_range()];
    let digits = raw
        .strip_prefix("0b")
        .or_else(|| raw.strip_prefix("0B"))
        .unwrap_or(raw);
    digits
        .bytes()
        .any(|c| matches!(c,b'1'..=b'9'|b'a'..=b'f'|b'A'..=b'F'))
}

fn negative(n: Node<'_>, text: &str) -> bool {
    let n = bare(n);
    n.kind() == "unary_expression"
        && token(n, "-")
        && n.child_by_field_name("operand")
            .is_some_and(|v| nonzero_integer(bare(v), text))
}

impl LocalFacts {
    pub(crate) fn observe_go(
        &mut self,
        n: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        if n.has_error() || scope.damaged {
            return Ok(());
        }
        self.additional.go.observe(n, text, scope)?;
        match n.kind() {
            "field_declaration_list" => {
                let count = items(n)
                    .map(|f| {
                        f.children_by_field_name("name", &mut f.walk())
                            .count()
                            .max(1)
                    })
                    .sum::<usize>();
                self.additional
                    .fields
                    .push((site(n, text, scope)?, count as u64));
            }
            "var_spec" | "const_spec" | "short_var_declaration" | "assignment_statement" => {
                self.go_assignment(n, text, scope)?
            }
            "parameter_declaration" | "variadic_parameter_declaration" => {
                if let Some(d) = &mut self.duplicates {
                    for name in n.children_by_field_name("name", &mut n.walk()) {
                        d.bindings.push(span(name, text)?);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn go_assignment(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let names: Vec<_> = if let Some(left) = n.child_by_field_name("left") {
            items(left).collect()
        } else {
            n.children_by_field_name("name", &mut n.walk()).collect()
        };
        if n.kind() != "assignment_statement" {
            for name in &names {
                if &text[name.byte_range()] != "_" {
                    self.go_local(*name, n, text, scope)?;
                }
            }
        }
        let Some(values) = n
            .child_by_field_name("right")
            .or_else(|| n.child_by_field_name("value"))
        else {
            return Ok(());
        };
        if names.len() != items(values).count() {
            return Ok(());
        }
        for (name, value) in names.iter().zip(items(values)) {
            self.additional.literal(*name, value, text, scope)?;
            if names.len() == 1 {
                self.additional.write(n, *name, value, text, scope)?;
            }
        }
        Ok(())
    }

    fn go_local(
        &mut self,
        name: Node<'_>,
        n: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        let binding = site(name, text, scope)?;
        if scope.owner.is_none() {
            if n.kind() == "var_spec" {
                self.mutable_globals.push(binding);
            }
            return Ok(());
        }
        self.private_bindings.push(binding);
        if let Some(d) = &mut self.duplicates {
            d.bindings.push(binding.span);
        }
        let mut block = n.parent().unwrap_or(n);
        if matches!(block.kind(), "var_declaration" | "const_declaration") {
            block = block.parent().unwrap_or(block);
        }
        self.additional.bindings.push(Binding {
            site: binding,
            block: span(block, text)?,
            parameter: false,
            boolean: false,
            string: n
                .child_by_field_name("type")
                .is_some_and(|v| &text[v.byte_range()] == "string"),
        });
        Ok(())
    }
}

impl Facts {
    pub(super) fn go_parameters(
        &mut self,
        param: Node<'_>,
        body: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        let ty = param
            .child_by_field_name("type")
            .map(|v| &text[v.byte_range()]);
        for name in param.children_by_field_name("name", &mut param.walk()) {
            self.bindings.push(Binding {
                site: site(name, text, scope)?,
                block: span(body, text)?,
                parameter: true,
                boolean: ty == Some("bool"),
                string: ty == Some("string"),
            });
        }
        Ok(())
    }
}

impl GoFacts {
    fn observe(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        match n.kind() {
            "defer_statement" if scope.loops > 0 => self.loop_defers.push(site(n, text, scope)?),
            "slice_expression"
                if ["start", "end", "capacity"]
                    .iter()
                    .filter_map(|field| n.child_by_field_name(field))
                    .any(|bound| negative(bound, text)) =>
            {
                self.negative_bounds.push(site(n, text, scope)?);
            }
            "call_expression" => self.call(n, text, scope)?,
            _ => {}
        }
        Ok(())
    }

    fn call(&mut self, n: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let (Some(f), Some(args)) = (
            n.child_by_field_name("function"),
            n.child_by_field_name("arguments"),
        ) else {
            return Ok(());
        };
        let mut args = items(args);
        let Some(first) = args.next() else {
            return Ok(());
        };
        if first.kind() == "channel_type"
            && &text[f.byte_range()] == "make"
            && args.next().is_some_and(|v| negative(v, text))
        {
            self.negative_channels
                .push((site(n, text, scope)?, span(f, text)?));
            return Ok(());
        }
        if f.kind() != "selector_expression" || args.next().is_some() {
            return Ok(());
        }
        let (Some(receiver), Some(field)) = (
            f.child_by_field_name("operand"),
            f.child_by_field_name("field"),
        ) else {
            return Ok(());
        };
        let pair = (site(n, text, scope)?, span(receiver, text)?);
        match &text[field.byte_range()] {
            "Sleep" if nonzero_integer(bare(first), text) => self.unitless_sleep.push(pair),
            "Since" if deferred_argument(n) => self.deferred_since.push(pair),
            _ => {}
        }
        Ok(())
    }
}

fn deferred_argument(n: Node<'_>) -> bool {
    n.parent()
        .filter(|p| p.kind() == "argument_list")
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .is_some_and(|p| p.kind() == "defer_statement")
}
