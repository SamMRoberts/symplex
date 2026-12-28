use crate::{
    ArchitecturePolicy, ArchitectureRule, Confidence, DependencyEdge, DependencyGraph,
    ForbiddenImport, Limits, RuleId, RuleOptions, ScanPolicy, ScanRule, Severity,
};

/// Defaults attached to findings before policy overrides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleMetadata {
    pub severity: Severity,
    pub confidence: Confidence,
    /// Actionable guidance independent of source text.
    pub message: &'static str,
}

/// Effective setting. An absent maximum or an empty boundary list disables the rule.
#[derive(Debug, PartialEq, Eq)]
pub enum RuleSetting<'a> {
    Toggle(bool),
    Maximum(Option<u64>),
    Forbidden(&'a [ForbiddenImport]),
}

/// The policy field owned by one rule. Only the applicable setting can be edited.
pub enum RuleSettingMut<'a> {
    Toggle(&'a mut bool),
    Maximum(&'a mut Option<u64>),
    Forbidden(&'a mut Vec<ForbiddenImport>),
}

/// Stage at which a rule's inputs become available.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleCategory {
    Syntax,
    Metric,
    Architecture,
}

/// Shared interface to built-in rules. Execution stays in the analysis engine.
pub trait Rule: Sync {
    /// Stable identity used by reports and baselines.
    fn id(&self) -> ScanRule;
    /// Selects the input this rule consumes.
    fn category(&self) -> RuleCategory;
    /// Finding defaults before severity overrides.
    fn metadata(&self) -> RuleMetadata;
    /// Read this rule's current setting without copying boundary lists.
    fn setting<'a>(&self, policy: &'a ScanPolicy) -> RuleSetting<'a>;
    /// Edit just this setting. Severity overrides remain independent.
    fn setting_mut<'a>(&self, policy: &'a mut ScanPolicy) -> RuleSettingMut<'a>;
}

/// Enumerate all built-in checks, including disabled ones.
///
/// ```
/// use symplex_analysis::{builtin_rules, RuleCategory};
/// let mut syntax = builtin_rules().filter(|rule| rule.category() == RuleCategory::Syntax);
/// assert!(syntax.any(|rule| rule.id().as_str() == "rust.unwrap"));
/// ```
pub fn builtin_rules() -> impl Iterator<Item = &'static dyn Rule> {
    SYNTAX
        .iter()
        .map(|r| r as &dyn Rule)
        .chain(METRICS.iter().map(|r| r as &dyn Rule))
        .chain(GRAPH.iter().map(|r| r as &dyn Rule))
}

/// Look up an exact stable ID, independent of the configured policy.
pub fn builtin_rule(name: &str) -> Option<&'static dyn Rule> {
    builtin_rules().find(|rule| rule.id().as_str() == name)
}

impl RuleMetadata {
    const fn warning(message: &'static str) -> Self {
        Self {
            severity: Severity::Warning,
            confidence: Confidence::High,
            message,
        }
    }
}

pub(super) struct SyntaxRule {
    pub check: fn(&mut super::SyntaxContext<'_>) -> Result<(), crate::SpanError>,
    pub id: RuleId,
    pub option: fn(&mut RuleOptions) -> &mut bool,
    pub metadata: RuleMetadata,
}

impl SyntaxRule {
    // Read a copy through the same field selector used to edit the policy.
    pub fn enabled(&self, mut options: RuleOptions) -> bool {
        *(self.option)(&mut options)
    }
}

impl Rule for SyntaxRule {
    fn category(&self) -> RuleCategory {
        RuleCategory::Syntax
    }

    fn id(&self) -> ScanRule {
        ScanRule::Local(self.id)
    }

    fn metadata(&self) -> RuleMetadata {
        self.metadata
    }

    fn setting<'a>(&self, policy: &'a ScanPolicy) -> RuleSetting<'a> {
        RuleSetting::Toggle(self.enabled(policy.local))
    }

    fn setting_mut<'a>(&self, policy: &'a mut ScanPolicy) -> RuleSettingMut<'a> {
        RuleSettingMut::Toggle((self.option)(&mut policy.local))
    }
}

pub(super) struct MetricRule {
    pub measure: fn(&crate::CallableMetrics) -> u64,
    pub id: RuleId,
    pub option: fn(&mut Limits) -> &mut Option<u64>,
    pub message: &'static str,
}

impl MetricRule {
    pub fn maximum(&self, mut limits: Limits) -> Option<u64> {
        *(self.option)(&mut limits)
    }
}

impl Rule for MetricRule {
    fn category(&self) -> RuleCategory {
        RuleCategory::Metric
    }

    fn id(&self) -> ScanRule {
        ScanRule::Local(self.id)
    }

    fn metadata(&self) -> RuleMetadata {
        RuleMetadata::warning(self.message)
    }

