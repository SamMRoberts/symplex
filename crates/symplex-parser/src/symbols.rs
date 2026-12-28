mod declarations;
mod jsx;
mod modules;
mod uses;

pub(super) use declarations::bound_callable;
use declarations::{declaration, kind, reliable_header};
pub use jsx::JsxTag;
use symplex_core::{
    Branch, ByteSpan, Call, Declaration, DeclarationKind, Export, Import, Reference, SpanError,
};
use tree_sitter::Node;

use super::{Language, LocalFacts, RustMethod, checked_span, local};

/// Owned syntax facts scoped to the accompanying parsed input.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyntaxFacts {
    /// Reliable declarations in source order.
    pub declarations: Vec<Declaration>,
    pub imports: Vec<Import>,
    pub exports: Vec<Export>,
    /// Identifier uses before binding analysis.
    pub references: Vec<Reference>,
    pub calls: Vec<Call>,
    pub tags: Vec<JsxTag>,
    /// Callable spans with a direct JSX return, including fragments.
    pub jsx_returns: Vec<ByteSpan>,
    /// Pairs of local name and lexical extent, including parameters and imports.
    pub bindings: Vec<(ByteSpan, ByteSpan)>,
}

#[derive(Clone, Copy)]
struct Context {
    control: crate::additional::Scope,
    scope: Option<ByteSpan>,
    non_reference: Option<ByteSpan>,
    lexical: ByteSpan,
    function_scope: ByteSpan,
    caller: Option<ByteSpan>,
    branch: Option<Branch>,
    in_test: bool,
    annotation: Option<ByteSpan>,
}

impl Context {
    fn observe(
        &mut self,
        node: Node<'_>,
        source: &str,
        language: Language,
        local: Option<&mut LocalFacts>,
    ) -> Result<(), SpanError> {
        if language != Language::Rust {
            self.branch = jsx::branch(node, source)?.or(self.branch);
        }
        let Some(facts) = local else { return Ok(()) };
        if language != Language::Rust {
            self.annotation_facts(node, source, facts)?;
        } else if !self.in_test {
            self.in_test = local::test_scope(node, source)?;
        }
        facts
            .additional
            .observe(node, source, &mut self.control, self.in_test)?;
        facts.observe(node, source, language, self.caller, self.in_test)
    }

    fn enter_scope(mut self, node: Node<'_>, source: &str) -> Result<Option<Self>, SpanError> {
        match node.kind() {
            "variable_declaration" => self.lexical = self.function_scope,
            "block" | "statement_block" | "declaration_list" | "catch_clause" | "for_statement"
            | "for_in_statement" | "class_body" => self.lexical = checked_span(node, source)?,
            "arrow_function"
            | "function_expression"
            | "generator_function"
            | "closure_expression" => {
                if node.has_error() {
                    return Ok(None);
                }
                if node.parent().and_then(bound_callable) != Some(node) {
                    self.enter_callable(checked_span(node, source)?);
                }
            }
            _ => {}
        }
        Ok(Some(self))
    }

