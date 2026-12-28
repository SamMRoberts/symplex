# Symplex

Symplex is a static analysis tool for Rust, Go, JavaScript, JSX, TypeScript, TSX, C#, and Python. It uses Tree-sitter to map symbols and dependencies, measure code complexity, and flag issues such as explicit TypeScript `any` annotations or conditional React state hooks. Run it locally to review findings or in CI to enforce quality rules against a Git or snapshot baseline.

## Install from a release package

Download the archive for your operating system and CPU from **Assets** on the [latest GitHub release](https://github.com/SamMRoberts/symplex/releases/latest). If the release has only source archives, sign in to GitHub and download the package from **Artifacts** on a successful [Release Symplex workflow run](https://github.com/SamMRoberts/symplex/actions/workflows/release.yml). If an artifact download wraps the package in an outer archive, extract that first.

<!-- The testing guide links here for the expected release archives. -->
<a name="package-a-release"></a>

| Platform | Example package |
| --- | --- |
| macOS Apple Silicon | `symplex-0.1.0-macos-arm64.tar.gz` |
| Linux x86_64 | `symplex-0.1.0-linux-x86_64.tar.gz` |
| Linux ARM64 | `symplex-0.1.0-linux-arm64.tar.gz` |
| Windows x86_64 | `symplex-0.1.0-windows-x86_64.zip` |

Packages contain the executable and the license. If an archive is unavailable for your platform, [build from source](#build-and-install-from-source).

### macOS and Linux

Open a terminal in the download directory and substitute the filename of your archive in the `tar` command.

```sh
mkdir -p symplex-dist "$HOME/.local/bin"
tar -xzf symplex-0.1.0-macos-arm64.tar.gz -C symplex-dist
install -m 755 symplex-dist/symplex "$HOME/.local/bin/symplex"
export PATH="$HOME/.local/bin:$PATH"
symplex --version
```

Add the `export PATH` line to your shell startup file, such as `~/.zshrc` or `~/.bashrc`, to use `symplex` in new terminals.

### Windows PowerShell

Open PowerShell in the download directory and substitute your ZIP filename.

```powershell
$SymplexDir = Join-Path $env:LOCALAPPDATA 'Programs\Symplex'
Expand-Archive -LiteralPath .\symplex-0.1.0-windows-x86_64.zip -DestinationPath $SymplexDir
$env:Path = "$SymplexDir;$env:Path"
symplex --version
```

Add `%LOCALAPPDATA%\Programs\Symplex` to your user `Path` in **Edit environment variables for your account** to use `symplex` in new terminals.

## Build and install from source

Install Git, [stable Rust and Cargo](https://rust-lang.org/tools/install/), and a C11 compiler for Tree-sitter. Common options are Xcode Command Line Tools on macOS (`xcode-select --install`), `build-essential` on Ubuntu or Debian, and Visual Studio Build Tools with **Desktop development with C++** on Windows with the MSVC toolchain.

Clone the repository and use Cargo to build and install the CLI.

```sh
git clone https://github.com/SamMRoberts/symplex.git
cd symplex
cargo install --locked --path crates/symplex-cli
symplex --version
```

Cargo prints the installation path. If your shell cannot find `symplex`, add Cargo's bin directory to `PATH`. The defaults are `$HOME/.cargo/bin` on macOS and Linux and `%USERPROFILE%\.cargo\bin` on Windows.

To build an executable in the checkout, run the following from the repository root. The result is `target/release/symplex` (`target\release\symplex.exe` on Windows).

```sh
cargo build --release --locked -p symplex-cli
```

## Run Symplex

Run `symplex --help` for a quick start or `symplex scan --help` for options and examples. To check the current project, run this command from its root.

```sh
symplex scan . --local
```

Replace `.` with any directory path to choose a different scan root. Symplex discovers `.rs`, `.go`, `.js`, `.jsx`, `.mjs`, `.cjs`, `.ts`, `.tsx`, `.cs`, `.py`, and `.pyi` files and skips common dependency and build directories such as `node_modules` and `target`. The text report opens and closes with the result. Each file has a heading followed by its findings in source order. Look for `[BLOCKING]` to see which warnings failed a quality gate.

For example, a strict scan of a Git repository with two files and one blocking warning might print the following.

```text
QUALITY GATE FAILED  ·  1 blocking warning

view.ts  ·  1 finding
  1:10  WARNING  typescript.explicit-any  [BLOCKING]
    Explicit any weakens type checking.
    Use a precise type or narrow unknown.

Summary
  Files       2 complete, 0 incomplete, 0 failed, 1 excluded
  Results     1 finding, 1 blocking
  Graph       0 edges, 0 unresolved references
  Gate        Failed (strict)

QUALITY GATE FAILED  Fix marked warnings and rerun the scan.
```

Set `NO_COLOR=1` to turn off terminal styling. Redirected streams use plain text. **If a script reads the previous text layout, switch it to `--format json`.** The JSON schema and scan exit codes are unchanged.

Local scans default to advisory mode. Check the summary for partial coverage even if the command exits successfully. In JSON, inspect `coverage.complete` and `diagnostics`. See the [report and option reference](docs/specifications/Reporting.md).

| Exit code | Meaning |
| ---: | --- |
| `0` | Gate passed or an advisory report was produced, possibly with partial coverage |
| `1` | Quality gate failed |
| `2` | Invalid invocation, configuration, or scan root, or a discovery limit was exceeded |
| `3` | Required scan, comparison, or output could not complete |

## Scan JavaScript and JSX

A normal scan includes JavaScript alongside TypeScript. To focus on JavaScript or measure complexity across a mixed project, run either command below.

```sh
symplex scan . --local --include '**/*.js' --include '**/*.jsx' --include '**/*.mjs' --include '**/*.cjs'
symplex scan . --local --complexity-only --format json
```

JavaScript uses the same [quality and React checks](docs/specifications/Rules.md#javascript-and-jsx) as TypeScript where the syntax applies. Symplex follows [static imports and literal CommonJS requires](docs/specifications/Metrics.md#resolution) without running Node.js. Explicitly generated files provide context only. If an older snapshot predates JavaScript coverage, [refresh it](docs/specifications/Quality-Gates.md#javascript-snapshots) when selecting JavaScript or use a Git comparison.

## Scan Go projects

Run from the module root so Symplex can read `go.mod` and [resolve local package imports](docs/specifications/Metrics.md#go-modules). Symplex scans `.go` files, including tests, without running Go or downloading dependencies.

```sh
symplex scan . --local --include '**/*.go' --format json
symplex scan . --local --include '**/*.go' --complexity-only
symplex scan . --local --rule go.panic-call=on --rule go.print-call=on
```

The [Go checks](docs/specifications/Rules.md#go-checks) flag negative slice bounds, negative channel sizes and elapsed times captured too early by `defer`. Generated files provide context only. When comparing Go against a [snapshot from an older release](docs/specifications/Quality-Gates.md#go-snapshots), review and refresh the baseline or use a Git comparison.

## Scan Python projects

Python is included in standard scans. Symplex reads source, stubs and [project settings](docs/specifications/Metrics.md#python-projects) directly. Scanning requires no Python interpreter or installed packages.

```sh
symplex scan . --local --include '**/*.py' --include '**/*.pyi' --format json
symplex scan . --local --include '**/*.py' --complexity-only
symplex scan . --local --rule python.call-default=on --rule python.print-call=on
```

The [Python rules](docs/specifications/Rules.md#python-checks) include warnings for tuple assertions, identity comparisons with literals and raising `NotImplemented`. Generated files and stubs provide context without producing findings. The first scan that includes Python needs a [refreshed snapshot](docs/specifications/Quality-Gates.md#python-snapshots) if you compare against an older baseline. Git comparisons rescan both revisions automatically.

## Scan C# projects

Run a normal scan to include C# alongside other languages. To focus on C# or enable the two optional [C# checks](docs/specifications/Rules.md#c-checks), use these examples.

```sh
symplex scan . --include '**/*.cs' --format json
symplex scan . --include '**/*.cs' --complexity-only
symplex scan . --rule csharp.missing-disposal=on --rule csharp.http-client-loop=on
```

Symplex reads [project references and compile items](docs/specifications/Metrics.md#c-projects) from `.csproj` files without building the project or requiring .NET. Ambiguous links stay unresolved. Generated files such as `Form.Designer.cs` contribute context while their own findings stay out of the report. C# build output under `bin` and `obj` is skipped.

If the scan now includes C#, [review a new snapshot](docs/specifications/Quality-Gates.md#c-snapshots) or compare Git revisions. Older snapshots remain usable for compatible scans without C#.

## Anti-pattern checks

Standard scans warn above 50 physical lines per callable, three logical operators per condition and three nesting levels. Confirmed dependency cycles and definite unreachable code can also block a gate. Potentially unused declarations, empty error handlers and explicitly mutable globals appear for review. Existing language checks remain enabled.

Five additional warnings cover self-assignment, duplicate keys, identical branches, and returns or escaping throws in finally blocks. Empty branches, unused parameters, possible hardcoded credentials, blocking calls in async code and direct recursion without a visible exit are advisory by default.

The [additional rule catalog](docs/specifications/Rules.md#additional-local-checks) includes 15 opt-in checks. For example, enable reviews for more than five returns, loop depth above two, and Rust `.expect(…)`, `.expect_err(…)` or `.unwrap_err()` calls.

```sh
symplex scan . --local --rule quality.returns=on --rule quality.loop-nesting=2 --rule rust.forced-unwrap=on
```

Enable the God Class, magic value and duplication reviews together with this command.

```sh
symplex scan . --local --rule quality.god-class=on --rule quality.magic-values=on --rule quality.duplication=on
```

The defaults require both more than 20 methods and combined complexity above 50, at least three uses of a literal per file, or at least 50 matching tokens per copy. Duplication follows consistent local renames and preserves literal values. Go, Python, C# and Rust each have their own comparison group. JavaScript, JSX, TypeScript and TSX share one.

For a shared policy, use `symplex.json` at the scan root. This example promotes only the duplication review to a warning.

```json
{
  "rules": ["quality.god-class=20,50", "quality.magic-values=3", "quality.duplication=50"],
  "severity": ["quality.duplication=warning"]
}
```

Use `--rule quality.nesting=off` to disable a check. Severity alone never enables a rule. See [all settings and limitations](docs/specifications/Rules.md#anti-pattern-policy). **Existing snapshots** require an equivalent policy. Restore prior settings or [review a fresh baseline](docs/specifications/Quality-Gates.md#upgrading-an-existing-baseline).

## Examples

### Scan a subdirectory

```sh
symplex scan src --local
```

### Export a filtered JSON report

Scan Rust files and skip fixture directories. Quote globs so Symplex matches paths relative to the scan root.

```sh
symplex scan . --local --include '**/*.rs' --exclude '**/fixtures' --format json > symplex-report.json
```

### Check complexity only

```sh
symplex scan . --complexity-only
```

By default, this warns when a function's cyclomatic complexity exceeds 10 or its cognitive complexity exceeds 15. It skips anti-patterns, architecture checks and all other limits. Ordinary scans keep their existing settings.

Override either limit in `symplex.json` or on the command line. For example, to raise the cyclomatic limit to 12 and keep the current cognitive limit, run

```sh
symplex scan . --complexity-only --rule quality.cyclomatic=12
```

Use the same flag and limits when writing and comparing a [baseline snapshot](#check-for-regressions-in-ci).

### Enforce a parameter limit

Use strict mode to fail the gate when a callable has more than four parameters or the scan finds another qualifying warning. For a shared policy, set `rules` to `["quality.parameters=4"]` in `symplex.json` at the scan root. See the [rule reference](docs/specifications/Rules.md).

```sh
symplex scan . --local --mode strict --rule quality.parameters=4
```

### Check for regressions in CI

Compare the working files with the current Git commit. Git must be on `PATH`. For a pull request, substitute the target branch ref or commit and make sure it is available in the checkout. CI defaults to ratcheting, which blocks new or worsening qualifying warnings.

```sh
symplex scan . --ci --git HEAD
```

For a project without Git history, capture and review a baseline snapshot. Run the second command after making changes. Use the same filters, rules, severity overrides, and file size limit for both scans. See the [quality gate reference](docs/specifications/Quality-Gates.md).

```sh
symplex scan . --local --write-baseline symplex-baseline.json
symplex scan . --ci --baseline symplex-baseline.json
```

## Project documentation

- [Rust library entry point](crates/symplex-analysis/src/lib.rs) for embedding the engine.
- [Architecture](docs/Architecture.md), [development plan](docs/Development-Plan.md), and [contributor instructions](AGENTS.md).
- [Testing and release checks](docs/Testing-Strategy.md).
- [Prepare a draft release](docs/Testing-Strategy.md#choose-a-release-path) with **Patch**, **Minor** or **Major** on `main`, or push a matching version tag. **Build only** creates packages without changing the repository.

Licensed under the [MIT License](LICENSE).
