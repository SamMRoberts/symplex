//! Structural facts only. Policy, grouping and finding construction live in analysis.
use crate::{Language, LocalFacts, checked_span};
use symplex_core::{ByteSpan, SpanError};
use tree_sitter::Node;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    pub span: ByteSpan,
    pub owner: Option<ByteSpan>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Literal {
    pub span: ByteSpan,
    pub callee: Option<ByteSpan>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Statement {
    pub span: ByteSpan,
    pub exits: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sequence {
    pub owner: ByteSpan,
    pub statements: Vec<Statement>,
}

impl LocalFacts {
    pub(crate) fn observe(
        &mut self,
        node: Node<'_>,
        text: &str,
        lang: Language,
        owner: Option<ByteSpan>,
        in_test: bool,
    ) -> Result<(), SpanError> {
        if node.has_error() {
            return Ok(());
        }
        if let Some(duplicates) = &mut self.duplicates {
            duplicates.observe(node, text, owner)?;
        }
        match node.kind() {
            "int_literal"
            | "interpreted_string_literal"
            | "rune_literal"
            | "integer"
            | "float"
            | "number"
            | "integer_literal"
            | "float_literal"
            | "string"
            | "string_literal"
            | "raw_string_literal" => {
                if let Some(literals) = &mut self.literals {
                    literals.extend(logic_literal(node, text)?);
                }
            }
            "token_tree" => self.macro_arguments.push(checked_span(node, text)?),
            "catch_clause" | "match_arm" => {
                if let Some(body) = handler(node, text)? {
                    self.empty_handlers.push(Site {
                        span: checked_span(body, text)?,
                        owner,
                    });
                }
            }
            "statement_list" | "block" | "statement_block" | "switch_section" | "switch_case"
            | "switch_default" => {
                if let Some(owner) = owner {
                    self.sequences.push(sequence(node, owner, text)?);
                }
            }
            _ => self.declaration(node, text, lang, owner, in_test)?,
        }
        Ok(())
    }

    fn observe_static(&mut self, node: Node<'_>, site: Site) {
        if node
            .named_children(&mut node.walk())
            .any(|n| n.kind() == "mutable_specifier")
        {
            self.mutable_globals.push(site);
        }
    }

    fn csharp_variable(&mut self, node: Node<'_>, text: &str, site: Site) {
        let Some(stmt) = node.parent().and_then(|x| x.parent()) else {
            return;
        };
        match stmt.kind() {
            "local_declaration_statement" if site.owner.is_some() => {
                self.private_bindings.push(site)
            }
            "field_declaration" => {
                let modifier = |s: &str| {
                    stmt.named_children(&mut stmt.walk())
                        .any(|n| n.kind() == "modifier" && &text[n.byte_range()] == s)
                };
                if modifier("static") && !modifier("readonly") && !modifier("const") {
                    self.mutable_globals.push(site);
                }
            }
            _ => {}
        }
    }

    fn declaration(
        &mut self,
        node: Node<'_>,
        text: &str,
        lang: Language,
        owner: Option<ByteSpan>,
        in_test: bool,
    ) -> Result<(), SpanError> {
        let field = match node.kind() {
            "let_declaration" => "pattern",
            "variable_declarator"
            | "function_item"
            | "function_declaration"
            | "generator_function_declaration"
            | "static_item" => "name",
            _ => return Ok(()),
        };
        let Some(name) = node.child_by_field_name(field) else {
            return Ok(());
        };
        let site = |target| checked_span(target, text).map(|span| Site { span, owner });
        if node.kind() == "static_item" {
            self.observe_static(node, site(name)?);
            return Ok(());
        }
        if lang == Language::CSharp {
            self.csharp_variable(node, text, site(name)?);
            return Ok(());
        }
        if mutable_module_variable(node) {
            for binding in binding_names(name) {
                self.mutable_globals.push(site(binding)?);
            }
        }
        if !in_test && name.kind() == "identifier" && private_candidate(node, lang, owner) {
            self.private_bindings.push(site(name)?);
        }
        Ok(())
    }
}

fn handler<'a>(node: Node<'a>, text: &str) -> Result<Option<Node<'a>>, SpanError> {
    let field = if node.kind() == "catch_clause" {
        "body"
    } else {
        let Some(pattern) = node
            .child_by_field_name("pattern")
            .and_then(|p| p.named_child(0))
            .filter(|p| p.kind() == "tuple_struct_pattern")
        else {
            return Ok(None);
        };
        let Some(path) = pattern.child_by_field_name("type") else {
            return Ok(None);
        };
        let name = path.child_by_field_name("name").unwrap_or(path);
        if checked_span(name, text)?.slice(text)? != "Err" {
            return Ok(None);
        }
        "value"
    };
    Ok(node.child_by_field_name(field).filter(|b| {
        matches!(b.kind(), "block" | "statement_block")
            && b.named_children(&mut b.walk()).all(|n| n.is_extra())
    }))
}

