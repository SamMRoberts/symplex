use super::*;

impl Facts {
    pub(super) fn members(
        &mut self,
        node: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        match node.kind() {
            "record_declaration"
            | "struct_declaration"
            | "class_declaration"
            | "abstract_class_declaration"
            | "class" => {
                let Some(body) = node.child_by_field_name("body") else {
                    return Ok(());
                };
                let (fields, public) = class_counts(body, text);
                let class = site(node, text, scope)?;
                self.fields.push((class, fields));
                self.public.push((class, public));
            }
            "struct_item" => {
                if let Some(body) = node.child_by_field_name("body") {
                    let fields = items(body)
                        .filter(|x| !matches!(x.kind(), "visibility_modifier" | "attribute_item"))
                        .count();
                    self.fields.push((site(node, text, scope)?, fields as u64));
                }
            }
            "program" | "source_file" => self.module(node, node, text, scope)?,
            "mod_item" | "internal_module" | "module" if node.parent().is_some() => {
                if let Some(body) = node.child_by_field_name("body") {
                    self.module(node, body, text, scope)?
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn module(
        &mut self,
        node: Node<'_>,
        body: Node<'_>,
        text: &str,
        scope: &Scope,
    ) -> Result<(), SpanError> {
        let mut count = 0;
        for child in items(body) {
            if child.kind() == "export_statement" {
                count += exported(child);
            } else if items(child)
                .any(|v| v.kind() == "visibility_modifier" && &text[v.byte_range()] == "pub")
                && child.kind() != "impl_item"
            {
                count += 1;
            }
        }
        self.public.push((site(node, text, scope)?, count));
        Ok(())
    }
}

fn exported(node: Node<'_>) -> u64 {
    if let Some(clause) = items(node).find(|v| v.kind() == "export_clause") {
        return items(clause).count() as u64;
    }
    if let Some(decl) = node.child_by_field_name("declaration")
        && matches!(decl.kind(), "lexical_declaration" | "variable_declaration")
    {
        return items(decl)
            .filter(|x| x.kind() == "variable_declarator")
            .count() as u64;
    }
    u64::from(!token(node, "*"))
}

fn visible(node: Node<'_>, text: &str) -> bool {
    if !matches!(
        node.kind(),
        "field_definition"
            | "public_field_definition"
            | "method_definition"
            | "abstract_method_signature"
    ) {
        return false;
    }
    if items(node)
        .any(|x| x.kind() == "accessibility_modifier" && &text[x.byte_range()] != "public")
    {
        return false;
    }
    node.child_by_field_name("name")
        .or_else(|| node.child_by_field_name("property"))
        .is_some_and(|x| {
            x.kind() != "private_property_identifier" && &text[x.byte_range()] != "constructor"
        })
}

fn csharp_counts(body: Node<'_>, text: &str) -> (u64, u64) {
    let mut fields = 0;
    let mut public = 0;
    for member in items(body) {
        let modifiers = |name: &str| {
            items(member).any(|m| m.kind() == "modifier" && &text[m.byte_range()] == name)
        };
        let count = if member.kind() == "field_declaration" {
            let n = items(member)
                .filter(|n| n.kind() == "variable_declaration")
                .flat_map(items)
                .filter(|v| v.kind() == "variable_declarator")
                .count() as u64;
            if !modifiers("static") && !modifiers("const") {
                fields += n;
            }
            n
        } else {
            1
        };
        if modifiers("public") {
            public += count
        }
    }
    (fields, public)
}

fn class_counts(body: Node<'_>, text: &str) -> (u64, u64) {
    if body.kind() == "declaration_list" {
        return csharp_counts(body, text);
    }
    let mut fields = 0;
    let mut public = 0;
    for member in items(body) {
        if matches!(
            member.kind(),
            "field_definition" | "public_field_definition"
        ) && !token(member, "static")
        {
            fields += 1;
        }
        if member.kind() == "method_definition"
            && member
                .child_by_field_name("name")
                .is_some_and(|node| &text[node.byte_range()] == "constructor")
            && let Some(params) = member.child_by_field_name("parameters")
        {
            let (extra, exposed) = parameter_properties(params, text);
            fields += extra;
            public += exposed;
        }
        if visible(member, text) {
            public += 1;
        }
    }
    (fields, public)
}

fn parameter_properties(params: Node<'_>, text: &str) -> (u64, u64) {
    let mut fields = 0;
    let mut public = 0;
    for param in items(params) {
        let access = items(param).find(|c| c.kind() == "accessibility_modifier");
        if access.is_some() || token(param, "readonly") {
            fields += 1;
            public += u64::from(access.is_none_or(|c| &text[c.byte_range()] == "public"));
        }
    }
    (fields, public)
}
