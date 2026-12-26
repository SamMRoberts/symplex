# Quality gates and baselines

**Future scanner behavior, milestone H.** The repository's [build workflow](../../.github/workflows/ci.yml) currently runs Rust checks only.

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

## Baseline sources

- **Git.** For a pull request default to the target branch. Resolve the target to an immutable commit for the run. Read its source without switching branches or modifying the working tree. Use the same policy on both inputs. Report an unavailable target, including a shallow checkout, as a comparison failure.
- **Snapshot.** Generate a versioned, deterministic file only on explicit request after a complete scan. Include source revision when available, compatibility information, effective policy identity, and comparable findings. Validate before use. Review updates in version control. A normal scan never rewrites the baseline.

After a reduction from 25 to 18, a baseline of 18 catches an increase to 22. A snapshot still at 25 misses it. Refresh reviewed snapshots after improvements. Never silently fall back to a different source.

## Incomplete results

Keep useful observations and identify failed inputs. Distinguish intentionally excluded files from incomplete analysis of in-scope files. An unresolved reference expected under structural analysis is not itself a scan failure.

| Proposed code | Meaning |
| ---: | --- |
| 0 | Completed with no blocking violations, or a tolerant local advisory run with clearly marked partial output |
| 1 | Complete evidence establishes a quality gate failure |
| 2 | Invalid invocation or configuration |
| 3 | Required analysis or comparison could not complete |

Validate inputs first. In CI, incomplete coverage takes precedence over a violation result. Locally, warn and return usable partial findings with the gate explicitly unevaluated. A requested blocking gate still requires a valid comparison. Agents must inspect the [coverage record](Reporting.md) before treating a report as complete.