fn mutable_module_variable(node: Node<'_>) -> bool {
    let Some(decl) = node.parent() else {
        return false;
    };
    if node.kind() != "variable_declarator"
        || !decl
            .children(&mut decl.walk())
            .any(|c| matches!(c.kind(), "let" | "var"))
    {
        return false;
    }
    let mut scope = decl.parent();
    if scope.is_some_and(|s| s.kind() == "export_statement") {
        scope = scope.and_then(|s| s.parent());
    }
    scope.is_some_and(|s| s.kind() == "program")
}

fn binding_names(node: Node<'_>) -> Vec<Node<'_>> {
    let mut pending = vec![node];
    let mut names = vec![];
    while let Some(n) = pending.pop() {
        match n.kind() {
            "identifier" | "shorthand_property_identifier_pattern" => names.push(n),
            "pair_pattern" => pending.extend(n.child_by_field_name("value")),
            "assignment_pattern" | "object_assignment_pattern" => {
                pending.extend(n.child_by_field_name("left"))
            }
            "object_pattern" | "array_pattern" | "rest_pattern" => {
                pending.extend(n.named_children(&mut n.walk()))
            }
            _ => {}
        }
    }
    names
}

fn private_candidate(node: Node<'_>, lang: Language, owner: Option<ByteSpan>) -> bool {
    if lang == Language::Rust {
        if node.kind() == "let_declaration" {
            return owner.is_some();
        }
        return node
            .parent()
            .is_some_and(|n| matches!(n.kind(), "source_file" | "block"))
            && !node
                .named_children(&mut node.walk())
                .any(|n| n.kind() == "visibility_modifier")
            && !attributed(node);
    }
    let decl = if node.kind() == "variable_declarator" {
        node.parent().unwrap_or(node)
    } else {
        node
    };
    decl.parent()
        .is_some_and(|n| matches!(n.kind(), "program" | "statement_block"))
}

fn attributed(node: Node<'_>) -> bool {
    std::iter::successors(node.prev_named_sibling(), |n| n.prev_named_sibling())
        .find(|n| !n.is_extra())
        .is_some_and(|n| n.kind() == "attribute_item")
}

pub(crate) fn executable(n: Node<'_>) -> bool {
    if n.kind() == "variable_declaration" {
        return n
            .named_children(&mut n.walk())
            .any(|child| child.child_by_field_name("value").is_some());
    }
    !n.is_extra()
        && !n.kind().ends_with("_item")
        && !matches!(
            n.kind(),
            "function_declaration"
                | "generator_function_declaration"
                | "function_signature"
                | "interface_declaration"
                | "type_alias_declaration"
                | "empty_statement"
                | "label"
                | "ambient_declaration"
        )
}

fn sequence(node: Node<'_>, owner: ByteSpan, source: &str) -> Result<Sequence, SpanError> {
    let mut statements: Vec<Statement> = vec![];
    let case = node.child_by_field_name("value");
    for child in node
        .named_children(&mut node.walk())
        .filter(|n| executable(*n) && Some(*n) != case)
    {
        // A Go goto can enter here even when the preceding statement exits.
        if node.kind() == "statement_list"
            && child.kind() == "labeled_statement"
            && let Some(previous) = statements.last_mut()
        {
            previous.exits = false;
        }
        statements.push(Statement {
            span: checked_span(child, source)?,
            exits: exits(child),
        });
    }
    Ok(Sequence { owner, statements })
}

// Follow only explicit branches, never jumping into callbacks, loops or arbitrary calls.
// Refuse to prove an exit if the branch tree exceeds the inspection budget.
fn exits(node: Node<'_>) -> bool {
    always_exits(node, true)
}
pub(crate) fn always_exits(node: Node<'_>, allow_jump: bool) -> bool {
    let mut pending = vec![node];
    for _ in 0..256 {
        let Some(n) = pending.pop() else { return true };
        if attributed(n) {
            return false;
        }
        match n.kind() {
            "raise_statement" | "return_statement" | "throw_statement" | "return_expression" => {}
            "break_statement"
            | "break_expression"
            | "continue_statement"
            | "continue_expression" => {
                if !allow_jump || !valid_jump(n) {
                    return false;
                }
            }
            "expression_statement" | "else_clause" => {
                let Some(inner) = n.named_children(&mut n.walk()).find(|c| !c.is_extra()) else {
                    return false;
                };
                pending.push(inner);
            }
            "statement_list" | "statement_block" | "block" => {
                let Some(last) = last_statement(n) else {
                    return false;
                };
                pending.push(last);
            }
            "if_statement" | "if_expression" => {
                let (Some(yes), Some(no)) = (
                    n.child_by_field_name("consequence"),
                    n.child_by_field_name("alternative"),
                ) else {
                    return false;
                };
                pending.extend([yes, no]);
            }
            _ => return false,
        }
    }
    false
}

fn last_statement(block: Node<'_>) -> Option<Node<'_>> {
    // A labeled block may break to its own end.
    if block
        .named_children(&mut block.walk())
        .any(|child| child.kind() == "label")
    {
        return None;
    }
    block
        .named_children(&mut block.walk())
        .filter(|c| executable(*c))
        .last()
}

fn valid_jump(node: Node<'_>) -> bool {
    if node.named_child_count() != 0 {
        return false;
    }
    for parent in std::iter::successors(node.parent(), |n| n.parent()) {
        if crate::metrics::is_callable(parent) {
            return false;
        }
        match parent.kind() {
            "loop_expression" | "while_expression" | "for_expression" | "do_statement"
            | "while_statement" | "for_statement" | "for_in_statement" => return true,
            "switch_statement" if node.kind() == "break_statement" => return true,
            _ => {}
        }
    }
    false
}

fn constant_value(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if parent.child_by_field_name("value") != Some(node) {
        return false;
    }
    match parent.kind() {
        "const_item" | "static_item" => true,
        "variable_declarator" => parent
            .parent()
            .is_some_and(|d| d.child(0).is_some_and(|k| k.kind() == "const")),
        _ => false,
    }
}

// Include a written minus sign so opposite signs never share a value group.
fn signed_literal(n: Node<'_>) -> Node<'_> {
    if let Some(parent) = n
        .parent()
        .filter(|p| p.kind() == "unary_expression" && p.child(0).is_some_and(|op| op.kind() == "-"))
    {
        return parent;
    }
    n
}

fn logic_literal(node: Node<'_>, text: &str) -> Result<Option<Literal>, SpanError> {
    let n = signed_literal(node);
    if constant_value(n) {
        return Ok(None);
    }
    let mut literal = Literal {
        span: checked_span(n, text)?,
        callee: None,
    };
    for p in std::iter::successors(n.parent(), |p| p.parent()).take(32) {
        match p.kind() {
            "jsx_attribute" | "literal_type" | "import_statement" | "export_clause"
            | "attribute_item" => return Ok(None),
            "export_statement" if p.child_by_field_name("source") == Some(n) => return Ok(None),
            "expression_statement" | "jsx_expression" if n.parent() == Some(p) => return Ok(None),
            "call_expression" => {
                literal.callee = p
                    .child_by_field_name("function")
                    .map(|f| checked_span(f, text))
                    .transpose()?
            }
            "statement_block" | "block" | "program" | "source_file" => break,
            _ => continue,
        }
        break;
    }
    Ok(Some(literal))
}

/// Reliable sibling boundaries and the simple bindings eligible for renaming.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DuplicateFacts {
    pub blocks: Vec<Block>,
    pub bindings: Vec<ByteSpan>,
    pub fixed: Vec<ByteSpan>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub owner: ByteSpan,
    pub statements: Vec<ByteSpan>,
}

fn simple_parameter(n: Node<'_>) -> Option<Node<'_>> {
    if !matches!(
        n.parent()?.kind(),
        "closure_parameters" | "formal_parameters"
    ) {
        return None;
    }
    match n.kind() {
        "identifier" => Some(n),
        "assignment_pattern" => n.child_by_field_name("left"),
        _ => None,
    }
}

impl DuplicateFacts {
    fn observe(
        &mut self,
        n: Node<'_>,
        text: &str,
        owner: Option<ByteSpan>,
    ) -> Result<(), SpanError> {
        if let Some(owner) = owner
            && matches!(n.kind(), "block" | "statement_block" | "statement_list")
        {
            let statements = n
                .named_children(&mut n.walk())
                .filter(|c| !c.is_extra() && c.kind() != "statement_list")
                .map(|s| checked_span(s, text))
                .collect::<Result<Vec<_>, _>>()?;
            if !statements.is_empty() {
                self.blocks.push(Block { owner, statements });
            }
        }
        if n.kind() == "arrow_expression_clause"
            && let Some(owner) = owner
            && let Some(body) = n.named_child(0)
        {
            self.blocks.push(Block {
                owner,
                statements: vec![checked_span(body, text)?],
            });
        }
        if matches!(
            n.kind(),
            "lambda" | "arrow_function" | "closure_expression" | "lambda_expression"
        ) && let Some(body) = n.child_by_field_name("body")
            && !matches!(body.kind(), "block" | "statement_block")
        {
            self.blocks.push(Block {
                owner: checked_span(n, text)?,
                statements: vec![checked_span(body, text)?],
            });
        }
        self.binding(n, text, owner)
    }

    fn binding(
        &mut self,
        n: Node<'_>,
        text: &str,
        owner: Option<ByteSpan>,
    ) -> Result<(), SpanError> {
        let binding = match n.kind() {
            "variable_declarator" if owner.is_some() => n.child_by_field_name("name"),
            "let_declaration" | "parameter" | "required_parameter" | "optional_parameter" => n
                .child_by_field_name("pattern")
                .or_else(|| n.child_by_field_name("name")),
            "implicit_parameter" => Some(n),
            "arrow_function" => n.child_by_field_name("parameter"),
            "identifier" | "assignment_pattern" => simple_parameter(n),
            _ => return self.fixed_name(n, text),
        };
        if let Some(name) =
            binding.filter(|b| matches!(b.kind(), "identifier" | "implicit_parameter"))
        {
            self.bindings.push(checked_span(name, text)?);
        }
        Ok(())
    }

    fn fixed_name(&mut self, n: Node<'_>, text: &str) -> Result<(), SpanError> {
        let name = match n.kind() {
            "call" | "invocation_expression" | "call_expression" | "new_expression" => n
                .child_by_field_name("function")
                .or_else(|| n.child_by_field_name("constructor")),
            "shorthand_property_identifier" | "shorthand_field_identifier" => Some(n),
            _ => None,
        };
        self.fixed
            .extend(name.map(|f| checked_span(f, text)).transpose()?);
        Ok(())
    }
}
