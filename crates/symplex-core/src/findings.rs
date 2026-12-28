use crate::{Branch, ByteSpan, SourceLocation};

// Define each local ID together with its stable external spelling. Changes
// to declaration order must never affect serialized rule names.
macro_rules! rule_ids {
    ($($id:ident => $name:literal,)+) => {
        /// Built-in rules. Use [`Self::as_str`] for stable external identities.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum RuleId { $($id,)+ }

        impl RuleId {
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$id => $name,)+ }
            }
        }
    }
}

rule_ids! {
    GoDeferInLoop => "go.defer-in-loop",
    GoDeferTimeSince => "go.defer-time-since",
    GoDotImport => "go.dot-import",
    GoNegativeChannelSize => "go.negative-channel-size",
    GoNegativeSliceBound => "go.negative-slice-bound",
    GoPanicCall => "go.panic-call",
    GoPrintCall => "go.print-call",
    GoSleepDuration => "go.sleep-duration",
    PythonAssertTuple => "python.assert-tuple",
    PythonBareExcept => "python.bare-except",
    PythonCallDefault => "python.call-default",
    PythonLiteralIdentity => "python.literal-identity",
    PythonMutableDefault => "python.mutable-default",
    PythonPrintCall => "python.print-call",
    PythonRaiseNotImplemented => "python.raise-not-implemented",
    PythonSingletonComparison => "python.singleton-comparison",
    CSharpAsyncVoid => "csharp.async-void",
    CSharpBrokenNullChain => "csharp.broken-null-chain",
    CSharpHttpClientLoop => "csharp.http-client-loop",
    CSharpMissingDisposal => "csharp.missing-disposal",
    CSharpNullDereference => "csharp.null-dereference",
    CSharpRethrow => "csharp.rethrow",
    CSharpReturnDisposed => "csharp.return-disposed",
    CSharpSharedLock => "csharp.shared-lock",
    Cognitive => "quality.cognitive",
    Cyclomatic => "quality.cyclomatic",
    LogicalOperators => "quality.logical-operators",
    Nesting => "quality.nesting",
    Parameters => "quality.parameters",
    PhysicalLines => "quality.physical-lines",
    ConditionalState => "react.conditional-state",
    Placeholder => "rust.placeholder",
    Unwrap => "rust.unwrap",
    ExplicitAny => "typescript.explicit-any",
    GodClass => "quality.god-class",
    MagicValues => "quality.magic-values",
    EmptyHandler => "quality.empty-handler",
    GlobalMutableState => "quality.global-mutable-state",
    Unreachable => "quality.unreachable",
    PotentiallyUnused => "quality.potentially-unused",
    SelfAssignment => "quality.self-assignment",
    Returns => "quality.returns",
    Cases => "quality.cases",
    BooleanFlag => "quality.boolean-flag",
    EmptyBranch => "quality.empty-branch",
    RedundantConditional => "quality.redundant-conditional",
    UnnecessaryElse => "quality.unnecessary-else",
    NestedTernary => "quality.nested-ternary",
    Shadowing => "quality.shadowing",
    UnusedParameter => "quality.unused-parameter",
    OverwrittenAssignment => "quality.overwritten-assignment",
    DuplicateKey => "quality.duplicate-key",
    InstanceFields => "quality.instance-fields",
    PublicMembers => "quality.public-members",
    CatchAll => "quality.catch-all",
    ExceptionControlFlow => "quality.exception-control-flow",
    ReturnInFinally => "quality.return-in-finally",
    ThrowInFinally => "quality.throw-in-finally",
    HardcodedCredentials => "quality.hardcoded-credentials",
    ForcedUnwrap => "rust.forced-unwrap",
    BusyWait => "quality.busy-wait",
    BlockingAsync => "quality.blocking-async",
    LoopStringConcat => "quality.loop-string-concat",
    LoopNesting => "quality.loop-nesting",
    UnboundedRecursion => "quality.unbounded-recursion",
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
    /// Local syntax at the primary location, classified by the rule ID.
    Pattern,
    EmptyHandler,
    MutableBinding,
    Unreferenced,
    Unreachable {
        exit: ByteSpan,
    },
    /// Measured count or score in the rule's units.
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
