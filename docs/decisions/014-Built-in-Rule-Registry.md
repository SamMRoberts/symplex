# 014 — Built-in rule registry

**Accepted for [RF1–RF8](../Development-Plan.md#rf-built-in-rule-framework).** A new rule used to require coordinated edits to analysis dispatch, CLI lookup and JSON policy rendering. A missed edit could leave a working library check unavailable to the CLI.

Keep one explicit [registry](../../crates/symplex-analysis/src/rules/registry.rs) in analysis. The shared `Rule` trait exposes identity, category, metadata and typed policy access. Concrete descriptors pair each rule with a function that consumes file facts, a callable measurement or the dependency graph. This keeps evaluation at the stage where its inputs are available. New built-ins require a rebuild. [Decision 015](015-Anti-Pattern-Detection.md) adds repository-wide duplication and aggregate settings.

The CLI owns parsing and rendering. It looks up settings and snapshot IDs through analysis. Existing policy fields, stable ID types, evidence, ordering and [baseline semantics](011-Quality-Gates.md) remain in place. See the [authoring guide](../specifications/Rules.md#adding-a-built-in-rule) for changes that require a compatibility review.
