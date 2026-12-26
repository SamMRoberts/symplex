# Symplex

Symplex is a Rust project for exploring symbols, measuring complexity, and identifying code quality issues with Tree-sitter. The planned engine will serve developers, coding agents, CI, and Rust applications.

**Current status — Symbol extraction and structural relationships (C1–C4).** [symplex-analysis](crates/symplex-analysis/src/lib.rs) analyzes a Rust, TypeScript or TSX buffer. It returns declarations, references, calls, imports, exports, JSX uses and hook evidence alongside coverage and diagnostics. See the [symbol contracts](docs/specifications/Symbols.md#extracted-records) for scope and recovery limits.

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

Read [AGENTS.md](AGENTS.md) and the [development plan](docs/Development-Plan.md). The next planned task is **D1**, measuring callable shape.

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
