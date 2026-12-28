use crate::{
    Analysis, ByteSpan, Call, CallableMetrics, Confidence, Direction, Evidence, Finding,
    HookEvidence, LogicalPath, MeasuredAnalysis, ParseError, RuleId, Severity, SourceLocation,
    SpanError, Target, measure_input,
};
use symplex_parser::{LocalFacts, MetricFacts, ParsedInput, SyntaxFacts};

/// Per-callable inclusive maxima. Each `None` disables that check.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    /// One plus local decisions.
    pub cyclomatic: Option<u64>,
    /// Depth-weighted control structures and Boolean runs.
    pub cognitive: Option<u64>,
    /// Peak control-flow depth.
    pub nesting: Option<u64>,
    /// Inclusive physical lines, including blanks and nested callables.
    pub physical_lines: Option<u64>,
    /// Declared value parameters.
    pub parameters: Option<u64>,
    /// Maximum logical operator count in one condition.
    pub logical_operators: Option<u64>,
}

/// Local syntax checks default to enabled. Metric limits require explicit settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleOptions {
    pub limits: Limits,
    pub unwrap: bool,
    pub explicit_any: bool,
    pub conditional_state: bool,
    pub placeholder: bool,
}

impl Default for RuleOptions {
    fn default() -> Self {
        Self {
            limits: Limits::default(),
            unwrap: true,
            explicit_any: true,
            conditional_state: true,
            placeholder: true,
        }
    }
}

impl RuleOptions {
    pub(crate) fn extract(
        &self,
        path: LogicalPath,
        source: &[u8],
    ) -> Result<(ParsedInput, SyntaxFacts, MetricFacts, LocalFacts), ParseError> {
        if self.unwrap || self.explicit_any || self.conditional_state || self.placeholder {
            return symplex_parser::extract_for_checks(path, source);
        }
        let (parsed, facts, metrics) = symplex_parser::extract_with_metrics(path, source)?;
        Ok((parsed, facts, metrics, LocalFacts::default()))
    }
}

/// A skipped rule application, separate from parser coverage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleDiagnostic {
    /// A conditional `useState` spelling lacks a unique binding.
    UnresolvedStateBinding { call: ByteSpan },
}

/// One measured input and its findings ordered by byte span and stable rule ID.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckedAnalysis {
    pub measured: MeasuredAnalysis,
    pub findings: Vec<Finding>,
    pub rule_diagnostics: Vec<RuleDiagnostic>,
}

/// Evaluate enabled local rules with the coverage and errors of [`crate::analyze_with_metrics`].
///
/// Inspect coverage even when there are no findings. A missing binding can
/// produce a rule diagnostic without changing input coverage.
///
/// ```
/// use symplex_analysis::{check, InputStatus, LogicalPath, RuleId, RuleOptions};
///
/// let source = "fn read(x: X) { x.unwrap(); }";
/// let mut options = RuleOptions::default();
/// options.limits.parameters = Some(0);
/// let result = check(LogicalPath::new("src/lib.rs")?, source.as_bytes(), &options)?;
/// assert_eq!(result.measured.analysis.coverage.status, InputStatus::Complete);
/// assert_eq!(result.findings[0].rule, RuleId::Parameters);
/// assert_eq!(result.findings[1].rule, RuleId::Unwrap);
/// assert_eq!(result.findings[1].primary.span.slice(source)?, "x.unwrap()");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn check(
    path: LogicalPath,
    source: &[u8],
    options: &RuleOptions,
) -> Result<CheckedAnalysis, ParseError> {
    let (parsed, facts, syntax, local) = options.extract(path, source)?;
    let text = str::from_utf8(source).ok();
    let measured = measure_input(parsed, facts, syntax, text)?;
    evaluate(measured, &local, text, options)
}

pub(crate) fn evaluate(
    measured: MeasuredAnalysis,
    local: &LocalFacts,
    text: Option<&str>,
    options: &RuleOptions,
) -> Result<CheckedAnalysis, ParseError> {
    let mut reports = Reports {
        path: &measured.analysis.coverage.path,
        findings: Vec::new(),
    };
    for callable in &measured.metrics.callables {
        reports.thresholds(callable, options.limits);
    }
    let analysis = &measured.analysis;
    let rule_diagnostics = match text {
        Some(text) => reports
            .syntax(analysis, local, text, options)
            .map_err(|e| {
                ParseError::InvalidSpan(analysis.coverage.path.clone(), analysis.language, e)
            })?,
        None => Vec::new(),
    };
    let mut findings = reports.findings;
    findings.sort_by_key(|f| (f.primary.span, f.rule.as_str()));
    Ok(CheckedAnalysis {
        measured,
        findings,
        rule_diagnostics,
    })
}

struct Reports<'a> {
    path: &'a LogicalPath,
    findings: Vec<Finding>,
}

