# Quality gates and baselines

**Implemented in [H1–H4](../Development-Plan.md#h-baselines-and-quality-gates).** The CLI evaluates gates locally. The repository's [build workflow](../../.github/workflows/ci.yml) runs Rust checks only.

## Choose a gate

Use `symplex scan ROOT` with the [configuration and overrides](Reporting.md#inputs-and-policy) for your project. A plain local scan reports observations and leaves the gate unevaluated. Requesting a mode or comparison evaluates a complete report.

- `--mode advisory` reports all findings without blocking.
- `--mode strict` blocks all current qualifying warnings, even when unchanged.
- `--mode regression` blocks newly introduced warnings.
- `--mode ratcheting` also blocks a higher score or more severe categorical finding.

High-confidence warnings qualify. A review finding requires an explicit `warning` override to block. Informational findings never block. Regression and ratcheting need a baseline. Any supplied baseline must be readable and compatible, even in advisory and strict modes.

Use `--local` or `--ci` to override automatic detection. `CI=1` or `CI=true` (case insensitive) selects CI. In CI with a nonempty `GITHUB_BASE_REF` and no explicit source, the CLI uses `refs/remotes/origin/<GITHUB_BASE_REF>`. Make that ref and its objects available in the checkout. Elsewhere supply `--git REV` or `--baseline PATH` for a comparison.

### Read a gate result

In a [text report](Reporting.md#terminal-reports-and-help), the first and last lines give the verdict. For example, if a ratcheting comparison finds one unchanged warning and one new qualifying warning, only the new warning carries `[BLOCKING]`. The summary shows two findings and one blocker. A missing baseline instead leaves the gate unevaluated and explains how to supply a comparison source.

## Compare individual violations

Local runs default to advisory. CI defaults to ratcheting. The table assumes a complete scan and configured blocking findings. The example uses a maximum allowed score of 10.

| Prior → current | Advisory | Strict | Regression-based | Ratcheting |
| --- | --- | --- | --- | --- |
| 8 → 10 | Pass | Pass | Pass | Pass |
| 8 → 11 | Pass | Fail | Fail | Fail |
| 18 → 18 | Pass | Fail | Pass | Pass |
| 25 → 18 | Pass | Fail | Pass | Pass |
| 18 → 22 | Pass | Fail | Pass | Fail |
| 18 → 8 | Pass | Pass | Pass | Pass |

A removed finding cannot cancel a new one. Compare numeric values in the unfavorable direction for each metric. For categorical findings compare configured severity when an ordering exists. Advisory still reports all applicable findings.

Match by rule, logical path, qualified symbol, and stable evidence within the symbol. Line shifts alone must not create regressions. Test repeated occurrences and ambiguous matches. Preserve ambiguity as an incomplete comparison instead of silently discarding duplicates.

The [library](../../crates/symplex-analysis/src/gates.rs) offers `current.compare(&prior, mode)` for two reports, `prior.baseline()` to retain compact evidence and `current.apply_gate(mode, Some(&baseline))` to update report statuses. Direct comparisons require compatible versions and matching local, architecture and duplication settings. Severity may differ between supplied reports. Numeric findings compare scores, categorical findings order `info` below `warning`.

Named scopes use their enclosing declarations. Anonymous callables also use a nearby binding or callee when available. Within a scope, evidence includes the method receiver, annotated identifier, macro name or hook call as applicable. Metric findings follow the callable through score changes. Architecture findings use the directed file pair. Renames or changed evidence can appear as removal plus addition. When a matching identity repeats on either side, comparison fails with `ambiguous`. The [gate tests](../../crates/symplex-analysis/tests/gates.rs) exercise these boundaries.

The standard length, predicate, nesting, confirmed cycle and unreachable warnings follow the selected gate. Potentially unused declarations, empty handlers, mutable globals and the optional aggregate checks are informational reviews. Only an explicit `warning` override on an enabled review makes it eligible to block. The [additional local checks](Rules.md#additional-local-checks) add five warnings and five default reviews. The five optional maxima compare measured values. Other reviews compare categorically, including minimum settings and the paired class setting. Copy identity uses its own scope and normalized tokens, independent of a peer's location.

## Upgrading an existing baseline

Snapshot v1 verifies its checksum and completeness before comparing the policy. IDs added after the original twelve can be omitted when disabled. The original twelve settings, including disabled keys, must still match. A missing original ID or a newly enabled check prevents comparison. Invalid records, including impossible severities, are rejected.

For a snapshot taken after AP13, retain your previous settings and add the following overrides to `symplex.json`. They disable only the ten new defaults.

```json
{
  "rules": [
    "quality.self-assignment=off", "quality.empty-branch=off",
    "quality.redundant-conditional=off", "quality.unused-parameter=off",
    "quality.duplicate-key=off", "quality.return-in-finally=off",
    "quality.throw-in-finally=off", "quality.hardcoded-credentials=off",
    "quality.blocking-async=off", "quality.unbounded-recursion=off"
  ]
}
```

For a snapshot from before AP1, also include these eight assignments if they match your previous policy. Combine both lists in a single `rules` array.

```json
{
  "rules": [
    "quality.physical-lines=off", "quality.logical-operators=off",
    "quality.nesting=off", "architecture.cycle=off",
    "quality.empty-handler=off", "quality.global-mutable-state=off",
    "quality.unreachable=off", "quality.potentially-unused=off"
  ]
}
```

To adopt the new defaults, remove these overrides and review a complete scan. Run `symplex scan . --local --write-baseline review.json` explicitly, review the changes and then run `symplex scan . --ci --baseline review.json`. An incompatible comparison returns exit 3 and leaves the existing file untouched. Git comparisons use the current policy on both trees.

## Baseline sources

- **Git.** For a pull request default to the target branch. Resolve the target to an immutable commit for the run. Read its source without switching branches or modifying the working tree. Use the same policy on both inputs. Report an unavailable target, including a shallow checkout, as a comparison failure.
- **Snapshot.** Generate a versioned, deterministic file only on explicit request after a complete scan. Include source revision when available, compatibility information, effective policy identity, and comparable findings. Validate before use. Review updates in version control. A normal scan never rewrites the baseline.

### Git revisions

Run `symplex scan . --ci --git HEAD` to compare working files with the last commit. Git must be on PATH. An option-like target or a file selector is invalid. Ambiguous short names, missing objects or Git errors fail comparison. Git reads raw committed blobs under the scan root using the working tree's settings. The CLI never checks out a revision, fetches, runs source filters or publishes results. Each Git operation has a 30-second timeout. The recursive tree listing is limited to 16 MiB and 50,000 entries. Source inputs share the [scan limits](Reporting.md#discovery-limits).

### Reviewed snapshots

Run `symplex scan . --write-baseline review.json` to capture the current tree, then `symplex scan . --ci --baseline review.json` to check it later. Generation is a separate operation with no gate decision. Use a root-relative `.json` path in an existing directory outside version control metadata. The root configuration file and symlinks are ineligible. Write through a temporary file, sync it and rename it into place. A missing or damaged baseline cannot pass a comparison.

Snapshot version 1 allows up to 16 MiB. It carries the report version, completeness, optional HEAD revision, effective policy and ordered findings. HEAD is provenance only, since working files may have edits. Each record stores rule, logical path, severity, fingerprint and numeric score or null. The SHA-256 checksum covers compact, key-sorted JSON excluding the checksum itself. It detects corruption and does not authenticate the author. Review changes before trusting them. Compatibility requires the same measurement and graph versions, rules, severity settings, filters and byte limit. Changing format, mode or CI context alone is safe.

After a reduction from 25 to 18, a baseline of 18 catches an increase to 22. A snapshot still at 25 misses it. Refresh reviewed snapshots after improvements. Never silently fall back to a different source.

## Incomplete results

Keep useful observations and identify failed inputs. Distinguish intentionally excluded files from incomplete analysis of in-scope files. An unresolved reference expected under structural analysis is not itself a scan failure.

| Exit code | Meaning |
| ---: | --- |
| 0 | Completed with no blocking violations, or a tolerant local advisory run with clearly marked partial output |
| 1 | Complete evidence establishes a quality gate failure |
| 2 | Invalid invocation or configuration |
| 3 | Required analysis or comparison could not complete |

Validate inputs first. In CI, incomplete coverage takes precedence over a violation result. In local advisory mode, warn and return usable partial findings with the gate explicitly unevaluated. A blocking mode requires complete coverage. An unavailable, damaged or ambiguous baseline returns 3. Agents must inspect the [coverage record](Reporting.md) before treating a report as complete.

## C# snapshots

The snapshot policy records `csharp: 1` when C# files are selected. This includes generated files, clean scans and complexity-only scans. An unmarked snapshot cannot establish prior coverage of C#. A comparison returns `incompatible_snapshot` with exit 3 and leaves the gate unevaluated and snapshot untouched. This also applies when adding the first C# file.

Review a complete scan and use `symplex scan . --write-baseline review.json` with matching settings, or use `--git REV` to rescan both revisions. Removing the last C# input still allows comparison against a marked snapshot. Otherwise compatible older snapshots continue working without C# inputs. C# callable identity includes signature evidence so moving overloaded methods preserves their scores for comparison. Signature edits can change identity.

## Python snapshots

Python has an independent `python` policy marker with value 1. Selecting any Python source or stub requires a marked snapshot even under `--complexity-only` or with Python rules disabled. Comparing an older snapshot returns `incompatible_snapshot` and exit 3 without rewriting it. Review a complete scan and explicitly write a fresh baseline with matching settings, or use a Git baseline. After removing the last Python input, compare against a marked snapshot with its Python policy still validated. Otherwise compatible Rust, TypeScript, TSX and C# snapshots continue to work when Python is absent.

## JavaScript snapshots

Selecting any `.js`, `.jsx`, `.mjs` or `.cjs` source records the independent `javascript` policy marker with value 1. This includes generated files and complexity-only scans. An older unmarked snapshot yields `incompatible_snapshot` and exit 3 when JavaScript is selected. Review a complete scan and use `symplex scan . --write-baseline review.json` with matching settings, or use `--git REV` to scan both revisions. Removing the last JavaScript file still permits comparison to a marked baseline. Scans without JavaScript retain compatibility with otherwise matching historical snapshots.

## Go snapshots

Selecting Go records the independent `go` policy marker with value 1. This includes generated sources, tests and complexity-only scans. A module file alone does not activate the marker. A comparison with an older unmarked snapshot reports `incompatible_snapshot` and exits 3 without modifying the snapshot. Review a complete scan and refresh the baseline with matching settings or use `--git REV`. Removing the last Go file permits comparison against a marked snapshot with matching Go settings. Otherwise compatible snapshots remain valid when Go is absent.
