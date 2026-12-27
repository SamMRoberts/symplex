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
