# Built-in rule design

**Implemented for E1–E5, F3, RF1–RF8 and AP1–AP13.** See [Adding a built-in rule](#adding-a-built-in-rule) for the contributor workflow.

[`symplex_analysis::check`](../../crates/symplex-analysis/src/rules.rs) takes one logical path, its bytes and a borrowed `RuleOptions`. It returns the [measured analysis](Metrics.md), findings and rule diagnostics for the same revision. The [anti-pattern policy](#anti-pattern-policy) lists standard and optional checks. Cyclomatic, cognitive and parameter maxima require explicit settings in standard scans. Scanner limits are independent of the project's [engineering guidelines](../Engineering-Standards.md).

For example, set `options.limits.parameters = Some(0)` on `RuleOptions::default()`. Checking `pub fn read(x: X) { x.unwrap(); }` then yields a parameter warning for the function (1 above a maximum of 0) and an informational review of `x.unwrap()`. Setting `options.unwrap = false` leaves only the parameter warning. The [library example](../../crates/symplex-analysis/src/rules.rs) runs as a doctest.

The CLI's [complexity-only option](Reporting.md#complexity-only-scans) enables two limits for one scan and skips the syntax and architecture checks. Library defaults stay the same.

## Rule contract

Use [`RuleId::as_str`](../../crates/symplex-core/src/findings.rs) for the stable ID. Its prefix names the category. Each finding includes the primary path and half-open UTF-8 byte span, enclosing declaration or anonymous callable span when present, severity, confidence, typed evidence and an actionable message. Order findings by primary start, end, then stable ID within the input. Use the matching source revision to read names and follow [declaration scopes](Symbols.md#declarations-and-scopes). Keep [baseline identities](Quality-Gates.md) independent of localized wording and line numbers.

Severity describes importance. High confidence applies to the written pattern or score. Review findings are heuristic and advisory by default. Rule evaluation makes no CI decision. Inspect `measured.analysis.coverage` even for empty results. Reliable neighboring facts can yield findings during syntax recovery. Failed decoding yields no findings. `rule_diagnostics` records skipped checks separately from input diagnostics.

## Anti-pattern policy

Standard scans enable seven categories. Dead code has separate settings for a definite exit and a missing reference. The four existing language checks remain enabled. Use these assignments in the `rules` array of `symplex.json` or pass one per `--rule`. Every entry accepts `off`. The three optional entries accept `on` for the limits shown.

| Setting | Standard scan | Evidence and interpretation |
| --- | --- | --- |
| `quality.physical-lines=50` | Warning | Count a callable from its first to last line, including blank lines, comments and nested callables. |
| `quality.logical-operators=3` | Warning | Use the largest combined count of `&&` and `\|\|` in any single condition. |
| `quality.nesting=3` | Warning | Measure peak control-flow depth per callable. |
| `architecture.cycle=on` | Warning | Report each confirmed cyclic dependency edge once, including a self-import. |
| `quality.unreachable=on` | Warning | Mark the first executable statement after a direct exit or a complete conditional whose branches exit. Evidence includes the exit span. Check the branch logic before removing code. |
| `quality.potentially-unused=on` | Review | Highlight the name of a private helper or local binding with no observed reference. Check implicit uses, macros and entry points before changing it. |
| `quality.empty-handler=on` | Review | An empty or comment-only TS/TSX catch block or Rust `Err` match arm may hide errors. Handle or propagate the error. Logging, rethrowing, fallback expressions, discarded results and `.ok()` alone stay clear. |
| `quality.global-mutable-state=on` | Review | Highlight each Rust `static mut` or module-level TS/TSX `let` or `var` binding. Consider narrowing ownership. This checks declared storage even when no write is observed. Interior mutability and changes inside a `const` object alone stay clear. |
| `quality.god-class=20,50` | Off | Review one TS/TSX class or one Rust `impl` when both its direct method count and summed cyclomatic complexity exceed the respective maxima. Consider splitting responsibilities. |
| `quality.magic-values=3` | Off | Review a number or string used at least this many times in one file. A named constant helps when uses share meaning. |
| `quality.duplication=50` | Off | Review structurally equivalent blocks of at least this many tokens. Extract shared behavior only when copies should change together. |

The three metric maxima are inclusive. The first violations are 51, 4 and 4. The optional minimum settings require positive integers. The paired setting requires two unsigned integers in method,complexity order. With the default pair, 21 methods totaling 51 qualify. Either 20 methods or a total of 50 stays clear. Only reliable callable scores count. Bodyless signatures and nested callbacks contribute nothing to their enclosing method count. Separate implementations of one type remain separate.

**Dead code.** Track statements within a callable and one block or switch case. Recognize return, throw and simple unlabeled loop or switch exits where valid. Stop proof at uncertain branches, attributed exits or after 256 branch inspection steps. A call, macro or Rust `?` alone cannot establish an exit. Control flow through exceptions, arbitrary expressions and cross-function calls remains outside this check.

For unused code, restrict suggestions to simple private bindings in complete files. Skip script globals, visible Rust APIs, directly exported declarations, test scopes, `main` and underscore names. Another occurrence anywhere in the file can suppress a suggestion, including a re-export, macro argument, JSX reference or shadowed name. Rust format captures also count. Dynamic lookup can still hide a use. No suggestion proves removal safe.

**Magic values.** Group exact source spellings, so number and string tokens, quote styles and numeric formats stay distinct. Report the first location, occurrence count and all spans. Exclude common zero and unit values, empty strings, direct named constant initializers, import paths, JSX text and attributes, and recognizable logging calls. Context filtering is syntactic. Custom logging wrappers, translation helpers and unrelated values with the same spelling can still match.

## Structural duplication

Use repository `scan` for same-file and cross-file copies. The single-buffer `check` has no duplication index. Compare Rust with Rust and TypeScript with TSX. Analyze callable bodies, expression bodies and runs of consecutive sibling statements in intact blocks. Count keywords, names, operators, literals and punctuation. For example, `let total = price * tax;` contributes seven tokens. Block delimiters surrounding the selected run stay outside it. Ignore comments and formatting between tokens.

Verify each candidate with a fresh one-to-one correspondence of known parameters and simple local bindings. Keep operators, literal spellings, properties, call targets and unresolved names distinct. An altered literal interrupts that run. Prefer longer non-overlapping matches and emit one finding per selected occurrence with one peer location. Similar boilerplate can be intentional. Destructuring, ambiguous binding and dialect-specific syntax can prevent a match.

The repository index accepts up to 1,000,000 input tokens from files with eligible blocks, including comments before filtering. Candidate generation and verification share 16,000,000 units for prefix tokens, statement pairs and compared tokens. Store at most 100,000 verified pairs. Exceeding any limit produces `duplication_limit`, incomplete coverage and no partial duplication results. Narrow the included files or disable the rule before retrying. CI and baseline creation require complete coverage.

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

**Implemented in F3.** Call [`graph.check_architecture(&policy)`](../../crates/symplex-analysis/src/graph/architecture.rs) on a [dependency graph](Metrics.md#repository-graph). `ArchitecturePolicy::default()` checks cycles and has no forbidden pairs. Both support Rust, TS and TSX and produce high-confidence warnings based on confirmed structural edges. An unresolved alias, ambiguous candidate, external package or speculative call cannot establish a violation. Check graph coverage separately.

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

For example, a future check for `.unwrap_err()` could reuse these method facts and receiver evidence. Give it its own ID, option, module, message, tests and registration. A check that needs argument details would first require new facts and fixtures in `symplex-parser`. Keep Tree-sitter handles there.

### Metric, graph and repository checks

- **Repository** — Follow the duplication descriptor for policy access and the [bounded index](../../crates/symplex-analysis/src/duplication.rs) for work that consumes multiple files. Finalize before ordering and applying severity. Keep this work out of single-buffer checks.

- **Metric** — Add an optional inclusive maximum to `Limits` and a `MetricRule` entry to `METRICS`. Follow `quality.parameters` to select a callable measurement and its limit. The shared loop handles disabled limits, strictly greater values and measured evidence. Test below, equal, above, zero and unavailable cases using [hand-counted values](../../crates/symplex-analysis/tests/limits.rs).
- **Architecture** — Add the identity, policy field and check in [architecture.rs](../../crates/symplex-analysis/src/graph/architecture.rs). Register a `GraphRule` in `GRAPH` with its check, read and edit functions, and message. Follow `architecture.cycle` for a toggle or `architecture.forbidden-import` for path pairs. Skip disabled work and emit each confirmed matching edge once. Test [ambiguous imports, repeated sites and ordering](../../crates/symplex-analysis/tests/architecture.rs).

### Compatibility and verification

Update the expected IDs in the [registry tests](../../crates/symplex-analysis/tests/registry.rs) and document dialects, defaults, prerequisites, false positives, risk and remediation here. Run the relevant category tests and the [workspace checks](../Testing-Strategy.md). Exercise both library and CLI behavior, including disabled settings, override precedence and complexity-only scans.

Review public enum and struct changes for downstream callers. New evidence needs a [fingerprint decision](../../crates/symplex-analysis/src/identity.rs) and [JSON representation](../../crates/symplex-cli/src/json.rs). A new setting kind needs matching typed access, validation, rendering and snapshot checks. Existing setting kinds need no additional CLI rule list.

The [snapshot contract](Quality-Gates.md) compares the full effective policy. Even a disabled new ID can change the serialized keys. Test compatibility explicitly and document any required migration before shipping a new rule. Keep the original [compatibility fixture](../../crates/symplex-cli/tests/fixtures/pre_registry.json) intact.
