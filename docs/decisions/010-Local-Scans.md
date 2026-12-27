# 010 — Local scans and agent reports

**Accepted for [G1–G4](../Development-Plan.md#g-library-cli-and-agent-interfaces).** Rust callers and CLI consumers need the same observations, even for a scan that could only analyze some inputs.

Expose [`scan`](../../crates/symplex-analysis/src/report.rs) in analysis. Sort logical inputs and reject duplicate identities before parsing. Feed each source's syntax facts to the [graph builder](009-Dependency-Graph.md) and [local checks](008-Local-Checks.md) in one pass through the parser. A failure produces a typed diagnostic for that path. Keep failed files in the dependency table so they cannot make an ambiguous import look unique. Omit intentional exclusions from the graph. Keep the existing single-input and graph APIs.

The CLI owns bounded reads, root-relative filters, configuration and rendering. Repository settings use JSON so configuration and agent output share one codec. A duplicate key or rule assignment within a layer is an error. Plain local scans never invoke Git, execute source, write a baseline or evaluate a gate. [Decision 011](011-Quality-Gates.md) extends this contract for requested comparisons, snapshot writes and enforcement.

Use `serde_json` with `serde_core` for duplicate-aware input and streaming record arrays. Keep schema names explicit in CLI so changes to Rust debug output or grammar types cannot silently change the wire format. The declaration tag table has cyclomatic complexity 16 because it maps all 15 variants exhaustively. One flat match lets the compiler flag missing schema decisions when a variant is added.

Use `globset` for path matching, `rustix` for descriptor-relative no-follow operations on Unix and `tempfile` for isolated tests. All offer MIT licensing. The [report contract](../specifications/Reporting.md) defines the limits, policy precedence and schema version independently of scoring versions.
