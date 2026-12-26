# Engineering standards

Apply these guidelines to Symplex itself. Scanner thresholds are a separate product setting. See the [metric specification](specifications/Metrics.md).

## Change discipline

- Start from one assigned task in the [development plan](Development-Plan.md). Identify its observable outcome and the smallest change that can prove it. Preserve compatibility with callers.
- Test behavior before implementation. Keep I/O at the boundaries. Prefer owned, typed results to implicit state or strings with hidden conventions.
- Keep the [crate dependency direction](Architecture.md). Document public behavior, units, uncertainty, and errors at the point of use. Do not expose grammar-specific types outside the parser.
- Handle expected input errors without panics. Retain path and operation context, omit source contents and credentials from diagnostics, and preserve the original error where appropriate.
- Review every new dependency for necessity, maintenance, license compatibility, and its build steps. Commit the workspace lockfile with intentional changes. Unsafe Rust is forbidden by the workspace lint policy.

## Review indicators

| Per function | Target | Explain above |
| --- | ---: | ---: |
| Cyclomatic complexity | 10 | 15 |
| Cognitive complexity | 15 | 20 |
| Control-flow nesting | 3 | 4 |
| Length in lines | 50 | 100 |
| Parameters | 4 | 6 |
| Logical operators in a condition | 3 | 5 |

Investigate values above the target. Explain why a higher value remains appropriate when it exceeds the last column. Preserve cohesive logic and avoid splitting a function solely to change a score.

[Clippy settings](../clippy.toml) cover selected indicators with Clippy's own counting rules. CI denies warnings. A written justification alone does not clear a lint. Prefer simplifying the code. If an exception is necessary, use the narrowest justified scope and document the reason. Keep the workspace checks enabled.

## Review evidence

Run the [test guide](Testing-Strategy.md), inspect the full change including new files, and verify the relevant docs against actual behavior. Report any skipped checks and separate existing failures from regressions. Record decisions that change interfaces or dependency direction in a new architecture decision record.
