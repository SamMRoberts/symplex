//! Conservative C# checks based on syntax and verified local bindings.
use super::{ByteSpan, SpanError, SyntaxContext};
use crate::{InputStatus, Target};
use std::collections::{BTreeMap, BTreeSet};

fn known(ctx: &SyntaxContext<'_>, written: &str, namespace: &str, ty: &str) -> bool {
    let written = written.trim_start_matches("global::");
    if written
        .strip_prefix(namespace)
        .and_then(|s| s.strip_prefix('.'))
        == Some(ty)
    {
        return true;
    }
    if written != ty {
        return false;
    }
    let named = |span: ByteSpan| span.slice(ctx.text) == Ok(ty);
    !ctx.analysis.declarations.iter().any(|d| named(d.name))
        && !ctx
            .local
            .additional
            .bindings
            .iter()
            .any(|b| named(b.site.span))
        && !ctx
            .analysis
            .imports
            .iter()
            .any(|i| i.alias.is_some_and(named))
}

pub(super) fn rethrow(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let facts = &ctx.local.additional.csharp;
    let writes: BTreeSet<_> = facts.writes.iter().filter_map(|&s| ctx.target(s)).collect();
    for &(site, usage, caught) in &facts.throws {
        if ctx.target(usage) == Some(caught) && !writes.contains(&caught) {
            ctx.pattern(site)
        }
    }
    Ok(())
}

pub(super) fn async_void(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let facts = &ctx.local.additional.csharp;
    let handlers: BTreeSet<_> = facts
        .subscriptions
        .iter()
        .map(|s| s.slice(ctx.text))
        .collect::<Result<_, _>>()?;
    for (site, params) in &facts.async_void {
        if handlers.contains(site.span.slice(ctx.text)?) {
            continue;
        }
        if let [sender, event] = params.as_slice()
            && (event.slice(ctx.text)?.ends_with("EventArgs")
                || matches!(sender.slice(ctx.text)?, "object" | "object?")
                    && event.slice(ctx.text)?.ends_with("Args"))
        {
            continue;
        }
        ctx.pattern(*site);
    }
    Ok(())
}

pub(super) fn shared_lock(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.csharp.locks {
        ctx.pattern(site)
    }
    Ok(())
}
pub(super) fn broken_null_chain(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.csharp.chains {
        ctx.pattern(site)
    }
    Ok(())
}
pub(super) fn null_dereference(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let facts = &ctx.local.additional.csharp;
    for &(site, test, access) in &facts.null_access {
        if let Some(target) = ctx.target(test)
            && ctx.target(access) == Some(target)
            && facts.types.contains_key(&target)
        {
            ctx.pattern(site);
        }
    }
    Ok(())
}

pub(super) fn blocking(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let facts = &ctx.local.additional.csharp;
    for m in facts.members.iter().filter(|m| m.asynchronous) {
        let member = m.name.slice(ctx.text)?;
        if m.invoked
            && member == "Sleep"
            && ctx.target(m.receiver).is_none()
            && known(
                ctx,
                m.receiver.slice(ctx.text)?,
                "System.Threading",
                "Thread",
            )
        {
            ctx.pattern(m.site);
            continue;
        }
        if !matches!((member, m.invoked), ("Wait", true) | ("Result", false)) {
            continue;
        }
        let Some(ty) = ctx
            .target(m.receiver)
            .and_then(|name| facts.types.get(&name))
        else {
            continue;
        };
        let ty = ty.slice(ctx.text)?.split('<').next().unwrap_or("").trim();
        if known(ctx, ty, "System.Threading.Tasks", "Task") {
            ctx.pattern(m.site);
        }
    }
    Ok(())
}

fn stream(
    ctx: &SyntaxContext<'_>,
    factory: ByteSpan,
    construction: bool,
) -> Result<bool, SpanError> {
    let name = factory.slice(ctx.text)?;
    if !construction
        && let Some((class, method)) = name.rsplit_once('.')
        && matches!(
            method,
            "Open" | "OpenRead" | "OpenWrite" | "OpenText" | "Create" | "CreateText"
        )
    {
        return Ok(known(ctx, class, "System.IO", "File"));
    }
    Ok(construction
        && ["FileStream", "StreamReader", "StreamWriter", "MemoryStream"]
            .iter()
            .any(|ty| known(ctx, name, "System.IO", ty)))
}

pub(super) fn return_disposed(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let facts = &ctx.local.additional.csharp;
    let managed: BTreeMap<_, _> = facts
        .resources
        .iter()
        .filter(|s| s.managed)
        .map(|s| (s.variable.span, s))
        .collect();
    for &(site, name) in &facts.returns {
        if let Some(resource) = ctx.target(name).and_then(|t| managed.get(&t))
            && site.owner == resource.variable.owner
            && stream(ctx, resource.factory, resource.construction)?
        {
            ctx.pattern(site)
        }
    }
    Ok(())
}

fn escaped_bindings(ctx: &SyntaxContext<'_>) -> Result<BTreeSet<ByteSpan>, SpanError> {
    let facts = &ctx.local.additional.csharp;
    // Only simple method uses retain known ownership. Any other use can transfer it.
    let mut simple = BTreeSet::new();
    for member in &facts.members {
        if member.invoked
            && matches!(
                member.name.slice(ctx.text)?,
                "Read" | "ReadByte" | "ReadLine" | "Write" | "WriteByte" | "Flush" | "Seek"
            )
        {
            simple.insert(member.receiver);
        }
    }
    let mut escaped = BTreeSet::new();
    for usage in &ctx.analysis.references {
        if let Target::Binding(target) = usage.target
            && !simple.contains(&usage.name)
        {
            escaped.insert(target);
        }
    }
    Ok(escaped)
}

pub(super) fn missing_disposal(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    if ctx.analysis.coverage.status != InputStatus::Complete {
        return Ok(());
    }
    let escaped = escaped_bindings(ctx)?;
    let facts = &ctx.local.additional.csharp;
    for resource in &facts.resources {
        if !resource.managed
            && resource.variable.owner.is_some()
            && !escaped.contains(&resource.variable.span)
            && stream(ctx, resource.factory, resource.construction)?
        {
            ctx.pattern(resource.variable);
        }
    }
    Ok(())
}

pub(super) fn http_client_loop(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &(site, ty) in &ctx.local.additional.csharp.constructions {
        if known(ctx, ty.slice(ctx.text)?, "System.Net.Http", "HttpClient") {
            ctx.pattern(site)
        }
    }
    Ok(())
}
