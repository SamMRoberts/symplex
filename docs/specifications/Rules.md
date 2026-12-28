# Built-in rule design

**Implemented for E1–E5, F3, RF1–RF8 and AP1–AP41.** See [Adding a built-in rule](#adding-a-built-in-rule) for the contributor workflow.

[`symplex_analysis::check`](../../crates/symplex-analysis/src/rules.rs) takes one logical path, its bytes and a borrowed `RuleOptions`. It returns the [measured analysis](Metrics.md), findings and rule diagnostics for the same revision. The [anti-pattern policy](#anti-pattern-policy) lists standard and optional checks. Cyclomatic, cognitive and parameter maxima require explicit settings in standard scans. Scanner limits are independent of the project's [engineering guidelines](../Engineering-Standards.md).

For example, set `options.limits.parameters = Some(0)` on `RuleOptions::default()`. Checking `pub fn read(x: X) { x.unwrap(); }` then yields a parameter warning for the function (1 above a maximum of 0) and an informational review of `x.unwrap()`. Setting `options.unwrap = false` leaves only the parameter warning. The [library example](../../crates/symplex-analysis/src/rules.rs) runs as a doctest.

The CLI's [complexity-only option](Reporting.md#complexity-only-scans) enables two limits for one scan and skips the syntax and architecture checks. Library defaults stay the same.

## Rule contract

Use [`RuleId::as_str`](../../crates/symplex-core/src/findings.rs) for the stable ID. Its prefix names the category. Each finding includes the primary path and half-open UTF-8 byte span, enclosing declaration or anonymous callable span when present, severity, confidence, typed evidence and an actionable message. Order findings by primary start, end, then stable ID within the input. Use the matching source revision to read names and follow [declaration scopes](Symbols.md#declarations-and-scopes). Keep [baseline identities](Quality-Gates.md) independent of localized wording and line numbers.

Severity describes importance. High confidence applies to the written pattern or score. Review findings are heuristic and advisory by default. Rule evaluation makes no CI decision. Inspect `measured.analysis.coverage` even for empty results. Reliable neighboring facts can yield findings during syntax recovery. Failed decoding yields no findings. `rule_diagnostics` records skipped checks separately from input diagnostics.

## Anti-pattern policy

See also the [25 additional local checks](#additional-local-checks). Dead code has separate settings for a definite exit and a missing reference. The four existing language checks remain enabled. Use these assignments in the `rules` array of `symplex.json` or pass one per `--rule`. Every entry accepts `off`. The three optional entries in the table below accept `on` for the limits shown.

| Setting | Standard scan | Evidence and interpretation |
| --- | --- | --- |
| `quality.physical-lines=50` | Warning | Count a callable from its first to last line, including blank lines, comments and nested callables. |
| `quality.logical-operators=3` | Warning | Use the largest combined count of `&&` and `\|\|` in any single condition. |
| `quality.nesting=3` | Warning | Measure peak control-flow depth per callable. |
| `architecture.cycle=on` | Warning | Report each confirmed cyclic dependency edge once, including a self-import. |
| `quality.unreachable=on` | Warning | Mark the first executable statement after a direct exit or a complete conditional whose branches exit. Evidence includes the exit span. Check the branch logic before removing code. |
| `quality.potentially-unused=on` | Review | Highlight the name of a private helper or local binding with no observed reference. Check implicit uses, macros and entry points before changing it. |
| `quality.empty-handler=on` | Review | An empty or comment-only JavaScript or TypeScript catch block or Rust `Err` match arm may hide errors. Handle or propagate the error. Logging, rethrowing, fallback expressions, discarded results and `.ok()` alone stay clear. |
| `quality.global-mutable-state=on` | Review | Highlight each Rust `static mut` or module-level JavaScript or TypeScript `let` or `var` binding. Consider narrowing ownership. This checks declared storage even when no write is observed. Interior mutability and changes inside a `const` object alone stay clear. |
| `quality.god-class=20,50` | Off | Review one JavaScript or TypeScript class or one Rust `impl` when both its direct method count and summed cyclomatic complexity exceed the respective maxima. Consider splitting responsibilities. |
| `quality.magic-values=3` | Off | Review a number or string used at least this many times in one file. A named constant helps when uses share meaning. |
| `quality.duplication=50` | Off | Review structurally equivalent blocks of at least this many tokens. Extract shared behavior only when copies should change together. |

The three metric maxima are inclusive. The first violations are 51, 4 and 4. The optional minimum settings require positive integers. The paired setting requires two unsigned integers in method,complexity order. With the default pair, 21 methods totaling 51 qualify. Either 20 methods or a total of 50 stays clear. Only reliable callable scores count. Bodyless signatures and nested callbacks contribute nothing to their enclosing method count. Separate implementations of one type remain separate.

**Dead code.** Track statements within a callable and one block or switch case. Recognize return, throw and simple unlabeled loop or switch exits where valid. Stop proof at uncertain branches, attributed exits or after 256 branch inspection steps. A call, macro or Rust `?` alone cannot establish an exit. Control flow through exceptions, arbitrary expressions and cross-function calls remains outside this check.

For unused code, restrict suggestions to simple private bindings in complete files. Skip script globals, visible Rust APIs, directly exported declarations, test scopes, `main` and underscore names. Another occurrence anywhere in the file can suppress a suggestion, including a re-export, macro argument, JSX reference or shadowed name. Rust format captures also count. Dynamic lookup can still hide a use. No suggestion proves removal safe.

**Magic values.** Group exact source spellings, so number and string tokens, quote styles and numeric formats stay distinct. Report the first location, occurrence count and all spans. Exclude common zero and unit values, empty strings, direct named constant initializers, import paths, JSX text and attributes, and recognizable logging calls. Context filtering is syntactic. Custom logging wrappers, translation helpers and unrelated values with the same spelling can still match.

## JavaScript and JSX

JavaScript and JSX share the existing complexity, flow, class, state, async, duplication, architecture and React checks with TypeScript. The same IDs, thresholds and gate settings apply. The `react.conditional-state` check uses confirmed React bindings from ES imports or supported CommonJS requires. A local parameter can shadow an imported hook. The `typescript.explicit-any` check remains specific to TypeScript and TSX. See the [JavaScript tests](../../crates/symplex-analysis/tests/javascript.rs).

## Go checks

| Rule | Default | Evidence and risk |
| --- | --- | --- |
| `go.defer-time-since` | Warning | A direct argument to a deferred call invokes `time.Since`. The interval is measured immediately. Evaluate it in a deferred closure. |
| `go.negative-channel-size` | Warning | A direct built-in `make` call supplies a negative integer literal as a channel capacity. |
| `go.negative-slice-bound` | Warning | A slice start, end or capacity is a negative integer literal. A single index may be a valid map key. |
| `go.defer-in-loop` | Review | Deferred cleanup accumulates until the function returns. Function literals start a new scope. |
| `go.dot-import` | Review | A dot import can obscure which package defines a name. Blank imports are separate. |
| `go.sleep-duration` | Review | A positive integer literal passed to `time.Sleep` means nanoseconds. Confirm the intended unit. |
| `go.panic-call` | Off | Review direct calls to the built-in `panic` for recoverable failures. |
| `go.print-call` | Off | Review direct built-in `print` and `println` calls for leftover debugging output. |

Time checks require a matching import of `time`, including aliases. Local shadowing suppresses built-in and time checks. Shared checks include unreachable statements, direct recursion, unused parameters and locals, self-assignment, mutable globals, credentials and duplication. Count named and embedded struct fields and exported top-level declarations per file. See the [Go fixtures](../../crates/symplex-analysis/tests/go.rs).

## Python checks

| Stable ID | Default | Evidence and limits |
| --- | --- | --- |
| `python.assert-tuple` | Warning | A nonempty tuple used as the assertion condition is truthy. Use the two-argument assertion form for a message. |
| `python.literal-identity` | Warning | A single `is` or `is not` comparison uses a number, string or mutable collection literal. Comparisons to `None` stay clear. |
| `python.raise-not-implemented` | Warning | A direct raise of the unshadowed `NotImplemented` sentinel should use an exception such as `NotImplementedError`. |
| `python.bare-except` | Review | An untyped handler can swallow interrupts. A typed broad catch uses the optional shared catch-all check. |
| `python.mutable-default` | Review | A collection literal, comprehension or recognized built-in collection constructor provides a shared parameter default. |
| `python.singleton-comparison` | Review | A single equality or inequality comparison to `None` can invoke user-defined comparison logic. |
| `python.call-default` | Off | Review calls evaluated at definition time. Recognized mutable constructors have their own rule. |
| `python.print-call` | Off | Review direct calls to an unshadowed `print`. Explicit stream and logging methods stay clear. |

Use `--rule ID=on` to enable an optional review and `--severity ID=warning` to promote it. Shared evidence includes pass-only handlers, unreachable code, parameter use, adjacent assignments, mutable globals, direct recursion, literal dictionary keys, credentials and imported blocking calls in async functions. Count public functions and classes by names without a leading underscore. Count distinct direct `self` fields initialized in `__init__`. See the [Python fixtures](../../crates/symplex-analysis/tests/python.rs).

## C# checks

[CS16–CS24](../Development-Plan.md#cs-c-parsing-and-analysis) reuse the standard limits, applicable shared checks, optional duplication and confirmed architecture rules. Empty catches use `quality.empty-handler`. Typed and filtered catches stay clear of the optional catch-all check. Synchronous waits on recognizable tasks and thread sleeps in async bodies use `quality.blocking-async`. Mutable static fields use `quality.global-mutable-state`. TypeScript, React and Rust checks remain specific to their languages.

| Rule | Default | Evidence and boundaries |
| --- | --- | --- |
| `csharp.rethrow` | Warning | Throwing the unchanged caught variable resets the stack trace. A bare rethrow, wrapper or reassigned binding stays clear. |
| `csharp.return-disposed` | Warning | A direct return of a recognized stream acquired with `using` or `await using` leaves the caller with a disposed resource. Returning data read from it is fine. |
| `csharp.null-dereference` | Warning | A local or parameter has an immediate member read in its own `is null` branch. Skip intervening statements and method calls that could be null-safe extensions. |
| `csharp.async-void` | Review | Named async methods returning void cannot be awaited. Skip recognizable event signatures, observed subscriptions and overrides. |
| `csharp.broken-null-chain` | Review | Parentheses in `(user?.Name).Length` interrupt null propagation. A following conditional access stays clear. |
| `csharp.shared-lock` | Review | Locks on `this`, type objects or string literals can be shared unexpectedly. Prefer a private lock object. |
| `csharp.missing-disposal` | Off | Review a local stream with no visible cleanup. Skip uncertain ownership and transfers. |
| `csharp.http-client-loop` | Off | Review parameterless HTTP client construction inside a loop. Factory calls and reuse stay clear. |

Use `--rule ID=on` or `--rule ID=off`. Review findings require explicit promotion to block. Framework type names are structural hints. Local shadowing and aliases can prevent matches, and symbols in other assemblies can share these names. See the [C# fixtures](../../crates/symplex-analysis/tests/csharp.rs) for boundaries.

## Additional local checks

These 25 checks use the [local rule registry](../../crates/symplex-analysis/src/rules/registry.rs). Pass one `--rule ID=VALUE` per setting or add the same assignments to the `rules` array in `symplex.json`. Every rule accepts `off`. A warning can block the active gate. A review is informational unless explicitly promoted with `--severity ID=warning`. The [fixtures](../../crates/symplex-analysis/tests/additional.rs) show matching and excluded cases.

### Enabled by default

| ID | Default | Evidence and limits |
| --- | --- | --- |
| `quality.self-assignment` | Warning | Both sides of a direct assignment refer to the same local binding. Exclude properties and compound writes. |
| `quality.duplicate-key` | Warning | A repeated static object key in JavaScript or TypeScript, or a repeated literal in a Rust standard collection map constructed with `from` and an array of pairs. Skip computed keys, accessor pairs and struct initializers. Different escape spellings can evade detection. |
| `quality.redundant-conditional` | Warning | Nonempty if and else branches or both arms of a ternary have identical syntax including names, operators and literal spellings. Ignore comments and spacing. Comparison stops after 4,096 node pairs. Preserve condition side effects when consolidating. |
| `quality.return-in-finally` | Warning | A JavaScript or TypeScript return inside cleanup can suppress a pending result. Skip nested functions. |
| `quality.throw-in-finally` | Warning | A JavaScript or TypeScript throw can escape cleanup. Ignore throws protected by a local catch and throws in callbacks. |
| `quality.empty-branch` | Review | An if or else branch contains no executable statement. A Rust value expression counts as work. Empty handlers use `quality.empty-handler`. |
| `quality.unused-parameter` | Review | A simple parameter has no observed use in a complete file. Respect lexical bindings, captures, JSX, macro arguments and underscore prefixes. Destructuring and constructor parameter properties are excluded. Check interface requirements before changing a signature. |
| `quality.hardcoded-credentials` | Review | A string literal appears in a sensitive assignment or known argument position. Review the site privately and rotate any exposed credential. |
| `quality.blocking-async` | Review | Recognized synchronous calls in async bodies include Rust standard thread and filesystem APIs and imported Node filesystem, child process and crypto APIs. Unknown wrappers and bare ambiguous names stay clear. |
| `quality.unbounded-recursion` | Review | A direct call resolves to its enclosing named callable with no visible alternative path. Indirect recursion and dynamic dispatch are excluded. Check for a missing base case. |

The credential check recognizes names such as `password`, `api_key`, `clientSecret` and `token`, the first argument to `bearer_auth` or `setPassword`, and the second argument to `basic_auth` or `login`. It skips runtime lookups, interpolated templates, common placeholders and literals shorter than six bytes. The finding points to the name and uses that name for identity. Reports and snapshots omit the value. This limited check cannot establish that a repository is free of secrets.

### Opt-in maxima

Use `on` to select the listed maximum, or supply an unsigned integer including zero. Each enabled rule emits a review only above the maximum. Counts stay local to one declaration or dispatch. Nested functions have their own counts.

| ID | Maximum | First finding | Count |
| --- | ---: | ---: | --- |
| `quality.returns` | 5 | 6 | Explicit return statements or expressions per function. Implicit returns do not count. |
| `quality.cases` | 10 | 11 | Explicit switch cases excluding default, or Rust match arms including a wildcard. Multiple patterns in one arm count once. |
| `quality.instance-fields` | 10 | 11 | Direct instance fields per class or Rust struct, including TS constructor parameter properties. Skip static members. |
| `quality.public-members` | 20 | 21 | Direct public class members, file exports or module declarations. Skip private, protected and inherited members. Do not expand wildcard exports. |
| `quality.loop-nesting` | 3 | 4 | Maximum simultaneous loop depth per function. Intervening conditional branches add no depth. |

### Opt-in switches

These reviews accept `on` or `off`. They use local syntax and lexical bindings. Dynamic dispatch, aliases and uncertain paths may hide matches.

| ID | Evidence and limits |
| --- | --- |
| `quality.boolean-flag` | An explicitly boolean parameter appears directly in a condition. Skip forwarding to another call. |
| `quality.unnecessary-else` | The preceding branch always returns or throws. Skip partial exits and Rust expressions that may supply a value. |
| `quality.nested-ternary` | A JavaScript or TypeScript conditional expression contains another in the same function. |
| `quality.shadowing` | A local hides a binding from an enclosing block. Ignore same-block Rust rebinding. |
| `quality.overwritten-assignment` | An adjacent simple assignment writes the same local again without reading it. Stop at uncertain statements, calls and branches. Check initializer side effects. |
| `quality.catch-all` | A nonempty JavaScript or TypeScript catch has no visible filtering or propagation. A conditional, rethrow or returned call can suppress the suggestion. Returning a literal fallback alone still qualifies. |
| `quality.exception-control-flow` | A local throw uses a literal sentinel tested with strict equality in its own catch. Ordinary throws alone stay clear. Handler inspection is bounded to 512 nodes per region. |
| `rust.forced-unwrap` | Rust dot calls to `.expect(…)`, `.expect_err(…)` or `.unwrap_err()` with the expected argument count outside explicit tests. Receiver types are unknown. Recovery calls and the existing `rust.unwrap` policy stay separate. |
| `quality.busy-wait` | An unbounded or simple polling loop is empty, continues immediately or uses a recognized spin hint. Unknown calls may wait, so the check skips them. |
| `quality.loop-string-concat` | A loop accumulates text in a binding from outside the loop using addition or compound addition with string evidence. Numeric addition alone stays clear. |

Shared mutable default arguments remain deferred. Rust has no default arguments and fresh JavaScript and TypeScript array or object defaults are evaluated per call.

## Structural duplication

Use repository `scan` for same-file and cross-file copies. The single-buffer `check` has no duplication index. Compare Go, Python, C# and Rust within their own language groups. JavaScript, JSX, TypeScript and TSX share one group. Analyze callable bodies, expression bodies and runs of consecutive sibling statements in intact blocks. Count keywords, names, operators, literals and punctuation. For example, `let total = price * tax;` contributes seven tokens. Block delimiters surrounding the selected run stay outside it. Ignore comments and formatting between tokens.

Verify each candidate with a fresh one-to-one correspondence of known parameters and simple local bindings. Keep operators, literal spellings, properties, call targets and unresolved names distinct. An altered literal interrupts that run. Prefer longer non-overlapping matches and emit one finding per selected occurrence with one peer location. Similar boilerplate can be intentional. Destructuring, ambiguous binding and dialect-specific syntax can prevent a match.

The repository index accepts up to 1,000,000 input tokens from files with eligible blocks, including comments before filtering. Candidate generation and verification share 16,000,000 units for prefix tokens, statement pairs and compared tokens. Store at most 100,000 verified pairs. Exceeding any limit produces `duplication_limit`, incomplete coverage and no partial duplication results. Narrow the included files or disable the rule before retrying. CI and baseline creation require complete coverage.

## General quality

These rules support Rust, Go, JavaScript, JSX, TypeScript, TSX, C# and Python. Each requires a reliable [version 1 callable measurement](Metrics.md#per-callable). Each has warning severity and high confidence. The primary span and owner both identify the measured callable, including anonymous callbacks. Evidence contains the value, configured limit and direction (`Maximum`). Only values strictly above an enabled limit trigger. Unavailable scores produce no finding. See the [boundary tests](../../crates/symplex-analysis/tests/limits.rs).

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
| `react.conditional-state` (`conditional_state`) | JS, JSX, TS and TSX, warning, high | A [React import binding](Symbols.md#react-evidence) for `useState` and a conditional region in the same callable. Highlight the call and retain the binding, original hook name and nearest branch kind and span. | Hook order can vary. Move the call to the top level of a component or hook. A syntactic branch may always execute. No reachability or early-return analysis is performed. |
| `rust.placeholder` (`placeholder`) | Rust, warning, review | The sole expression in a production function or method is `todo!` or `unimplemented!`, optionally qualified with `std::` or `core::`. Highlight the invocation excluding the semicolon and retain its macro path. | A stub can leave behavior missing. A macro may be shadowed. Implement the behavior or remove the unused function. Comments, documentation, strings and mixed bodies do not establish a stub. |

Rust test context includes `#[test]`, qualified test attributes such as `#[tokio::test]`, direct `#[cfg(test)]` and inner `#![cfg(test)]`. Nested scopes inherit it. The checks do not evaluate compound configuration, infer test status from file names, expand macros or infer authorship.

React checks use named imports, aliases, and default or namespace members. A conditional region can be an if or ternary arm, short-circuit right operand, switch case or loop body. An unconditional call, a known shadowing binding, and conditional [React `use`](https://react.dev/reference/eslint-plugin-react-hooks/lints/rules-of-hooks) are clear. A conditional `useState` spelling without a unique binding yields `RuleDiagnostic::UnresolvedStateBinding` at the call instead of a finding.

## Architecture checks

**Implemented in F3.** Call [`graph.check_architecture(&policy)`](../../crates/symplex-analysis/src/graph/architecture.rs) on a [dependency graph](Metrics.md#repository-graph). `ArchitecturePolicy::default()` checks cycles and has no forbidden pairs. Both support Rust, JS, JSX, TS, TSX, C# and Python. They produce high-confidence warnings based on confirmed structural edges. An unresolved alias, ambiguous candidate, external package or speculative call cannot establish a violation. Check graph coverage separately.

| Stable architecture ID | Required evidence | Risk, limits and remediation |
| --- | --- | --- |
| `architecture.forbidden-import` | A confirmed direct edge matches a `ForbiddenImport` in `policy.forbidden`. Each endpoint matches an exact logical path or a directory prefix ending at a component boundary. | The import bypasses an intended boundary. Type-only and re-export links also count. Move access behind an allowed interface or narrow an overly broad policy. |
| `architecture.cycle` | `policy.cycles` is enabled and a confirmed edge is a self-loop or joins members of the same strongly connected group. | Cycles can couple otherwise independent files. A static cycle may have no runtime effect. Remove the edge or extract a shared dependency. |

For example, forbidding `ui` → `db` catches `ui/card.tsx` → `db/store.ts`. The reverse direction and `ui2` → `db` remain permitted. Each `ArchitectureFinding` names one rule and one edge, including all contributing sites. Its primary location and owner come from the first site. Repeated imports and overlapping boundaries do not multiply findings for the same rule and edge. Results sort by importer, first span, rule ID and target. See the [policy fixtures](../../crates/symplex-analysis/tests/architecture.rs). Set [CLI or repository options](Reporting.md#inputs-and-policy) to enable checks and override severity. See [quality gates](Quality-Gates.md) for blocking behavior.

Additional rules require stable IDs, documented prerequisites, risk, false positives, remediation and fixtures for each supported dialect.

## Adding a built-in rule

Start with the [registry](../../crates/symplex-analysis/src/rules/registry.rs). The syntax, metric, graph and repository descriptors form one catalog. Each entry implements the shared `Rule` interface through its descriptor type. Use `builtin_rules()` to enumerate all entries and `builtin_rule("rust.unwrap")` for exact lookup. The default setting comes from `ScanPolicy::default()`. Severity overrides do not enable checks.

### Worked example · rust.unwrap

1. **Test the behavior.** In [local rule tests](../../crates/symplex-analysis/tests/local_rules.rs), check a real call, a near miss such as `x.unwrap_or(1)`, a test function, damaged syntax beside a valid call, and a disabled check. Assert the exact primary span, receiver, owner and review confidence. Run the test and inspect the failure.
2. **Define the identity and setting.** Give the rule a stable [RuleId and external spelling](../../crates/symplex-core/src/findings.rs). Add its switch and default to [RuleOptions](../../crates/symplex-analysis/src/rules.rs). Keep existing IDs stable across moves and message edits.
3. **Write the check.** Declare its module in `rules.rs`. The [unwrap module](../../crates/symplex-analysis/src/rules/unwrap.rs) reads zero-argument method facts, excludes test contexts and checks the name against the current source revision. It calls `ctx.record` with the call span, owner and `Evidence::Method`. The engine supplies the path, metadata and ordering.
4. **Register once.** Add the entry to `SYNTAX`. The option selector names the same field for reading and editing. The CLI discovers the ID, toggle, severity override and JSON setting through the catalog.

```rust
SyntaxRule {
    id: RuleId::Unwrap,
    check: super::unwrap::check,
    option: SyntaxOption::Toggle(|o| &mut o.unwrap),
    metadata: RuleMetadata {
        severity: Severity::Info,
        confidence: Confidence::Review,
        message: "Review this .unwrap() call. The receiver type is unknown. Handle a possible failure explicitly.",
    },
}
```

For a check that needs argument counts, see [the separate Rust forced-unwrap rule](../../crates/symplex-analysis/src/rules/reliability.rs) and [its invocation facts](../../crates/symplex-parser/src/additional/values.rs). Keep Tree-sitter handles in the parser.

### Metric, graph and repository checks

- **Repository** — Follow the duplication descriptor for policy access and the [bounded index](../../crates/symplex-analysis/src/duplication.rs) for work that consumes multiple files. Finalize before ordering and applying severity. Keep this work out of single-buffer checks.

- **Metric** — Add an optional inclusive maximum to `Limits` and a `MetricRule` entry to `METRICS`. Follow `quality.parameters` to select a callable measurement and its limit. The shared loop handles disabled limits, strictly greater values and measured evidence. Test below, equal, above, zero and unavailable cases using [hand-counted values](../../crates/symplex-analysis/tests/limits.rs).
- **Architecture** — Add the identity, policy field and check in [architecture.rs](../../crates/symplex-analysis/src/graph/architecture.rs). Register a `GraphRule` in `GRAPH` with its check, read and edit functions, and message. Follow `architecture.cycle` for a toggle or `architecture.forbidden-import` for path pairs. Skip disabled work and emit each confirmed matching edge once. Test [ambiguous imports, repeated sites and ordering](../../crates/symplex-analysis/tests/architecture.rs).

### Compatibility and verification

Update the expected IDs in the [registry tests](../../crates/symplex-analysis/tests/registry.rs) and document dialects, defaults, prerequisites, false positives, risk and remediation here. Run the relevant category tests and the [workspace checks](../Testing-Strategy.md). Exercise both library and CLI behavior, including disabled settings, override precedence and complexity-only scans.

Review public enum and struct changes for downstream callers. New evidence needs a [fingerprint decision](../../crates/symplex-analysis/src/identity.rs) and [JSON representation](../../crates/symplex-cli/src/json.rs). A new setting kind needs matching typed access, validation, rendering and snapshot checks. Existing setting kinds need no additional CLI rule list.

The [snapshot contract](Quality-Gates.md) compares the full effective policy. Even a disabled new ID can change the serialized keys. Test compatibility explicitly and document any required migration before shipping a new rule. Keep the original [compatibility fixture](../../crates/symplex-cli/tests/fixtures/pre_registry.json) intact.
