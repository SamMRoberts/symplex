use super::{ByteSpan, SpanError, SyntaxContext};
use crate::{Language, Target};
use symplex_parser::Site;

fn emit(ctx: &mut SyntaxContext<'_>, sites: &[Site]) -> Result<(), SpanError> {
    for &site in sites {
        ctx.pattern(site);
    }
    Ok(())
}

pub(super) fn assert_tuple(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    emit(ctx, &ctx.local.additional.python.tuple_assertions)
}

pub(super) fn bare_except(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    emit(ctx, &ctx.local.additional.python.bare_handlers)
}

pub(super) fn singleton_comparison(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    emit(ctx, &ctx.local.additional.python.none_equalities)
}

pub(super) fn literal_identity(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    emit(ctx, &ctx.local.additional.python.identity_literals)
}

fn unbound(ctx: &SyntaxContext<'_>, span: ByteSpan) -> bool {
    let refs = &ctx.analysis.references;
    refs.binary_search_by_key(&span, |r| r.name)
        .is_ok_and(|i| matches!(refs[i].target, Target::Unknown))
}

pub(super) fn raise_not_implemented(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.python.raised_names {
        if site.span.slice(ctx.text)? == "NotImplemented" && unbound(ctx, site.span) {
            ctx.pattern(site)
        }
    }
    Ok(())
}

pub(super) fn print_call(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    if ctx.analysis.language != Language::Python {
        return Ok(());
    }
    for call in &ctx.analysis.calls {
        if call.callee.receiver.is_none()
            && matches!(call.callee.target, Target::Unknown)
            && call.callee.name.slice(ctx.text)? == "print"
        {
            ctx.pattern(Site {
                span: call.span,
                owner: call.callee.caller,
            })
        }
    }
    Ok(())
}

fn default_calls(ctx: &mut SyntaxContext<'_>, mutable: bool) -> Result<(), SpanError> {
    for &(site, name) in &ctx.local.additional.python.call_defaults {
        let collection = name.is_some_and(|n| {
            matches!(n.slice(ctx.text), Ok("list" | "dict" | "set" | "bytearray"))
                && unbound(ctx, n)
        });
        if collection == mutable {
            ctx.pattern(site)
        }
    }
    Ok(())
}

pub(super) fn mutable_default(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    emit(ctx, &ctx.local.additional.python.collection_defaults)?;
    default_calls(ctx, true)
}

pub(super) fn call_default(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    default_calls(ctx, false)
}
