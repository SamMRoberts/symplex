use super::*;
mod metrics;

pub(super) struct File<'a>(pub &'a MeasuredAnalysis);

impl Serialize for File<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let a = &self.0.analysis;
        let language = match a.language {
            Language::Go => "go",
            Language::Python => "python",
            Language::CSharp => "csharp",
            Language::Rust => "rust",
            Language::TypeScript => "typescript",
            Language::Tsx => "tsx",
            Language::JavaScript => "javascript",
            Language::Jsx => "jsx",
        };
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("path", a.coverage.path.as_str())?;
        map.serialize_entry("language", language)?;
        map.serialize_entry("symbols", &Symbols(a))?;
        map.serialize_entry("metrics", &metrics::Measurements(&self.0.metrics))?;
        map.end()
    }
}

struct Symbols<'a>(&'a Analysis);
impl Serialize for Symbols<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let a = self.0;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("declarations", &Rows(&a.declarations, declaration))?;
        map.serialize_entry("components", &Rows(&a.components, declaration))?;
        map.serialize_entry("imports", &Rows(&a.imports, import))?;
        map.serialize_entry("exports", &Rows(&a.exports, export))?;
        map.serialize_entry("references", &Rows(&a.references, reference))?;
        map.serialize_entry("calls", &Rows(&a.calls, call))?;
        map.serialize_entry("jsx", &Rows(&a.jsx, jsx))?;
        map.end()
    }
}

// One exhaustive table keeps all 15 stable declaration tags reviewable together.
fn declaration(d: &Declaration) -> Value {
    use DeclarationKind::*;
    let kind = match d.kind {
        Module => "module",
        Struct => "struct",
        Enum => "enum",
        Union => "union",
        Trait => "trait",
        Implementation => "implementation",
        TypeAlias => "type_alias",
        Constant => "constant",
        Static => "static",
        Function => "function",
        Method => "method",
        Interface => "interface",
        Class => "class",
        ArrowFunction => "arrow_function",
        Variable => "variable",
    };
    json!({"kind":kind,"name":span(d.name),"span":span(d.span),"scope":d.scope.map(span),
        "signature":d.signature.map(span),"visibility":d.visibility.map(span),"export":d.export.map(span)})
}

fn import(i: &Import) -> Value {
    use ImportKind::*;
    let kind = match i.kind {
        Named => "named",
        Default => "default",
        Namespace => "namespace",
        Wildcard => "wildcard",
        SideEffect => "side_effect",
    };
    json!({"kind":kind,"span":span(i.span),"source":span(i.source),"name":i.name.map(span),"alias":i.alias.map(span),
        "type_only":i.type_only,"caller":i.caller.map(span)})
}

fn export(e: &Export) -> Value {
    json!({"span":span(e.span),"name":e.name.map(span),"alias":e.alias.map(span),"source":e.source.map(span),"caller":e.caller.map(span)})
}

fn target(t: &Target) -> Value {
    match t {
        Target::Unknown => json!({"kind":"unknown"}),
        Target::Binding(b) => json!({"kind":"binding","span":span(*b)}),
        Target::Candidates(c) => json!({"kind":"candidates","spans":Rows(c,|s|span(*s))}),
    }
}

fn reference(r: &Reference) -> Value {
    json!({"name":span(r.name),"receiver":r.receiver.map(span),"caller":r.caller.map(span),"target":target(&r.target)})
}

fn call(c: &Call) -> Value {
    use CallKind::*;
    let kind = match c.kind {
        Direct => "direct",
        Member => "member",
        Constructor => "constructor",
        Dynamic => "dynamic",
    };
    let hook = c.hook.map(|e| match e {
        HookEvidence::Tentative => json!({"kind":"tentative"}),
        HookEvidence::ReactImport { binding, hook } => {
            json!({"kind":"react_import","binding":span(binding),"hook":span(hook)})
        }
    });
    json!({"kind":kind,"span":span(c.span),"callee":reference(&c.callee),"branch":c.branch.map(branch),"hook":hook})
}

pub(super) fn branch(b: Branch) -> Value {
    use BranchKind::*;
    let kind = match b.kind {
        Consequence => "consequence",
        Alternative => "alternative",
        ShortCircuit => "short_circuit",
        SwitchCase => "switch_case",
        LoopBody => "loop_body",
    };
    json!({"kind":kind,"span":span(b.span)})
}

fn jsx(tag: &JsxUse) -> Value {
    let kind = match tag.kind {
        JsxKind::Intrinsic => "intrinsic",
        JsxKind::ComponentReference => "component_reference",
    };
    json!({"kind":kind,"span":span(tag.span),"name":span(tag.name),"caller":tag.caller.map(span),
        "component":tag.component.map(span),"target":target(&tag.target)})
}
