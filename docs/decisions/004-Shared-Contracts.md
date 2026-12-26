# 004 — Source locations and input coverage

**Accepted for [A1–A3](../Development-Plan.md#a-shared-contracts).** Consumers need locations and failure context after releasing the source buffer. Keeping source snippets in errors would also expose scanned text.

Store checked byte offsets and repository-relative names in core. Recheck offsets when using a supplied buffer and derive display positions on demand. The caller must supply the matching revision. This keeps records independent of the parser and avoids storing a second coordinate system that could go stale.

Group diagnostics under one explicit outcome per logical path. A file-level failure can then identify its input without inventing a span. Reject duplicate outcomes so aggregation order cannot hide a failure. Keep codes typed and omit free-form messages. Renderers can supply wording later.

See [source locations](../specifications/Symbols.md#source-locations) and [input coverage](../specifications/Reporting.md#input-coverage) for the boundary and ordering rules.
