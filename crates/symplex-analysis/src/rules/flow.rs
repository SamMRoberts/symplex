use super::{SpanError, SyntaxContext};
use symplex_parser::Site;
pub(super) fn returns(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for f in &ctx.local.additional.functions {
        ctx.maximum(
            Site {
                span: f.span,
                owner: Some(f.span),
            },
            f.returns,
            ctx.options.returns,
        );
    }
    Ok(())
}

pub(super) fn loop_nesting(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for f in &ctx.local.additional.functions {
        ctx.maximum(
            Site {
                span: f.span,
                owner: Some(f.span),
            },
            f.depth,
            ctx.options.loop_nesting,
        );
    }
    Ok(())
}

pub(super) fn cases(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &(site, value) in &ctx.local.additional.cases {
        ctx.maximum(site, value, ctx.options.cases);
    }
    Ok(())
}

pub(super) fn instance_fields(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &(site, value) in &ctx.local.additional.fields {
        ctx.maximum(site, value, ctx.options.instance_fields);
    }
    Ok(())
}

pub(super) fn public_members(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &(site, value) in &ctx.local.additional.public {
        let count = if ctx.analysis.language == crate::Language::Go {
            ctx.analysis
                .declarations
                .iter()
                .filter(|d| d.scope.is_none() && d.export.is_some())
                .count() as u64
        } else {
            value
        };
        ctx.maximum(site, count, ctx.options.public_members);
    }
    Ok(())
}

pub(super) fn empty_branch(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.empty {
        ctx.pattern(site);
    }
    Ok(())
}

pub(super) fn redundant_conditional(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.identical {
        ctx.pattern(site);
    }
    Ok(())
}

pub(super) fn unnecessary_else(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.after_exit {
        ctx.pattern(site);
    }
    Ok(())
}

pub(super) fn nested_ternary(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.ternaries {
        ctx.pattern(site);
    }
    Ok(())
}
