use super::{Evidence, SpanError, SyntaxContext};
use crate::DeclarationKind;
use std::collections::BTreeMap;

pub(super) fn god_class(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let Some(limit) = ctx.options.god_class else {
        return Ok(());
    };
    let scores: BTreeMap<_, _> = ctx
        .metrics
        .callables
        .iter()
        .map(|c| (c.span, c.cyclomatic as u64))
        .collect();
    let mut totals = BTreeMap::new();
    for d in &ctx.analysis.declarations {
        if d.kind == DeclarationKind::Method
            && let Some(parent) = d.scope
            && let Some(score) = scores.get(&d.span)
        {
            let (count, sum) = totals.entry(parent).or_insert((0u64, 0u64));
            *count += 1;
            *sum += score;
        }
    }
    for d in &ctx.analysis.declarations {
        if matches!(
            d.kind,
            DeclarationKind::Class | DeclarationKind::Implementation
        ) && let Some(&(methods, complexity)) = totals.get(&d.span)
            && methods > limit.methods
            && complexity > limit.complexity
        {
            ctx.record(
                d.name,
                Some(d.span),
                Evidence::Class {
                    methods,
                    complexity,
                    max_methods: limit.methods,
                    max_complexity: limit.complexity,
                },
            );
        }
    }
    Ok(())
}

fn nonlogic_call(name: &str) -> bool {
    name.starts_with("console.")
        || name.starts_with("logger.")
        || matches!(name, "log" | "print" | "import" | "require" | "alert")
}

pub(super) fn magic_values(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let Some(min) = ctx.options.magic_values else {
        return Ok(());
    };
    let mut groups = BTreeMap::new();
    for site in ctx.local.literals.as_deref().unwrap_or_default() {
        let span = site.span;
        if let Some(callee) = site.callee
            && nonlogic_call(callee.slice(ctx.text)?)
        {
            continue;
        }
        let literal = span.slice(ctx.text)?;
        if matches!(literal, "0" | "1" | "-1" | "0.0" | "1.0" | "''" | "\"\"") {
            continue;
        }
        groups.entry(literal).or_insert_with(Vec::new).push(span);
    }
    for locations in groups.into_values() {
        if locations.len() as u64 >= min.get() {
            ctx.record(
                locations[0],
                None,
                Evidence::Repeated {
                    locations,
                    minimum: min.get(),
                },
            );
        }
    }
    Ok(())
}
