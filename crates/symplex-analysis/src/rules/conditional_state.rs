use super::{RuleDiagnostic, SyntaxContext};
use crate::{Analysis, Call, Evidence, HookEvidence, SpanError, Target};

pub(super) fn check(ctx: &mut SyntaxContext<'_>) -> Result<(), SpanError> {
    let analysis = ctx.analysis;
    let mut declaration_at = crate::bindings::enclosing(&analysis.declarations);
    for call in &analysis.calls {
        let Some(branch) = call.branch else { continue };
        match call.hook {
            Some(HookEvidence::ReactImport { binding, hook })
                if hook.slice(ctx.text)? == "useState" =>
            {
                ctx.record(
                    call.span,
                    call.callee
                        .caller
                        .or_else(|| declaration_at(call.span.start())),
                    Evidence::Hook {
                        binding,
                        hook,
                        branch,
                    },
                );
            }
            Some(HookEvidence::Tentative)
                if call.callee.name.slice(ctx.text)? == "useState"
                    && !has_binding(call, analysis) =>
            {
                ctx.reports
                    .diagnostics
                    .push(RuleDiagnostic::UnresolvedStateBinding { call: call.span });
            }
            _ => {}
        }
    }
    Ok(())
}

// For a member the callee target describes method candidates. Check the
// receiver's lexical binding instead, so a shadowing parameter stays clear.
fn has_binding(call: &Call, analysis: &Analysis) -> bool {
    let Some(receiver) = call.callee.receiver else {
        return matches!(call.callee.target, Target::Binding(_));
    };
    let references = &analysis.references;
    references
        .binary_search_by_key(&receiver, |r| r.name)
        .is_ok_and(|i| matches!(references[i].target, Target::Binding(_)))
}
