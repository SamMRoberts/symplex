use crate::{
    ArchitecturePolicy, ArchitectureRule, ClassLimits, Confidence, DependencyEdge, DependencyGraph,
    ForbiddenImport, Limits, RuleId, RuleOptions, ScanPolicy, ScanRule, Severity,
};
use std::num::NonZeroU64;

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
    Minimum(Option<NonZeroU64>),
    Class(Option<ClassLimits>),
    Forbidden(&'a [ForbiddenImport]),
}

/// The policy field owned by one rule. Only the applicable setting can be edited.
pub enum RuleSettingMut<'a> {
    Toggle(&'a mut bool),
    Maximum(&'a mut Option<u64>),
    Minimum(&'a mut Option<NonZeroU64>, NonZeroU64),
    Class(&'a mut Option<ClassLimits>),
    Forbidden(&'a mut Vec<ForbiddenImport>),
}

/// Stage at which a rule's inputs become available.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleCategory {
    Syntax,
    Metric,
    Architecture,
    Repository,
}

/// Shared interface to built-in rules. Execution stays in the analysis engine.
pub trait Rule: Sync {
    /// Stable identity used by reports and baselines.
    fn id(&self) -> ScanRule;
    /// Selects the input this rule consumes.
    fn category(&self) -> RuleCategory;
    /// Finding defaults before severity overrides.
    fn metadata(&self) -> RuleMetadata;
    /// Inclusive maximum selected by an explicit "on", when supported.
    fn default_maximum(&self) -> Option<u64> {
        None
    }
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
        .chain(std::iter::once(&Duplication as &dyn Rule))
}

/// Look up an exact stable ID, independent of the configured policy.
pub fn builtin_rule(name: &str) -> Option<&'static dyn Rule> {
    builtin_rules().find(|rule| rule.id().as_str() == name)
}

impl RuleMetadata {
    const fn review(message: &'static str) -> Self {
        Self {
            severity: Severity::Info,
            confidence: Confidence::Review,
            message,
        }
    }

    const fn warning(message: &'static str) -> Self {
        Self {
            severity: Severity::Warning,
            confidence: Confidence::High,
            message,
        }
    }
}

pub(super) enum SyntaxOption {
    Toggle(fn(&mut RuleOptions) -> &mut bool),
    Maximum(fn(&mut RuleOptions) -> &mut Option<u64>, u64),
    MagicValues,
    GodClass,
}

pub(super) struct SyntaxRule {
    pub check: fn(&mut super::SyntaxContext<'_>) -> Result<(), crate::SpanError>,
    pub id: RuleId,
    pub option: SyntaxOption,
    pub metadata: RuleMetadata,
}

impl SyntaxRule {
    // Read a copy through the same field selector used to edit the policy.
    pub fn enabled(&self, mut options: RuleOptions) -> bool {
        match self.option {
            SyntaxOption::Maximum(field, _) => field(&mut options).is_some(),
            SyntaxOption::Toggle(field) => *field(&mut options),
            SyntaxOption::MagicValues => options.magic_values.is_some(),
            SyntaxOption::GodClass => options.god_class.is_some(),
        }
    }
}

impl Rule for SyntaxRule {
    fn default_maximum(&self) -> Option<u64> {
        if let SyntaxOption::Maximum(_, value) = self.option {
            Some(value)
        } else {
            None
        }
    }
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
        match self.option {
            SyntaxOption::Maximum(field, _) => RuleSetting::Maximum({
                let mut local = policy.local;
                *field(&mut local)
            }),
            SyntaxOption::Toggle(_) => RuleSetting::Toggle(self.enabled(policy.local)),
            SyntaxOption::MagicValues => RuleSetting::Minimum(policy.local.magic_values),
            SyntaxOption::GodClass => RuleSetting::Class(policy.local.god_class),
        }
    }

    fn setting_mut<'a>(&self, policy: &'a mut ScanPolicy) -> RuleSettingMut<'a> {
        match self.option {
            SyntaxOption::Maximum(field, _) => RuleSettingMut::Maximum(field(&mut policy.local)),
            SyntaxOption::Toggle(field) => RuleSettingMut::Toggle(field(&mut policy.local)),
            SyntaxOption::MagicValues => {
                RuleSettingMut::Minimum(&mut policy.local.magic_values, NonZeroU64::new(3).unwrap())
            }
            SyntaxOption::GodClass => RuleSettingMut::Class(&mut policy.local.god_class),
        }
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
        id: RuleId::GoDeferInLoop,
        check: super::go::defer_in_loop,
        option: SyntaxOption::Toggle(|o| &mut o.go_defer_in_loop),
        metadata: RuleMetadata::review(
            "A defer inside a loop runs when the function returns. Check for accumulated resources.",
        ),
    },
    SyntaxRule {
        id: RuleId::GoDeferTimeSince,
        check: super::go::defer_time_since,
        option: SyntaxOption::Toggle(|o| &mut o.go_defer_time_since),
        metadata: RuleMetadata::warning(
            "Deferred arguments are evaluated immediately. Measure elapsed time inside a deferred closure.",
        ),
    },
    SyntaxRule {
        id: RuleId::GoDotImport,
        check: super::go::dot_import,
        option: SyntaxOption::Toggle(|o| &mut o.go_dot_import),
        metadata: RuleMetadata::review(
            "A dot import hides the origin of package names. Consider a qualified import.",
        ),
    },
    SyntaxRule {
        id: RuleId::GoNegativeChannelSize,
        check: super::go::negative_channel_size,
        option: SyntaxOption::Toggle(|o| &mut o.go_negative_channel_size),
        metadata: RuleMetadata::warning(
            "A channel cannot have a negative buffer size. Use a nonnegative capacity.",
        ),
    },
    SyntaxRule {
        id: RuleId::GoNegativeSliceBound,
        check: super::go::negative_slice_bound,
        option: SyntaxOption::Toggle(|o| &mut o.go_negative_slice_bound),
        metadata: RuleMetadata::warning(
            "A slice bound cannot be a negative constant. Check the range before slicing.",
        ),
    },
    SyntaxRule {
        id: RuleId::GoPanicCall,
        check: super::go::panic_call,
        option: SyntaxOption::Toggle(|o| &mut o.go_panic_call),
        metadata: RuleMetadata::review(
            "Review whether this panic can be handled with a returned error.",
        ),
    },
    SyntaxRule {
        id: RuleId::GoPrintCall,
        check: super::go::print_call,
        option: SyntaxOption::Toggle(|o| &mut o.go_print_call),
        metadata: RuleMetadata::review(
            "Built-in print and println are debugging aids. Check whether this output belongs in production.",
        ),
    },
    SyntaxRule {
        id: RuleId::GoSleepDuration,
        check: super::go::sleep_duration,
        option: SyntaxOption::Toggle(|o| &mut o.go_sleep_duration),
        metadata: RuleMetadata::review(
            "An integer passed to time.Sleep is measured in nanoseconds. Check whether a duration unit is missing.",
        ),
    },
    SyntaxRule {
        id: RuleId::PythonAssertTuple,
        check: super::python::assert_tuple,
        option: SyntaxOption::Toggle(|o| &mut o.python_assert_tuple),
        metadata: RuleMetadata::warning(
            "A nonempty tuple is always truthy. Use assert condition, message without surrounding parentheses.",
        ),
    },
    SyntaxRule {
        id: RuleId::PythonBareExcept,
        check: super::python::bare_except,
        option: SyntaxOption::Toggle(|o| &mut o.python_bare_except),
        metadata: RuleMetadata::review(
            "A bare except also catches process exits and interrupts. Catch the expected exception types.",
        ),
    },
    SyntaxRule {
        id: RuleId::PythonCallDefault,
        check: super::python::call_default,
        option: SyntaxOption::Toggle(|o| &mut o.python_call_default),
        metadata: RuleMetadata::review(
            "A default call runs at definition time. Check whether each invocation needs a fresh result.",
        ),
    },
    SyntaxRule {
        id: RuleId::PythonLiteralIdentity,
        check: super::python::literal_identity,
        option: SyntaxOption::Toggle(|o| &mut o.python_literal_identity),
        metadata: RuleMetadata::warning(
            "Identity comparison with a literal can depend on object reuse. Compare values with == or !=.",
        ),
    },
    SyntaxRule {
        id: RuleId::PythonMutableDefault,
        check: super::python::mutable_default,
        option: SyntaxOption::Toggle(|o| &mut o.python_mutable_default),
        metadata: RuleMetadata::review(
            "A mutable default is shared across calls. Use a sentinel and create the collection inside the function.",
        ),
    },
    SyntaxRule {
        id: RuleId::PythonPrintCall,
        check: super::python::print_call,
        option: SyntaxOption::Toggle(|o| &mut o.python_print_call),
        metadata: RuleMetadata::review(
            "This print call writes directly to a stream. Check whether it is intentional output or debugging.",
        ),
    },
    SyntaxRule {
        id: RuleId::PythonRaiseNotImplemented,
        check: super::python::raise_not_implemented,
        option: SyntaxOption::Toggle(|o| &mut o.python_raise_not_implemented),
        metadata: RuleMetadata::warning(
            "Raising the NotImplemented sentinel causes a TypeError. Raise NotImplementedError or return the sentinel.",
        ),
    },
    SyntaxRule {
        id: RuleId::PythonSingletonComparison,
        check: super::python::singleton_comparison,
        option: SyntaxOption::Toggle(|o| &mut o.python_singleton_comparison),
        metadata: RuleMetadata::review(
            "Equality with None can invoke custom comparison code. Consider is None or is not None.",
        ),
    },
    SyntaxRule {
        id: RuleId::CSharpAsyncVoid,
        check: super::csharp::async_void,
        option: SyntaxOption::Toggle(|o| &mut o.csharp_async_void),
        metadata: RuleMetadata::review(
            "An async void method cannot be awaited. Return Task unless a void signature is required.",
        ),
    },
    SyntaxRule {
        id: RuleId::CSharpBrokenNullChain,
        check: super::csharp::broken_null_chain,
        option: SyntaxOption::Toggle(|o| &mut o.csharp_broken_null_chain),
        metadata: RuleMetadata::review(
            "Parentheses interrupt conditional access. Check for null before continuing the chain.",
        ),
    },
    SyntaxRule {
        id: RuleId::CSharpHttpClientLoop,
        check: super::csharp::http_client_loop,
        option: SyntaxOption::Toggle(|o| &mut o.csharp_http_client_loop),
        metadata: RuleMetadata::review(
            "Repeated HTTP client construction can exhaust connections. Reuse a client or use a factory.",
        ),
    },
    SyntaxRule {
        id: RuleId::CSharpMissingDisposal,
        check: super::csharp::missing_disposal,
        option: SyntaxOption::Toggle(|o| &mut o.csharp_missing_disposal),
        metadata: RuleMetadata::review(
            "This local stream has no visible cleanup. Check ownership and consider a using declaration.",
        ),
    },
    SyntaxRule {
        id: RuleId::CSharpNullDereference,
        check: super::csharp::null_dereference,
        option: SyntaxOption::Toggle(|o| &mut o.csharp_null_dereference),
        metadata: RuleMetadata::warning(
            "The null branch dereferences the checked value. Return early or use a safe fallback.",
        ),
    },
    SyntaxRule {
        id: RuleId::CSharpRethrow,
        check: super::csharp::rethrow,
        option: SyntaxOption::Toggle(|o| &mut o.csharp_rethrow),
        metadata: RuleMetadata::warning(
            "Rethrowing the caught exception resets its stack trace. Use a bare throw to preserve it.",
        ),
    },
    SyntaxRule {
        id: RuleId::CSharpReturnDisposed,
        check: super::csharp::return_disposed,
        option: SyntaxOption::Toggle(|o| &mut o.csharp_return_disposed),
        metadata: RuleMetadata::warning(
            "The returned stream is disposed before the caller receives it. Transfer ownership or return the data instead.",
        ),
    },
    SyntaxRule {
        id: RuleId::CSharpSharedLock,
        check: super::csharp::shared_lock,
        option: SyntaxOption::Toggle(|o| &mut o.csharp_shared_lock),
        metadata: RuleMetadata::review(
            "Other code can lock this object. Use a dedicated private lock.",
        ),
    },
    SyntaxRule {
        id: RuleId::SelfAssignment,
        check: super::state::self_assignment,
        option: SyntaxOption::Toggle(|o| &mut o.self_assignment),
        metadata: RuleMetadata::warning(
            "A local is assigned its own value. Remove the redundant assignment.",
        ),
    },
    SyntaxRule {
        id: RuleId::Returns,
        check: super::flow::returns,
        option: SyntaxOption::Maximum(|o| &mut o.returns, 5),
        metadata: RuleMetadata::review(
            "This function has many explicit returns. Simplify its exit paths.",
        ),
    },
    SyntaxRule {
        id: RuleId::Cases,
        check: super::flow::cases,
        option: SyntaxOption::Maximum(|o| &mut o.cases, 10),
        metadata: RuleMetadata::review(
            "This dispatch has many cases. Consider grouping related behavior.",
        ),
    },
    SyntaxRule {
        id: RuleId::BooleanFlag,
        check: super::state::boolean_flag,
        option: SyntaxOption::Toggle(|o| &mut o.boolean_flag),
        metadata: RuleMetadata::review(
            "A boolean parameter selects execution paths. Consider separate named operations.",
        ),
    },
    SyntaxRule {
        id: RuleId::EmptyBranch,
        check: super::flow::empty_branch,
        option: SyntaxOption::Toggle(|o| &mut o.empty_branch),
        metadata: RuleMetadata::review(
            "This branch does no work. Remove it or explain why it is empty.",
        ),
    },
    SyntaxRule {
        id: RuleId::RedundantConditional,
        check: super::flow::redundant_conditional,
        option: SyntaxOption::Toggle(|o| &mut o.redundant_conditional),
        metadata: RuleMetadata::warning(
            "Both branches contain identical code. Consolidate them while preserving condition side effects.",
        ),
    },
    SyntaxRule {
        id: RuleId::UnnecessaryElse,
        check: super::flow::unnecessary_else,
        option: SyntaxOption::Toggle(|o| &mut o.unnecessary_else),
        metadata: RuleMetadata::review(
            "The preceding branch exits. Consider removing the else and reducing indentation.",
        ),
    },
    SyntaxRule {
        id: RuleId::NestedTernary,
        check: super::flow::nested_ternary,
        option: SyntaxOption::Toggle(|o| &mut o.nested_ternary),
        metadata: RuleMetadata::review(
            "Nested ternaries can obscure decisions. Use a named expression or separate conditions.",
        ),
    },
    SyntaxRule {
        id: RuleId::Shadowing,
        check: super::state::shadowing,
        option: SyntaxOption::Toggle(|o| &mut o.shadowing),
        metadata: RuleMetadata::review(
            "This local hides an enclosing binding. Consider a distinct name.",
        ),
    },
    SyntaxRule {
        id: RuleId::UnusedParameter,
        check: super::state::unused_parameter,
        option: SyntaxOption::Toggle(|o| &mut o.unused_parameter),
        metadata: RuleMetadata::review(
            "No use of this parameter was observed. Verify the signature before removing it.",
        ),
    },
    SyntaxRule {
        id: RuleId::OverwrittenAssignment,
        check: super::state::overwritten_assignment,
        option: SyntaxOption::Toggle(|o| &mut o.overwritten_assignment),
        metadata: RuleMetadata::review(
            "A later assignment replaces this value before a read. Check for lost work and side effects.",
        ),
    },
    SyntaxRule {
        id: RuleId::DuplicateKey,
        check: super::state::duplicate_key,
        option: SyntaxOption::Toggle(|o| &mut o.duplicate_key),
        metadata: RuleMetadata::warning(
            "This key appears more than once. Check which value should be retained.",
        ),
    },
    SyntaxRule {
        id: RuleId::InstanceFields,
        check: super::flow::instance_fields,
        option: SyntaxOption::Maximum(|o| &mut o.instance_fields, 10),
        metadata: RuleMetadata::review(
            "This type has many instance fields. Consider grouping related state.",
        ),
    },
    SyntaxRule {
        id: RuleId::PublicMembers,
        check: super::flow::public_members,
        option: SyntaxOption::Maximum(|o| &mut o.public_members, 20),
        metadata: RuleMetadata::review(
            "This public interface is large. Consider narrowing the exposed API.",
        ),
    },
    SyntaxRule {
        id: RuleId::CatchAll,
        check: super::reliability::catch_all,
        option: SyntaxOption::Toggle(|o| &mut o.catch_all),
        metadata: RuleMetadata::review(
            "This catch handles every error without filtering or propagation. Check for unexpected failures.",
        ),
    },
    SyntaxRule {
        id: RuleId::ExceptionControlFlow,
        check: super::reliability::exception_control_flow,
        option: SyntaxOption::Toggle(|o| &mut o.exception_control_flow),
        metadata: RuleMetadata::review(
            "A locally caught sentinel selects a path. Consider an explicit branch.",
        ),
    },
    SyntaxRule {
        id: RuleId::ReturnInFinally,
        check: super::reliability::return_in_finally,
        option: SyntaxOption::Toggle(|o| &mut o.return_in_finally),
        metadata: RuleMetadata::warning(
            "A return in finally can suppress a failure or replace a return value. Move it outside cleanup.",
        ),
    },
    SyntaxRule {
        id: RuleId::ThrowInFinally,
        check: super::reliability::throw_in_finally,
        option: SyntaxOption::Toggle(|o| &mut o.throw_in_finally),
        metadata: RuleMetadata::warning(
            "A throw escaping finally can mask an earlier failure. Handle cleanup failures separately.",
        ),
    },
    SyntaxRule {
        id: RuleId::HardcodedCredentials,
        check: super::reliability::hardcoded_credentials,
        option: SyntaxOption::Toggle(|o| &mut o.hardcoded_credentials),
        metadata: RuleMetadata::review(
            "Possible hardcoded credential. Use a secret provider and rotate exposed credentials.",
        ),
    },
    SyntaxRule {
        id: RuleId::ForcedUnwrap,
        check: super::reliability::forced_unwrap,
        option: SyntaxOption::Toggle(|o| &mut o.forced_unwrap),
        metadata: RuleMetadata::review(
            "This Rust method may panic on an unexpected result. Review the receiver and handle failure explicitly.",
        ),
    },
    SyntaxRule {
        id: RuleId::BusyWait,
        check: super::performance::busy_wait,
        option: SyntaxOption::Toggle(|o| &mut o.busy_wait),
        metadata: RuleMetadata::review(
            "This loop may spin without waiting. Consider a blocking wait or a yield.",
        ),
    },
    SyntaxRule {
        id: RuleId::BlockingAsync,
        check: super::performance::blocking_async,
        option: SyntaxOption::Toggle(|o| &mut o.blocking_async),
        metadata: RuleMetadata::review(
            "A synchronous call can block async execution. Use an async API or a dedicated worker.",
        ),
    },
    SyntaxRule {
        id: RuleId::LoopStringConcat,
        check: super::performance::loop_string_concat,
        option: SyntaxOption::Toggle(|o| &mut o.loop_string_concat),
        metadata: RuleMetadata::review(
            "Repeated string concatenation in a loop can allocate repeatedly. Consider buffering the pieces.",
        ),
    },
    SyntaxRule {
        id: RuleId::LoopNesting,
        check: super::flow::loop_nesting,
        option: SyntaxOption::Maximum(|o| &mut o.loop_nesting, 3),
        metadata: RuleMetadata::review(
            "Loops exceed the nesting limit. Consider simplifying the traversal.",
        ),
    },
    SyntaxRule {
        id: RuleId::UnboundedRecursion,
        check: super::performance::unbounded_recursion,
        option: SyntaxOption::Toggle(|o| &mut o.unbounded_recursion),
        metadata: RuleMetadata::review(
            "A direct recursive call has no visible termination path. Check for a missing base case.",
        ),
    },
    SyntaxRule {
        id: RuleId::GodClass,
        check: super::aggregate::god_class,
        option: SyntaxOption::GodClass,
        metadata: RuleMetadata::review(
            "Many complex methods share this declaration. Consider separating responsibilities.",
        ),
    },
    SyntaxRule {
        id: RuleId::MagicValues,
        check: super::aggregate::magic_values,
        option: SyntaxOption::MagicValues,
        metadata: RuleMetadata::review(
            "A literal recurs in program logic. Consider naming its shared meaning.",
        ),
    },
    SyntaxRule {
        id: RuleId::EmptyHandler,
        check: super::patterns::empty_handler,
        option: SyntaxOption::Toggle(|o| &mut o.empty_handler),
        metadata: RuleMetadata::review(
            "An empty error handler can hide failures. Handle the error or propagate it.",
        ),
    },
    SyntaxRule {
        id: RuleId::GlobalMutableState,
        check: super::patterns::global_mutable_state,
        option: SyntaxOption::Toggle(|o| &mut o.global_mutable_state),
        metadata: RuleMetadata::review(
            "This global binding is declared mutable. Consider local ownership or an immutable binding.",
        ),
    },
    SyntaxRule {
        id: RuleId::Unreachable,
        check: super::patterns::unreachable,
        option: SyntaxOption::Toggle(|o| &mut o.unreachable),
        metadata: RuleMetadata::warning(
            "An earlier exit makes this statement unreachable. Check the control flow.",
        ),
    },
    SyntaxRule {
        id: RuleId::PotentiallyUnused,
        check: super::patterns::potentially_unused,
        option: SyntaxOption::Toggle(|o| &mut o.potentially_unused),
        metadata: RuleMetadata::review(
            "No reference to this private declaration was observed. Verify indirect uses before changing it.",
        ),
    },
    SyntaxRule {
        id: RuleId::Unwrap,
        check: super::unwrap::check,
        option: SyntaxOption::Toggle(|o| &mut o.unwrap),
        metadata: RuleMetadata {
            severity: Severity::Info,
            confidence: Confidence::Review,
            message: "Review this .unwrap() call. The receiver type is unknown. Handle a possible failure explicitly.",
        },
    },
    SyntaxRule {
        id: RuleId::Placeholder,
        check: super::placeholder::check,
        option: SyntaxOption::Toggle(|o| &mut o.placeholder),
        metadata: RuleMetadata {
            severity: Severity::Warning,
            confidence: Confidence::Review,
            message: "Review this placeholder body. Implement the missing behavior or remove the unused function.",
        },
    },
    SyntaxRule {
        id: RuleId::ExplicitAny,
        check: super::explicit_any::check,
        option: SyntaxOption::Toggle(|o| &mut o.explicit_any),
        metadata: RuleMetadata::warning(
            "Explicit any weakens type checking. Use a precise type or narrow unknown.",
        ),
    },
    SyntaxRule {
        id: RuleId::ConditionalState,
        check: super::conditional_state::check,
        option: SyntaxOption::Toggle(|o| &mut o.conditional_state),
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

pub(crate) struct Duplication;

impl Rule for Duplication {
    fn id(&self) -> ScanRule {
        ScanRule::Duplication
    }
    fn category(&self) -> RuleCategory {
        RuleCategory::Repository
    }
    fn metadata(&self) -> RuleMetadata {
        RuleMetadata::review(
            "This code repeats another block. Consider extracting the shared behavior.",
        )
    }
    fn setting<'a>(&self, policy: &'a ScanPolicy) -> RuleSetting<'a> {
        RuleSetting::Minimum(policy.duplication)
    }
    fn setting_mut<'a>(&self, policy: &'a mut ScanPolicy) -> RuleSettingMut<'a> {
        RuleSettingMut::Minimum(&mut policy.duplication, NonZeroU64::new(50).unwrap())
    }
}
