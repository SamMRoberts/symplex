mod aggregate;
mod conditional_state;
mod csharp;
mod explicit_any;
mod flow;
mod go;
mod patterns;
mod performance;
mod placeholder;
mod python;
pub(crate) mod registry;
mod reliability;
mod state;
mod unwrap;

use crate::{
    Analysis, ByteSpan, CallableMetrics, Direction, Evidence, Finding, LogicalPath,
    MeasuredAnalysis, ParseError, Rule, RuleId, RuleMetadata, SourceLocation, SpanError,
    measure_input,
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

/// Both inclusive limits must be exceeded in one declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassLimits {
    pub methods: u64,
    pub complexity: u64,
}
impl Default for ClassLimits {
    fn default() -> Self {
        Self {
            methods: 20,
            complexity: 50,
        }
    }
}

/// Standard scans check syntax, length, nesting and logical operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleOptions {
    pub go_defer_in_loop: bool,
    pub go_defer_time_since: bool,
    pub go_dot_import: bool,
    pub go_negative_channel_size: bool,
    pub go_negative_slice_bound: bool,
    pub go_panic_call: bool,
    pub go_print_call: bool,
    pub go_sleep_duration: bool,
    pub python_assert_tuple: bool,
    pub python_bare_except: bool,
    pub python_call_default: bool,
    pub python_literal_identity: bool,
    pub python_mutable_default: bool,
    pub python_print_call: bool,
    pub python_raise_not_implemented: bool,
    pub python_singleton_comparison: bool,
    pub csharp_async_void: bool,
    pub csharp_broken_null_chain: bool,
    pub csharp_http_client_loop: bool,
    pub csharp_missing_disposal: bool,
    pub csharp_null_dereference: bool,
    pub csharp_rethrow: bool,
    pub csharp_return_disposed: bool,
    pub csharp_shared_lock: bool,
    pub self_assignment: bool,
    pub returns: Option<u64>,
    pub cases: Option<u64>,
    pub boolean_flag: bool,
    pub empty_branch: bool,
    pub redundant_conditional: bool,
    pub unnecessary_else: bool,
    pub nested_ternary: bool,
    pub shadowing: bool,
    pub unused_parameter: bool,
    pub overwritten_assignment: bool,
    pub duplicate_key: bool,
    pub instance_fields: Option<u64>,
    pub public_members: Option<u64>,
    pub catch_all: bool,
    pub exception_control_flow: bool,
    pub return_in_finally: bool,
    pub throw_in_finally: bool,
    pub hardcoded_credentials: bool,
    pub forced_unwrap: bool,
    pub busy_wait: bool,
    pub blocking_async: bool,
    pub loop_string_concat: bool,
    pub loop_nesting: Option<u64>,
    pub unbounded_recursion: bool,
    pub god_class: Option<ClassLimits>,
    pub magic_values: Option<std::num::NonZeroU64>,
    pub empty_handler: bool,
    pub global_mutable_state: bool,
    pub unreachable: bool,
    pub potentially_unused: bool,
    pub limits: Limits,
    pub unwrap: bool,
    pub explicit_any: bool,
    pub conditional_state: bool,
    pub placeholder: bool,
}

impl Default for RuleOptions {
    fn default() -> Self {
        Self {
            limits: Limits {
                physical_lines: Some(50),
                nesting: Some(3),
                logical_operators: Some(3),
                ..Limits::default()
            },
            go_defer_in_loop: true,
            go_defer_time_since: true,
            go_dot_import: true,
            go_negative_channel_size: true,
            go_negative_slice_bound: true,
            go_panic_call: false,
            go_print_call: false,
            go_sleep_duration: true,
            python_assert_tuple: true,
            python_bare_except: true,
            python_call_default: false,
            python_literal_identity: true,
            python_mutable_default: true,
            python_print_call: false,
            python_raise_not_implemented: true,
            python_singleton_comparison: true,
            csharp_async_void: true,
            csharp_broken_null_chain: true,
            csharp_http_client_loop: false,
            csharp_missing_disposal: false,
            csharp_null_dereference: true,
            csharp_rethrow: true,
            csharp_return_disposed: true,
            csharp_shared_lock: true,
            self_assignment: true,
            returns: None,
            cases: None,
            boolean_flag: false,
            empty_branch: true,
            redundant_conditional: true,
            unnecessary_else: false,
            nested_ternary: false,
            shadowing: false,
            unused_parameter: true,
            overwritten_assignment: false,
            duplicate_key: true,
            instance_fields: None,
            public_members: None,
            catch_all: false,
            exception_control_flow: false,
            return_in_finally: true,
            throw_in_finally: true,
            hardcoded_credentials: true,
            forced_unwrap: false,
            busy_wait: false,
            blocking_async: true,
            loop_string_concat: false,
            loop_nesting: None,
            unbounded_recursion: true,
            god_class: None,
            magic_values: None,
            unwrap: true,
            empty_handler: true,
            global_mutable_state: true,
            unreachable: true,
            potentially_unused: true,
            explicit_any: true,
            conditional_state: true,
            placeholder: true,
        }
    }
}

