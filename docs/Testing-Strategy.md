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

The second command requires [actionlint](https://github.com/rhysd/actionlint). Once [Release Symplex](../.github/workflows/release.yml) is on the default branch, start a manual run. Check that all four native jobs pass, four downloads appear and the draft job is skipped. Each job runs the workspace tests, builds the optimized CLI, extracts its archive, compares the license and version, and checks that a local advisory scan fully analyzes one Rust file.

Before tagging, set `[workspace.package].version` in the root `Cargo.toml` to an unused release version and run `cargo check --workspace` to refresh `Cargo.lock`. Verify the intended tag locally from the repository root (replace the example version).

```sh
GITHUB_EVENT_NAME=push GITHUB_REF=refs/tags/v0.2.1 GITHUB_OUTPUT=/dev/null python3 -B .github/scripts/release.py prepare
```

Commit both files and tag that commit. Retrying an existing tag builds the original commit with its original version.

On the next version tag push, check that the draft has the [four expected files](../README.md#package-a-release) and remains unpublished. The workflow rejects a version mismatch before building and checks that the tag still points to the build commit before creating the draft.

If a build fails, fix the cause before retrying. If an upload fails, inspect **Releases** for a partial draft. Compare it with the artifacts from that run and complete missing uploads from the same run before publishing. A rerun stops when a draft or published release already exists for the tag. It never replaces release assets.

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
