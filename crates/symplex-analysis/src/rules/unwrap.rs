use super::{Evidence, SpanError, SyntaxContext};

pub(super) fn check(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for method in &ctx.local.empty_methods {
        let call = &ctx.analysis.calls[method.call_index];
        if !method.in_test
            && call.callee.name.slice(ctx.text)? == "unwrap"
            && let Some(receiver) = call.callee.receiver
        {
            ctx.record(call.span, method.owner, Evidence::Method { receiver });
        }
    }
    Ok(())
}
