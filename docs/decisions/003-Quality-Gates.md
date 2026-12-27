# 003 — Ratcheting with two baseline sources

**Accepted and implemented in [011](011-Quality-Gates.md).** Existing repositories may already exceed thresholds. A total finding count can hide a new violation when an unrelated one disappears.

Compare individual findings against a Git revision or reviewed snapshot. Default to advisory locally and ratcheting in CI. Pull requests use the target branch by default. A complete Git comparison costs a second scan but follows merged improvements. Snapshots work without Git history and need deliberate refreshes to retain progress.

A failed comparison must be visible. CI fails when required coverage is missing. Local users keep useful partial results with warnings. The [quality gate contract](../specifications/Quality-Gates.md) defines examples and exit statuses.
