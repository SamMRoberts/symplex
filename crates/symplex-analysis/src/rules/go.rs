use super::{ByteSpan, SpanError, SyntaxContext};
use crate::{Language, Target};
use symplex_parser::Site;

pub(super) fn defer_in_loop(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.go.loop_defers {
        ctx.pattern(site)
    }
    Ok(())
}

pub(super) fn negative_slice_bound(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.go.negative_bounds {
        ctx.pattern(site)
    }
    Ok(())
}

pub(super) fn negative_channel_size(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &(site, name) in &ctx.local.additional.go.negative_channels {
        if ctx
            .analysis
            .references
            .binary_search_by_key(&name, |r| r.name)
            .is_ok_and(|index| matches!(ctx.analysis.references[index].target, Target::Unknown))
        {
            ctx.pattern(site)
        }
    }
    Ok(())
}

pub(super) fn dot_import(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    if ctx.analysis.language == Language::Go {
        for import in &ctx.analysis.imports {
            if let Some(span) = import.alias
                && span.slice(ctx.text)? == "."
            {
                ctx.pattern(Site { span, owner: None });
            }
        }
    }
    Ok(())
}

fn time_calls(ctx: &mut SyntaxContext<'_>, sites: &[(Site, ByteSpan)]) -> Result<(), SpanError> {
    if sites.is_empty() {
        return Ok(());
    }
    let Some(import) = ctx
        .analysis
        .imports
        .iter()
        .find(|i| i.source.slice(ctx.text) == Ok("time"))
    else {
        return Ok(());
    };
    if let Some(binding) = import.alias.or(import.name) {
        for &(site, receiver) in sites {
            if ctx.target(receiver) == Some(binding) {
                ctx.pattern(site)
            }
        }
    }
    Ok(())
}

pub(super) fn defer_time_since(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    time_calls(ctx, &ctx.local.additional.go.deferred_since)
}

pub(super) fn sleep_duration(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    time_calls(ctx, &ctx.local.additional.go.unitless_sleep)
}

fn builtin(ctx: &mut SyntaxContext<'_>, names: &[&str]) -> Result<(), SpanError> {
    if ctx.analysis.language != Language::Go {
        return Ok(());
    }
    for call in &ctx.analysis.calls {
        if call.callee.receiver.is_none()
            && matches!(call.callee.target, Target::Unknown)
            && names.contains(&call.callee.name.slice(ctx.text)?)
        {
            ctx.pattern(Site {
                span: call.span,
                owner: call.callee.caller,
            })
        }
    }
    Ok(())
}
pub(super) fn panic_call(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    builtin(ctx, &["panic"])
}
pub(super) fn print_call(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    builtin(ctx, &["print", "println"])
}
