# 013 — Complexity-only scans

**Accepted.** Setting complexity limits alone leaves other checks active. Developers need a single invocation that isolates complexity violations, including in CI.

The CLI resolves [`--complexity-only`](../specifications/Reporting.md#complexity-only-scans) into the existing scan policy before analysis. Apply the two default limits before project and command-line overrides so an explicit `off` survives. Restrict the validated policy to those two rules so reports, comparisons and gates agree.

When syntax checks are disabled, analysis skips collecting their evidence. Keep shared measurements and graph data for the existing JSON contract. Snapshot compatibility follows the effective policy under [decision 011](011-Quality-Gates.md).
