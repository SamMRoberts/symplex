# Symplex development plan

**Current status.** Milestones A through H (A1–H4), CLI1–CLI5, RF1–RF8, AP1–AP41 and CS1–CS28 are implemented. [Scans](specifications/Reporting.md) and [quality gates](specifications/Quality-Gates.md) are available through the analysis library and CLI. The CLI supports Git revisions, reviewed snapshots, text and versioned JSON output.

## Assign one task

For example, “Implement only B2. Check that B1 is present, follow AGENTS.md and report tests and limits.” Verify prerequisites against the checkout. If a prerequisite is missing, report the dependency before expanding scope. Milestone order suggests a sequence. The listed task IDs define the actual dependencies.

Each package list names the intended implementation scope. Include its tests, directly affected docs, and required manifest updates. Follow the [architecture](Architecture.md) for dependency direction. Keep tests executable at each step without relying on a later task.

Start with the specified failing test. Run the task's package command and confirm the new test ran by name. After implementation, run that command again and then all [workspace checks](Testing-Strategy.md). When adding dependencies, update and review the lockfile before running locked checks. Update the [README](../README.md) as commands ship. Report the task ID, changed behavior, checks and remaining limitations.

## Milestones

- [A — Shared contracts](#a-shared-contracts)
- [B — Tree-sitter integration](#b-tree-sitter-integration)
- [C — Symbol extraction and structural relationships](#c-symbol-extraction-and-structural-relationships)
- [D — Complexity and maintainability](#d-complexity-and-maintainability)
- [E — Local anti-pattern checks](#e-local-anti-pattern-checks)
- [F — Dependency graph and architecture](#f-dependency-graph-and-architecture)
- [G — Library, CLI, and agent interfaces](#g-library-cli-and-agent-interfaces)
- [H — Baselines and quality gates](#h-baselines-and-quality-gates)
- [CLI — Terminal reports and help](#cli-terminal-reports-and-help)
- [RF — Built-in rule framework](#rf-built-in-rule-framework)
- [AP1–AP13 — Anti-pattern detection](#ap-anti-pattern-detection)
- [AP14–AP41 — Additional local rules](#ap-additional-local-rules)
- [CS1–CS28 — C#](#cs-c-parsing-and-analysis)

## A Shared contracts

[Source locations](specifications/Symbols.md#source-locations) and [coverage](specifications/Reporting.md#input-coverage)

### A1 — Represent UTF-8 source ranges

- **Requires** None
- **Crates** `symplex-core`
- **Scope** Define a checked half-open byte span and safe slicing against a supplied source. Keep display coordinates and paths for A2.
- **Test first** Slice é from aé followed by a newline. Cover an empty file, zero-width EOF, reversed bounds, a split code point, and past EOF.
- **Accept when** Valid spans return the exact text. Invalid boundaries return typed errors without panicking.
- **Verify** `cargo test --locked -p symplex-core`

### A2 — Attach paths and display coordinates

- **Requires** A1
- **Crates** `symplex-core`
- **Scope** Associate spans with logical paths and compute one-based display positions. Exclude filesystem discovery.
- **Test first** Use multibyte characters, a tab, CRLF, an empty last line, and two files with the same basename.
- **Accept when** Positions match the source specification and paths disambiguate files without consulting the current directory.
- **Verify** `cargo test --locked -p symplex-core`

### A3 — Describe diagnostics and coverage

- **Requires** A2
- **Crates** `symplex-core`
- **Scope** Represent diagnostic code, affected input, optional span, and whether processing completed. Leave CLI output and exit codes to G and H.
- **Test first** Combine a valid file, a skipped file, and a failed file in both orders. Include a failure without a span.
- **Accept when** Coverage distinguishes exclusion from failure. The same inputs produce the same ordered diagnostics with no source text leakage.
- **Verify** `cargo test --locked -p symplex-core`

## B Tree-sitter integration

[Parsing and recovery](specifications/Symbols.md)

### B1 — Parse a Rust source buffer

- **Requires** A3
- **Crates** `symplex-parser`
- **Scope** Add the core dependency, Tree-sitter runtime, and compatible Rust grammar in parser. Keep node handles private. Defer other grammars and declaration capture.
- **Test first** Parse a minimal Rust function, an empty file, and a second buffer using the same entry point.
- **Accept when** Grammar initialization succeeds, valid files have complete coverage, and a second parse retains no facts from the first.
- **Verify** `cargo test --locked -p symplex-parser`

### B2 — Dispatch TypeScript and TSX

- **Requires** B1
- **Crates** `symplex-parser`
- **Scope** Select distinct grammars for .ts and .tsx and retain .rs routing. Defer JSX relationships and directory walking.
- **Test first** Parse a .ts angle-bracket assertion, a .tsx JSX element, a Rust file, and an unsupported explicit extension.
- **Accept when** Each supported input uses its intended grammar. Unsupported input produces a diagnostic without guessing a language.
- **Verify** `cargo test --locked -p symplex-parser`

### B3 — Preserve recoverable input

- **Requires** B2
- **Crates** `symplex-parser`
- **Scope** Translate invalid UTF-8, missing tokens, and error nodes into coverage and source diagnostics. Exclude semantic recovery.
- **Test first** Use damaged files for all three grammars, including zero-width recovery and an unaffected neighboring function. Include invalid bytes.
- **Accept when** A damaged file remains incomplete even with a usable tree. A valid neighboring file still succeeds.
- **Verify** `cargo test --locked -p symplex-parser`

### B4 — Run grammar-specific queries

- **Requires** B3
- **Crates** `symplex-parser`
- **Scope** Compile and execute a minimal capture query per grammar. Map captures to source ranges. Leave symbol classification to C.
- **Test first** Use a known identifier, a query with no matches, and a deliberately invalid query for each grammar.
- **Accept when** Captures match expected slices. A query failure identifies its language and cannot be mistaken for zero matches.
- **Verify** `cargo test --locked -p symplex-parser`

## C Symbol extraction and structural relationships

[Symbol records](specifications/Symbols.md)

### C1 — Expose Rust declarations through the library

- **Requires** B4
- **Crates** `symplex-core`, `symplex-parser`, `symplex-analysis`
- **Scope** Define declaration records in core, extract Rust syntax in parser and expose the first single-input analysis entry point. Exclude cross-file resolution.
- **Test first** Exercise modules, structs, generic functions, methods with identical names, explicit visibility and a damaged sibling.
- **Accept when** Library output identifies kind, name, signature, scope and ranges for each reliable declaration. Distinct methods remain separate.
- **Verify** `cargo test --locked -p symplex-core -p symplex-parser -p symplex-analysis`

### C2 — Extract TypeScript declarations

- **Requires** C1
- **Crates** `symplex-core`, `symplex-parser`, `symplex-analysis`
- **Scope** Extend declaration extraction to both TS dialects, including named exports and bound arrow functions. Defer component classification.
- **Test first** Pair class methods, interfaces, exported arrows, and nested declarations across .ts and .tsx.
- **Accept when** Equivalent declarations have consistent kinds and qualified scopes. Unrelated declarations with equal names stay distinct.
- **Verify** `cargo test --locked -p symplex-core -p symplex-parser -p symplex-analysis`

### C3 — Capture references and calls

- **Requires** C2
- **Crates** `symplex-core`, `symplex-parser`, `symplex-analysis`
- **Scope** Record imports, exports, aliases, references, receiver text and call sites. Associate them with callers. Exclude dependency graph construction and type inference.
- **Test first** Check two receivers with a method called get, repeated calls, an alias, and a shadowed name across languages.
- **Accept when** Each occurrence retains its own location. Ambiguous and unknown targets remain distinct from observed references.
- **Verify** `cargo test --locked -p symplex-core -p symplex-parser -p symplex-analysis`

### C4 — Identify React relationships

- **Requires** C3
- **Crates** `symplex-core`, `symplex-parser`, `symplex-analysis`
- **Scope** Recognize component candidates, JSX uses, and React hook bindings. Capture the enclosing branch for conditional hook calls. Leave rule decisions to E.
- **Test first** Check a component arrow, a conditional hook call, a custom hook, an aliased import, an intrinsic element and a capitalized helper.
- **Accept when** JSX uses carry enclosing component and binding evidence. Naming alone cannot produce a confirmed hook or component target.
- **Verify** `cargo test --locked -p symplex-core -p symplex-parser -p symplex-analysis`

## D Complexity and maintainability

[Measurement conventions](specifications/Metrics.md)

### D1 — Measure callable shape

- **Requires** C2
- **Crates** `symplex-parser`, `symplex-analysis`
- **Scope** Expose required syntax facts from parser and calculate physical length, parameter count, and control-flow depth in analysis. Exclude policy thresholds.
- **Test first** Hand-count a Rust method with self, destructured TS props, nested callbacks, JSX and multiline bodies.
- **Accept when** All three values match the fixture annotations. Inner functions reset nesting and JSX tags add no control depth.
- **Verify** `cargo test --locked -p symplex-parser -p symplex-analysis`

### D2 — Score decisions and conditions

- **Requires** D1
- **Crates** `symplex-parser`, `symplex-analysis`
- **Scope** Compute cyclomatic complexity and maximum logical operators per condition. Keep cognitive penalties for D3.
- **Test first** Use a straight-line function, the nested condition in the metric spec, a match, a switch, optional chaining and an inner closure.
- **Accept when** Each callable has its own baseline of one. The worked nested condition yields 4 and 1 respectively.
- **Verify** `cargo test --locked -p symplex-parser -p symplex-analysis`

### D3 — Score cognitive complexity

- **Requires** D2
- **Crates** `symplex-parser`, `symplex-analysis`
- **Scope** Document and apply nesting penalties and Boolean runs independently of cyclomatic scoring. Exclude compiler-specific inference.
- **Test first** Pair flat and nested Rust and TS branches, else-if chains, early returns and callbacks.
- **Accept when** Worked example scores 4. Equivalent nesting produces equal scores in both languages. No callback contribution leaks to its parent.
- **Verify** `cargo test --locked -p symplex-parser -p symplex-analysis`

### D4 — Count tokens and lines

- **Requires** D1
- **Crates** `symplex-parser`, `symplex-analysis`
- **Scope** Document operator and operand tables per dialect. Calculate Halstead counts, derived measures and code-to-comment ratios. Exclude maintainability index.
- **Test first** Hand-classify repeated operands, a mixed comment line, blank lines, JSX and a comment-only file. Verify the example counts in the specification.
- **Accept when** Volume, difficulty and effort match 16, 2.5 and 40 for the example. Undefined ratios include a reason.
- **Verify** `cargo test --locked -p symplex-parser -p symplex-analysis`

### D5 — Calculate maintainability index

- **Requires** D2, D4
- **Crates** `symplex-parser`, `symplex-analysis`
- **Scope** Combine volume, code lines and cyclomatic complexity at the same scope. Attach a scoring version. Exclude quality gate decisions.
- **Test first** Compare hand-evaluated logarithms within a declared tolerance. Exercise zero input and a score that clamps to zero.
- **Accept when** Available scores lie between 0 and 100. Undefined terms never produce a non-finite report value.
- **Verify** `cargo test --locked -p symplex-parser -p symplex-analysis`

## E Local anti-pattern checks

[Rule contract](specifications/Rules.md)

### E1 — Report threshold findings

- **Requires** D3, D5
- **Crates** `symplex-core`, `symplex-analysis`
- **Scope** Introduce stable IDs, severity, confidence and measured evidence in core. Evaluate configured general quality limits in analysis. Leave CI decisions for H.
- **Test first** Test below, equal and above each of the six limits. Include a disabled rule and an unavailable score.
- **Accept when** Only enabled violations yield findings. Each contains the correct value, limit, owner and primary span.
- **Verify** `cargo test --locked -p symplex-core -p symplex-analysis`

### E2 — Detect Rust review candidates

- **Requires** E1, C3
- **Crates** `symplex-parser`, `symplex-analysis`
- **Scope** Capture Rust test context and add the unwrap pattern. Avoid claims about receiver type or runtime failure.
- **Test first** Use a real invocation, a string containing the spelling, a test function and an unrelated method.
- **Accept when** Only an applicable call is flagged for review. The message states the evidence and preserves uncertainty.
- **Verify** `cargo test --locked -p symplex-parser -p symplex-analysis`

### E3 — Detect explicit TypeScript any

- **Requires** E1, C2
- **Crates** `symplex-parser`, `symplex-analysis`
- **Scope** Check explicit type annotations in .ts and .tsx. Add the needed grammar facts in parser. Exclude inferred types.
- **Test first** Test a typed parameter, JSX prop annotation, a property named any and a string literal.
- **Accept when** The same rule ID and exact type span appear in both dialects. Non-type uses pass.
- **Verify** `cargo test --locked -p symplex-parser -p symplex-analysis`

### E4 — Check conditional React hooks

- **Requires** E1, C4
- **Crates** `symplex-analysis`
- **Scope** Use binding and branch evidence for a conditional React state hook rule. Exclude full control-flow reasoning.
- **Test first** Test imported useState, an alias, a shadowing local, an unconditional call, and conditional use.
- **Accept when** The confirmed conditional useState call is detected. The exception and shadowed function are clear.
- **Verify** `cargo test --locked -p symplex-analysis`

### E5 — Identify unfinished production bodies

- **Requires** E1, C1
- **Crates** `symplex-parser`, `symplex-analysis`
- **Scope** Detect a Rust body consisting solely of a placeholder. Add syntax facts if needed. Never classify the author or introduce generic duplicate detection.
- **Test first** Compare a todo! body, a comment, a documentation snippet and a real implementation.
- **Accept when** The finding identifies the placeholder span and remediation without labeling who wrote it.
- **Verify** `cargo test --locked -p symplex-parser -p symplex-analysis`

## F Dependency graph and architecture

[Graph conventions](specifications/Metrics.md) and [architecture rules](specifications/Rules.md)

### F1 — Build the internal dependency graph

- **Requires** C3
- **Crates** `symplex-analysis`
- **Scope** Accept multiple logical inputs. Resolve supported Rust module links and relative TS imports using an explicit path table. Exclude dynamic resolution and package execution.
- **Test first** Use duplicate imports, an external package, an ambiguous path, and an unresolved alias. Permute input order.
- **Accept when** Confirmed edges are unique and stable. Unknown and external references have distinct records and stay outside the confirmed graph.
- **Verify** `cargo test --locked -p symplex-analysis`

### F2 — Measure coupling and cycles

- **Requires** F1
- **Crates** `symplex-analysis`
- **Scope** Compute fan-in, fan-out, coupling, strongly connected groups and collapsed dependency depth. Exclude policy evaluation.
- **Test first** Use the A–B cycle from the graph specification, a self-loop, a disconnected node, and a long chain.
- **Accept when** Scores match the hand-drawn graph, traversal terminates on cycles, and results do not depend on input order.
- **Verify** `cargo test --locked -p symplex-analysis`

### F3 — Enforce architectural boundaries

- **Requires** F2, E1
- **Crates** `symplex-analysis`
- **Scope** Evaluate forbidden imports and cycle rules over confirmed edges. Leave configuration file parsing for G.
- **Test first** Test permitted and forbidden directions, a real cycle, a self-loop, and an unresolved alias.
- **Accept when** Findings identify the relevant source edges. Unresolved candidates cannot establish a violation.
- **Verify** `cargo test --locked -p symplex-analysis`

## G Library, CLI, and agent interfaces

[Reporting contract](specifications/Reporting.md)

### G1 — Assemble the library report

- **Requires** C4, D5, E2, E3, E4, E5, F3
- **Crates** `symplex-core`, `symplex-analysis`
- **Scope** Combine symbols, metrics, rules, graph data and coverage in a typed result. Re-export necessary contracts through analysis. Exclude filesystem I/O.
- **Test first** Analyze a mixed-language fixture twice in different orders, followed by an empty scan. Include a damaged file.
- **Accept when** Records and diagnostics match across permutations and no records leak into a subsequent scan.
- **Verify** `cargo test --locked -p symplex-core -p symplex-analysis`

### G2 — Read inputs and validate settings

- **Requires** G1
- **Crates** `symplex-cli`
- **Scope** Add CLI option and repository configuration parsing, bounded discovery and path filtering. Exclude Git comparison and baseline writes.
- **Test first** Use temporary roots with ignored directories, unsupported files, symlinks, oversized files, unknown keys and conflicting settings.
- **Accept when** Inputs stay inside the root. Valid settings follow documented precedence and invalid settings return actionable errors.
- **Verify** `cargo test --locked -p symplex-cli`

### G3 — Run the first local scan

- **Requires** G2
- **Crates** `symplex-analysis`, `symplex-cli`
- **Scope** Wire the CLI to analysis and render human-readable results. Preserve version behavior. Replace the scaffold scan rejection test with an end-to-end test of real work. Exclude JSON and gating.
- **Test first** Scan a small mixed repository and a partial input. Test the empty directory case, bad options and version invocation.
- **Accept when** Paths, displayed positions, warnings and summaries agree with the library. The CLI never labels a partial scan clean.
- **Verify** `cargo test --locked -p symplex-analysis -p symplex-cli`

### G4 — Publish deterministic JSON

- **Requires** G3
- **Crates** `symplex-analysis`, `symplex-cli`
- **Scope** Render a versioned agent report using the same result as text mode. Keep human diagnostics off stdout. Exclude baseline persistence.
- **Test first** Parse stdout as one JSON document. Compare repeat runs, Unicode paths, partial coverage, and text versus structured findings.
- **Accept when** Stable input produces byte-identical output. Agents can recover the same ordered findings and coverage as Rust callers.
- **Verify** `cargo test --locked -p symplex-analysis -p symplex-cli`

## H Baselines and quality gates

[Enforcement and failure policy](specifications/Quality-Gates.md)

### H1 — Compare individual findings

- **Requires** G1
- **Crates** `symplex-analysis`
- **Scope** Match findings and evaluate advisory, strict, regression-based and ratcheting policies on supplied reports. Exclude filesystem access.
- **Test first** Exercise every row in the quality gate table, repeated findings, shifted lines, ambiguous identity and a fix alongside a new violation.
- **Accept when** Removed violations never offset additions. Worsening fails ratcheting. An ambiguous comparison has explicit incomplete status.
- **Verify** `cargo test --locked -p symplex-analysis`

### H2 — Support reviewed snapshots

- **Requires** H1, G4
- **Crates** `symplex-analysis`, `symplex-cli`
- **Scope** Add explicit snapshot generation, validation and read-only comparisons. Leave Git reference reading for H3.
- **Test first** Round-trip a complete result. Try incompatible, truncated, stale-policy and missing files. Attempt generation from a partial scan.
- **Accept when** Repeated generation is deterministic. Failed operations preserve existing data. An ordinary scan never refreshes the baseline.
- **Verify** `cargo test --locked -p symplex-analysis -p symplex-cli`

### H3 — Compare with Git revisions

- **Requires** H1, G4
- **Crates** `symplex-analysis`, `symplex-cli`
- **Scope** Read target sources from a resolved Git commit and scan under the current policy. Exclude automatic fallback and working-tree changes.
- **Test first** Use a disposable repository with two revisions, uncommitted edits, a missing reference and a revision-like option string.
- **Accept when** The target revision is identified unambiguously. HEAD, index, and uncommitted data remain unchanged. Invalid targets cannot produce a passing comparison.
- **Verify** `cargo test --locked -p symplex-analysis -p symplex-cli`

### H4 — Integrate enforcement and failure policy

- **Requires** H2, H3
- **Crates** `symplex-analysis`, `symplex-cli`
- **Scope** Apply local and CI defaults, explicit overrides and exit statuses. Surface coverage and comparison outcomes in text and JSON. Exclude remote publishing.
- **Test first** Exercise all modes against both sources. Include a target-branch PR, worsening score, invalid config, missing baseline and damaged source locally and in CI mode.
- **Accept when** CI rejects incomplete evidence independently of violations. Local partial runs expose diagnostics and an unevaluated gate. Status codes match the documented contract.
- **Verify** `cargo test --locked -p symplex-analysis -p symplex-cli`

## CLI Terminal reports and help

[Report contract](specifications/Reporting.md#terminal-reports-and-help) and [decision 012](decisions/012-Terminal-Reports.md). The CLI owns these tasks. Verify each with `cargo test --locked -p symplex-cli` and the [workspace checks](Testing-Strategy.md).

| Task | Requires | Test first and accept when |
| --- | --- | --- |
| CLI1 — Terminal styles | G3, G4 | Check each output stream separately. Labels stay readable with color disabled or output redirected. |
| CLI2 — Verdicts | CLI1, H4 | Compare the first and last lines for empty, partial, failed and complete scans, comparisons and writes. Keep gate decisions distinct from coverage. |
| CLI3 — File groups | CLI2 | Compare ordered findings with the library and JSON. Every finding appears once and only blockers carry a marker. |
| CLI4 — Help and errors | CLI1, CLI2 | Exercise both help forms before discovery. Invalid commands retain exit 2 and give a correction. |
| CLI5 — Verification and documentation | CLI1–CLI4 | Review long and narrow reports, escaped paths, JSON stability, examples and migration guidance. |

## RF Built-in rule framework

See [Adding a built-in rule](specifications/Rules.md#adding-a-built-in-rule) and [decision 014](decisions/014-Built-in-Rule-Registry.md). RF1–RF3 establish the contract, RF4–RF6 migrate the remaining categories and RF7–RF8 integrate the CLI and contributor guide. Run the [workspace checks](Testing-Strategy.md) after each task.

| Task | Requires | Crates | Test first and accept when |
| --- | --- | --- | --- |
| RF1 — Compatibility baseline | E1–E5, F3, G1–G4, H1–H4 | analysis, CLI | Capture a reviewed snapshot covering all 12 rules. Identical policy reproduces it byte for byte. A changed policy fails comparison. |
| RF2 — Shared registry | RF1 | analysis | Check exact IDs, uniqueness, metadata and typed settings. Each edit affects only the chosen rule. |
| RF3 — Rust unwrap | RF2 | analysis | Compare both entry points on valid and recovered input. Each eligible call produces one review finding. |
| RF4 — Other syntax checks | RF3 | analysis | Enable each check separately. Disabling all syntax checks skips local facts and retains measurements and graph inputs. |
| RF5 — Metric limits | RF3 | analysis | Compare hand-counted scores at each boundary. Only enabled maxima exceeded by reliable values produce findings. |
| RF6 — Graph checks | RF3 | analysis | Compare direct and repository checks. Each confirmed matching edge appears once per rule with all sites. |
| RF7 — CLI integration | RF4–RF6 | analysis, CLI | Round-trip every setting. Validate overrides, complexity-only scans, snapshots, Git comparisons and exits. |
| RF8 — Contributor workflow | RF7 | analysis, CLI | Exercise a temporary syntax rule through the CLI without changing its rule lists. Keep the shipped set unchanged. |

Run `cargo test --locked -p symplex-analysis --test registry` for catalog coverage and `cargo test --locked -p symplex-analysis -p symplex-cli` for all category, reporting and baseline tests.

## AP Anti-pattern detection

See [decision 015](decisions/015-Anti-Pattern-Detection.md), the [rule settings](specifications/Rules.md#anti-pattern-policy) and [baseline migration](specifications/Quality-Gates.md#upgrading-an-existing-baseline). The five milestones cover compatibility, standard checks, optional file checks, repository duplication and rollout.

| Task | Requires | Crates | Evidence |
| --- | --- | --- | --- |
| AP1 — Original policy | RF1–RF8, G1–G4, H1–H4 | analysis, CLI | Reverse file order with damaged syntax. Reproduce the 12-rule snapshot byte for byte. |
| AP2 — Limits and cycles | AP1 | analysis, CLI | First violations at 51 lines, 4 logical operators and depth 4. One warning per confirmed cyclic edge. |
| AP3 — Empty handlers | AP2 | all | Check TS catches, Rust error arms and compatible disabled additions. |
| AP4 — Mutable globals | AP3 | all | Distinguish declarations from writes and local bindings. |
| AP5 — Unreachable code | AP3 | all | Check exits, complete branches, callback and loop boundaries. |
| AP6 — Potentially unused | AP3 | all | Protect exports, tests, ambiguous references and damaged files. |
| AP7 — God Class | AP3 | core, analysis, CLI | Require both maxima on one declaration. |
| AP8 — Magic values | AP3 | all | Group repeated literals by file and omit their contents. |
| AP9 — Block facts | AP3 | parser, analysis | Check token counts, local roles and recovery. |
| AP10 — Structural matches | AP9 | parser, analysis | Verify renamed bindings, preserve literals and suppress overlaps. |
| AP11 — Repository duplication | AP8, AP10 | all | Check compatible files, ordering, identity and budget failure. |
| AP12 — Gates and baselines | AP4–AP7, AP11 | analysis, CLI | Compare both revisions, promotions, snapshots, modes and exits. |
| AP13 — Upgrade | AP12 | analysis, CLI, docs | Exercise documented settings, help, migration and workspace checks. |

Run `cargo test --locked -p symplex-analysis --test antipatterns --test duplication`, the [CLI and baseline suites](Testing-Strategy.md) and all workspace checks.

## AP Additional local rules

[Decision 016](decisions/016-Additional-Local-Rules.md) covers the extension. Each rule task touches core and analysis, with parser facts and CLI support as needed. Run `cargo test --locked -p symplex-analysis --test additional --test registry`, `cargo test --locked -p symplex-parser --test rule_facts`, the [CLI and gate suites](Testing-Strategy.md) and all workspace checks.

### Prove registration and configuration

| Task | Requires | Activation | Acceptance |
| --- | --- | --- | --- |
| AP14 — Self-assignment | AP13 | Warning | Resolve both sides of `x = x` to one local. Skip properties, other bindings and recovered syntax. Verify one location in the library, text and JSON, plus off, promotion and legacy snapshot behavior. |
| AP15 — Excessive returns | AP14 | Opt-in | Count explicit returns in one function. Five pass and six trigger. Exclude nested functions and implicit returns. Verify custom maxima and measured evidence in snapshots. |

### Function and control flow

| Task | Requires | Activation | Acceptance |
| --- | --- | --- | --- |
| AP16 — Excessive cases | AP15 | Opt-in | Measure each switch or match independently. Ten pass and eleven trigger. Count each explicit case or match arm once, even with multiple patterns. Test nested dispatch separately. |
| AP17 — Boolean parameter flag | AP14 | Opt-in | Require an explicitly boolean parameter used to choose paths. Skip forwarding, unrelated same-name bindings and untyped truthiness. |
| AP18 — Empty conditional branch | AP14 | Advisory | Flag an empty or comment-only branch. Skip a branch with executable code or a Rust value expression. Keep catch handling separate. |
| AP19 — Redundant conditional | AP18 | Warning | Compare nonempty branches with identical syntax, names, operators and literal values. Ignore comments and spacing. Skip different values, damaged branches and double reports of empty branches. |
| AP20 — Unnecessary else | AP14 | Opt-in | Find an unconditional return or throw before else. Skip partial exits, callback returns and Rust expressions where the else supplies a required value. |
| AP21 — Nested ternary | AP14 | Opt-in | Find a ternary inside another in TS and TSX, including parentheses. Skip separate expressions, inner function bodies and optional chaining. |

### Data and state

| Task | Requires | Activation | Acceptance |
| --- | --- | --- | --- |
| AP22 — Variable shadowing | AP14 | Opt-in | Require a declaration in a nested scope that hides an enclosing variable. Skip Rust rebinding in the same block and unrelated scopes. |
| AP23 — Unused parameters | AP22 | Advisory | Check actual references per binding. Respect underscore names, captured uses, JSX, Rust format captures and ambiguity. Avoid duplicate unused-code findings. |
| AP24 — Overwritten assignment | AP14 | Opt-in | Require a second write to the same local before any read. Stop on uncertain calls, branches or escapes. Skip read-modify-write and self-assignment. |
| AP25 — Duplicate map keys | AP14 | Warning | Find repeated static TS or TSX object keys and literal keys in clearly identified Rust map constructions. Skip uncertain computed keys, accessor pairs and Rust struct initializers. |
| AP26 — Excessive instance fields | AP15 | Opt-in | Count direct instance fields on one class or Rust struct. Exclude static members and methods. Ten pass and eleven trigger. |
| AP27 — Excessive public members | AP15 | Opt-in | Count directly visible public members per class or module. Skip private and inherited members and unknown wildcard exports. Twenty pass and twenty-one trigger. |

### Error handling and reliability

| Task | Requires | Activation | Acceptance |
| --- | --- | --- | --- |
| AP28 — Catch-all exception | AP18 | Opt-in | Find nonempty TS or TSX catches without narrowing or propagation. Skip filtered catches, rethrows and existing empty-handler findings. |
| AP29 — Exception-driven control flow | AP28 | Opt-in | Require direct evidence that a locally thrown sentinel selects an ordinary path in its own handler. Skip normal error propagation and avoid inferring intent from a throw alone. |
| AP30 — Return in finally | AP14 | Warning | Find returns in a TS or TSX finally block that can override prior control flow. Exclude returns from nested functions. |
| AP31 — Throw in finally | AP30 | Warning | Find throws escaping a finally block. Exclude locally caught throws and independent callbacks. |
| AP32 — Hardcoded credentials | AP14 | Advisory | Check recognized sensitive assignments and API arguments for literal values. Exclude obvious placeholders and runtime lookups. Verify a synthetic marker never appears in text, JSON, diagnostics or snapshots. Changing the literal alone must preserve the finding identity. |
| AP33 — Additional Rust unwrap methods | AP14 | Opt-in advisory | Check production `.expect(…)`, `.unwrap_err()` and `.expect_err(…)` under one separate ID. Verify argument counts, test exclusions, fallback methods and unchanged `rust.unwrap` behavior. |

### Performance and resources

| Task | Requires | Activation | Acceptance |
| --- | --- | --- | --- |
| AP34 — Busy waiting | AP14 | Opt-in | Require a clearly unbounded empty loop or visible polling without delay, blocking or yield. Skip finite traversals and unknown operations that may wait. |
| AP35 — Blocking in async | AP14 | Advisory | Resolve known blocking APIs by qualified path or import in an async body. Test aliases, shadowing, asynchronous alternatives and separate nested functions. |
| AP36 — String concatenation in loops | AP14 | Opt-in | Require repeated accumulation inside a loop with string evidence. Skip numeric addition, one-off expressions and separate callbacks. |
| AP37 — Excessive loop nesting | AP15 | Opt-in | Count only loops in the same function. Three levels pass and four trigger. Intervening conditionals do not increase loop depth. |
| AP38 — Unbounded recursion | AP14 | Advisory | Resolve a direct self-call with no identifiable exit path. Skip guarded termination, ambiguous names, mutual recursion and separate callbacks. Describe the visible risk without claiming nontermination. |

### Integration and release checks

| Task | Requires | Crates | Acceptance |
| --- | --- | --- | --- |
| AP39 — Registry and reports | AP14–AP38 | core, analysis, CLI | Verify 25 distinct new IDs, five warnings, five advisories and fifteen opt-in rules. Test overrides, invalid values, help, deterministic ordering and complexity-only isolation. Check the four reused rules and existing unwrap rule without duplicate reports. |
| AP40 — CI and baselines | AP39 | analysis, CLI | Compare Git revisions with the same policy. Test promotions, measured regressions, incomplete scans, compatible older snapshots when new settings are off, and explicit rejection of mismatched policies. Preserve the original fixture. |
| AP41 — Documentation and verification | AP40 | all crates and docs | Update the development plan, rule catalog, reporting and migration docs, CLI examples and README. Verify links, task IDs, example commands, full workspace checks and the final diff. Report local and hosted results separately. |

## CS C# parsing and analysis

See [decision 017](decisions/017-CSharp.md). Each task includes package tests and the workspace checks above. Pair each case with a near miss and recovery or boundary evidence.

### 1. Parse C# safely

| Task | Requires | Scope | Test first and acceptance |
| --- | --- | --- | --- |
| CS1 — Record the C# contract | AP41 | Docs | Check the language limits in decision 016, the existing rule registry and the CLI snapshot fixture. Reserve CS1–CS28 in the repository plan and add a decision record for the agreed scope. Map every built-in rule to supported, shared with C# limits, or inapplicable with a reason. Cover the five C# categories and preserve existing rule IDs. Verify the task links and boundaries. No behavior changes. |
| CS2 — Load the grammar | CS1 | Parser, Analysis | Parse a minimal class with a Unicode name from `.cs`. Verify a similar `.csx` path remains unsupported. Evaluate [tree-sitter-c-sharp](https://docs.rs/tree-sitter-c-sharp/0.25.1/tree_sitter_c_sharp/) against the workspace runtime and review licensing, maintenance and build steps. A real parser load and parse pass on the selected dependency. Review Cargo.lock and metadata. Dispatch C# explicitly and prevent fallback to TS, TSX or Rust in downstream paths. Keep unfinished scan paths visibly unsupported. |
| CS3 — Preserve recovery and coverage | CS2 | Core, Parser | Parse a damaged method next to a valid sibling, invalid UTF-8 and a valid file with multibyte characters and CRLF. Return checked byte spans. Syntax recovery marks incomplete coverage and retains trustworthy neighbors. Decoding failure yields failed coverage and no facts. Diagnostics contain no source excerpts. |
| CS4 — Extract declarations and scopes | CS3 | Core, Parser | Compare block and file-scoped namespaces, nested and partial types, generic records, interfaces, structs, enums, fields and properties. Include a declaration inside damaged syntax. Keep names, kind, arity, scope and source locations distinct. Capture aliases, global and static imports and explicit type uses as evidence. A namespace import alone cannot establish a dependency. |
| CS5 — Separate executable bodies | CS4 | Parser | Test constructors, methods, operators, expression bodies, explicit accessors, local functions, anonymous delegates, lambdas and top-level statements alongside bodyless signatures. Each executable body has a clear owner and span. Nested decisions stay with their own callable. Treat top-level executable statements as one file-local entry point. Skip implicit or bodyless members and avoid counting initializers twice. |

### 2. Measure code and preserve identity

| Task | Requires | Scope | Test first and acceptance |
| --- | --- | --- | --- |
| CS6 — Bind names and distinguish overloads | CS5 | Analysis | Move two overloaded methods down several lines and reorder them. Add a local hiding a field and a second partial declaration. Stable identities use containing types and signature evidence for C# overloads. Line shifts and reordering preserve matches. Keep ambiguous bindings unresolved. Existing Rust, TS and TSX fingerprints stay unchanged. |
| CS7 — Classify generated source | CS6 | Parser, Analysis | Pair `Form.cs` with `Form.Designer.cs`. Compare the [generated suffixes and leading comment](specifications/Reporting.md#discovery-limits) against ordinary code containing the same marker inside a string. Retain declarations, references and input diagnostics for generated files. Suppress findings originating there and exclude them from copy matching. A user exclusion still removes the file completely. Keep generated input distinct from `ScanInput::Excluded`. |
| CS8 — Score control flow | CS5 | Parser, Analysis | Hand-score `if (a && b) { if (c) Work(); }` inside a method. Add switch statements and expressions, fallback arms, guards, loops, filtered catches, ternaries, lambdas and null operators. The nested example scores 4 cyclomatic, 4 cognitive, 2 nesting and 1 logical operator. Count decisions once, skip fallback arms and separate nested callables. Document C# mappings without changing existing language scores. |
| CS9 — Measure maintainability and limits | CS7, CS8 | Parser, Analysis | Test known token counts, multiline strings, comments, parameters and code lines. Compare exact maxima with the first score above each. Include a damaged sibling. Check all six callable limits, Halstead measures and maintainability against hand calculations. Respect unavailable values and partial coverage. Complexity-only defaults report 11 and 16, while 10 and 15 pass. Overrides and disabled rules still work. |

### 3. Resolve project dependencies

| Task | Requires | Scope | Test first and acceptance |
| --- | --- | --- | --- |
| CS10 — Supply project metadata to the library | CS7 | Analysis, Core | Scan a standalone `.cs` file through the current API. Repeat through the extended `scan` input contract with a logical `.csproj` path and supplied bytes. Pass missing, duplicate and unreadable inputs. Keep the original entry point usable. Treat metadata separately from source and capture its diagnostics. Without a project, retain local checks and uniquely supported source links. No guessed project membership. |
| CS11 — Read the supported project subset | CS10 | Analysis | Use two [SDK projects](https://learn.microsoft.com/en-us/dotnet/core/project-sdk/overview#default-includes-and-excludes) with default compile items, explicit include and remove paths, disabled defaults and unconditional [project references](https://learn.microsoft.com/en-us/visualstudio/msbuild/common-msbuild-project-items#projectreference). Add conditions, build-only references, malformed XML and escaping paths. Resolve literal paths within the supplied root using either separator. Never run MSBuild, load external entities, expand arbitrary imports or fetch dependencies. Bound input size and nesting. Malformed metadata affects coverage. Unsupported conditions leave affected links uncertain. |
| CS12 — Resolve type references | CS11 | Analysis | Give `Live` and `Mock` the same `Billing.Invoice` type. Make only `Live` available to `App`, then add ambiguity. Test qualification, aliases, generic arity, multiple partial declarations and reversed input order. A uniquely supported use yields one file pair with all distinct sites. Imports, project references and same-file uses alone add no edge. Missing, external and ambiguous cases remain distinguishable. An uncertain partial target cannot manufacture a cycle. |
| CS13 — Apply graph metrics and architecture rules | CS12 | Analysis | Exercise a confirmed two-file cycle, a forbidden path pair, duplicate uses and a dependency on a generated declaration. Change an edge to an unresolved reference. Check fan-in, fan-out, coupling, depth and cycle membership. Only confirmed edges can trigger findings. Keep generated dependency evidence and suppress findings anchored in generated files. No speculative or duplicate violations. |
| CS14 — Discover project inputs in both revisions | CS11 | CLI | Use paired local and Git fixtures with `--include '**/*.cs'`, ignored directories, explicit exclusions, links, oversize metadata, standalone files and Rust `src/bin`. Test discovery separately before switching the public scan command. Select `.cs` and relevant `.csproj` metadata consistently. Honor explicit exclusions, root and byte limits. Skip project C# build outputs without globally ignoring `bin`. Read Git blobs for that revision without checking out files. |

### 4. Protect comparisons and extend shared rules

| Task | Requires | Scope | Test first and acceptance |
| --- | --- | --- | --- |
| CS15 — Protect legacy snapshots | CS9, CS13, CS14 | Analysis, CLI | Compare the original pre-registry fixture with and without selected C# inputs. Exercise a clean C# file, a generated file, a first C# addition, all C# rules off, complexity-only mode and removal of the last C# file. Record C# capability and relevant settings in the checksummed snapshot policy for selected C# inputs. Reject unmarked baselines when C# is selected with `incompatible_snapshot` and exit 3. Never rewrite during comparison. When the last C# input disappears, compare against the marked baseline using its C# capability to validate settings. Preserve the historical fixture byte for byte and keep checks on other policy mismatches. |
| CS16 — Apply shared flow and state rules | CS15 | Parser, Analysis | Exercise unreachable statements, empty and redundant branches, self-assignment, unused bindings, parameters, mutable static state and recursion. Pair each with an intentional counterexample. Use the CS1 applicability list. Preserve opt-in behavior for shadowing, overwrites, Boolean flags, nested ternaries, unnecessary else and similar checks. Skip uncertain branches, implicit entry points and members that may be referenced from another partial definition. |
| CS17 — Apply remaining shared checks | CS16 | Parser, Analysis, CLI | Check the applicable class and member limits, repeated literals, sensitive assignments, loop patterns and optional maxima. Include threshold boundaries, unrelated calls and a synthetic sensitive marker. Cover every remaining applicable shared rule outside CS18–CS20. Preserve defaults and overrides. Never include the marker in output, diagnostics or snapshots. Unsupported language-specific rules remain silent. Reconcile the registry with the applicability list. |
| CS18 — Detect C# duplication | CS15 | Parser, Analysis | Compare two handwritten blocks differing only in local names, then change a literal or call target. Add a generated copy and equivalent-looking TypeScript. Test the configured minimum and its lower neighbor. Opt-in duplication finds C# peers only, with stable locations in either input order. Generated code cannot create a copy finding. Respect token budgets and incomplete coverage. Standard and complexity-only scans retain their existing behavior. |

### 5. Add C# rules

| Task | Requires | Scope | Test first and acceptance |
| --- | --- | --- | --- |
| CS19 — Check exception handling | CS16 | Core, Parser, Analysis, CLI | Compare rethrowing the original caught binding with a bare rethrow, wrapping, reassignment and nested handlers. Exercise empty catches, filtered catches and throws inside `finally`. Warn only on a confirmed direct rethrow of the original binding. Reuse the empty-handler review, optional catch-all rule and escaping-throw warning. Exclude filtered or narrowed catches from catch-all and locally handled throws from escaping throws. Avoid duplicate findings. |
| CS20 — Check async code | CS16 | Core, Parser, Analysis, CLI | Compare an ordinary `async void` method with an event handler. Exercise known task `.Result` and `.Wait()` calls, `Thread.Sleep`, awaited code, nested callbacks and unrelated members with matching names. Report eligible async methods for review. Reuse the shared blocking-async review when evidence identifies the blocking operation. Exclude event handlers and required signatures where recognizable. Avoid guesses based only on member spelling. |
| CS21 — Check resource lifetimes | CS16 | Core, Parser, Analysis, CLI | Return a known file stream directly from `using` or `await using`. Compare returning data read from it. Test a local stream with no cleanup against disposal, ownership transfer and ambiguous escape. Warn on direct return of a known resource that will be disposed. The separate missing-disposal review is opt-in. Suppress it on unknown ownership, aliases, cleanup or transfer. |
| CS22 — Check null handling | CS16 | Core, Parser, Analysis, CLI | Dereference a known nullable string immediately inside its `is null` branch. Contrast reassignment and conditional access. Compare `(user?.Name).Length` with `(user?.Name)?.Length`. Warn on a proven null dereference. Review a broken conditional access chain when applicable. Skip uncertain control flow, reassigned bindings, unsupported member kinds and duplicate reports. |
| CS23 — Check shared locks and HTTP clients | CS16 | Core, Parser, Analysis, CLI | Compare `lock(this)`, a type object and a string literal with a private lock. Compare a new parameterless `HttpClient` inside a loop with factory calls, reused clients and an unrelated class. Review shared lock targets by default. Repeated construction of a known HTTP client is opt-in. Each rule has its own ID and toggle. Neither enters a complexity-only report. |

### 6. Integrate, verify and document

| Task | Requires | Scope | Test first and acceptance |
| --- | --- | --- | --- |
| CS24 — Audit rule and report parity | CS17, CS18, CS19, CS20, CS21, CS22, CS23 | Core, Analysis, CLI | Generate a mixed library report. Check every new rule with default, disabled, promoted and demoted settings. Pass invalid and duplicate settings. Run the historical snapshot test with new defaults active. Stable IDs, primary spans, severity, confidence, evidence and actionable messages agree across report consumers. Overrides cannot enable disabled rules. No Rust, TS or React checks leak into C#. Validate every CS1 mapping. |
| CS25 — Enable C# in normal scans | CS24 | CLI, Analysis | Run compiled scans on a mixed tree with a designer file, project references, standalone source, damaged syntax and a Rust binary. Compare local text, JSON, library output, includes, exclusions and `--complexity-only`. Enable automatic discovery for local and Git inputs together. Verify Unicode positions, deterministic file grouping, help, verdicts, blockers and diagnostics. Only cyclomatic and cognitive violations appear in complexity-only mode. Generated files supply context without quality findings. |
| CS26 — Exercise gates and migration end to end | CS25 | CLI, Analysis | Change only a project reference across two Git commits. Then move an overload, increase a score and promote a review. Test advisory, strict, regression and ratcheting modes, legacy and refreshed snapshots, and incomplete coverage. Rescan each Git revision with its own inputs and one policy. Verify added, removed and unchanged findings and exact exit codes for success, failure, invalid input and incomplete comparisons. A failed comparison leaves the gate unevaluated. Only explicit generation writes a snapshot. Preserve the checkout, index and old baseline on failure. |
| CS27 — Stress mixed and incomplete inputs | CS26 | All crates | Repeat scans under input permutations. Include malformed C#, ambiguous project ownership, unsupported conditions, oversized input, generated-only files, duplicate paths, deeply nested syntax and out-of-root references. No panic, external resolution, source leakage or false clean result. Preserve diagnostics, stable ordering and coverage limits. Compare Rust-only, TS-only and TSX-only fixtures with their prior outputs. Confirm C# scans work without a .NET SDK. |
| CS28 — Publish the verified contracts in the repository | CS27 | All crates, Docs | Check every documented example against the compiled CLI. Reconcile the rule list and IDs with the registry, the development plan and the acceptance tests. Update README, architecture decisions, syntax and metrics specifications, rule catalog, reporting, migration guidance and test strategy. Check links, review the full diff and record local verification separately from any hosted CI. Leave release and merge actions separate. |

## PY — Python parsing and analysis

Build on CS28. Keep the existing crate boundaries, language defaults and source-free reports. Use observable failing fixtures for each behavior, then run the workspace checks in [Testing-Strategy.md](Testing-Strategy.md).

| Task | Requires | Scope and acceptance |
| --- | --- | --- |
| PY1 — Parse Python | CS28 | Parser, analysis. Load the Python grammar for source and stub files. Check Unicode, unsupported inputs, malformed syntax and intact siblings. Extract scopes, decorators, methods, calls, bindings and imports. |
| PY2 — Measure Python | PY1 | Parser, analysis. Hand-score Boolean conditions, loops, comprehensions, match guards and nested callables. Check parameter counts, token metrics and independent duplication groups. |
| PY3 — Resolve modules | PY1 | Analysis. Test packages, relative imports, aliases, source roots, ambiguous names and project isolation with supplied pyproject.toml files. Keep malformed metadata visible. Never execute Python or project configuration. |
| PY4 — Evaluate rules | PY2 | Core, parser, analysis. Exercise shared checks and Python-specific warnings, reviews and opt-ins with counterexamples and recovery. Retain generated and stub context without findings. |
| PY5 — Integrate scans | PY3, PY4 | CLI. Match local and Git selection, help, report tags and overrides. Check legacy, mixed and refreshed snapshots, complexity-only mode and exact gate exit codes. |
| PY6 — Verify and document | PY5 | All crates, docs. Check registry, dependency direction, workspace tests, deterministic CLI behavior without Python on PATH, documentation and links. |

## JS — JavaScript and JSX

Extend the TypeScript and TSX paths after PY6. Keep the existing policy defaults, grammar boundaries and deterministic reports.

| Task | Requires | Scope and acceptance |
| --- | --- | --- |
| JS1 — Parse JavaScript | PY6 | Parser, analysis. Load the JavaScript grammar for .js, .jsx, .mjs and .cjs. Check Unicode, malformed syntax, functions, parameter bindings, classes, JSX and React evidence. |
| JS2 — Reuse analysis | JS1 | Parser, analysis. Compare hand-scored metrics, shared checks and duplication with TypeScript. Isolate type-specific rules. Check static ES modules, literal CommonJS requires, shadowing and ambiguous mixed-language paths. |
| JS3 — Integrate scans | JS2 | CLI. Check discovery, exclusions and JSON tags in local and Git scans. Test strict gates, complexity-only mode and snapshot migration with and without JavaScript. |
| JS4 — Verify contracts | JS3 | All crates, docs. Run the workspace checks, verify examples, dependency direction, links and mixed-language regressions. |

## GO — Go parsing and analysis

Follow [decision 020](decisions/020-Go.md). Keep inputs static and never run project code.

| Task | Requires | Scope and acceptance |
| --- | --- | --- |
| GO1 — Parse and measure | JS4 | Parser and analysis. Check package, type, import and binding spans, functions, receivers, grouped parameters, nested literals, loops, switch and select cases, recovery and Unicode. |
| GO2 — Resolve packages | GO1 | Analysis. Use supplied go.mod files and directory packages. Test multi-file targets, test sources, nested module isolation, missing imports, malformed metadata and stable order. |
| GO3 — Evaluate rules | GO1 | Core, parser and analysis. Check Go warnings, reviews and opt-ins, shared rules, duplication, generated context, counterexamples and damaged bodies. |
| GO4 — Integrate and verify | GO2, GO3 | CLI and docs. Test selection, Git revisions, gates, JSON, snapshot migration and complexity-only mode. Run workspace checks and CLI examples without Go on PATH. |