impl Reports<'_> {
    fn record(
        &mut self,
        rule: RuleId,
        span: ByteSpan,
        owner: Option<ByteSpan>,
        evidence: Evidence,
    ) {
        let (severity, confidence) = match rule {
            RuleId::Unwrap => (Severity::Info, Confidence::Review),
            RuleId::Placeholder => (Severity::Warning, Confidence::Review),
            _ => (Severity::Warning, Confidence::High),
        };
        self.findings.push(Finding {
            rule,
            primary: SourceLocation {
                path: self.path.clone(),
                span,
            },
            owner,
            severity,
            confidence,
            evidence,
            message: message(rule),
        });
    }

    fn syntax(
        &mut self,
        analysis: &Analysis,
        local: &LocalFacts,
        text: &str,
        options: &RuleOptions,
    ) -> Result<Vec<RuleDiagnostic>, SpanError> {
        if options.unwrap {
            self.unwrap_calls(&analysis.calls, local, text)?;
        }
        if options.placeholder {
            self.placeholders(local, text)?;
        }
        if options.explicit_any {
            self.explicit_any(local, text)?;
        }
        if options.conditional_state {
            return self.conditional_state(analysis, text);
        }
        Ok(Vec::new())
    }

    fn explicit_any(&mut self, local: &LocalFacts, text: &str) -> Result<(), SpanError> {
        for ty in &local.annotated_types {
            if ty.span.slice(text)? == "any" {
                self.record(
                    RuleId::ExplicitAny,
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

    fn conditional_state(
        &mut self,
        analysis: &Analysis,
        text: &str,
    ) -> Result<Vec<RuleDiagnostic>, SpanError> {
        let mut diagnostics = Vec::new();
        let mut declaration_at = crate::bindings::enclosing(&analysis.declarations);
        for call in &analysis.calls {
            let Some(branch) = call.branch else { continue };
            match call.hook {
                Some(HookEvidence::ReactImport { binding, hook })
                    if hook.slice(text)? == "useState" =>
                {
                    self.record(
                        RuleId::ConditionalState,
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
                    if call.callee.name.slice(text)? == "useState"
                        && !has_binding(call, analysis) =>
                {
                    diagnostics.push(RuleDiagnostic::UnresolvedStateBinding { call: call.span });
                }
                _ => {}
            }
        }
        Ok(diagnostics)
    }

    fn placeholders(&mut self, local: &LocalFacts, text: &str) -> Result<(), SpanError> {
        for body in &local.macro_bodies {
            let written = body.name.slice(text)?;
            let path = written.strip_prefix("::").unwrap_or(written);
            let name = path
                .strip_prefix("std::")
                .or_else(|| path.strip_prefix("core::"))
                .unwrap_or(path);
            if !body.in_test && matches!(name, "todo" | "unimplemented") {
                self.record(
                    RuleId::Placeholder,
                    body.span,
                    Some(body.owner),
                    Evidence::Placeholder { name: body.name },
                );
            }
        }
        Ok(())
    }

    fn unwrap_calls(
        &mut self,
        calls: &[Call],
        local: &LocalFacts,
        text: &str,
    ) -> Result<(), SpanError> {
        for method in &local.empty_methods {
            let call = &calls[method.call_index];
            if !method.in_test
                && call.callee.name.slice(text)? == "unwrap"
                && let Some(receiver) = call.callee.receiver
            {
                self.record(
                    RuleId::Unwrap,
                    call.span,
                    method.owner,
                    Evidence::Method { receiver },
                );
            }
        }
        Ok(())
    }

    fn thresholds(&mut self, c: &CallableMetrics, limits: Limits) {
        use RuleId::*;
        for (rule, value, limit) in [
            (Cognitive, c.cognitive, limits.cognitive),
            (Cyclomatic, c.cyclomatic as u64, limits.cyclomatic),
            (
                LogicalOperators,
                c.max_logical_operators as u64,
                limits.logical_operators,
            ),
            (Nesting, c.max_nesting as u64, limits.nesting),
            (Parameters, c.parameters as u64, limits.parameters),
            (
                PhysicalLines,
                c.physical_lines as u64,
                limits.physical_lines,
            ),
        ] {
            if let Some(limit) = limit
                && value > limit
            {
                self.record(
                    rule,
                    c.span,
                    Some(c.span),
                    Evidence::Measured {
                        value,
                        limit,
                        direction: Direction::Maximum,
                    },
                );
            }
        }
    }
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

fn message(rule: RuleId) -> &'static str {
    match rule {
        RuleId::Cognitive => "Cognitive complexity exceeds the limit. Simplify nested decisions.",
        RuleId::Cyclomatic => {
            "Cyclomatic complexity exceeds the limit. Separate independent decision paths."
        }
        RuleId::LogicalOperators => {
            "A condition exceeds the logical operator limit. Extract named predicates."
        }
        RuleId::Nesting => "Control flow exceeds the nesting limit. Consider guard clauses.",
        RuleId::Parameters => "The parameter count exceeds the limit. Group related inputs.",
        RuleId::PhysicalLines => {
            "The callable exceeds the physical line limit. Extract a cohesive operation."
        }
        RuleId::Unwrap => {
            "Review this .unwrap() call. The receiver type is unknown. Handle a possible failure explicitly."
        }
        RuleId::ExplicitAny => {
            "Explicit any weakens type checking. Use a precise type or narrow unknown."
        }
        RuleId::ConditionalState => {
            "React useState is in a conditional region. Move it to the top level of the component or hook."
        }
        RuleId::Placeholder => {
            "Review this placeholder body. Implement the missing behavior or remove the unused function."
        }
    }
}
