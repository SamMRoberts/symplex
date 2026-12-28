mod commonjs;
mod declarations;
mod go;
mod jsx;
mod modules;
pub(crate) mod python;
mod uses;

pub(super) use declarations::bound_callable;
use declarations::{declaration, kind, reliable_header};
pub use jsx::JsxTag;
use symplex_core::{
    Branch, ByteSpan, Call, Declaration, DeclarationKind, Export, Import, Reference, SpanError,
};
use tree_sitter::Node;

use super::{Language, LocalFacts, RustMethod, Site, checked_span, local};

/// Owned syntax facts scoped to the accompanying parsed input.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyntaxFacts {
    /// Reliable declarations in source order.
    pub declarations: Vec<Declaration>,
    /// Explicit C# type positions. The second span identifies the enclosing callable.
    pub type_uses: Vec<Site>,
    /// Generic arity by type name span.
    pub arities: std::collections::BTreeMap<ByteSpan, usize>,
    /// Type declarations carrying an explicit partial modifier.
    pub partial_types: std::collections::BTreeSet<ByteSpan>,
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
        if language.supports_react() {
            self.branch = jsx::branch(node, source)?.or(self.branch);
        }
        let Some(facts) = local else { return Ok(()) };
        if matches!(language, Language::TypeScript | Language::Tsx) {
            self.annotation_facts(node, source, facts)?;
        } else if language == Language::Rust && !self.in_test {
            self.in_test = local::test_scope(node, source)?;
        }
        facts
            .additional
            .observe(node, source, &mut self.control, self.in_test)?;
        if language == Language::Go {
            facts.observe_go(node, source, &self.control)?;
        }
        if language == Language::Python {
            facts.observe_python(node, source, &self.control)?;
        }
        if language == Language::CSharp {
            facts
                .additional
                .observe_csharp(node, source, &self.control)?;
        }
        facts.observe(node, source, language, self.caller, self.in_test)
    }

    fn enter_scope(
        mut self,
        node: Node<'_>,
        source: &str,
        language: Language,
    ) -> Result<Option<Self>, SpanError> {
        match node.kind() {
            "variable_declaration" if language != Language::CSharp => {
                self.lexical = self.function_scope
            }
            "using_statement" | "foreach_statement" if language == Language::CSharp => {
                self.lexical = checked_span(node, source)?
            }
            "block" | "statement_block" | "declaration_list" | "catch_clause" | "for_statement"
            | "for_in_statement" | "class_body" => self.lexical = checked_span(node, source)?,
            "func_literal"
            | "lambda_expression"
            | "anonymous_method_expression"
            | "arrow_function"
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
        let mut names = std::collections::BTreeSet::new();
        let mut commonjs = commonjs::CommonJs::default();
        let mut visit = |node, mut ctx: Context| {
            if language == Language::Python {
                if python::missing_body(node) {
                    return Ok(None);
                }
                ctx.observe(node, source, language, local.as_deref_mut())?;
                self.python_node(node, source, ctx, &mut names)
            } else if language == Language::Go {
                ctx.observe(node, source, language, local.as_deref_mut())?;
                self.go_node(node, source, ctx, local.as_deref_mut())
            } else {
                if matches!(language, Language::JavaScript | Language::Jsx) {
                    commonjs.observe(node, source, ctx.caller)?;
                }
                self.visit(node, source, language, ctx, local.as_deref_mut())
            }
        };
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
                && let Some(inner) = visit(node, context)?
                && cursor.goto_first_child()
            {
                parents.push(context);
                context = inner;
                continue;
            }
            while !cursor.goto_next_sibling() {
                let Some(parent) = parents.pop() else {
                    commonjs.finish(self, source)?;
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
        if language == Language::CSharp && !node.has_error() && type_position(node) {
            self.type_uses.push(Site {
                span: checked_span(node, source)?,
                owner: context.caller,
            });
        }
        if language == Language::CSharp && node.kind() == "using_directive" {
            self.csharp_import(node, source, context)?;
            return Ok(None);
        }
        let Some(kind) = kind(node, language) else {
            return self.visit_use(node, source, language, context, local);
        };
        if node.has_error() && !reliable_header(node, kind) {
            return Ok(None);
        }
        if let Some(item) = declaration(node, source, kind, context.scope)? {
            if language == Language::CSharp {
                self.csharp_declaration(node, source, item, context.lexical);
            }
            self.visit_declaration(node, source, &mut context, local, item)?;
        }
        Ok(Some(context))
    }

    fn visit_declaration(
        &mut self,
        node: Node<'_>,
        source: &str,
        context: &mut Context,
        local: Option<&mut LocalFacts>,
        item: Declaration,
    ) -> Result<(), SpanError> {
        if let Some(facts) = local
            && node.kind() == "function_item"
            && let Some(body) = local::macro_body(node, item.span, context.in_test, source)?
        {
            facts.macro_bodies.push(body);
        }
        self.declare(item, context);
        if node.kind() == "property_declaration" && crate::metrics::is_callable(node) {
            context.enter_callable(item.span);
        }
        Ok(())
    }

    fn visit_use(
        &mut self,
        node: Node<'_>,
        source: &str,
        language: Language,
        mut context: Context,
        local: Option<&mut LocalFacts>,
    ) -> Result<Option<Context>, SpanError> {
        match node.kind() {
            "jsx_element" | "jsx_self_closing_element" if !node.has_error() => {
                self.jsx(node, source, &mut context)?
            }
            "implicit_parameter" => {
                self.bindings
                    .push((checked_span(node, source)?, context.lexical));
                return Ok(None);
            }
            "use_declaration" | "import_statement" => {
                self.imports(node, source, context)?;
                return Ok(None);
            }
            "export_statement" => self.exports(node, source, context)?,
            "jsx_closing_element"
            | "export_clause"
            | "namespace_export"
            | "token_tree"
            | "macro_definition" => {
                return Ok(None);
            }
            "invocation_expression"
            | "object_creation_expression"
            | "call_expression"
            | "new_expression"
                if !node.has_error() =>
            {
                self.visit_call(node, source, language, context, local)?;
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
        context.enter_scope(node, source, language)
    }

    fn visit_call(
        &mut self,
        node: Node<'_>,
        source: &str,
        language: Language,
        context: Context,
        local: Option<&mut LocalFacts>,
    ) -> Result<(), SpanError> {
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
        Ok(())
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

impl SyntaxFacts {
    fn csharp_declaration(
        &mut self,
        node: Node<'_>,
        source: &str,
        item: Declaration,
        lexical: ByteSpan,
    ) {
        if let Some(params) = node
            .named_children(&mut node.walk())
            .find(|c| c.kind() == "type_parameter_list")
        {
            self.arities.insert(
                item.name,
                params
                    .named_children(&mut params.walk())
                    .filter(|n| n.kind() == "type_parameter")
                    .count(),
            );
        }
        if matches!(
            item.kind,
            DeclarationKind::Class | DeclarationKind::Struct | DeclarationKind::Interface
        ) && node
            .named_children(&mut node.walk())
            .any(|n| n.kind() == "modifier" && &source[n.byte_range()] == "partial")
        {
            self.partial_types.insert(item.span);
        }
        if item.kind == DeclarationKind::Method {
            self.bindings.push((item.name, lexical));
        }
    }

    fn csharp_import(
        &mut self,
        node: Node<'_>,
        text: &str,
        context: Context,
    ) -> Result<(), SpanError> {
        if node.has_error() {
            return Ok(());
        }
        let Some(target) = node
            .named_children(&mut node.walk())
            .filter(|n| !n.is_extra())
            .last()
        else {
            return Ok(());
        };
        let alias = node
            .child_by_field_name("name")
            .map(|n| checked_span(n, text))
            .transpose()?;
        if let Some(a) = alias {
            self.bindings.push((a, context.lexical));
        }
        self.imports.push(Import {
            kind: symplex_core::ImportKind::Namespace,
            span: checked_span(node, text)?,
            source: checked_span(target, text)?,
            name: None,
            alias,
            type_only: false,
            caller: context.scope,
        });
        Ok(())
    }
}

fn type_position(node: Node<'_>) -> bool {
    if !matches!(
        node.kind(),
        "identifier" | "generic_name" | "qualified_name" | "alias_qualified_name"
    ) {
        return false;
    }
    let Some(parent) = node.parent() else {
        return false;
    };
    matches!(parent.kind(), "type_argument_list" | "base_list")
        || ["type", "returns"]
            .iter()
            .any(|field| parent.child_by_field_name(field) == Some(node))
}
