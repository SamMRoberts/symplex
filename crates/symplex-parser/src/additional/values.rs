use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub site: Site,
    pub block: ByteSpan,
    pub parameter: bool,
    pub boolean: bool,
    pub string: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Write {
    pub site: Site,
    pub name: ByteSpan,
    pub rhs: ByteSpan,
    pub declaration: bool,
    pub next: Option<ByteSpan>,
    pub accumulation: Option<ByteSpan>,
    pub string: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiteralValue {
    pub name: Site,
    pub value: ByteSpan,
    pub argument: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub site: Site,
    pub method: Option<ByteSpan>,
    pub arguments: usize,
    pub in_test: bool,
    pub asynchronous: bool,
}

impl Facts {
    pub(super) fn parameters(
        &mut self,
        node: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        let Some(body) = node.child_by_field_name("body") else {
            return Ok(());
        };
        let params = node
            .child_by_field_name("parameters")
            .into_iter()
            .flat_map(items)
            .chain(node.child_by_field_name("parameter"));
        for (index, p) in params.enumerate() {
            if matches!(
                p.kind(),
                "parameter_declaration" | "variadic_parameter_declaration"
            ) {
                self.go_parameters(p, body, text, scope)?;
                continue;
            }
            if items(p).any(|node| node.kind() == "accessibility_modifier") || token(p, "readonly")
            {
                continue;
            }
            let name = crate::symbols::python::parameter_name(p)
                .or_else(|| p.child_by_field_name("left"))
                .or_else(|| p.child_by_field_name("pattern"))
                .or_else(|| p.child_by_field_name("name"))
                .unwrap_or(p);
            if name.kind() != "identifier" || &text[name.byte_range()] == "this" {
                continue;
            }
            if index == 0
                && crate::symbols::python::method(node)
                && matches!(&text[name.byte_range()], "self" | "cls")
            {
                continue;
            }
            let ty = p
                .child_by_field_name("type")
                .map(|v| text[v.byte_range()].trim_start_matches(':').trim());
            self.bindings.push(Binding {
                site: site(name, text, scope)?,
                block: span(body, text)?,
                parameter: true,
                boolean: matches!(ty, Some("boolean" | "bool")),
                string: matches!(ty, Some("string" | "String")),
            });
        }
        Ok(())
    }

    pub(super) fn values(
        &mut self,
        node: Node<'_>,
        text: &str,
        scope: &Scope,
        in_test: bool,
    ) -> Result<(), SpanError> {
        match node.kind() {
            "variable_declarator" | "let_declaration" => self.variable(node, text, scope)?,
            "assignment"
            | "augmented_assignment"
            | "assignment_expression"
            | "augmented_assignment_expression"
            | "compound_assignment_expr" => {
                if let (Some(left), Some(right)) = (
                    node.child_by_field_name("left"),
                    node.child_by_field_name("right"),
                ) {
                    self.literal(left, right, text, scope)?;
                    self.write(node, left, right, text, scope)?;
                }
            }
            "pair"
            | "field_initializer"
            | "field_definition"
            | "public_field_definition"
            | "const_item"
            | "static_item" => {
                if let (Some(name), Some(value)) = (key(node), node.child_by_field_name("value")) {
                    self.literal(name, value, text, scope)?;
                }
            }
            "object" => self
                .keys
                .push((site(node, text, scope)?, object_keys(node, text)?)),
            "call" | "invocation_expression" | "call_expression" => {
                self.invocation(node, text, scope, in_test)?
            }
            _ => {}
        }
        Ok(())
    }

    fn variable(&mut self, node: Node<'_>, text: &str, scope: &Scope) -> Result<(), SpanError> {
        let Some(name) = node
            .child_by_field_name("name")
            .or_else(|| node.child_by_field_name("pattern"))
            .filter(|x| x.kind() == "identifier")
        else {
            return Ok(());
        };
        let rhs = node.child_by_field_name("value").or_else(|| {
            if token(node, "=") {
                items(node).find(|c| c.start_byte() >= name.end_byte())
            } else {
                None
            }
        });
        let statement = statement(node);
        // TypeScript var declarations belong to the callable, even inside a block.
        let block = if statement.kind() == "variable_declaration" {
            scope.owner
        } else {
            statement
                .parent()
                .filter(|p| {
                    matches!(
                        p.kind(),
                        "block" | "statement_block" | "program" | "source_file"
                    )
                })
                .map(|p| span(p, text))
                .transpose()?
        };
        if let Some(block) = block {
            let string = rhs
                .is_some_and(|r| string_value(r) || &text[r.byte_range()] == "String::new()")
                || node.child_by_field_name("type").is_some_and(|v| {
                    matches!(
                        text[v.byte_range()].trim_start_matches(':').trim(),
                        "string" | "String"
                    )
                });
            self.bindings.push(Binding {
                site: site(name, text, scope)?,
                block,
                parameter: false,
                boolean: false,
                string,
            });
        }
        if let Some(value) = rhs {
            self.literal(name, value, text, scope)?;
            self.write(node, name, value, text, scope)?;
        }
        Ok(())
    }

    pub(super) fn write(
        &mut self,
        node: Node<'_>,
        left: Node<'_>,
        right: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        if left.kind() != "identifier" {
            return Ok(());
        }
        let declaration = matches!(
            node.kind(),
            "var_spec" | "short_var_declaration" | "let_declaration" | "variable_declarator"
        );
        let plain = match node.kind() {
            "assignment_statement" => token(node, "="),
            "assignment_expression" | "assignment" => true,
            _ => declaration,
        };
        let plus = plain && appends_to(left, right, text);
        let accumulation = scope.loop_span.filter(|_| plus || token(node, "+="));
        if !plain && accumulation.is_none() {
            return Ok(());
        }
        let next = if plain {
            next_assignment(node).map(|x| span(x, text)).transpose()?
        } else {
            None
        };
        self.writes.push(Write {
            site: site(node, text, scope)?,
            name: span(left, text)?,
            rhs: span(bare(right), text)?,
            declaration,
            next,
            accumulation,
            string: string_value(right)
                || plus && right.child_by_field_name("right").is_some_and(string_value),
        });
        Ok(())
    }

    pub(super) fn literal(
        &mut self,
        name: Node<'_>,
        value: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        if string_value(value) {
            self.literals.push(LiteralValue {
                name: site(member(name), text, scope)?,
                value: span(value, text)?,
                argument: None,
            });
        }
        Ok(())
    }

    fn invocation(
        &mut self,
        node: Node<'_>,
        text: &str,
        scope: &Scope,
        in_test: bool,
    ) -> Result<(), SpanError> {
        let (Some(f), Some(args)) = (
            node.child_by_field_name("function"),
            node.child_by_field_name("arguments"),
        ) else {
            return Ok(());
        };
        let name = member(f);
        let method = if f.kind() == "field_expression" {
            Some(span(name, text)?)
        } else {
            None
        };
        self.invocations.push(Invocation {
            site: site(node, text, scope)?,
            method,
            arguments: items(args).count(),
            in_test,
            asynchronous: scope.asynchronous,
        });
        for (i, arg) in items(args).enumerate() {
            let arg = if arg.kind() == "argument" {
                items(arg).last().unwrap_or(arg)
            } else {
                arg
            };
            if string_value(arg) {
                self.literals.push(LiteralValue {
                    name: site(name, text, scope)?,
                    value: span(arg, text)?,
                    argument: Some(i),
                });
            }
        }
        self.map_keys(node, f, args, text, scope)
    }

    fn map_keys(
        &mut self,
        node: Node<'_>,
        f: Node<'_>,
        args: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        if f.kind() == "scoped_identifier"
            && f.child_by_field_name("name")
                .is_some_and(|name| &text[name.byte_range()] == "from")
            && let Some(array) = items(args)
                .next()
                .filter(|a| a.kind() == "array_expression")
        {
            let mut keys = vec![];
            for pair in items(array).filter(|p| p.kind() == "tuple_expression") {
                if let Some(k) = items(pair).next().filter(|k| {
                    matches!(
                        k.kind(),
                        "integer_literal" | "string_literal" | "char_literal"
                    )
                }) {
                    keys.push(span(k, text)?);
                }
            }
            self.keys.push((site(node, text, scope)?, keys));
        }
        Ok(())
    }
}

fn statement(node: Node<'_>) -> Node<'_> {
    if let Some(stmt) = node
        .parent()
        .and_then(|n| n.parent())
        .filter(|p| p.kind() == "local_declaration_statement")
    {
        return stmt;
    }
    node.parent()
        .filter(|p| {
            matches!(
                p.kind(),
                "expression_statement" | "lexical_declaration" | "variable_declaration"
            )
        })
        .unwrap_or(node)
}

fn member(node: Node<'_>) -> Node<'_> {
    node.child_by_field_name("field")
        .or_else(|| node.child_by_field_name("attribute"))
        .or_else(|| node.child_by_field_name("property"))
        .or_else(|| node.child_by_field_name("name"))
        .unwrap_or(node)
}

fn key(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() == "shorthand_property_identifier" {
        return Some(node);
    }
    node.child_by_field_name("key")
        .or_else(|| node.child_by_field_name("property"))
        .or_else(|| node.child_by_field_name("name"))
        .or_else(|| node.child_by_field_name("field"))
}

fn string_value(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "interpreted_string_literal" | "string" | "string_literal" | "raw_string_literal"
    ) || node.kind() == "template_string"
        && !items(node).any(|v| v.kind() == "template_substitution")
}

fn appends_to(left: Node<'_>, right: Node<'_>, text: &str) -> bool {
    right.kind() == "binary_expression"
        && token(right, "+")
        && right
            .child_by_field_name("left")
            .is_some_and(|v| text[v.byte_range()] == text[left.byte_range()])
}

fn next_assignment(node: Node<'_>) -> Option<Node<'_>> {
    if matches!(
        node.kind(),
        "assignment_statement" | "short_var_declaration"
    ) {
        return node
            .next_named_sibling()
            .filter(|n| n.kind() == "assignment_statement");
    }
    let stmt = statement(node);
    if stmt == node && node.kind() != "let_declaration" {
        return None;
    }
    if stmt.kind() == "lexical_declaration" && items(stmt).count() != 1 {
        return None;
    }
    let next = stmt
        .next_named_sibling()
        .filter(|x| x.kind() == "expression_statement")?;
    items(next)
        .next()
        .filter(|x| matches!(x.kind(), "assignment_expression" | "assignment"))
}

fn object_keys(node: Node<'_>, text: &str) -> Result<Vec<ByteSpan>, SpanError> {
    let mut keys = vec![];
    for p in items(node) {
        if p.kind() == "method_definition" && (token(p, "get") || token(p, "set")) {
            continue;
        }
        let Some(k) = key(p) else { continue };
        if matches!(
            k.kind(),
            "property_identifier" | "shorthand_property_identifier" | "string" | "number"
        ) {
            keys.push(span(k, text)?);
        }
    }
    Ok(keys)
}