    fn annotation_facts(
        &mut self,
        node: Node<'_>,
        source: &str,
        facts: &mut LocalFacts,
    ) -> Result<(), SpanError> {
        match node.kind() {
            "type_annotation"
            | "opting_type_annotation"
            | "adding_type_annotation"
            | "omitting_type_annotation"
            | "type_predicate_annotation" => {
                self.annotation = if node.has_error() {
                    None
                } else {
                    Some(checked_span(node, source)?)
                };
            }
            "predefined_type" if !node.has_error() => {
                if let Some(annotation) = self.annotation {
                    facts.annotated_types.push(local::AnnotatedType {
                        span: checked_span(node, source)?,
                        annotation,
                        owner: self.scope.max(self.caller),
                    });
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn enter_callable(&mut self, span: ByteSpan) {
        self.branch = None;
        self.caller = Some(span);
        self.function_scope = span;
        self.lexical = span;
    }
}

impl SyntaxFacts {
    pub(super) fn collect(
        &mut self,
        root: Node<'_>,
        source: &str,
        language: Language,
        mut local: Option<&mut LocalFacts>,
    ) -> Result<(), SpanError> {
        // Keep nesting on the heap and restore the enclosing scope at each sibling.
        let mut cursor = root.walk();
        let mut parents = Vec::new();
        let file = checked_span(root, source)?;
        let mut context = Context {
            control: Default::default(),
            lexical: file,
            function_scope: file,
            scope: None,
            non_reference: None,
            caller: None,
            branch: None,
            in_test: false,
            annotation: None,
        };
        loop {
            let node = cursor.node();
            if node.is_named()
                && !node.is_error()
                && !node.is_missing()
                && let Some(inner) =
                    self.visit(node, source, language, context, local.as_deref_mut())?
                && cursor.goto_first_child()
            {
                parents.push(context);
                context = inner;
                continue;
            }
            while !cursor.goto_next_sibling() {
                let Some(parent) = parents.pop() else {
                    return Ok(());
                };
                cursor.goto_parent();
                context = parent;
            }
        }
    }

    fn visit(
        &mut self,
        node: Node<'_>,
        source: &str,
        language: Language,
        mut context: Context,
        mut local: Option<&mut LocalFacts>,
    ) -> Result<Option<Context>, SpanError> {
        context.observe(node, source, language, local.as_deref_mut())?;
        if let Some(kind) = kind(node, language) {
            if node.has_error() && !reliable_header(node, kind) {
                return Ok(None);
            }
            if let Some(item) = declaration(node, source, kind, context.scope)? {
                if let Some(facts) = local
                    && node.kind() == "function_item"
                    && let Some(body) = local::macro_body(node, item.span, context.in_test, source)?
                {
                    facts.macro_bodies.push(body);
                }
                self.declare(item, &mut context);
            }
            return Ok(Some(context));
        }
        match node.kind() {
            "jsx_element" | "jsx_self_closing_element" if !node.has_error() => {
                self.jsx(node, source, &mut context)?
            }
            "jsx_closing_element" => return Ok(None),
            "use_declaration" | "import_statement" => {
                self.imports(node, source, context)?;
                return Ok(None);
            }
            "export_statement" => self.exports(node, source, context)?,
            "export_clause" | "namespace_export" | "token_tree" | "macro_definition" => {
                return Ok(None);
            }
            "call_expression" | "new_expression" if !node.has_error() => {
                let call_index = self.calls.len();
                self.call(node, source, context)?;
                if let Some(facts) = local
                    && language == Language::Rust
                    && self.calls.len() > call_index
                    && local::empty_method(node)
                {
                    facts.empty_methods.push(RustMethod {
                        call_index,
                        owner: context.caller.or(context.scope),
                        in_test: context.in_test,
                    });
                }
            }
            "identifier"
            | "type_identifier"
            | "property_identifier"
            | "field_identifier"
            | "shorthand_property_identifier"
            | "shorthand_property_identifier_pattern" => {
                self.occurrence(node, source, context)?;
                return Ok(None);
            }
            _ => {}
        }
        context.enter_scope(node, source)
    }

    fn declare(&mut self, item: Declaration, context: &mut Context) {
        use DeclarationKind::*;
        if let Some(span) = item.export {
            self.exports.push(Export {
                span,
                name: Some(item.name),
                alias: None,
                source: None,
                caller: context.caller,
            });
        }
        if !matches!(
            item.kind,
            Implementation | Method | Interface | TypeAlias | Trait
        ) {
            self.bindings.push((item.name, context.lexical));
        }
        if matches!(item.kind, Function | Method | ArrowFunction) {
            context.enter_callable(item.span);
        }
        context.scope = Some(item.span);
        context.non_reference = Some(item.name);
        self.declarations.push(item);
    }
}
