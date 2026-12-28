use super::{Evidence, SpanError, SyntaxContext};

pub(super) fn check(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for ty in &ctx.local.annotated_types {
        if ty.span.slice(ctx.text)? == "any" {
            ctx.record(
                ty.span,
                ty.owner,
                Evidence::Annotation {
                    span: ty.annotation,
                },
            );
        }
    }
    Ok(())
}
