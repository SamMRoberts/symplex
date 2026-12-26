use std::collections::{BTreeMap, BTreeSet};

use symplex_core::{
    ByteSpan, CallKind, Declaration, DeclarationKind, HookEvidence, Import, ImportKind, JsxKind,
    JsxUse, Reference, SpanError, Target,
};
use symplex_parser::SyntaxFacts;

use crate::bindings::Bindings;

#[derive(Default)]
pub(super) struct ReactFacts {
    pub components: Vec<Declaration>,
    pub jsx: Vec<JsxUse>,
}

pub(super) fn classify(
    facts: &mut SyntaxFacts,
    bindings: &Bindings<'_>,
    source: &str,
) -> Result<ReactFacts, SpanError> {
    let imports = react_imports(&facts.imports, source)?;
    for call in &mut facts.calls {
        if matches!(call.kind, CallKind::Direct | CallKind::Member) {
            call.hook = hook(&call.callee, bindings, &imports, source)?;
        }
    }

    let returned: BTreeSet<_> = facts.jsx_returns.iter().copied().collect();
    let mut result = ReactFacts::default();

    for item in &facts.declarations {
        if matches!(
            item.kind,
            DeclarationKind::Function | DeclarationKind::ArrowFunction
        ) && returned.contains(&item.span)
            && item.name.slice(source)?.starts_with(char::is_uppercase)
        {
            result.components.push(*item);
        }
    }
    result.jsx = jsx_uses(&result.components, &facts.tags, bindings, source)?;
    Ok(result)
}

/// Walk nested declaration spans once. Supply byte positions in source order.
pub(super) fn enclosing(
    declarations: &[Declaration],
) -> impl FnMut(usize) -> Option<ByteSpan> + '_ {
    let mut starts = declarations.iter().map(|d| d.span).peekable();
    let mut enclosing = Vec::new();
    move |position| {
        while let Some(span) = starts.next_if(|span| span.start() <= position) {
            enclosing.push(span);
        }
        while enclosing.last().is_some_and(|span| span.end() <= position) {
            enclosing.pop();
        }
        enclosing.last().copied()
    }
}

fn jsx_uses(
    components: &[Declaration],
    tags: &[symplex_parser::JsxTag],
    bindings: &Bindings<'_>,
    source: &str,
) -> Result<Vec<JsxUse>, SpanError> {
    let mut result = Vec::with_capacity(tags.len());
    // A callback changes the caller, but JSX inside it may still belong to
    // the surrounding component. Both sequences are in source order.
    let mut component_at = enclosing(components);
    for tag in tags {
        let (kind, target) = if tag.intrinsic {
            (JsxKind::Intrinsic, Target::Unknown)
        } else {
            (
                JsxKind::ComponentReference,
                bindings.local(tag.root, source)?,
            )
        };
        result.push(JsxUse {
            span: tag.span,
            name: tag.name,
            kind,
            target,
            component: component_at(tag.span.start()),
            caller: tag.caller,
        });
    }
    Ok(result)
}

fn react_imports(
    imports: &[Import],
    source: &str,
) -> Result<BTreeMap<ByteSpan, Import>, SpanError> {
    let mut react = BTreeMap::new();
    for import in imports {
        if !import.type_only
            && matches!(import.source.slice(source)?, "\"react\"" | "'react'")
            && let Some(local) = import.local_name()
        {
            react.insert(local, *import);
        }
    }
    Ok(react)
}

fn hook(
    callee: &Reference,
    bindings: &Bindings<'_>,
    imports: &BTreeMap<ByteSpan, Import>,
    source: &str,
) -> Result<Option<HookEvidence>, SpanError> {
    let target = match callee.receiver {
        Some(receiver) => bindings.local(receiver, source)?,
        None => callee.target.clone(),
    };
    if let Target::Binding(binding) = target
        && let Some(import) = imports.get(&binding)
    {
        let original = match (import.kind, callee.receiver) {
            (ImportKind::Named, None) => import.name,
            (ImportKind::Namespace | ImportKind::Default, Some(_)) => Some(callee.name),
            _ => None,
        };
        if let Some(hook) = original
            && hook_name(hook.slice(source)?)
        {
            return Ok(Some(HookEvidence::ReactImport { binding, hook }));
        }
    }
    Ok(hook_name(callee.name.slice(source)?).then_some(HookEvidence::Tentative))
}

fn hook_name(name: &str) -> bool {
    name == "use"
        || name
            .strip_prefix("use")
            .and_then(|suffix| suffix.chars().next())
            .is_some_and(|c| c.is_uppercase() || c.is_ascii_digit())
}
