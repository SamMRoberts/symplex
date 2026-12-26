# Metrics

**Planned for D and F.** The following proposed Symplex conventions give implementers testable starting points. Lock each convention down with fixtures before exposing a score. A changed formula requires a measurement version change and baseline compatibility review. Keep raw measurements separate from [enforcement](Quality-Gates.md).

## Per callable

Measure functions, methods, closures, arrow functions, and components. Give nested callables their own control-flow counts. A function with a callback containing a single `if` scores 1 for outer cyclomatic complexity and 2 for the callback. The physical span of the parent still includes the callback.

| Metric | Proposed counting rule |
| --- | --- |
| Cyclomatic | Start at 1. Add one per conditional branch test, loop, non-default switch case, non-fallback match arm, catch, ternary, and short-circuit Boolean operator. Exclude plain else, Rust `?`, optional chaining and nullish coalescing. |
| Cognitive | Start at 0. Add 1 plus current nesting for each conditional, loop, catch, ternary, and whole match or switch. Count an else-if at its original depth. Add one per run of like Boolean operators in a condition. Ignore plain returns. |
| Nesting | Count active control structures, starting at zero. Alternative branches share a level. JSX elements and bare blocks add no depth. |
| Length | Count physical lines from the start of the declaration through the last occupied line, including internal comments and blank lines. |
| Parameters | Count declared value parameters. A destructured pattern or rest parameter counts once. Exclude a Rust receiver and TypeScript's type-only `this`. |
| Logical operators | Return the maximum count of `&&` and `\|\|` in any single condition, including parenthesized subexpressions. Exclude operators in nested callable bodies. |

For `if a && b { if c { work() } }` inside a Rust function, cyclomatic complexity is 4, cognitive complexity is 4 (outer test 1, Boolean run 1, inner test 2), nesting is 2, and the maximum logical count is 1. Pair it with the TypeScript equivalent. Test JSX short-circuit expressions separately from explicit branch conditions.

## Maintainability

Use a per-language token table with fixture examples. Classify operators and operands consistently, ignore comments and whitespace, and publish the token counts alongside derived values. At minimum, test assignment, repeated identifiers, literals, and language-specific operators.

- Let `n1` and `n2` count distinct operators and operands. Let `N1` and `N2` count their occurrences. Vocabulary is `n1 + n2` and length is `N1 + N2`.
- [Halstead measures](https://radon.readthedocs.io/en/latest/intro.html) use volume `V = length × log2(vocabulary)`, difficulty `D = (n1 / 2) × (N2 / n2)`, and effort `D × V`. Counts `(2, 2, 3, 5)` yield volume 16, difficulty 2.5, and effort 40.
- Use the [normalized maintainability index](https://learn.microsoft.com/en-us/visualstudio/code-quality/code-metrics-maintainability-index-range-and-meaning) with cyclomatic score `G` and code lines `L`. Calculate `max(0, (171 − 5.2 ln(V) − 0.23 G − 16.2 ln(L)) × 100 / 171)`.
- The code-to-comment ratio is code lines divided by comment-only lines. Exclude blanks and count mixed lines as code. Keep both counts.
- Return an unavailable value with a reason for invalid logarithms or zero divisors. Never serialize infinity or NaN. Compare unrounded values and round only for display.

## Repository graph

A node is a repository file. An edge points from an importer to a uniquely resolved internal dependency. Deduplicate edges and keep unresolved and external imports separate. Exclude speculative call targets. Describe the supported path-resolution rules in F1 fixtures.

Fan-in counts distinct incoming neighbors, fan-out counts outgoing neighbors, and coupling counts their union, excluding the node itself. Report strongly connected groups and self-loops as cycles. Collapse cycles before computing the longest outgoing path in edges to a leaf.

For `A → B`, `B → A`, `B → C`, file B has fan-in 1, fan-out 2, and coupling 2. The cycle contains A and B. Its collapsed depth is 1 and C has depth 0. Publish unresolved-edge counts so consumers can judge coverage.
