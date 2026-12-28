use super::{Context, SyntaxFacts, checked_span as span, declaration, reliable_header};
use symplex_core::{DeclarationKind, Import, ImportKind, SpanError};
use tree_sitter::Node;

pub(crate) fn empty_suite(node: Node<'_>) -> bool {
    node.kind() == "block" && node.named_children(&mut node.walk()).all(|c| c.is_extra())
}

pub(crate) fn missing_body(node: Node<'_>) -> bool {
    matches!(node.kind(), "function_definition" | "class_definition")
        && node.child_by_field_name("body").is_some_and(empty_suite)
}

pub(crate) fn method(node: Node<'_>) -> bool {
    if node.kind() != "function_definition" {
        return false;
    }
    let parent = node
        .parent()
        .filter(|p| p.kind() == "decorated_definition")
        .unwrap_or(node);
    parent
        .parent()
        .and_then(|b| b.parent())
        .is_some_and(|p| p.kind() == "class_definition")
}

pub(super) fn kind(node: Node<'_>) -> Option<DeclarationKind> {
    match node.kind() {
        "class_definition" => Some(DeclarationKind::Class),
        "function_definition" if method(node) => Some(DeclarationKind::Method),
        "function_definition" => Some(DeclarationKind::Function),
        _ => None,
    }
}

pub(crate) fn parameter_name(n: Node<'_>) -> Option<Node<'_>> {
    match n.kind() {
        "identifier" => Some(n),
        "default_parameter" | "typed_default_parameter" => n.child_by_field_name("name"),
        "typed_parameter" | "list_splat_pattern" | "dictionary_splat_pattern" => {
            n.named_child(0).filter(|c| c.kind() == "identifier")
        }
        _ => None,
    }
}

fn binding(n: Node<'_>) -> bool {
    let mut name = n;
    while let Some(parent) = name.parent() {
        return match parent.kind() {
            "parameters" | "lambda_parameters" => true,
            "typed_parameter"
            | "typed_default_parameter"
            | "default_parameter"
            | "list_splat_pattern"
            | "dictionary_splat_pattern" => parameter_name(parent) == Some(name),
            "assignment" | "for_statement" | "for_in_clause" => {
                parent.child_by_field_name("left") == Some(name)
            }
            "as_pattern_target" => true,
            "named_expression" => parent.child_by_field_name("name") == Some(name),
            "tuple_pattern" | "list_pattern" | "pattern_list" => {
                name = parent;
                continue;
            }
            _ => false,
        };
    }
    false
}

type Names<'a> = std::collections::BTreeSet<(symplex_core::ByteSpan, &'a str)>;

impl SyntaxFacts {
    pub(super) fn python_node<'a>(
        &mut self,
        n: Node<'_>,
        text: &'a str,
        mut ctx: Context,
        names: &mut Names<'a>,
    ) -> Result<Option<Context>, SpanError> {
        if let Some(k) = kind(n) {
            return self.python_declaration(n, text, ctx, k);
        }
        match n.kind() {
            "import_statement" | "import_from_statement" | "future_import_statement" => {
                if !n.has_error() {
                    self.python_imports(n, text, ctx)?;
                }
                return Ok(None);
            }
            "identifier" => {
                self.python_identifier(n, text, ctx, names)?;
                return Ok(None);
            }
            "call" if !n.has_error() => self.call(n, text, ctx)?,
            "lambda" => ctx.enter_callable(span(n, text)?),
            "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension"
            | "generator_expression" => ctx.lexical = span(n, text)?,
            _ => {}
        }
        Ok(Some(ctx))
    }

    fn python_declaration(
        &mut self,
        n: Node<'_>,
        text: &str,
        mut ctx: Context,
        k: DeclarationKind,
    ) -> Result<Option<Context>, SpanError> {
        if n.has_error() && !reliable_header(n, k) {
            return Ok(None);
        }
        if let Some(d) = declaration(n, text, k, ctx.scope)? {
            self.declare(d, &mut ctx);
            if k == DeclarationKind::Class {
                ctx.lexical = d.span;
            }
        }
        Ok(Some(ctx))
    }

    fn python_identifier<'a>(
        &mut self,
        n: Node<'_>,
        text: &'a str,
        ctx: Context,
        names: &mut Names<'a>,
    ) -> Result<(), SpanError> {
        if n.parent().is_some_and(|p| {
            p.kind() == "keyword_argument" && p.child_by_field_name("name") == Some(n)
        }) {
            return Ok(());
        }
        if binding(n) && names.insert((ctx.lexical, &text[n.byte_range()])) {
            if let Some(parent) = n
                .parent()
                .filter(|p| p.kind() == "assignment" && !p.has_error())
                && let Some(d) = declaration(parent, text, DeclarationKind::Variable, ctx.scope)?
            {
                self.declarations.push(d);
            }
            self.bindings.push((span(n, text)?, ctx.lexical));
            return Ok(());
        }
        self.occurrence(n, text, ctx)
    }

    fn python_imports(&mut self, n: Node<'_>, text: &str, ctx: Context) -> Result<(), SpanError> {
        if n.kind() == "future_import_statement" {
            if let Some(feature) = n.children(&mut n.walk()).find(|c| c.kind() == "__future__") {
                self.imports.push(Import {
                    kind: ImportKind::SideEffect,
                    span: span(n, text)?,
                    source: span(feature, text)?,
                    name: None,
                    alias: None,
                    type_only: false,
                    caller: ctx.caller,
                });
            }
            return Ok(());
        }
        let module = n.child_by_field_name("module_name");
        for spec in n
            .named_children(&mut n.walk())
            .filter(|s| !s.is_extra() && Some(*s) != module)
        {
            let item = spec.child_by_field_name("name").unwrap_or(spec);
            let (kind, name) = match (module, spec.kind()) {
                (_, "wildcard_import") => (ImportKind::Wildcard, None),
                (Some(_), _) => (ImportKind::Named, Some(item)),
                _ => (ImportKind::Namespace, item.named_child(0)),
            };
            let import = Import {
                kind,
                span: span(spec, text)?,
                source: span(module.unwrap_or(item), text)?,
                name: name.map(|v| span(v, text)).transpose()?,
                alias: spec
                    .child_by_field_name("alias")
                    .map(|v| span(v, text))
                    .transpose()?,
                type_only: false,
                caller: ctx.caller,
            };
            if let Some(local) = import.local_name() {
                self.bindings.push((local, ctx.lexical));
            }
            self.imports.push(import);
        }
        Ok(())
    }
}
