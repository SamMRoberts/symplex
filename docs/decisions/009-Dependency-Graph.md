# 009 — Explicit repository dependency graph

**Accepted for [F1–F3](../Development-Plan.md#f-dependency-graph-and-architecture).** Callers need to inspect file relationships and evaluate architecture policies without building the scanned project or reading ambient configuration.

Add [`symplex_analysis::dependency_graph`](../../crates/symplex-analysis/src/graph.rs) over pairs of logical paths and borrowed bytes. The supplied paths are the entire lookup table. Parse each input once. Reuse static declarations, imports, re-exports and Rust tokens while the source is available. Keep only paths, byte ranges and typed outcomes in the graph. A failed file still has a node and coverage record. An unresolved link stays outside the confirmed graph.

Build one directed edge per importer and target. Retain every distinct source site so duplicate statements can be reviewed without inflating coupling. Use iterative strongly connected component traversal and compute depth in reverse component order. [Graph version 1](../specifications/Metrics.md#repository-graph) starts an independent comparison series. It leaves callable and maintainability conventions unchanged. Changes to resolution or graph scoring require a graph version and baseline compatibility review.

[`DependencyGraph::check_architecture`](../../crates/symplex-analysis/src/graph/architecture.rs) accepts explicit policy after measurement, so callers can check several policies without another parse. Analysis owns the architecture IDs and edge evidence and uses the existing core severity, confidence and source locations. This preserves the local rule contract and the crate dependency direction. Combining results, reading configuration and making gate decisions remain later tasks.
