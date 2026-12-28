use crate::{
    ArchitectureFinding, ArchitecturePolicy, ArchitectureRule, ByteSpan, CheckedAnalysis,
    Confidence, Coverage, DependencyEdge, DependencyGraph, Diagnostic, DiagnosticCode,
    DuplicateInput, Evidence, Finding, InputCoverage, InputStatus, LogicalPath, MeasuredAnalysis,
    ParseError, RuleDiagnostic, RuleId, RuleOptions, Severity, SourceLocation, graph,
    measure_input, rules,
};
use std::collections::BTreeMap;

/// A borrowed revision or an explicit discovery outcome. No filesystem access.
#[derive(Clone, Copy)]
pub enum ScanInput<'a> {
    /// Source bytes, including potentially invalid UTF-8.
    Source(&'a [u8]),
    /// A deliberate exclusion outside the dependency path table.
    Excluded,
    /// Reading an in-scope path failed.
    Unreadable,
    /// The caller could not load the input within its byte budget.
    TooLarge,
}

/// Stable rule identities across local, graph and repository checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScanRule {
    Local(RuleId),
    Architecture(ArchitectureRule),
    Duplication,
}

impl ScanRule {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Duplication => "quality.duplication",
            Self::Local(rule) => rule.as_str(),
            Self::Architecture(rule) => rule.as_str(),
        }
    }
}

/// Effective analysis settings. Severity overrides do not enable rules.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanPolicy {
    pub local: RuleOptions,
    /// Minimum number of tokens per copy. None disables repository indexing.
    pub duplication: Option<std::num::NonZeroU64>,
    pub architecture: ArchitecturePolicy,
    pub severity: BTreeMap<ScanRule, Severity>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScanEvidence {
    Local(Evidence),
    Edge(DependencyEdge),
    Duplicate { tokens: usize, peer: SourceLocation },
}

/// One ordered finding, including effective severity and all supporting facts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanFinding {
    /// Versioned digest of the qualified scope and rule-specific evidence.
    /// Absent for individual local findings converted without source context.
    pub fingerprint: Option<[u8; 32]>,
    pub rule: ScanRule,
    pub primary: SourceLocation,
    pub owner: Option<ByteSpan>,
    pub severity: Severity,
    pub confidence: Confidence,
    pub message: &'static str,
    pub evidence: ScanEvidence,
}

/// An ordinary scan makes no decision until a gate is evaluated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateStatus {
    Unevaluated,
    Pass,
    Fail,
}

/// Comparison status is independent of whether violations block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComparisonStatus {
    NotRequested,
    Complete,
    Incomplete,
}

/// In-scope inputs are requested. Analyzed includes partial syntax trees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub requested: usize,
    pub analyzed: usize,
    pub incomplete: usize,
    pub failed: usize,
    pub excluded: usize,
    pub findings: usize,
}

/// Report schema version. Independent of the graph and measurement versions.
pub const REPORT_VERSION: u32 = 1;

/// Owned repository facts, independent of input lifetimes and traversal order.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub schema_version: u32,
    pub policy: ScanPolicy,
    /// Complete and recovered inputs, in logical path order.
    pub files: Vec<MeasuredAnalysis>,
    pub graph: DependencyGraph,
    pub coverage: Coverage,
    pub findings: Vec<ScanFinding>,
    /// Includes skipped rule applications as well as input diagnostics.
    pub diagnostics: Vec<(LogicalPath, Diagnostic)>,
    pub summary: Summary,
    pub comparison: ComparisonStatus,
    pub gate: GateStatus,
}

