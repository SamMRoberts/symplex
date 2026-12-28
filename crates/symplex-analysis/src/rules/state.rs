use super::{ByteSpan, SpanError, SyntaxContext};
use crate::{InputStatus, Language, Target};
use std::collections::{BTreeMap, BTreeSet};
use symplex_parser::{Site, additional::Write};

fn contains(outer: ByteSpan, inner: ByteSpan) -> bool {
    outer.start() <= inner.start() && inner.end() <= outer.end()
}

pub(super) fn self_assignment(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let locals: BTreeSet<_> = ctx
        .local
        .additional
        .bindings
        .iter()
        .map(|b| b.site.span)
        .collect();
    for w in &ctx.local.additional.writes {
        if w.declaration || w.accumulation.is_some() {
            continue;
        }
        if let Some(binding) = ctx.target(w.name)
            && locals.contains(&binding)
            && ctx.target(w.rhs) == Some(binding)
        {
            ctx.pattern(w.site);
        }
    }
    Ok(())
}

pub(super) fn boolean_flag(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let parameters: BTreeMap<_, _> = ctx
        .local
        .additional
        .bindings
        .iter()
        .filter(|b| b.boolean)
        .map(|b| (b.site.span, b.site))
        .collect();
    let mut seen = BTreeSet::new();
    for cond in &ctx.local.additional.conditions {
        if let Some(binding) = ctx.target(cond.span)
            && let Some(site) = parameters.get(&binding)
            && site.owner == cond.owner
            && seen.insert(binding)
        {
            ctx.pattern(*site);
        }
    }
    Ok(())
}

pub(super) fn shadowing(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let mut scopes = BTreeMap::<_, Vec<ByteSpan>>::new();
    for b in &ctx.local.additional.bindings {
        let name = b.site.span.slice(ctx.text)?;
        let blocks = scopes.entry(name).or_default();
        while blocks.last().is_some_and(|p| !contains(*p, b.block)) {
            blocks.pop();
        }
        if blocks.last() == Some(&b.block) {
            continue;
        }
        if !blocks.is_empty() && !b.parameter && !name.starts_with('_') {
            ctx.pattern(b.site);
        }
        blocks.push(b.block);
    }
    Ok(())
}

pub(super) fn unused_parameter(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    if ctx.analysis.coverage.status != InputStatus::Complete {
        return Ok(());
    }
    let mut used = BTreeSet::new();
    let mut uncertain = BTreeSet::new();
    for r in &ctx.analysis.references {
        match &r.target {
            Target::Binding(name) => {
                used.insert(*name);
            }
            Target::Candidates(names) => used.extend(names.iter().copied()),
            _ => {
                uncertain.insert(r.name.slice(ctx.text)?);
            }
        }
    }
    // Macro input is opaque, including Rust format captures.
    for args in &ctx.local.macro_arguments {
        uncertain.extend(
            args.slice(ctx.text)?
                .split(|c: char| !c.is_alphanumeric() && c != '_'),
        );
    }
    for param in ctx.local.additional.bindings.iter().filter(|b| b.parameter) {
        let name = param.site.span.slice(ctx.text)?;
        if !used.contains(&param.site.span) && !uncertain.contains(name) && !name.starts_with('_') {
            ctx.pattern(param.site);
        }
    }
    Ok(())
}

fn direct_target(ctx: &SyntaxContext<'_>, w: &Write) -> Option<ByteSpan> {
    if w.declaration {
        return Some(w.name);
    }
    ctx.target(w.name)
        .or_else(|| (ctx.analysis.language == Language::Python).then_some(w.name))
}

pub(super) fn overwritten_assignment(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let writes = &ctx.local.additional.writes;
    let locals: BTreeSet<_> = ctx
        .local
        .additional
        .bindings
        .iter()
        .map(|b| b.site.span)
        .collect();
    for w in writes {
        let Some(next) = w.next else { continue };
        let Ok(i) = writes.binary_search_by_key(&next, |n| n.site.span) else {
            continue;
        };
        let second = &writes[i];
        let Some(binding) = direct_target(ctx, w) else {
            continue;
        };
        if !locals.contains(&binding)
            || ctx.target(second.name) != Some(binding)
            || ctx.target(w.rhs) == Some(binding)
        {
            continue;
        }
        // Require an adjacent write with a simple RHS, so no intervening
        // control flow, hidden calls or read of the old value is possible.
        let rhs = second.rhs.slice(ctx.text)?;
        if rhs.parse::<f64>().is_ok()
            || matches!(rhs, "true" | "false" | "null")
            || second.string
            || ctx.target(second.rhs).is_some_and(|r| r != binding)
        {
            ctx.pattern(w.site);
        }
    }
    Ok(())
}

pub(super) fn duplicate_key(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let known_maps = map_imports(ctx)?;
    for (group, keys) in &ctx.local.additional.keys {
        if ctx.analysis.language == Language::Rust && !standard_map(ctx, group.span, &known_maps)? {
            continue;
        }

        let mut seen = BTreeSet::new();
        for &span in keys {
            let raw = span.slice(ctx.text)?;
            let key = if ctx.analysis.language == Language::Rust {
                raw
            } else if raw.starts_with(['\'', '"']) {
                &raw[1..raw.len() - 1]
            } else {
                raw
            };
            if !seen.insert(key) {
                ctx.pattern(Site {
                    span,
                    owner: group.owner,
                });
            }
        }
    }
    Ok(())
}

fn map_imports(ctx: &SyntaxContext<'_>) -> Result<BTreeSet<ByteSpan>, SpanError> {
    let mut known = BTreeSet::new();
    for import in &ctx.analysis.imports {
        if let Some(binding) = import.local_name()
            && let Some(name) = import.name
            && import
                .source
                .slice(ctx.text)?
                .starts_with("std::collections::")
            && matches!(name.slice(ctx.text)?, "HashMap" | "BTreeMap")
        {
            known.insert(binding);
        }
    }
    Ok(known)
}

fn standard_map(
    ctx: &SyntaxContext<'_>,
    span: ByteSpan,
    imports: &BTreeSet<ByteSpan>,
) -> Result<bool, SpanError> {
    let Some((path, _)) = span.slice(ctx.text)?.split_once("::from") else {
        return Ok(false);
    };
    if matches!(
        path,
        "std::collections::HashMap" | "std::collections::BTreeMap"
    ) {
        return Ok(true);
    }
    let receiver = ByteSpan::new(ctx.text, span.start(), span.start() + path.len())?;
    Ok(ctx
        .target(receiver)
        .is_some_and(|binding| imports.contains(&binding)))
}
