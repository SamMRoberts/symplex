use super::{SpanError, SyntaxContext};
use crate::Language;

pub(super) fn catch_all(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.unfiltered {
        ctx.pattern(site);
    }
    Ok(())
}

pub(super) fn exception_control_flow(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.sentinels {
        ctx.pattern(site);
    }
    Ok(())
}

pub(super) fn return_in_finally(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.finally_returns {
        ctx.pattern(site);
    }
    Ok(())
}

pub(super) fn throw_in_finally(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.finally_throws {
        ctx.pattern(site);
    }
    Ok(())
}

pub(super) fn forced_unwrap(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    if ctx.analysis.language != Language::Rust {
        return Ok(());
    }
    for call in &ctx.local.additional.invocations {
        let Some(name) = call.method.filter(|_| !call.in_test) else {
            continue;
        };
        if matches!(
            (name.slice(ctx.text)?, call.arguments),
            ("expect" | "expect_err", 1) | ("unwrap_err", 0)
        ) {
            ctx.pattern(call.site);
        }
    }
    Ok(())
}

pub(super) fn hardcoded_credentials(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for literal in &ctx.local.additional.literals {
        let name = literal
            .name
            .span
            .slice(ctx.text)?
            .trim_matches(['\'', '"'])
            .to_ascii_lowercase()
            .replace(['_', '-'], "");
        if sensitive(&name, literal.argument) && plausible(literal.value.slice(ctx.text)?) {
            // Never use the literal for a location, identity or message.
            ctx.pattern(literal.name);
        }
    }
    Ok(())
}

fn sensitive(name: &str, argument: Option<usize>) -> bool {
    match argument {
        None => matches!(
            name,
            "password"
                | "passwd"
                | "pwd"
                | "secret"
                | "clientsecret"
                | "apikey"
                | "token"
                | "accesstoken"
                | "authtoken"
                | "secretkey"
                | "privatekey"
                | "authorization"
        ),
        Some(0) => matches!(
            name,
            "bearerauth" | "setpassword" | "setapikey" | "settoken" | "setaccesstoken"
        ),
        Some(1) => matches!(name, "basicauth" | "login" | "signin"),
        _ => false,
    }
}

fn plausible(raw: &str) -> bool {
    let value = raw
        .trim_start_matches('r')
        .trim_matches(['#', '\'', '"', '`'])
        .trim();
    if value.len() < 6
        || value.starts_with(['<', '$', '{'])
        || value.chars().all(|c| matches!(c, '*' | 'x' | 'X'))
    {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    ![
        "example",
        "placeholder",
        "dummy",
        "your_",
        "your-",
        "replace",
        "changeme",
        "change_me",
        "redacted",
        "process.env",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
}
