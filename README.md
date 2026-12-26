# Symplex

Symplex is a Rust project for exploring symbols, measuring complexity, and identifying code quality issues with Tree-sitter. The planned engine will serve developers, coding agents, CI, and Rust applications.

**Current status — Dependency graph and architecture (F1–F3).** Use [`dependency_graph`](crates/symplex-analysis/src/graph.rs) with logical paths and source buffers to inspect [internal dependencies, coupling, cycles and depth](docs/specifications/Metrics.md#repository-graph). Apply [architecture rules](docs/specifications/Rules.md#architecture-checks) with `graph.check_architecture(&policy)`. Check input coverage and unresolved links before interpreting missing edges.

For a single Rust, TypeScript or TSX buffer, [symplex-analysis](crates/symplex-analysis/src/lib.rs) offers `analyze` for [symbols and relationships](docs/specifications/Symbols.md#extracted-records), `analyze_with_metrics` for [measurements](docs/specifications/Metrics.md), or `check` for both plus [local findings](docs/specifications/Rules.md). All three preserve input coverage and diagnostics.

`RuleOptions::default()` checks Rust `.unwrap()` calls and placeholder bodies, TypeScript `any` annotations and conditional React `useState` calls. Set individual callable limits to enable metric warnings. See the [executable example](crates/symplex-analysis/src/rules.rs).

The CLI reports its version. All other invocations, including `scan .`, print a diagnostic to stderr and exit with code 2.

## Build and check

Use current stable Rust, Cargo, rustfmt, Clippy and a C11 compiler for the Tree-sitter runtime and grammars. If you manage Rust with rustup, install the components with `rustup component add rustfmt clippy`. Run from the repository root.

```sh
cargo build --workspace --locked
cargo run --locked -p symplex-cli -- --version
cargo test --workspace --locked
```

The version command prints `symplex 0.1.0`. See the [test guide](docs/Testing-Strategy.md) for the full CI checks.

## Start contributing

Read [AGENTS.md](AGENTS.md) and the [development plan](docs/Development-Plan.md). The next planned task is **G1**, assembling the library report.

| Document | Use it to |
| --- | --- |
| [Architecture](docs/Architecture.md) | Locate responsibilities, dependencies, and design decisions |
| [Engineering standards](docs/Engineering-Standards.md) | Review Rust changes and apply complexity guidelines |
| [Symbols](docs/specifications/Symbols.md) | Understand parsing, locations, React, and uncertain references |
| [Metrics](docs/specifications/Metrics.md) | Compare counting rules and worked examples |
| [Rules](docs/specifications/Rules.md) | Configure local and architecture checks |
| [Reports and configuration](docs/specifications/Reporting.md) | Plan shared results and machine-readable output |
| [Quality gates](docs/specifications/Quality-Gates.md) | Evaluate regressions, missing coverage, and exit codes |

Licensed under the [MIT License](LICENSE).
