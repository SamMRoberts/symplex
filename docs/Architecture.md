# Symplex architecture

The [workspace](../Cargo.toml) builds the shared core contracts, a single-input parser, a multi-file analysis library and a scanning CLI for local and CI use. The parser depends on core, the Tree-sitter runtime and the Rust, Go, Python, C#, JavaScript and TypeScript grammar crates. Analysis depends on core and parser. It associates local bindings, identifies React relationships, calculates [versioned metrics](specifications/Metrics.md) and evaluates [local rules](specifications/Rules.md). It also resolves [repository dependencies](specifications/Metrics.md#repository-graph) over an explicit path table and evaluates [architecture policies](specifications/Rules.md#architecture-checks). The optional [duplication index](decisions/015-Anti-Pattern-Detection.md) lives in analysis and is scoped to one scan. The CLI depends on analysis and renders the [same report](specifications/Reporting.md#shared-result) available to Rust callers.

The [additional local checks](decisions/016-Additional-Local-Rules.md) use the same parse, registry, report and gate contracts.

[C# analysis](decisions/017-CSharp.md) receives project bytes as explicit inputs. The CLI reads files and Git blobs. Analysis reads bounded XML, indexes declarations and resolves type relationships after seeing every input. No project code or build logic runs.

[Python analysis](decisions/018-Python.md) uses the nearest supplied `pyproject.toml` to scope module lookup. The parser supplies import spans. Analysis resolves them against the explicit path table.

[Go analysis](decisions/020-Go.md) maps imports to package directories under the nearest supplied `go.mod`. Go and Python share metadata coverage and project boundary handling.

## Ownership

| Package | Owns | Permitted direct workspace dependencies |
| --- | --- | --- |
| [symplex-core](../crates/symplex-core/src/lib.rs) | Shared value types, spans, diagnostics, and result contracts | None |
| [symplex-parser](../crates/symplex-parser/src/lib.rs) | Grammars, language dispatch, queries, syntax recovery, extraction of source facts | core |
| [symplex-analysis](../crates/symplex-analysis/src/lib.rs) | Embeddable engine, graph construction, measurements, findings, comparisons | parser, core |
| [symplex-cli](../crates/symplex-cli/src/main.rs) | Arguments, configuration files, source discovery, Git and snapshot I/O, rendering, process status | analysis |

Add each dependency when its first consumer lands. The analysis library exposes the shared types its callers need. A CLI caller and a Rust caller use the same analysis entry point. Keep process exit, terminal output, working-directory discovery, and Git commands outside the libraries.

## From source to a report

```text
Rust caller ──────────────┐
                          ▼
CLI → inputs + policy → analysis → parser → language-specific syntax
                          ▲          │
                          └── facts ─┘
                          │
                          ▼
              results + coverage + diagnostics
                      │              │
                  Rust caller    CLI → text or JSON → developer, agent, CI
```

1. A caller supplies a logical path, source bytes, and explicit settings. The engine owns the scan lifetime. Group records by repository-relative path.
2. The parser selects a grammar per file. Extract syntax facts from one tree and release the tree once consumers have the needed facts. Keep Tree-sitter node handles inside the parser.
3. Analysis uses local facts to compute measurements and run local rules. Build repository-wide relationships only from supported evidence. Retain compact facts for cross-file work.
4. Return ordered results with coverage and diagnostics. For [quality gates](specifications/Quality-Gates.md), the CLI supplies a validated snapshot or scans an immutable Git revision under the current policy. Analysis matches individual findings and evaluates the gate in memory. The CLI selects a renderer and exit code.

For example, a TSX component calls an imported `useState` inside an `if`. The parser records the import, call span, and conditional context. Analysis identifies the hook binding. The E4 rule uses the binding and branch to return a structured finding. An unresolved state binding yields a rule diagnostic. The renderers keep this diagnostic separate from findings and input failures.

## Failure boundaries

- Treat repository paths, contents, configuration, and Git references as untrusted input. Never run scanned code or load repository plugins. Use bounded file reads and record skipped inputs.
- A recoverable syntax error belongs to the affected file. Preserve usable facts and mark coverage incomplete. Propagate a failed grammar or query initialization as a diagnostic. An empty result alone cannot establish success.
- Keep state scoped to a scan. A second scan must not inherit findings or paths from the first. Sort after aggregation so execution order cannot change a report.
- Separate a missing dependency edge from a proven absence of dependencies. Report coverage with graph results. See [quality gates](specifications/Quality-Gates.md) for the decision rules.

## Decision records

- [001 — One engine across four crates](decisions/001-Workspace.md)
- [002 — Structural analysis with Tree-sitter](decisions/002-Structural-Analysis.md)
- [003 — Ratcheting with two baseline sources](decisions/003-Quality-Gates.md)
- [004 — Source locations and input coverage](decisions/004-Shared-Contracts.md)
- [005 — Single-input parser results](decisions/005-Parser-Results.md)
- [006 — Single-input symbol analysis](decisions/006-Symbol-Analysis.md)
- [007 — Versioned single-input metrics](decisions/007-Measurements.md)
- [008 — Single-input local checks](decisions/008-Local-Checks.md)
- [009 — Explicit repository dependency graph](decisions/009-Dependency-Graph.md)
- [010 — Local scans and agent reports](decisions/010-Local-Scans.md)
- [011 — Finding identity and baseline operations](decisions/011-Quality-Gates.md)
- [012 — Terminal reports and help](decisions/012-Terminal-Reports.md)
- [013 — Complexity-only scans](decisions/013-Complexity-Only.md)
- [014 — Built-in rule registry](decisions/014-Built-in-Rule-Registry.md)
- [018 — Python source, stubs and imports](decisions/018-Python.md)
- [019 — JavaScript and JSX](decisions/019-JavaScript.md)
- [020 — Go packages and module boundaries](decisions/020-Go.md)

When a decision changes, link the superseding record from the earlier one and update the affected tasks and specifications.
