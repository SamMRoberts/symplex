use super::{Evidence, SpanError, SyntaxContext};

pub(super) fn check(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for body in &ctx.local.macro_bodies {
        let written = body.name.slice(ctx.text)?;
        let path = written.strip_prefix("::").unwrap_or(written);
        let name = path
            .strip_prefix("std::")
            .or_else(|| path.strip_prefix("core::"))
            .unwrap_or(path);
        if !body.in_test && matches!(name, "todo" | "unimplemented") {
            ctx.record(
                body.span,
                Some(body.owner),
                Evidence::Placeholder { name: body.name },
            );
        }
    }
    Ok(())
}
