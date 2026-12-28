# Testing strategy

## Local and hosted checks

Run these commands from the root. [GitHub Actions](../.github/workflows/ci.yml) runs the same checks on Linux for pull requests and manual runs.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --locked
cargo test --workspace --locked
```

Inspect package names, targets, and declared dependencies with `cargo metadata --format-version 1 --no-deps --locked`. Check each direct workspace dependency against the [architecture](Architecture.md). Review any lockfile change.

Run `cargo test --locked -p symplex-cli --test cli` for the [compiled CLI tests](../crates/symplex-cli/tests/cli.rs). They compare text and parsed JSON with library reports, including coverage, ordering, Unicode positions, stderr and exit status. Run `cargo test --locked -p symplex-cli` to include configuration and bounded discovery fixtures.

Run `cargo test --locked -p symplex-analysis --test gates` for the [gate table and matching cases](../crates/symplex-analysis/tests/gates.rs). Run `cargo test --locked -p symplex-cli --test baselines` with Git on PATH for [snapshot, Git and enforcement cases](../crates/symplex-cli/tests/baselines.rs). The fixtures create disposable repositories, control the CI environment per process and compare the original HEAD, index bytes and working files after reads. No remote is required.

### Terminal review

For [CLI1–CLI5](Development-Plan.md#cli-terminal-reports-and-help), review both help screens and a local scan at 60 and 80 columns. Use a long path and enough findings to scroll. Check that a user reading only the last screen can identify the result and next step. Verify a partial scan and a failed gate separately.

Repeat with `NO_COLOR=1` and with stdout and stderr redirected independently. Check that only terminal streams receive styling. Compare the results with `--format json` and verify `--version` stays plain. Use the compiled CLI and baseline suites above for coverage, ordering, blockers and exits.

## Release checks and recovery

Run the offline [release tests](../.github/scripts/test_release.py) from the repository root with Python 3.9 or later. They use temporary archives and simulate GitHub responses, including moved tags, existing releases and interrupted uploads.

```sh
python3 -B .github/scripts/test_release.py
actionlint .github/workflows/release.yml
```

The second command requires [actionlint](https://github.com/rhysd/actionlint). The Python suite needs Git on PATH. It exercises atomic pushes against disposable local repositories and checks release recovery with simulated GitHub responses.

### Choose a release path

Open [Release Symplex](https://github.com/SamMRoberts/symplex/actions/workflows/release.yml) and select **Run workflow**. For a version change, choose `main`. The example versions below assume the workspace starts at `0.2.1`.

| Choice | Result | Repository changes |
| --- | --- | --- |
| Build only (default) | Packages the selected revision | None, even on a tag |
| Patch | `0.2.2` | Version commit, tag and draft |
| Minor | `0.3.0` | Version commit, tag and draft |
| Major | `1.0.0` | Version commit, tag and draft |

Each platform tests the same source tree, builds the optimized CLI, checks the extracted license and version, and scans a Rust fixture. Check that **Build only** produces [four downloadable archives](../README.md#package-a-release) and skips the draft job.

For a bump, the workflow updates the shared version in `Cargo.toml` and the four workspace entries in `Cargo.lock`. After all four builds pass, the final job pushes the tested commit and matching tag together. This requires permission to write contents and repository rules that allow the Actions bot to update both refs. If `main` advanced or the tag is taken, inspect the conflict before starting a new run. Never move an existing tag to retry.

### Push a version tag manually

Set `[workspace.package].version` in the root manifest, run `cargo check --workspace`, review the lockfile and commit both files. From that clean commit, replace the example tag below with the intended unused tag and run the local preflight.

```sh
GITHUB_EVENT_NAME=push GITHUB_REF=refs/tags/v0.2.2 GITHUB_OUTPUT=/dev/null python3 -B .github/scripts/release.py prepare
```

Push the matching tag on that commit. A `v*` tag push checks the tagged CLI version before building. It never changes the version or moves the tag. Both release paths leave a draft. Review the four assets and notes in **Releases** before publishing manually.

### Recover an interrupted release

- **Before validation finishes**, retry a transient failure from the original Actions run. Failed checks leave a requested bump unapplied. A manually pushed tag already exists and stays in place.
- **After tagging or a partial upload**, choose **Re-run failed jobs** on the original run. A full rerun also recognizes the saved `release-run.json` artifact. Keep the hidden run marker in the draft notes until verification finishes. A new dispatch has a different run ID and cannot resume the draft.
- **During recovery**, the job verifies the tag, commit, original artifact IDs and checksums. It uploads only missing packages and leaves a complete matching draft alone. The record is an Actions artifact and never ships as a release asset.
- **If recovery stops**, inspect the original run and draft. Expired evidence, a moved tag, an unrelated or published release, and conflicting or unfinished assets require manual review. Do not mix packages from different builds or publish an unverified draft.

Use an isolated test repository to exercise a real bump, manual tag and interrupted upload. Confirm a retry preserves the commit, tag, existing asset IDs and notes. Keep production release tests on **Build only**.

## Red, green, refactor

1. Write a test describing the task's acceptance condition. Run the targeted command and inspect the failure. A misspelled import or missing fixture is insufficient evidence of a behavioral failure.
2. Implement the smallest change that passes. Run the targeted suite before refactoring. If a test filter selects zero cases, fix the selection.
3. Refactor, rerun targeted checks, then run all four workspace commands above. Include the failure and passing evidence in the handoff. Explain any unavoidable departure from this cycle.

## Tests as features land

| Boundary | Required evidence |
| --- | --- |
| Core | Byte offsets, Unicode boundaries, empty input, invalid ranges, stable diagnostic ordering |
| Parser | Small Rust, TS, and TSX source fixtures. Valid, missing-token, and unexpected-token cases. Confirm grammar and query compatibility |
| Analysis | Hand-counted values, positive and negative rule fixtures, ambiguous references, graph cycles, repeat scans in different orders |
| CLI | Spawn the real binary in isolated directories. Compare text, parsed JSON, status, stderr, and coverage with library results |
| Baselines | Use disposable Git repositories and snapshot files. Exercise clean, regressed, improved, incompatible, missing, and partial scans |

Keep fixtures near the owning crate under `tests/fixtures` when first needed. Prefer a minimal input and explicit expected facts. Include source coordinates and an explanation for surprising results. Never regenerate expected scores using the implementation under test.

Use temporary paths for writes and clean them up even on failure. Avoid network access, ambient repository history, real user configuration, and clock-dependent assertions. Compare logical paths and sort results before serialization. For grammar upgrades, rerun the full language fixture set and investigate changed captures.

## C# regression coverage

Run the grammar, [analysis](../crates/symplex-analysis/tests/csharp.rs) and [CLI baseline](../crates/symplex-cli/tests/baselines.rs) cases before the workspace checks.

```sh
cargo test --locked -p symplex-parser --test csharp
cargo test --locked -p symplex-analysis --test csharp
cargo test --locked -p symplex-cli --test baselines csharp
```

Check a mixed tree without .NET on PATH. Confirm generated declarations resolve dependencies without producing findings. Compare Git revisions with identical source and a changed project reference. Keep the historical snapshot fixture byte-identical. Check that ambiguous references, damaged syntax and invalid metadata are distinguished.

## Python regression coverage

Run `cargo test --locked -p symplex-analysis --test python` for syntax recovery, scores, project roots, graph ambiguity, duplicate blocks and rule counterexamples. Run `cargo test --locked -p symplex-cli --test baselines python` for Git inputs, snapshots and gate behavior. Include a smoke scan with an empty executable search path to verify interpreter independence.

## JavaScript regression coverage

Run `cargo test --locked -p symplex-analysis --test javascript` for grammar recovery, callable scores, JSX and React, ES modules, CommonJS shadowing and mixed-language duplication. Run `cargo test --locked -p symplex-cli --test baselines javascript` for extension discovery, JSON tags, snapshots, Git and gate behavior. Check the README commands without Node.js on the executable search path.

## Go regression coverage

Run `cargo test --locked -p symplex-analysis --test go` for symbols, control flow, token counts, package boundaries, generated context and rule counterexamples. Run `cargo test --locked -p symplex-cli --test baselines go_` for selection, Git revisions, snapshots and gates. Check the README commands with an empty executable search path.
