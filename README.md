# Symplex

Symplex is a Rust project for exploring symbols, measuring complexity, and identifying code quality issues with Tree-sitter. The planned engine will serve developers, coding agents, CI, and Rust applications.

**Current status — Tree-sitter integration (B1–B4).** [symplex-parser](crates/symplex-parser/src/lib.rs) parses Rust, TypeScript and TSX buffers. It returns identifier spans, diagnostics and coverage using [symplex-core](crates/symplex-core/src/lib.rs). The CLI reports its version. All other invocations, including `scan .`, print a diagnostic to stderr and exit with code 2.

## Build and check

Use current stable Rust, Cargo, rustfmt, Clippy and a C11 compiler for the Tree-sitter runtime and grammars. If you manage Rust with rustup, install the components with `rustup component add rustfmt clippy`. Run from the repository root.

```sh
cargo build --workspace --locked
cargo run --locked -p symplex-cli -- --version
cargo test --workspace --locked
```

The version command prints `symplex 0.1.0`. See the [test guide](docs/Testing-Strategy.md) for the full CI checks.

## Start contributing

Read [AGENTS.md](AGENTS.md) and the [development plan](docs/Development-Plan.md). The next planned task is **C1**, exposing Rust declarations through the library.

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
