# Symplex

Symplex is a Rust project for exploring symbols, measuring complexity, and identifying code quality issues with Tree-sitter. The planned engine will serve developers, coding agents, CI, and Rust applications.

**Current status — Complexity and maintainability (D1–D5).** [symplex-analysis](crates/symplex-analysis/src/lib.rs) analyzes a Rust, TypeScript or TSX buffer. Use `analyze` for [symbols and relationships](docs/specifications/Symbols.md#extracted-records) or `analyze_with_metrics` to also measure callable shape, complexity, Halstead counts, code and comment lines, and maintainability. Both return coverage and diagnostics. See the [measurement conventions](docs/specifications/Metrics.md) for examples and limits.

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

Read [AGENTS.md](AGENTS.md) and the [development plan](docs/Development-Plan.md). The next planned task is **E1**, reporting threshold findings.

| Document | Use it to |
| --- | --- |
| [Architecture](docs/Architecture.md) | Locate responsibilities, dependencies, and design decisions |
| [Engineering standards](docs/Engineering-Standards.md) | Review Rust changes and apply complexity guidelines |
| [Symbols](docs/specifications/Symbols.md) | Understand parsing, locations, React, and uncertain references |
| [Metrics](docs/specifications/Metrics.md) | Compare counting rules and worked examples |
| [Rules](docs/specifications/Rules.md) | Design findings and counterexamples |
| [Reports and configuration](docs/specifications/Reporting.md) | Plan shared results and machine-readable output |
| [Quality gates](docs/specifications/Quality-Gates.md) | Evaluate regressions, missing coverage, and exit codes |

Licensed under the [MIT License](LICENSE).
