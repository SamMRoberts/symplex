use super::{DependencyEdge, DependencyGraph};
use crate::{ByteSpan, Confidence, LogicalPath, Severity, SourceLocation};

/// Forbid direct imports from one file or directory tree to another.
/// Match case-sensitive whole path components.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForbiddenImport {
    pub from: LogicalPath,
    pub to: LogicalPath,
}

/// Explicit repository checks. Both rules are off by default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArchitecturePolicy {
    pub forbidden: Vec<ForbiddenImport>,
    /// Report each edge participating in a cycle, including self-loops.
    pub cycles: bool,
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
        let mut groups = std::collections::BTreeMap::new();
        if policy.cycles {
            for (id, group) in self.metrics.cycles.iter().enumerate() {
                // A self-loop can also belong to a larger component.
                if group.len() > 1 {
                    groups.extend(group.iter().map(|path| (path, id)));
                }
            }
        }
        for edge in &self.edges {
            if policy
                .forbidden
                .iter()
                .any(|boundary| boundary.matches(edge))
            {
                findings.push(finding(ArchitectureRule::ForbiddenImport, edge));
            }
            if policy.cycles
                && (edge.from == edge.to
                    || groups
                        .get(&edge.from)
                        .is_some_and(|id| groups.get(&edge.to) == Some(id)))
            {
                findings.push(finding(ArchitectureRule::Cycle, edge));
            }
        }
        findings.sort_unstable_by(|a, b| key(a).cmp(&key(b)));
        findings
    }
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

fn finding(rule: ArchitectureRule, edge: &DependencyEdge) -> ArchitectureFinding {
    let first = edge.sites[0];
    let message = match rule {
        ArchitectureRule::ForbiddenImport => {
            "This import crosses a forbidden boundary. Move the dependency behind an allowed interface."
        }
        ArchitectureRule::Cycle => {
            "This import participates in a dependency cycle. Remove the edge or extract a shared dependency."
        }
    };
    ArchitectureFinding {
        rule,
        primary: SourceLocation {
            path: edge.from.clone(),
            span: first.span,
        },
        owner: first.owner,
        edge: edge.clone(),
        severity: Severity::Warning,
        confidence: Confidence::High,
        message,
    }
}
