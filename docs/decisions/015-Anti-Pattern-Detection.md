# 015 — Anti-pattern detection

**Accepted for [AP1–AP13](../Development-Plan.md#ap-anti-pattern-detection).** Extend the [registry](014-Built-in-Rule-Registry.md) with the file aggregates, independent dead-code switches and a repository stage. Continue using the existing metric and dependency checks. No metric formula, graph version or crate dependency changes.

A confirmed unreachable sequence warrants a warning. Missing references warrant review because macro expansion, reflection and other scopes can hide uses. Empty handlers and declared mutable storage can be intentional. Keep all reviews advisory unless a project explicitly promotes them. Optional rules accept paired maxima or a positive minimum. Their findings compare categorically, so a minimum can never be mistaken for a maximum violation.

Duplication requires all included inputs. The parser supplies block boundaries, binding roles and existing lexical tokens from one tree. Analysis indexes compatible token prefixes only when requested and verifies candidates before reporting. The index borrows the current input revisions and drops them after the scan. Budget exhaustion invalidates coverage and discards partial matches. See [limits and examples](../specifications/Rules.md#structural-duplication).

Preserve version 1 snapshots under [equivalent settings](../specifications/Quality-Gates.md#upgrading-an-existing-baseline). Serialize disabled additions by omission in snapshots only. Keep every original key. Reports still include the complete policy.

Rust callers using exhaustive matches must handle new rule, setting, category, diagnostic and evidence variants. Policy literals need the new fields or struct update syntax with a default. Local evidence now owns repeated locations and implements Clone without Copy. Borrow evidence when matching it. Consumers of JSON v1 should accept the new evidence kinds and object settings.

## Complexity review

The optional complexity-only gate counts each arm of an exhaustive match as a decision. The rule ID mapping scores 17, JSON evidence rendering scores 15 and diagnostic descriptions score 13. These flat mappings keep every variant visible and compiler-checked. The rule ID mapping exceeds the engineering review threshold because 16 local IDs each need a stable external spelling. Keeping the match exhaustive avoids missing entries, positional coupling and fallback IDs. The complexity gate continues to report these scores.
