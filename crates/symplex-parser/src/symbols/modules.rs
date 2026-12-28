use super::{Context, SyntaxFacts, checked_span};
use symplex_core::{ByteSpan, Export, Import, ImportKind, SpanError};
use tree_sitter::Node;

impl SyntaxFacts {
    pub(super) fn imports(
        &mut self,
        node: Node<'_>,
        source: &str,
        context: Context,
    ) -> Result<(), SpanError> {
        if node.has_error() {
            return Ok(());
        }
        let rust = node.kind() == "use_declaration";
        let Some(path) = node.child_by_field_name(if rust { "argument" } else { "source" }) else {
            return Ok(());
        };
        let base = Import {
            span: checked_span(node, source)?,
            source: checked_span(path, source)?,
            kind: ImportKind::SideEffect,
            name: None,
            alias: None,
            type_only: has_token(node, "type"),
            caller: context.caller,
        };
        let start = self.imports.len();
        if rust {
            self.rust_imports(path, source, base)?;
        } else if let Some(clause) = child(node, "import_clause") {
            self.script_imports(clause, source, base)?;
        } else {
            self.imports.push(base);
        }
        let reexport = rust && child(node, "visibility_modifier").is_some();
        for import in &self.imports[start..] {
            if let Some(name) = import.local_name().filter(|_| !import.type_only) {
                self.bindings.push((name, context.lexical));
            }
            if reexport {
                self.exports.push(Export {
                    span: import.span,
                    name: import.name,
                    alias: import.alias,
                    source: Some(import.source),
                    caller: context.caller,
                });
            }
        }
        Ok(())
    }

    fn rust_imports(
        &mut self,
        path: Node<'_>,
        source: &str,
        base: Import,
    ) -> Result<(), SpanError> {
        let mut pending = vec![path];
        while let Some(item) = pending.pop() {
            match item.kind() {
                "scoped_use_list" => {
                    if let Some(list) = item.child_by_field_name("list") {
                        pending.push(list);
                    }
                }
                "use_list" => {
                    let start = pending.len();
                    pending.extend(
                        item.named_children(&mut item.walk())
                            .filter(|n| !n.is_extra()),
                    );
                    pending[start..].reverse();
                }
                "use_wildcard" => self.imports.push(Import {
                    span: checked_span(item, source)?,
                    kind: ImportKind::Wildcard,
                    ..base
                }),
                _ => {
                    let path = item
                        .child_by_field_name("path")
                        .filter(|_| item.kind() == "use_as_clause")
                        .unwrap_or(item);
                    let name = path.child_by_field_name("name").unwrap_or(path);
                    self.imports.push(Import {
                        span: checked_span(item, source)?,
                        kind: ImportKind::Named,
                        name: Some(checked_span(name, source)?),
                        alias: field(item, "alias", source)?,
                        ..base
                    });
                }
            }
        }
        Ok(())
    }

    fn script_imports(
        &mut self,
        clause: Node<'_>,
        source: &str,
        base: Import,
    ) -> Result<(), SpanError> {
        for item in clause.named_children(&mut clause.walk()) {
            match item.kind() {
                "identifier" => self.imports.push(Import {
                    span: checked_span(item, source)?,
                    kind: ImportKind::Default,
                    alias: Some(checked_span(item, source)?),
                    ..base
                }),
                "namespace_import" => self.imports.push(Import {
                    span: checked_span(item, source)?,
                    kind: ImportKind::Namespace,
                    alias: child(item, "identifier")
                        .map(|n| checked_span(n, source))
                        .transpose()?,
                    ..base
                }),
                "named_imports" => {
                    for spec in item
                        .named_children(&mut item.walk())
                        .filter(|n| n.kind() == "import_specifier")
                    {
                        self.imports.push(Import {
                            span: checked_span(spec, source)?,
                            kind: ImportKind::Named,
                            name: field(spec, "name", source)?,
                            alias: field(spec, "alias", source)?,
                            type_only: base.type_only || has_token(spec, "type"),
                            ..base
                        });
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn exports(
        &mut self,
        node: Node<'_>,
        source: &str,
        context: Context,
    ) -> Result<(), SpanError> {
        // Direct exports are emitted with the declarations, including multiple declarators.
        if node.has_error() || node.child_by_field_name("declaration").is_some() {
            return Ok(());
        }
        let base = Export {
            span: checked_span(node, source)?,
            name: field(node, "value", source)?,
            alias: None,
            source: field(node, "source", source)?,
            caller: context.caller,
        };
        if let Some(clause) = child(node, "export_clause") {
            for spec in clause
                .named_children(&mut clause.walk())
                .filter(|n| n.kind() == "export_specifier")
            {
                self.exports.push(Export {
                    span: checked_span(spec, source)?,
                    name: field(spec, "name", source)?,
                    alias: field(spec, "alias", source)?,
                    ..base
                });
            }
        } else {
            let alias = child(node, "namespace_export").and_then(|n| child(n, "identifier"));
            self.exports.push(Export {
                alias: alias.map(|n| checked_span(n, source)).transpose()?,
                ..base
            });
        }
        Ok(())
    }
}

fn child<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
    node.named_children(&mut node.walk())
        .find(|n| n.kind() == kind)
}

fn has_token(node: Node<'_>, kind: &str) -> bool {
    node.children(&mut node.walk())
        .any(|n| !n.is_named() && n.kind() == kind)
}

fn field(node: Node<'_>, field: &str, source: &str) -> Result<Option<ByteSpan>, SpanError> {
    node.child_by_field_name(field)
        .map(|n| checked_span(n, source))
        .transpose()
}