/// Analyze each source once. Exclusions never participate in graph resolution.
/// Individual failures become diagnostics. Duplicate paths reject the entire scan.
///
/// ```
/// use symplex_analysis::{scan, LogicalPath, ScanInput, ScanPolicy};
/// let report = scan([
///     (LogicalPath::new("main.rs")?, ScanInput::Source(b"fn main() { x.unwrap(); }")),
///     (LogicalPath::new("view.tsx")?, ScanInput::Unreadable),
/// ], &ScanPolicy::default())?;
/// assert_eq!(report.summary.analyzed, 1);
/// assert!(!report.coverage.is_complete());
/// assert_eq!(report.findings[0].rule.as_str(), "rust.unwrap");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// Include `.csproj`, `go.mod` or `pyproject.toml` paths for C#, Go or Python project resolution.
/// Their bytes are parsed as project metadata and never as source code.
/// The engine accesses only supplied inputs, including for relative references.
pub fn scan<'a>(
    inputs: impl IntoIterator<Item = (LogicalPath, ScanInput<'a>)>,
    policy: &ScanPolicy,
) -> Result<Report, DuplicateInput> {
    let inputs = graph::ordered(inputs)?;
    let mut builder = graph::Builder::new(inputs.iter().filter_map(|(path, input)| {
        (!matches!(input, ScanInput::Excluded) && !metadata(path)).then_some(path)
    }));
    let mut results = Results::default();
    let mut duplicates = policy.duplication.map(crate::duplication::Index::new);
    for (path, input) in inputs.iter().filter(|(path, _)| metadata(path)) {
        let record = if path.as_str().ends_with(".csproj") {
            builder.csharp.project(path, *input)
        } else if path.as_str().rsplit('/').next() == Some("go.mod") {
            builder.go.project(path, *input)
        } else {
            builder.python.project(path, *input)
        };
        results.records.push(record);
    }
    for (path, input) in inputs.iter().filter(|(path, _)| !metadata(path)) {
        match process(
            path,
            *input,
            &policy.local,
            &mut builder,
            duplicates.as_mut().filter(|d| d.active()),
        ) {
            Ok(checked) => results.add(checked, *input),
            Err(record) => results.records.push(record),
        }
    }
    if let Some(index) = duplicates {
        results.finish_duplicates(index);
    }
    results.finish(builder, policy)
}

fn metadata(path: &LogicalPath) -> bool {
    path.as_str().ends_with(".csproj")
        || matches!(
            path.as_str().rsplit('/').next(),
            Some("pyproject.toml" | "go.mod")
        )
}

impl Results {
    fn finish(
        self,
        builder: graph::Builder<'_>,
        policy: &ScanPolicy,
    ) -> Result<Report, DuplicateInput> {
        let Results {
            records,
            files,
            mut findings,
            mut diagnostics,
        } = self;
        let coverage = Coverage::new(records)?;
        diagnostics.extend(coverage.diagnostics().map(|(p, d)| (p.clone(), *d)));
        diagnostics.sort_unstable();
        let nodes = coverage
            .inputs()
            .iter()
            .filter(|r| r.status != InputStatus::Excluded && !metadata(&r.path));
        let graph = builder.finish(Coverage::new(nodes.cloned())?);
        apply_policy(&graph, policy, &mut findings);
        Ok(Report {
            schema_version: REPORT_VERSION,
            policy: policy.clone(),
            summary: Summary::new(&coverage, findings.len()),
            files,
            graph,
            coverage,
            findings,
            diagnostics,
            comparison: ComparisonStatus::NotRequested,
            gate: GateStatus::Unevaluated,
        })
    }
}

#[derive(Default)]
struct Results {
    records: Vec<InputCoverage>,
    files: Vec<MeasuredAnalysis>,
    findings: Vec<ScanFinding>,
    diagnostics: Vec<(LogicalPath, Diagnostic)>,
}

impl Results {
    fn finish_duplicates(&mut self, index: crate::duplication::Index<'_>) {
        match index.finish() {
            Ok(findings) => self.findings.extend(findings),
            Err(path) => {
                let mark = |input: &mut InputCoverage| {
                    input.status = InputStatus::Incomplete;
                    input.diagnostics.push(Diagnostic {
                        span: None,
                        code: DiagnosticCode::DuplicationLimit,
                    });
                };
                if let Some(record) = self.records.iter_mut().find(|r| r.path == path) {
                    mark(record);
                }
                if let Some(file) = self
                    .files
                    .iter_mut()
                    .find(|f| f.analysis.coverage.path == path)
                {
                    mark(&mut file.analysis.coverage);
                }
            }
        }
    }

    fn add(&mut self, checked: CheckedAnalysis, input_bytes: ScanInput) {
        let input = &checked.measured.analysis.coverage;
        self.records.push(input.clone());
        if input.status == InputStatus::Failed {
            return;
        }
        if let ScanInput::Source(bytes) = input_bytes
            && let Ok(text) = str::from_utf8(bytes)
        {
            self.findings.extend(crate::identity::local(
                &checked.measured.analysis,
                text,
                checked.findings,
            ));
        }
        for RuleDiagnostic::UnresolvedStateBinding { call } in checked.rule_diagnostics {
            self.diagnostics.push((
                input.path.clone(),
                Diagnostic {
                    span: Some(call),
                    code: DiagnosticCode::UnresolvedStateBinding,
                },
            ));
        }
        self.files.push(checked.measured);
    }
}

