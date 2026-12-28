use crate::{Branch, ByteSpan, SourceLocation};

/// Built-in rules. Use [`Self::as_str`] for stable external identities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuleId {
    Cognitive,
    Cyclomatic,
    LogicalOperators,
    Nesting,
    Parameters,
    PhysicalLines,
    ConditionalState,
    Placeholder,
    Unwrap,
    ExplicitAny,
    GodClass,
    MagicValues,
    EmptyHandler,
    GlobalMutableState,
    Unreachable,
    PotentiallyUnused,
}

impl RuleId {
    /// Independent of display text, source coordinates and enum ordering.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GodClass => "quality.god-class",
            Self::MagicValues => "quality.magic-values",
            Self::EmptyHandler => "quality.empty-handler",
            Self::GlobalMutableState => "quality.global-mutable-state",
            Self::Unreachable => "quality.unreachable",
            Self::PotentiallyUnused => "quality.potentially-unused",

            Self::Cognitive => "quality.cognitive",
            Self::Cyclomatic => "quality.cyclomatic",
            Self::LogicalOperators => "quality.logical-operators",
            Self::Nesting => "quality.nesting",
            Self::Parameters => "quality.parameters",
            Self::PhysicalLines => "quality.physical-lines",
            Self::ConditionalState => "react.conditional-state",
            Self::Placeholder => "rust.placeholder",
            Self::Unwrap => "rust.unwrap",
            Self::ExplicitAny => "typescript.explicit-any",
        }
    }
}

/// Default importance, independent of the strength of the evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Info,
    Warning,
}

/// Strength of the structural claim, never a runtime guarantee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confidence {
    High,
    /// Heuristic requiring human review. Advisory by default.
    Review,
}

/// Inclusive metric bound. Higher values violate a maximum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Maximum,
}

/// Supporting facts from the same revision as the primary location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Evidence {
    Class {
        methods: u64,
        complexity: u64,
        max_methods: u64,
        max_complexity: u64,
    },
    Repeated {
        locations: Vec<ByteSpan>,
        minimum: u64,
    },
    EmptyHandler,
    MutableBinding,
    Unreferenced,
    Unreachable {
        exit: ByteSpan,
    },
    /// Versioned per-callable score in the rule's units.
    Measured {
        value: u64,
        limit: u64,
        direction: Direction,
    },
    /// Written receiver of a zero-argument method call.
    Method {
        receiver: ByteSpan,
    },
    /// Enclosing TypeScript annotation.
    Annotation {
        span: ByteSpan,
    },
    /// React import binding, original hook name and nearest conditional region.
    Hook {
        binding: ByteSpan,
        hook: ByteSpan,
        branch: Branch,
    },
    /// Macro name in a single-expression body.
    Placeholder {
        name: ByteSpan,
    },
}

/// One local observation. No enforcement decision or source excerpts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub rule: RuleId,
    pub primary: SourceLocation,
    /// Enclosing declaration or anonymous callable span, if present.
    pub owner: Option<ByteSpan>,
    pub severity: Severity,
    pub confidence: Confidence,
    pub evidence: Evidence,
    /// Actionable guidance, independent of the input text.
    pub message: &'static str,
}
