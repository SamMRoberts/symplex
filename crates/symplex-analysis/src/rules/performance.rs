use super::{SpanError, SyntaxContext};
use crate::{Call, Import, ImportKind, Language, Target};
use std::collections::{BTreeMap, BTreeSet};
use symplex_parser::Site;

pub(super) fn busy_wait(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for &site in &ctx.local.additional.polling {
        ctx.pattern(site)
    }
    Ok(())
}

pub(super) fn loop_string_concat(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let strings: BTreeSet<_> = ctx
        .local
        .additional
        .bindings
        .iter()
        .filter(|b| b.string)
        .map(|b| b.site.span)
        .collect();
    for write in &ctx.local.additional.writes {
        if let Some(loop_span) = write.accumulation
            && !write.declaration
            && ctx.target(write.name).is_some_and(|b| {
                b.start() < loop_span.start() && (write.string || strings.contains(&b))
            })
        {
            ctx.pattern(write.site)
        }
    }
    Ok(())
}

pub(super) fn unbounded_recursion(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let mut candidates: BTreeMap<_, _> = ctx
        .local
        .additional
        .functions
        .iter()
        .filter(|f| !f.alternate_path)
        .map(|f| (f.span, None))
        .collect();
    for d in &ctx.analysis.declarations {
        if let Some(name) = candidates.get_mut(&d.span) {
            *name = Some(d.name);
        }
    }
    for call in &ctx.analysis.calls {
        let Some(owner) = call.callee.caller else {
            continue;
        };
        if let Target::Binding(target) = call.callee.target
            && candidates.get(&owner) == Some(&Some(target))
        {
            ctx.pattern(Site {
                span: call.span,
                owner: Some(owner),
            });
            candidates.remove(&owner);
        }
    }
    Ok(())
}

pub(super) fn blocking_async(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    if ctx.analysis.language == Language::CSharp {
        return super::csharp::blocking(ctx);
    }
    let imports: BTreeMap<_, _> = ctx
        .analysis
        .imports
        .iter()
        .filter(|i| !i.type_only)
        .filter_map(|i| Some((i.local_name()?, i)))
        .collect();
    let async_sites: BTreeSet<_> = ctx
        .local
        .additional
        .invocations
        .iter()
        .filter(|v| v.asynchronous)
        .map(|v| v.site.span)
        .collect();
    for call in &ctx.analysis.calls {
        if !async_sites.contains(&call.span) {
            continue;
        }
        let target = match call.callee.receiver {
            Some(r) => ctx.target(r),
            None => ctx.target(call.callee.name),
        };
        let import = target.and_then(|b| imports.get(&b)).copied();
        if blocking(ctx, call, import)? {
            ctx.pattern(Site {
                span: call.span,
                owner: call.callee.caller,
            })
        }
    }
    Ok(())
}

fn blocking(
    ctx: &SyntaxContext<'_>,
    call: &Call,
    import: Option<&Import>,
) -> Result<bool, SpanError> {
    let name = call.callee.name.slice(ctx.text)?;
    let receiver = call
        .callee
        .receiver
        .map(|s| s.slice(ctx.text))
        .transpose()?;
    if ctx.analysis.language == Language::Rust {
        return rust_blocking(ctx.text, import, receiver, name);
    }
    let Some(import) = import else {
        return Ok(false);
    };
    let module = import.source.slice(ctx.text)?.trim_matches(['\'', '"']);
    let method = match (import.kind, receiver, import.name) {
        (ImportKind::Named, None, Some(original)) => original.slice(ctx.text)?,
        (ImportKind::Namespace | ImportKind::Default, Some(_), _) => name,
        _ => return Ok(false),
    };
    if ctx.analysis.language == Language::Python {
        return Ok(matches!(
            (module, method),
            ("time", "sleep")
                | ("requests", "get" | "post" | "put" | "delete" | "request")
                | ("subprocess", "run" | "call" | "check_output" | "check_call")
        ));
    }
    Ok(matches!(
        (module.trim_start_matches("node:"), method),
        (
            "fs",
            "readFileSync"
                | "writeFileSync"
                | "readdirSync"
                | "statSync"
                | "openSync"
                | "existsSync"
                | "appendFileSync"
                | "unlinkSync"
                | "mkdirSync"
                | "copyFileSync"
                | "rmSync"
        ) | ("child_process", "execSync" | "execFileSync" | "spawnSync")
            | ("crypto", "pbkdf2Sync" | "scryptSync" | "randomFillSync")
    ))
}

fn rust_blocking(
    text: &str,
    import: Option<&Import>,
    receiver: Option<&str>,
    name: &str,
) -> Result<bool, SpanError> {
    let (path, method) = match (import, receiver) {
        (Some(i), Some(_)) => (
            i.source.slice(text)?.split(" as ").next().unwrap_or(""),
            name,
        ),
        (Some(i), None) => {
            let path = i.source.slice(text)?.split(" as ").next().unwrap_or("");
            path.rsplit_once("::").unwrap_or(("", ""))
        }
        (None, Some(path)) => (path, name),
        _ => return Ok(false),
    };
    Ok(matches!(
        (path, method),
        ("std::thread", "sleep" | "park" | "park_timeout")
            | (
                "std::fs",
                "read"
                    | "read_to_string"
                    | "write"
                    | "copy"
                    | "read_dir"
                    | "remove_file"
                    | "metadata"
                    | "create_dir_all"
            )
            | ("std::process::Command", "output" | "status")
    ))
}
