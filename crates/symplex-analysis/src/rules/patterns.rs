use super::{Evidence, SpanError, SyntaxContext};
use crate::{InputStatus, Language};
use std::collections::BTreeMap;

pub(super) fn empty_handler(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for site in &ctx.local.empty_handlers {
        ctx.record(site.span, site.owner, Evidence::EmptyHandler);
    }
    Ok(())
}

pub(super) fn global_mutable_state(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for site in &ctx.local.mutable_globals {
        ctx.record(site.span, site.owner, Evidence::MutableBinding);
    }
    Ok(())
}

pub(super) fn unreachable(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    for sequence in &ctx.local.sequences {
        if let Some(pair) = sequence.statements.windows(2).find(|pair| pair[0].exits) {
            ctx.record(
                pair[1].span,
                Some(sequence.owner),
                Evidence::Unreachable { exit: pair[0].span },
            );
        }
    }
    Ok(())
}

fn script_globals(analysis: &crate::Analysis) -> bool {
    analysis.language != Language::Rust
        && analysis.imports.is_empty()
        && analysis.exports.is_empty()
}

pub(super) fn potentially_unused(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let analysis = ctx.analysis;
    if analysis.coverage.status != InputStatus::Complete || ctx.local.private_bindings.is_empty() {
        return Ok(());
    }
    // Script globals can be referenced from another script. A second occurrence
    // anywhere, even in a macro or ambiguous scope, vetoes the suggestion.
    let script = script_globals(analysis);
    let occurrences = occurrences(ctx)?;
    for site in &ctx.local.private_bindings {
        let name = site.span.slice(ctx.text)?;
        if script && site.owner.is_none() {
            continue;
        }
        if name.starts_with('_') || name == "main" || occurrences.get(name) != Some(&1) {
            continue;
        }
        ctx.record(site.span, site.owner, Evidence::Unreferenced);
    }
    Ok(())
}

fn occurrences<'a>(ctx: &SyntaxContext<'a>) -> Result<BTreeMap<&'a str, usize>, SpanError> {
    let mut occurrences = BTreeMap::<_, usize>::new();
    for span in ctx.identifiers {
        *occurrences.entry(span.slice(ctx.text)?).or_default() += 1;
    }
    for reference in &ctx.analysis.references {
        occurrences.insert(reference.name.slice(ctx.text)?, 2);
    }
    // A format capture can reference a binding without an identifier node.
    for args in &ctx.local.macro_arguments {
        for fragment in args.slice(ctx.text)?.split('{').skip(1) {
            let name = fragment
                .split(|ch: char| !ch.is_alphanumeric() && ch != '_')
                .next()
                .unwrap_or_default();
            if !name.is_empty() {
                occurrences.insert(name, 2);
            }
        }
    }
    Ok(occurrences)
}