fn apply_policy(graph: &DependencyGraph, policy: &ScanPolicy, findings: &mut Vec<ScanFinding>) {
    findings.extend(
        graph
            .check_architecture(&policy.architecture)
            .into_iter()
            .map(ScanFinding::from),
    );
    for f in findings.iter_mut() {
        if let Some(&severity) = policy.severity.get(&f.rule) {
            f.severity = severity;
        }
    }
    findings.sort_by(|a, b| {
        (&a.primary.path, a.primary.span, a.rule.as_str()).cmp(&(
            &b.primary.path,
            b.primary.span,
            b.rule.as_str(),
        ))
    });
}

fn process<'a>(
    path: &LogicalPath,
    input: ScanInput<'a>,
    options: &RuleOptions,
    builder: &mut graph::Builder<'_>,
    index: Option<&mut crate::duplication::Index<'a>>,
) -> Result<CheckedAnalysis, InputCoverage> {
    let code = match input {
        ScanInput::Excluded => {
            return Err(InputCoverage {
                path: path.clone(),
                status: InputStatus::Excluded,
                diagnostics: vec![],
            });
        }
        ScanInput::Unreadable => DiagnosticCode::Unreadable,
        ScanInput::TooLarge => DiagnosticCode::TooLarge,
        ScanInput::Source(bytes) => match analyze_file(path, bytes, options, builder, index) {
            Ok(checked) => return Ok(checked),
            Err(error) => failure(error),
        },
    };
    Err(InputCoverage {
        path: path.clone(),
        status: InputStatus::Failed,
        diagnostics: vec![Diagnostic { span: None, code }],
    })
}

fn failure(error: ParseError) -> DiagnosticCode {
    match error {
        ParseError::UnsupportedExtension(_) => DiagnosticCode::UnsupportedExtension,
        ParseError::InputTooLarge(_) => DiagnosticCode::TooLarge,
        ParseError::Grammar(..) => DiagnosticCode::Grammar,
        ParseError::NoTree(..) => DiagnosticCode::NoTree,
        ParseError::Query(..) => DiagnosticCode::Query,
        ParseError::InvalidSpan(..) => DiagnosticCode::InvalidSpan,
    }
}

fn analyze_file<'a>(
    path: &LogicalPath,
    bytes: &'a [u8],
    options: &RuleOptions,
    builder: &mut graph::Builder<'_>,
    index: Option<&mut crate::duplication::Index<'a>>,
) -> Result<CheckedAnalysis, ParseError> {
    let (mut parsed, facts, syntax, mut local) =
        options.extract(path.clone(), bytes, index.is_some())?;
    let text = str::from_utf8(bytes).ok();
    if let Some(text) = text {
        builder.observe(&parsed, text, &facts, &syntax.tokens)?;
    }
    let tokens = local.duplicates.take().map(|d| (syntax.tokens.clone(), d));
    let identifiers = std::mem::take(&mut parsed.identifiers);
    let measured = measure_input(parsed, facts, syntax, text)?;
    if let (Some(index), Some(text), Some((tokens, blocks))) = (index, text, tokens)
        && !crate::generated(path, text)
    {
        index.observe(&measured.analysis, text, tokens, blocks);
    }
    rules::evaluate(measured, &local, text, options, &identifiers)
}

impl Summary {
    fn new(coverage: &Coverage, findings: usize) -> Self {
        let mut counts = Self {
            findings,
            ..Self::default()
        };
        for record in coverage.inputs() {
            match record.status {
                InputStatus::Complete => counts.analyzed += 1,
                InputStatus::Incomplete => {
                    counts.incomplete += 1;
                    counts.analyzed += 1;
                }
                InputStatus::Failed => counts.failed += 1,
                InputStatus::Excluded => counts.excluded += 1,
            }
        }
        counts.requested = counts.analyzed + counts.failed;
        counts
    }
}

impl From<Finding> for ScanFinding {
    fn from(f: Finding) -> Self {
        Self {
            fingerprint: None,
            rule: ScanRule::Local(f.rule),
            primary: f.primary,
            owner: f.owner,
            severity: f.severity,
            confidence: f.confidence,
            message: f.message,
            evidence: ScanEvidence::Local(f.evidence),
        }
    }
}

impl From<ArchitectureFinding> for ScanFinding {
    fn from(f: ArchitectureFinding) -> Self {
        Self {
            fingerprint: Some(crate::identity::edge(f.edge.to.as_str())),
            rule: ScanRule::Architecture(f.rule),
            primary: f.primary,
            owner: f.owner,
            severity: f.severity,
            confidence: f.confidence,
            message: f.message,
            evidence: ScanEvidence::Edge(f.edge),
        }
    }
}
