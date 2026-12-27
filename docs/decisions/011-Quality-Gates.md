# 011 — Finding identity and baseline operations

**Accepted for [H1–H4](../Development-Plan.md#h-baselines-and-quality-gates).** This implements [003](003-Quality-Gates.md) and extends the [local scan contract](010-Local-Scans.md). Keep a plain local scan advisory and unevaluated. Requested enforcement and CI reuse the same report and pure [comparison engine](../../crates/symplex-analysis/src/gates.rs).

Compute a digest of [scope and evidence](../../crates/symplex-analysis/src/identity.rs) while the original bytes are available. Match on path, rule and digest. This keeps coordinates and message changes out of identity and source excerpts out of snapshots. A detached local finding lacks the source context for comparison. Repeated indistinguishable evidence that overlaps both revisions makes comparison incomplete. A guess by position could hide a regression.

Use RustCrypto’s MIT or Apache-2.0 licensed `sha2` with default features disabled for stable digests and snapshot checksums. The locked dependency chain uses CPU feature detection and needs no external hashing tool. Checksums detect accidental changes. Review the snapshot and policy in version control to establish trust.

Only the CLI touches storage or starts Git. Write a bounded snapshot through a temporary file in the destination directory and rename after syncing it. Pin a Git target once, read raw blobs and run the current filters and rules on both revisions. This costs a second scan and needs local objects, but leaves the index and edits intact. Keep target diagnostics separate from current coverage. Never switch baseline sources on failure.

The [report schema](../specifications/Reporting.md) gains additive status and evidence fields. Snapshot version 1 covers the fingerprint convention and storage format. Change it if matching semantics change. Measurement and graph versions stay independent. The [gate contract](../specifications/Quality-Gates.md) defines failure precedence and CI defaults.