impl RuleOptions {
    fn enabled_syntax(&self) -> impl Iterator<Item = &'static registry::SyntaxRule> {
        registry::SYNTAX.iter().filter(|rule| rule.enabled(*self))
    }

    pub(crate) fn extract(
        &self,
        path: LogicalPath,
        source: &[u8],
        duplication: bool,
    ) -> Result<(ParsedInput, SyntaxFacts, MetricFacts, LocalFacts), ParseError> {
        if duplication || self.enabled_syntax().next().is_some() {
            return symplex_parser::extract_selected(
                path,
                source,
                duplication,
                self.magic_values.is_some(),
            );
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
/// let source = "pub fn read(x: X) { x.unwrap(); }";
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
    let (mut parsed, facts, syntax, local) = options.extract(path, source, false)?;
    let text = str::from_utf8(source).ok();
    let identifiers = std::mem::take(&mut parsed.identifiers);
    let measured = measure_input(parsed, facts, syntax, text)?;
    evaluate(measured, &local, text, options, &identifiers)
}

pub(crate) fn evaluate(
    measured: MeasuredAnalysis,
    local: &LocalFacts,
    text: Option<&str>,
    options: &RuleOptions,
    identifiers: &[ByteSpan],
) -> Result<CheckedAnalysis, ParseError> {
    let mut reports = Reports {
        findings: Vec::new(),
        diagnostics: Vec::new(),
    };
    if text.is_some_and(|s| crate::generated(&measured.analysis.coverage.path, s)) {
        return Ok(CheckedAnalysis {
            measured,
            findings: vec![],
            rule_diagnostics: vec![],
        });
    }
    for callable in &measured.metrics.callables {
        reports.thresholds(&measured.analysis.coverage.path, callable, options.limits);
    }
    let analysis = &measured.analysis;
    if let Some(text) = text {
        for rule in options.enabled_syntax() {
            let mut context = SyntaxContext {
                analysis,
                options,
                metrics: &measured.metrics,
                identifiers,
                local,
                text,
                rule,
                reports: &mut reports,
            };
            (rule.check)(&mut context).map_err(|error| {
                ParseError::InvalidSpan(analysis.coverage.path.clone(), analysis.language, error)
            })?;
        }
    }
    let mut findings = reports.findings;
    findings.sort_by_key(|f| (f.primary.span, f.rule.as_str()));
    Ok(CheckedAnalysis {
        measured,
        findings,
        rule_diagnostics: reports.diagnostics,
    })
}

struct Reports {
    diagnostics: Vec<RuleDiagnostic>,
    findings: Vec<Finding>,
}

struct SyntaxContext<'a> {
    analysis: &'a Analysis,
    options: &'a RuleOptions,
    metrics: &'a crate::Metrics,
    identifiers: &'a [ByteSpan],
    local: &'a LocalFacts,
    text: &'a str,
    rule: &'a registry::SyntaxRule,
    reports: &'a mut Reports,
}

impl SyntaxContext<'_> {
    fn pattern(&mut self, site: symplex_parser::Site) {
        self.record(site.span, site.owner, Evidence::Pattern)
    }

    fn target(&self, name: ByteSpan) -> Option<ByteSpan> {
        let refs = &self.analysis.references;
        let i = refs.binary_search_by_key(&name, |r| r.name).ok()?;
        match refs[i].target {
            crate::Target::Binding(b) => Some(b),
            _ => None,
        }
    }

    fn maximum(&mut self, site: symplex_parser::Site, value: u64, limit: Option<u64>) {
        if let Some(limit) = limit
            && value > limit
        {
            self.record(
                site.span,
                site.owner,
                Evidence::Measured {
                    value,
                    limit,
                    direction: Direction::Maximum,
                },
            );
        }
    }

    fn record(&mut self, span: ByteSpan, owner: Option<ByteSpan>, evidence: Evidence) {
        self.reports.findings.push(self.rule.metadata.local(
            self.rule.id,
            SourceLocation {
                path: self.analysis.coverage.path.clone(),
                span,
            },
            owner,
            evidence,
        ));
    }
}

impl RuleMetadata {
    fn local(
        self,
        rule: RuleId,
        primary: SourceLocation,
        owner: Option<ByteSpan>,
        evidence: Evidence,
    ) -> Finding {
        Finding {
            rule,
            primary,
            owner,
            evidence,
            severity: self.severity,
            confidence: self.confidence,
            message: self.message,
        }
    }
}

impl Reports {
    fn thresholds(&mut self, path: &LogicalPath, callable: &CallableMetrics, limits: Limits) {
        for rule in registry::METRICS {
            let Some(limit) = rule.maximum(limits) else {
                continue;
            };
            let value = (rule.measure)(callable);
            if value > limit {
                self.findings.push(rule.metadata().local(
                    rule.id,
                    SourceLocation {
                        path: path.clone(),
                        span: callable.span,
                    },
                    Some(callable.span),
                    Evidence::Measured {
                        value,
                        limit,
                        direction: Direction::Maximum,
                    },
                ));
            }
        }
    }
}