    fn setting<'a>(&self, policy: &'a ScanPolicy) -> RuleSetting<'a> {
        RuleSetting::Maximum(self.maximum(policy.local.limits))
    }

    fn setting_mut<'a>(&self, policy: &'a mut ScanPolicy) -> RuleSettingMut<'a> {
        RuleSettingMut::Maximum((self.option)(&mut policy.local.limits))
    }
}

type GraphCheck = fn(&DependencyGraph, &ArchitecturePolicy, &mut dyn FnMut(&DependencyEdge));

pub(crate) struct GraphRule {
    pub id: ArchitectureRule,
    message: &'static str,
    read: fn(&ArchitecturePolicy) -> RuleSetting<'_>,
    edit: fn(&mut ArchitecturePolicy) -> RuleSettingMut<'_>,
    pub check: GraphCheck,
}

impl Rule for GraphRule {
    fn category(&self) -> RuleCategory {
        RuleCategory::Architecture
    }

    fn id(&self) -> ScanRule {
        ScanRule::Architecture(self.id)
    }

    fn metadata(&self) -> RuleMetadata {
        RuleMetadata::warning(self.message)
    }

    fn setting<'a>(&self, policy: &'a ScanPolicy) -> RuleSetting<'a> {
        (self.read)(&policy.architecture)
    }

    fn setting_mut<'a>(&self, policy: &'a mut ScanPolicy) -> RuleSettingMut<'a> {
        (self.edit)(&mut policy.architecture)
    }
}

// Register each built-in once, grouped by the input its check needs.
pub(super) static SYNTAX: &[SyntaxRule] = &[
    SyntaxRule {
        id: RuleId::Unwrap,
        check: super::unwrap::check,
        option: |o| &mut o.unwrap,
        metadata: RuleMetadata {
            severity: Severity::Info,
            confidence: Confidence::Review,
            message: "Review this .unwrap() call. The receiver type is unknown. Handle a possible failure explicitly.",
        },
    },
    SyntaxRule {
        id: RuleId::Placeholder,
        check: super::placeholder::check,
        option: |o| &mut o.placeholder,
        metadata: RuleMetadata {
            severity: Severity::Warning,
            confidence: Confidence::Review,
            message: "Review this placeholder body. Implement the missing behavior or remove the unused function.",
        },
    },
    SyntaxRule {
        id: RuleId::ExplicitAny,
        check: super::explicit_any::check,
        option: |o| &mut o.explicit_any,
        metadata: RuleMetadata::warning(
            "Explicit any weakens type checking. Use a precise type or narrow unknown.",
        ),
    },
    SyntaxRule {
        id: RuleId::ConditionalState,
        check: super::conditional_state::check,
        option: |o| &mut o.conditional_state,
        metadata: RuleMetadata::warning(
            "React useState is in a conditional region. Move it to the top level of the component or hook.",
        ),
    },
];

pub(super) static METRICS: &[MetricRule] = &[
    MetricRule {
        id: RuleId::Cognitive,
        measure: |c| c.cognitive,
        option: |o| &mut o.cognitive,
        message: "Cognitive complexity exceeds the limit. Simplify nested decisions.",
    },
    MetricRule {
        id: RuleId::Cyclomatic,
        measure: |c| c.cyclomatic as u64,
        option: |o| &mut o.cyclomatic,
        message: "Cyclomatic complexity exceeds the limit. Separate independent decision paths.",
    },
    MetricRule {
        id: RuleId::LogicalOperators,
        measure: |c| c.max_logical_operators as u64,
        option: |o| &mut o.logical_operators,
        message: "A condition exceeds the logical operator limit. Extract named predicates.",
    },
    MetricRule {
        id: RuleId::Nesting,
        measure: |c| c.max_nesting as u64,
        option: |o| &mut o.nesting,
        message: "Control flow exceeds the nesting limit. Consider guard clauses.",
    },
    MetricRule {
        id: RuleId::Parameters,
        measure: |c| c.parameters as u64,
        option: |o| &mut o.parameters,
        message: "The parameter count exceeds the limit. Group related inputs.",
    },
    MetricRule {
        id: RuleId::PhysicalLines,
        measure: |c| c.physical_lines as u64,
        option: |o| &mut o.physical_lines,
        message: "The callable exceeds the physical line limit. Extract a cohesive operation.",
    },
];

pub(crate) static GRAPH: &[GraphRule] = &[
    GraphRule {
        id: ArchitectureRule::Cycle,
        check: DependencyGraph::check_cycles,
        read: |p| RuleSetting::Toggle(p.cycles),
        edit: |p| RuleSettingMut::Toggle(&mut p.cycles),
        message: "This import participates in a dependency cycle. Remove the edge or extract a shared dependency.",
    },
    GraphRule {
        id: ArchitectureRule::ForbiddenImport,
        check: DependencyGraph::check_forbidden,
        read: |p| RuleSetting::Forbidden(&p.forbidden),
        edit: |p| RuleSettingMut::Forbidden(&mut p.forbidden),
        message: "This import crosses a forbidden boundary. Move the dependency behind an allowed interface.",
    },
];
