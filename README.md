# Symplex

Symplex is a Rust project for exploring symbols, measuring complexity, and identifying code quality issues with Tree-sitter. The planned engine will serve developers, coding agents, CI, and Rust applications.

**Current status — shared contracts (A1–A3).** [symplex-core](crates/symplex-core/src/lib.rs) provides checked UTF-8 spans, logical paths, display positions, diagnostics, and coverage. The CLI reports its version. All other invocations, including `scan .`, print a diagnostic to stderr and exit with code 2.

## Build and check

Use stable Rust with edition 2024 support, Cargo, rustfmt, and Clippy. If you manage Rust with rustup, install the components with `rustup component add rustfmt clippy`. Run from the repository root.

```sh
cargo build --workspace --locked
cargo run --locked -p symplex-cli -- --version
cargo test --workspace --locked
```

The version command prints `symplex 0.1.0`. See the [test guide](docs/Testing-Strategy.md) for the full CI checks.

## Start contributing

Read [AGENTS.md](AGENTS.md) and the [development plan](docs/Development-Plan.md). The next planned task is **B1**, parsing a Rust source buffer. A typical assignment is “Implement only B1 from the development plan, run its checks, and report the evidence.”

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
