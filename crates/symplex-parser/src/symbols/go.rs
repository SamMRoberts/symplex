use super::*;
use symplex_core::ImportKind;

pub(super) fn kind(node: Node<'_>) -> Option<DeclarationKind> {
    use DeclarationKind::*;
    Some(match node.kind() {
        "package_clause" => Module,
        "function_declaration" => Function,
        "method_declaration" | "method_elem" => Method,
        "type_alias" => TypeAlias,
        "type_spec" => match node.child_by_field_name("type")?.kind() {
            "struct_type" => Struct,
            "interface_type" => Interface,
            _ => TypeAlias,
        },
        _ => return None,
    })
}

fn exported(name: &str) -> bool {
    name.starts_with(char::is_uppercase)
}

impl SyntaxFacts {
    pub(super) fn go_node(
        &mut self,
        node: Node<'_>,
        text: &str,
        mut ctx: Context,
        local: Option<&mut LocalFacts>,
    ) -> Result<Option<Context>, SpanError> {
        if let Some(kind) = kind(node) {
            return self.go_declaration(node, text, ctx, kind);
        }
        match node.kind() {
            "import_spec" => {
                if !node.has_error() {
                    self.go_import(node, text, ctx.lexical)?;
                }
                return Ok(None);
            }
            "function_type"
            | "if_statement"
            | "type_switch_statement"
            | "expression_switch_statement"
            | "expression_case"
            | "communication_case"
            | "type_case"
            | "default_case" => {
                ctx.lexical = checked_span(node, text)?;
            }
            "identifier" if self.go_binding(node, text, ctx)? => return Ok(None),
            "field_identifier"
                if node
                    .parent()
                    .is_some_and(|p| p.kind() == "field_declaration") =>
            {
                return Ok(None);
            }
            _ => {}
        }
        self.visit_use(node, text, Language::Go, ctx, local)
    }

    fn go_declaration(
        &mut self,
        node: Node<'_>,
        text: &str,
        mut ctx: Context,
        kind: DeclarationKind,
    ) -> Result<Option<Context>, SpanError> {
        if node.has_error() {
            return Ok(None);
        }
        let Some(mut item) = declaration(node, text, kind, ctx.scope)? else {
            return Ok(None);
        };
        if kind == DeclarationKind::Module {
            self.declarations.push(item);
            return Ok(None);
        }
        if ctx.caller.is_none() && exported(item.name.slice(text)?) {
            item.export = Some(item.name);
        }
        if matches!(
            kind,
            DeclarationKind::Interface | DeclarationKind::TypeAlias
        ) {
            self.bindings.push((item.name, ctx.lexical));
        }
        self.declare(item, &mut ctx);
        ctx.lexical = item.span;
        Ok(Some(ctx))
    }

    fn go_import(&mut self, node: Node<'_>, text: &str, scope: ByteSpan) -> Result<(), SpanError> {
        let Some(path) = node.child_by_field_name("path") else {
            return Ok(());
        };
        let source = ByteSpan::new(text, path.start_byte() + 1, path.end_byte() - 1)?;
        let alias = node
            .child_by_field_name("name")
            .map(|n| checked_span(n, text))
            .transpose()?;
        let name = if alias.is_none() {
            // Only a lexical candidate. The actual package name may differ.
            let last = source.slice(text)?.rsplit('/').next().unwrap_or_default();
            Some(ByteSpan::new(
                text,
                source.end() - last.len(),
                source.end(),
            )?)
        } else {
            None
        };
        if let Some(id) = alias.or(name)
            && !matches!(id.slice(text)?, "_" | "." | "")
        {
            self.bindings.push((id, scope));
        }
        self.imports.push(Import {
            kind: ImportKind::Namespace,
            span: checked_span(node, text)?,
            source,
            name,
            alias,
            type_only: false,
            caller: None,
        });
        Ok(())
    }

    fn go_binding(&mut self, node: Node<'_>, text: &str, ctx: Context) -> Result<bool, SpanError> {
        let Some(parent) = node.parent() else {
            return Ok(false);
        };
        let name = checked_span(node, text)?;
        if name.slice(text)? == "_" {
            return Ok(true);
        }
        match parent.kind() {
            "parameter_declaration"
            | "variadic_parameter_declaration"
            | "type_parameter_declaration" => {
                self.bindings.push((name, ctx.lexical));
            }
            "var_spec" | "const_spec" => {
                self.go_variable(parent, name, ctx, text)?;
            }
            "expression_list" => {
                let Some(stmt) = parent.parent().filter(|s| declared_list(*s, parent)) else {
                    return Ok(false);
                };
                self.go_variable(stmt, name, ctx, text)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn go_variable(
        &mut self,
        stmt: Node<'_>,
        name: ByteSpan,
        ctx: Context,
        text: &str,
    ) -> Result<(), SpanError> {
        if stmt.has_error() {
            return Ok(());
        }
        let extent = if ctx.caller.is_some() {
            let start = if stmt.kind() == "type_switch_statement" {
                stmt.child_by_field_name("value")
                    .map_or(stmt.end_byte(), |v| v.end_byte())
            } else {
                stmt.end_byte()
            };
            ByteSpan::new(text, start, ctx.lexical.end())?
        } else {
            ctx.lexical
        };
        self.bindings.push((name, extent));
        let kind = if stmt.kind() == "const_spec" {
            DeclarationKind::Constant
        } else {
            DeclarationKind::Variable
        };
        let export = (ctx.caller.is_none() && exported(name.slice(text)?)).then_some(name);
        if export.is_some() {
            self.exports.push(Export {
                span: name,
                name: Some(name),
                alias: None,
                source: None,
                caller: None,
            });
        }
        self.declarations.push(Declaration {
            kind,
            name,
            span: name,
            scope: ctx.caller,
            signature: Some(checked_span(stmt, text)?),
            visibility: None,
            export,
        });
        Ok(())
    }
}

fn declared_list(stmt: Node<'_>, list: Node<'_>) -> bool {
    match stmt.kind() {
        "short_var_declaration" => stmt.child_by_field_name("left") == Some(list),
        "range_clause" | "receive_statement" => {
            stmt.child_by_field_name("left") == Some(list)
                && stmt.children(&mut stmt.walk()).any(|n| n.kind() == ":=")
        }
        "type_switch_statement" => stmt.child_by_field_name("alias") == Some(list),
        _ => false,
    }
}
