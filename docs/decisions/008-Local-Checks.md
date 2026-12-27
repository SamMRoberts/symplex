# 008 — Single-input local checks

**Accepted for [E1–E5](../Development-Plan.md#e-local-anti-pattern-checks).** Library callers need actionable, ordered findings with the measurements and coverage that support them.

Add `symplex_analysis::check(LogicalPath, &[u8], &RuleOptions) -> Result<CheckedAnalysis, ParseError>`. Keep [existing measured analysis](007-Measurements.md) and symbol entry points available. The parser's `extract_for_checks` augments the same traversal with Rust test context, empty method calls, single-macro bodies and TypeScript annotation spans. All syntax handles stay in the parser. Core owns stable IDs, findings and evidence. Analysis selects rules, evaluates the evidence and re-exports the contracts.

Enable local syntax checks by default and let the caller opt into each inclusive callable maximum. This keeps repository engineering targets independent of product policy. Reuse version 1 scores without changing baseline semantics. Return [rule diagnostics](../specifications/Rules.md#rule-contract) for unresolved state bindings separately so uncertainty remains visible without changing parse coverage. Heuristic findings request review. Configuration files, cross-file checks and enforcement stay with their assigned milestones.
