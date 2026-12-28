# Built-in rule design

**Implemented for E1–E5.** [`symplex_analysis::check`](../../crates/symplex-analysis/src/rules.rs) takes one logical path, its bytes and a borrowed `RuleOptions`. It returns the [measured analysis](Metrics.md), findings and rule diagnostics for the same revision. The four syntax checks default to enabled. Each of the six numeric limits defaults to disabled. Scanner limits are independent of the project's [engineering guidelines](../Engineering-Standards.md).

For example, set `options.limits.parameters = Some(0)` on `RuleOptions::default()`. Checking `fn read(x: X) { x.unwrap(); }` then yields a parameter warning for the function (1 above a maximum of 0) and an informational review of `x.unwrap()`. Setting `options.unwrap = false` leaves only the parameter warning. The [library example](../../crates/symplex-analysis/src/rules.rs) runs as a doctest.

The CLI's [complexity-only option](Reporting.md#complexity-only-scans) enables two limits for one scan and skips the syntax and architecture checks. Library defaults stay the same.

## Rule contract

Use [`RuleId::as_str`](../../crates/symplex-core/src/findings.rs) for the stable ID. Its prefix names the category. Each finding includes the primary path and half-open UTF-8 byte span, enclosing declaration or anonymous callable span when present, severity, confidence, typed evidence and an actionable message. Order findings by primary start, end, then stable ID within the input. Use the matching source revision to read names and follow [declaration scopes](Symbols.md#declarations-and-scopes). Keep [baseline identities](Quality-Gates.md) independent of localized wording and line numbers.

Severity describes importance. High confidence applies to the written pattern or score. Review findings are heuristic and advisory by default. Rule evaluation makes no CI decision. Inspect `measured.analysis.coverage` even for empty results. Reliable neighboring facts can yield findings during syntax recovery. Failed decoding yields no findings. `rule_diagnostics` records skipped checks separately from input diagnostics.

## General quality

Each rule supports Rust, TypeScript and TSX and requires a reliable [version 1 callable measurement](Metrics.md#per-callable). Each has warning severity and high confidence. The primary span and owner both identify the measured callable, including anonymous callbacks. Evidence contains the value, configured limit and direction (`Maximum`). Only values strictly above an enabled limit trigger. Unavailable scores produce no finding. See the [boundary tests](../../crates/symplex-analysis/tests/limits.rs).

| ID | Measure and risk | Review consideration and remedy |
| --- | --- | --- |
| `quality.cyclomatic` | Independent decisions increase the number of paths to test | A flat dispatch table can be intentional. Separate independent paths when useful. |
| `quality.cognitive` | Nested decisions and Boolean runs can obscure intent | A familiar algorithm may be clear. Simplify nested decisions. |
| `quality.nesting` | Deep control flow can hide the main operation | Structured traversal may need depth. Consider guard clauses. |
| `quality.physical-lines` | Long callables can mix responsibilities | Comments and nested callables count. Extract cohesive operations. |
| `quality.parameters` | Many inputs can be hard to supply correctly | Interface signatures may be fixed. Group related values where possible. |
| `quality.logical-operators` | Long conditions can hide edge cases | A single predicate may be clearest. Consider named subconditions. |

## Syntax checks

See the [positive, negative and boundary cases](../../crates/symplex-analysis/tests/local_rules.rs) and [parser evidence](../../crates/symplex-parser/tests/rule_facts.rs).

| ID and option | Languages and default | Required evidence and primary span | Risk, limits and remediation |
| --- | --- | --- | --- |
| `rust.unwrap` (`unwrap`) | Rust, info, review | A zero-argument dot call named `unwrap` outside explicit test context. Highlight the entire call and retain its receiver. | Failure handling may be implicit. A custom method may be safe. Review the receiver and handle possible failure explicitly. |
| `typescript.explicit-any` (`explicit_any`) | TS and TSX, warning, high | A predefined `any` type within an explicit annotation, including a nested type. Highlight the token and retain the nearest annotation. | An intentional escape hatch can still weaken checking. Prefer a precise type or narrow `unknown`. Inference, property names, strings and standalone assertions are outside this check. |
| `react.conditional-state` (`conditional_state`) | TS and TSX, warning, high | A [React import binding](Symbols.md#react-evidence) for `useState` and a conditional region in the same callable. Highlight the call and retain the binding, original hook name and nearest branch kind and span. | Hook order can vary. Move the call to the top level of a component or hook. A syntactic branch may always execute. No reachability or early-return analysis is performed. |
| `rust.placeholder` (`placeholder`) | Rust, warning, review | The sole expression in a production function or method is `todo!` or `unimplemented!`, optionally qualified with `std::` or `core::`. Highlight the invocation excluding the semicolon and retain its macro path. | A stub can leave behavior missing. A macro may be shadowed. Implement the behavior or remove the unused function. Comments, documentation, strings and mixed bodies do not establish a stub. |

Rust test context includes `#[test]`, qualified test attributes such as `#[tokio::test]`, direct `#[cfg(test)]` and inner `#![cfg(test)]`. Nested scopes inherit it. The checks do not evaluate compound configuration, infer test status from file names, expand macros or infer authorship.

React checks use named imports, aliases, and default or namespace members. A conditional region can be an if or ternary arm, short-circuit right operand, switch case or loop body. An unconditional call, a known shadowing binding, and conditional [React `use`](https://react.dev/reference/eslint-plugin-react-hooks/lints/rules-of-hooks) are clear. A conditional `useState` spelling without a unique binding yields `RuleDiagnostic::UnresolvedStateBinding` at the call instead of a finding.

## Architecture checks

**Implemented in F3.** Call [`graph.check_architecture(&policy)`](../../crates/symplex-analysis/src/graph/architecture.rs) on a [dependency graph](Metrics.md#repository-graph). `ArchitecturePolicy::default()` disables both checks. Both support Rust, TS and TSX and produce high-confidence warnings based on confirmed structural edges. An unresolved alias, ambiguous candidate, external package or speculative call cannot establish a violation. Check graph coverage separately.

| Stable architecture ID | Required evidence | Risk, limits and remediation |
| --- | --- | --- |
| `architecture.forbidden-import` | A confirmed direct edge matches a `ForbiddenImport` in `policy.forbidden`. Each endpoint matches an exact logical path or a directory prefix ending at a component boundary. | The import bypasses an intended boundary. Type-only and re-export links also count. Move access behind an allowed interface or narrow an overly broad policy. |
| `architecture.cycle` | `policy.cycles` is enabled and a confirmed edge is a self-loop or joins members of the same strongly connected group. | Cycles can couple otherwise independent files. A static cycle may have no runtime effect. Remove the edge or extract a shared dependency. |

For example, forbidding `ui` → `db` catches `ui/card.tsx` → `db/store.ts`. The reverse direction and `ui2` → `db` remain permitted. Each `ArchitectureFinding` names one rule and one edge, including all contributing sites. Its primary location and owner come from the first site. Repeated imports and overlapping boundaries do not multiply findings for the same rule and edge. Results sort by importer, first span, rule ID and target. See the [policy fixtures](../../crates/symplex-analysis/tests/architecture.rs). Set [CLI or repository options](Reporting.md#inputs-and-policy) to enable checks and override severity. See [quality gates](Quality-Gates.md) for blocking behavior.

Additional rules require stable IDs, documented prerequisites, risk, false positives, remediation and fixtures for each supported dialect.
