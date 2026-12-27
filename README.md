# Symplex

Symplex uses Tree-sitter to explore Rust, TypeScript and TSX symbols, measure complexity and identify code quality issues. Local scans work through a Rust library or the CLI.

## Install Symplex

### Build from source with Cargo

Install Git and [current stable Rust with Cargo](https://rust-lang.org/tools/install/). Tree-sitter also needs a C11 compiler. On macOS, install Xcode Command Line Tools with `xcode-select --install`. On Linux, install your distribution's C build tools, such as `build-essential` on Ubuntu or Debian. On Windows with the MSVC Rust toolchain, install Visual Studio Build Tools with the **Desktop development with C++** workload.

Clone Symplex and install its CLI from the repository root.

```sh
git clone https://github.com/SamMRoberts/symplex.git
cd symplex
cargo install --locked --path crates/symplex-cli
symplex --version
```

If the `symplex` command is missing, add Cargo's `bin` directory to your `PATH` and open a new terminal. The default is `$HOME/.cargo/bin` on macOS and Linux and `%USERPROFILE%\.cargo\bin` on Windows. Cargo prints the install location when it finishes.

You can also run the CLI directly from the checkout with `cargo run --locked -p symplex-cli -- scan crates/symplex-cli/src --local`.

### Install a prebuilt binary

Look for an archive under **Assets** on [GitHub Releases](https://github.com/SamMRoberts/symplex/releases). If the release has only source downloads, sign in to GitHub, open a successful [Release Symplex workflow run](https://github.com/SamMRoberts/symplex/actions/workflows/release.yml), and download your platform's file from **Artifacts**. If the download contains a nested package, extract the outer file first. If there is no matching archive, use the Cargo installation above.

Choose the archive for your operating system and CPU from the [package list](#package-a-release). On Linux, run `uname -m` to check your CPU architecture. `x86_64` uses the `linux-x86_64` package and `aarch64` uses `linux-arm64`.

#### macOS and Linux

From the directory containing the downloaded `.tar.gz`, run the following. The example uses the Apple Silicon archive. Substitute your downloaded filename if it differs.

```sh
mkdir -p symplex-dist "$HOME/.local/bin"
tar -xzf symplex-0.1.0-macos-arm64.tar.gz -C symplex-dist
install -m 755 symplex-dist/symplex "$HOME/.local/bin/symplex"
export PATH="$HOME/.local/bin:$PATH"
symplex --version
```

Add the `export PATH` line to your shell startup file, such as `~/.zshrc` or `~/.bashrc`, to make the command available in new terminals.

#### Windows PowerShell

From the directory containing the downloaded `.zip`, run the following with your archive's filename.

```powershell
$SymplexDir = Join-Path $env:LOCALAPPDATA 'Programs\Symplex'
Expand-Archive -LiteralPath .\symplex-0.1.0-windows-x86_64.zip -DestinationPath $SymplexDir
$env:Path = "$SymplexDir;$env:Path"
symplex --version
```

To keep the command available in new terminals, add `%LOCALAPPDATA%\Programs\Symplex` to your user `Path` in **Edit environment variables for your account**.

## Scan a directory

Run `symplex scan . --local` from the root of the project you want to scan, or pass the path to a directory. Symplex scans `.rs`, `.ts`, and `.tsx` files and skips common dependency and build directories such as `node_modules` and `target`. Text output shows findings with source locations, rule IDs, and a summary.

From the Symplex checkout, scan Rust files under `crates/` and save the report as JSON. Quote globs so Symplex can match them against paths relative to the scan root. This example excludes test fixtures that include deliberately invalid source.

```sh
symplex scan . --local --include 'crates/**/*.rs' --exclude '**/fixtures' --format json > symplex-report.json
```

Local scans default to advisory mode. Check `coverage.complete` and `diagnostics` before interpreting findings, since an advisory scan with usable partial results can return exit code `0`. See [report fields and exit codes](docs/specifications/Reporting.md).

### Save scan settings

Place a `symplex.json` file in the directory you pass to `scan` to share settings across runs. For example, this enables a warning for callables with more than four parameters.

```json
{
  "rules": ["quality.parameters=4"]
}
```

Run `symplex scan . --local` from that directory to use the settings. For a one-off override, pass `--rule quality.parameters=6`. See [configuration options](docs/specifications/Reporting.md#inputs-and-policy) and [rule IDs](docs/specifications/Rules.md).

## Check for regressions

Use strict mode to block on current qualifying warnings. To block new or worsening warnings, compare the working files with a locally available Git commit. Run these examples from the Symplex checkout.

```sh
symplex scan crates/symplex-cli/src --local --mode strict
symplex scan crates/symplex-cli/src --ci --git HEAD --format json
```

Git comparisons require `git` on your `PATH`. `--git HEAD` uses the commit currently checked out. In pull request CI, use a locally available target branch ref or commit to include committed changes from the pull request in the comparison.

For a project without Git history, run the first command from its root to capture a baseline, then review the snapshot. Run the second after making changes. Both scans need complete coverage. Use the same filters, file size limit, rule settings, and severity overrides for both runs.

```sh
symplex scan . --local --write-baseline review.json
symplex scan . --ci --baseline review.json
```

CI defaults to ratcheting. Exit code `1` indicates a failed quality gate, `2` indicates an invocation error, and `3` indicates a scan or comparison failure. See [quality gates](docs/specifications/Quality-Gates.md) for pull request defaults and failure statuses.

## Embed the engine

Pass logical paths, source bytes and a `ScanPolicy` to [`symplex_analysis::scan`](crates/symplex-analysis/src/report.rs). The returned `Report` includes measured files, graph, findings, diagnostics and coverage. The CLI uses this same entry point. Use [`Report::compare`](crates/symplex-analysis/src/gates.rs) with a prior report and a `GateMode` to evaluate changes without I/O.

Use [`dependency_graph`](crates/symplex-analysis/src/graph.rs) with logical paths and source buffers to inspect [internal dependencies, coupling, cycles and depth](docs/specifications/Metrics.md#repository-graph). Apply [architecture rules](docs/specifications/Rules.md#architecture-checks) with `graph.check_architecture(&policy)`. Check input coverage and unresolved links before interpreting missing edges.

For a single Rust, TypeScript or TSX buffer, [symplex-analysis](crates/symplex-analysis/src/lib.rs) offers `analyze` for [symbols and relationships](docs/specifications/Symbols.md#extracted-records), `analyze_with_metrics` for [measurements](docs/specifications/Metrics.md), or `check` for both plus [local findings](docs/specifications/Rules.md). All three preserve input coverage and diagnostics.

`RuleOptions::default()` checks Rust `.unwrap()` calls and placeholder bodies, TypeScript `any` annotations and conditional React `useState` calls. Set individual callable limits to enable metric warnings. See the [executable example](crates/symplex-analysis/src/rules.rs).

## Build and check

For development, also install rustfmt and Clippy. If you manage Rust with rustup, run `rustup component add rustfmt clippy`. Build and test from the repository root.

```sh
cargo build --workspace --locked
cargo test --workspace --locked
```

See the [test guide](docs/Testing-Strategy.md) for the full CI checks.

## Package a release

To test a build, select **Actions → Release Symplex → Run workflow** on GitHub. Download the archives from the run summary. A manual run leaves releases unchanged, even when you select a tag.

Each archive contains the CLI and `LICENSE`. For example, version `0.1.0` produces these downloads.

| Platform | Archive |
| --- | --- |
| Linux x86_64 | `symplex-0.1.0-linux-x86_64.tar.gz` |
| Linux ARM64 | `symplex-0.1.0-linux-arm64.tar.gz` |
| macOS Apple Silicon | `symplex-0.1.0-macos-arm64.tar.gz` |
| Windows x86_64 | `symplex-0.1.0-windows-x86_64.zip` |

To prepare a draft, push a tag matching `v` plus the Cargo version, such as `v0.1.0`, on the intended commit. The [release workflow](.github/workflows/release.yml) checks the tag and waits for all four packages to pass before creating the draft. Review the assets and release notes in **Releases**, then publish manually. See [release checks and recovery](docs/Testing-Strategy.md#release-checks-and-recovery) if a run fails.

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
