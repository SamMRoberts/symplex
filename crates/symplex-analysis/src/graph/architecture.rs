use super::{DependencyEdge, DependencyGraph};
use crate::{
    ByteSpan, Confidence, LogicalPath, Rule, Severity, SourceLocation,
    rules::registry::{GRAPH, GraphRule},
};

/// Forbid direct imports from one file or directory tree to another.
/// Match case-sensitive whole path components.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForbiddenImport {
    pub from: LogicalPath,
    pub to: LogicalPath,
}

/// Confirmed cycles are checked by default.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchitecturePolicy {
    pub forbidden: Vec<ForbiddenImport>,
    /// Report each edge participating in a cycle, including self-loops.
    pub cycles: bool,
}

impl Default for ArchitecturePolicy {
    fn default() -> Self {
        Self {
            forbidden: vec![],
            cycles: true,
        }
    }
}

/// Repository rules with stable external identities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ArchitectureRule {
    ForbiddenImport,
    Cycle,
}

impl ArchitectureRule {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ForbiddenImport => "architecture.forbidden-import",
            Self::Cycle => "architecture.cycle",
        }
    }
}

/// One rule violation per distinct confirmed edge, with every source site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchitectureFinding {
    pub rule: ArchitectureRule,
    /// First source site in the importing file.
    pub primary: SourceLocation,
    /// Enclosing declaration or callable for the primary site, if present.
    pub owner: Option<ByteSpan>,
    pub edge: DependencyEdge,
    pub severity: Severity,
    pub confidence: Confidence,
    pub message: &'static str,
}

impl DependencyGraph {
    /// Apply a policy to confirmed edges only. Inspect coverage separately.
    /// Results are ordered by source path, first span, rule ID and target.
    pub fn check_architecture(&self, policy: &ArchitecturePolicy) -> Vec<ArchitectureFinding> {
        let mut findings = Vec::new();
        for rule in GRAPH {
            (rule.check)(self, policy, &mut |edge| findings.push(finding(rule, edge)));
        }
        findings.retain(|f| !self.generated.contains(&f.primary.path));
        findings.sort_unstable_by(|a, b| key(a).cmp(&key(b)));
        findings
    }

    pub(crate) fn check_forbidden(
        &self,
        policy: &ArchitecturePolicy,
        emit: &mut dyn FnMut(&DependencyEdge),
    ) {
        if policy.forbidden.is_empty() {
            return;
        }
        for edge in &self.edges {
            if policy
                .forbidden
                .iter()
                .any(|boundary| boundary.matches(edge))
            {
                emit(edge);
            }
        }
    }

    pub(crate) fn check_cycles(
        &self,
        policy: &ArchitecturePolicy,
        emit: &mut dyn FnMut(&DependencyEdge),
    ) {
        if !policy.cycles {
            return;
        }
        let groups = cycle_groups(self);
        for edge in &self.edges {
            if edge.from == edge.to
                || groups
                    .get(&edge.from)
                    .is_some_and(|id| groups.get(&edge.to) == Some(id))
            {
                emit(edge);
            }
        }
    }
}

fn cycle_groups(graph: &DependencyGraph) -> std::collections::BTreeMap<&LogicalPath, usize> {
    let mut groups = std::collections::BTreeMap::new();
    for (id, group) in graph.metrics.cycles.iter().enumerate() {
        // A self-loop can also belong to a larger component.
        if group.len() > 1 {
            groups.extend(group.iter().map(|path| (path, id)));
        }
    }
    groups
}

impl ForbiddenImport {
    fn matches(&self, edge: &DependencyEdge) -> bool {
        within(&edge.from, &self.from) && within(&edge.to, &self.to)
    }
}

fn key(f: &ArchitectureFinding) -> (&LogicalPath, ByteSpan, &str, &LogicalPath) {
    (&f.primary.path, f.primary.span, f.rule.as_str(), &f.edge.to)
}

fn within(path: &LogicalPath, prefix: &LogicalPath) -> bool {
    path.as_str()
        .strip_prefix(prefix.as_str())
        .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('/'))
}

fn finding(rule: &GraphRule, edge: &DependencyEdge) -> ArchitectureFinding {
    let first = edge.sites[0];
    let metadata = rule.metadata();
    ArchitectureFinding {
        rule: rule.id,
        primary: SourceLocation {
            path: edge.from.clone(),
            span: first.span,
        },
        owner: first.owner,
        edge: edge.clone(),
        severity: metadata.severity,
        confidence: metadata.confidence,
        message: metadata.message,
    }
}
