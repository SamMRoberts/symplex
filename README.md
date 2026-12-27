# Symplex

Symplex uses Tree-sitter to explore Rust, TypeScript and TSX symbols, measure complexity and identify code quality issues. Local scans work through a Rust library or the CLI.

## Scan a directory

From the workspace root, run either example.

```sh
cargo run --locked -p symplex-cli -- scan crates/symplex-cli/src
cargo run --locked -p symplex-cli -- scan . --exclude '**/fixtures' --format json
```

The first command prints findings with source coordinates and a summary. The second writes one JSON document to stdout and skips the test fixtures, some of which contain deliberate syntax errors. Check `coverage.complete` and `diagnostics` before interpreting findings. Local runs default to advisory and a usable partial result can exit successfully. See [configuration, reports and exit codes](docs/specifications/Reporting.md).

## Check for regressions

Use strict mode to block every configured warning. To block only new or worsening violations, compare the working tree with a local Git commit.

```sh
cargo run --locked -p symplex-cli -- scan crates/symplex-cli/src --local --mode strict
cargo run --locked -p symplex-cli -- scan crates/symplex-cli/src --ci --git HEAD --format json
```

For a project without Git history, run `symplex scan . --write-baseline review.json` after a complete scan and review the snapshot. Compare later changes with `symplex scan . --ci --baseline review.json`. CI defaults to ratcheting and requires complete coverage. See [quality gates](docs/specifications/Quality-Gates.md) for pull request defaults, overrides and failure statuses.

## Embed the engine

Pass logical paths, source bytes and a `ScanPolicy` to [`symplex_analysis::scan`](crates/symplex-analysis/src/report.rs). The returned `Report` includes measured files, graph, findings, diagnostics and coverage. The CLI uses this same entry point. Use [`Report::compare`](crates/symplex-analysis/src/gates.rs) with a prior report and a `GateMode` to evaluate changes without I/O.

Use [`dependency_graph`](crates/symplex-analysis/src/graph.rs) with logical paths and source buffers to inspect [internal dependencies, coupling, cycles and depth](docs/specifications/Metrics.md#repository-graph). Apply [architecture rules](docs/specifications/Rules.md#architecture-checks) with `graph.check_architecture(&policy)`. Check input coverage and unresolved links before interpreting missing edges.

For a single Rust, TypeScript or TSX buffer, [symplex-analysis](crates/symplex-analysis/src/lib.rs) offers `analyze` for [symbols and relationships](docs/specifications/Symbols.md#extracted-records), `analyze_with_metrics` for [measurements](docs/specifications/Metrics.md), or `check` for both plus [local findings](docs/specifications/Rules.md). All three preserve input coverage and diagnostics.

`RuleOptions::default()` checks Rust `.unwrap()` calls and placeholder bodies, TypeScript `any` annotations and conditional React `useState` calls. Set individual callable limits to enable metric warnings. See the [executable example](crates/symplex-analysis/src/rules.rs).

## Build and check

Use current stable Rust, Cargo, rustfmt, Clippy and a C11 compiler for the Tree-sitter runtime and grammars. If you manage Rust with rustup, install the components with `rustup component add rustfmt clippy`. Run from the repository root.

```sh
cargo build --workspace --locked
cargo run --locked -p symplex-cli -- --version
cargo test --workspace --locked
```

The version command prints `symplex 0.1.0`. See the [test guide](docs/Testing-Strategy.md) for the full CI checks.

## Package a release

To test a build, select **Actions → Release Symplex → Run workflow** on GitHub. Download the archives from the run summary. A manual run leaves releases unchanged, even when you select a tag.

Each archive contains the CLI and `LICENSE`. For example, version `0.1.0` produces these downloads.

| Platform | Archive |
| --- | --- |
| Linux x86_64 | `symplex-0.1.0-linux-x86_64.tar.gz` |
| Linux ARM64 | `symplex-0.1.0-linux-arm64.tar.gz` |
| macOS Apple Silicon | `symplex-0.1.0-macos-arm64.tar.gz` |
| macOS Intel | `symplex-0.1.0-macos-x86_64.tar.gz` |
| Windows x86_64 | `symplex-0.1.0-windows-x86_64.zip` |

To prepare a draft, push a tag matching `v` plus the Cargo version, such as `v0.1.0`, on the intended commit. The [release workflow](.github/workflows/release.yml) checks the tag and waits for all five packages to pass before creating the draft. Review the assets and release notes in **Releases**, then publish manually. See [release checks and recovery](docs/Testing-Strategy.md#release-checks-and-recovery) if a run fails.

## Start contributing

Read [AGENTS.md](AGENTS.md) and the [development plan](docs/Development-Plan.md).

| Document | Use it to |
| --- | --- |
| [Architecture](docs/Architecture.md) | Locate responsibilities, dependencies, and design decisions |
| [Engineering standards](docs/Engineering-Standards.md) | Review Rust changes and apply complexity guidelines |
| [Symbols](docs/specifications/Symbols.md) | Understand parsing, locations, React, and uncertain references |
| [Metrics](docs/specifications/Metrics.md) | Compare counting rules and worked examples |
| [Rules](docs/specifications/Rules.md) | Configure local and architecture checks |
| [Reports and configuration](docs/specifications/Reporting.md) | Run local scans and consume machine-readable output |
| [Quality gates](docs/specifications/Quality-Gates.md) | Evaluate regressions, missing coverage, and exit codes |

Licensed under the [MIT License](LICENSE).
