# Metrics

**Measurement version 1, implemented in D1–D5.** [`symplex_analysis::analyze_with_metrics`](../../crates/symplex-analysis/src/lib.rs) returns structural analysis and measurements for the same input. `metrics.version` covers the counting rules, token classifications, scopes and formulas below. A change to these conventions requires a new version and a baseline compatibility review. Compare only like versions. [Graph measurements](#repository-graph) have an independent version. [Quality gates](Quality-Gates.md) compare numeric violations under compatible measurement conventions.

`metrics.callables` contains reliable callable measurements in source order. `metrics.file` holds whole-file values only for complete coverage. A damaged callable is skipped with its contents. Reliable siblings remain measurable. Failed decoding yields no callable results. See the [architecture decision](../decisions/007-Measurements.md).

## Per callable

Measure functions, methods, closures, arrow functions, and components. Give nested callables their own control-flow counts. A function with a callback containing a single `if` scores 1 for outer cyclomatic complexity and 2 for the callback. The physical span of the parent still includes the callback.

| Metric | Counting rule |
| --- | --- |
| Cyclomatic | Start at 1. Add one per conditional branch test, loop, non-default switch case, non-fallback match arm, catch, ternary, and short-circuit Boolean operator. Exclude plain else, Rust `?`, optional chaining and nullish coalescing. |
| Cognitive | Start at 0. Add 1 plus current nesting for each conditional, loop, catch, ternary, and whole match or switch. Count an else-if at its original depth. Add one per run of like Boolean operators in a condition. Ignore plain returns. |
| Nesting | Count active control structures, starting at zero. Alternative branches share a level. JSX elements and bare blocks add no depth. |
| Length | Count physical lines from the start of the declaration through the last occupied line, including internal comments and blank lines. |
| Parameters | Count declared value parameters. A destructured pattern or rest parameter counts once. Exclude a Rust receiver and TypeScript's type-only `this`. |
| Logical operators | Return the maximum count of `&&` and `\|\|` in any single condition, including parenthesized subexpressions. Exclude operators in nested callable bodies. |

For `if a && b { if c { work() } }` inside a Rust function, cyclomatic complexity is 4, cognitive complexity is 4 (outer test 1, Boolean run 1, inner test 2), nesting is 2, and the maximum logical count is 1. The [paired fixtures](../../crates/symplex-analysis/tests/metrics.rs) verify the same scores in TypeScript.

### Callable boundaries and branches

- Count only callables with bodies. Use the [declaration span](Symbols.md#declarations-and-scopes) for a named function, method or directly bound arrow or function expression. A variable declarator begins at its name, excluding surrounding `export const`. Anonymous callbacks and Rust closures use their expression span. Parameter lists ignore comments, attributes and trailing commas. A single arrow parameter needs no parentheses.
- Count each `if` and `else if` test. A plain `else` adds no test. An `else if` replaces the preceding test at its current depth. A new `if` inside an explicit else block is nested. Loops include unconditional Rust `loop` and TypeScript `do` bodies. Only `catch` adds a control level in a try statement.
- A match or switch contributes one control structure for nesting and cognitive scoring. Cyclomatic scoring counts cases individually. A bare Rust wildcard contributes no pattern test. Other written patterns count once per arm, without type inference. A guard adds its own conditional test nested in the match. TypeScript default clauses add no test.
- Each `&&` or `||` in a binary expression or Rust let chain contributes one cyclomatic decision. Only explicit predicates on branches, loops, ternaries and guards contribute to the logical maximum and cognitive Boolean runs. Group operators by their nearest condition in source order, ignoring parentheses. In `a && (b && c || d) && e` there are four operators and three runs. In `<div>{ok && <Card/>}</div>` the expression adds one decision, zero runs and zero control depth. Neither closure delimiters nor Rust double borrows are Boolean operators.

Go measures body-bearing functions, methods and function literals independently. Exclude receivers, result lists and type parameters. Count grouped names individually and each variadic or unnamed parameter once. Each `for` including a range loop adds a decision. Expression switches, type switches and `select` each add one control level. Count one decision per non-default clause, even for multiple values. A loop with `a || b` and three separate switches or selects containing four non-default clauses in total scores 7 cyclomatic and 5 cognitive.

Python measures functions, methods, async functions and lambdas independently. Skip the initial `self` or `cls` receiver of a method and the `/` and `*` parameter separators. Count `if`, `elif`, loops, comprehension loops and filters, `except`, conditional expressions, `and` and `or` decisions. A match adds cognitive control. Count non-wildcard cases and guarded cases for cyclomatic complexity, with one more test per guard. A nested `if a and b` followed by an inner `if a` scores 4 cyclomatic and 4 cognitive.

C# counts methods and constructors with bodies, operators, explicit accessors, expression bodies, local functions, lambdas and anonymous delegates. Top-level statements form one entry point. Switch statements and expressions add one cognitive control. Count non-default cases and non-discard arms separately for cyclomatic complexity. Guards and catch filters add a test. Null propagation and coalescing add no branch. The [C# fixtures](../../crates/symplex-analysis/tests/csharp.rs) include the same hand-scored nested condition as the Rust and TypeScript examples.

## Maintainability

Each callable uses its own decisions, tokens and code lines, excluding nested callable spans. Parent physical length still includes nested code. A line shared by two callables can contribute code to both. File counts classify each physical line and token once across the entire input. File cyclomatic complexity is the sum of the callable scores, with a minimum baseline of one, plus decisions outside callables.

### Version 1 token table

Classify grammar tokens by exact spelling after trimming surrounding whitespace. Keep distinct operator and operand vocabularies. Each row extends the shared conventions. See the [parser token classes](../../crates/symplex-parser/src/metrics/tokens.rs) and [hand-counted cases](../../crates/symplex-analysis/tests/maintainability.rs).

| Dialect | Operands | Operators and example counts `(n1, n2, N1, N2)` |
| --- | --- | --- |
| All | Identifiers, property and type names, numbers, Booleans and quoted strings | Remaining keywords and symbols except the separators below. `a = b + a; b = a;` gives `(2, 2, 3, 5)`. |
| Go | Identifiers, package names, labels, numbers, strings, runes, Booleans, `nil` and `iota` | `package p` followed by `var a = 1` and `var b = "xy"` gives (3, 5, 5, 5). |
| Python | Identifiers, integers, floats, strings, Boolean literals and `None` | Two assignments `a = 1` and `b = 2` give `(1, 4, 2, 4)`. |
| C# | Predefined types, names, ordinary, raw and verbatim literals | `a = 1; b = 2;` gives `(1, 4, 2, 4)`. Semicolons are separators. |
| Rust | Primitive types, fields, metavariables, `self`, `super`, `crate`, character and raw string literals | Includes `fn`, `let`, `::`, `->` and `?`. `fn f() { let x = x + 1; x?; }` gives `(5, 3, 5, 5)`. Macro tokens are lexical only. |
| JavaScript and JSX | Names, literals, regular expressions, template fragments and JSX text | Use the same operators and separators as TypeScript and TSX. |
| TypeScript | Predefined types, `this`, `super`, `null`, `undefined`, regex literals and individual template text or escape fragments | Includes `=>`, `?.`, `??` and the template substitution opener. `foo?.x ?? "//text";` gives `(2, 3, 2, 3)`. |
| TSX | TypeScript operands plus tag and attribute names, nonblank JSX text and character references | TypeScript operators plus tag delimiters such as `<`, `</`, `>` and `/>`. `const view = <Card id={1}>Hello</Card>;` gives `(5, 5, 7, 6)`. |

Ignore whitespace, comments, parentheses, braces, square brackets, commas, semicolons and backticks in Halstead counts. Separators still mark code lines. Quoted strings and regular expressions are single tokens even when they contain comment markers. Treat shebangs as comments. Inspect each nonblank line of a multiline token. LF and CRLF both end a line. A comment followed by code on the same line counts as code.

### Derived measures

- Let `n1` and `n2` count distinct operators and operands. Let `N1` and `N2` count their occurrences. Vocabulary is `n1 + n2` and length is `N1 + N2`.
- [Halstead measures](https://radon.readthedocs.io/en/latest/intro.html) use volume `V = length × log2(vocabulary)`, difficulty `D = (n1 / 2) × (N2 / n2)`, and effort `D × V`. Counts `(2, 2, 3, 5)` yield volume 16, difficulty 2.5, and effort 40.
- Use the [normalized maintainability index](https://learn.microsoft.com/en-us/visualstudio/code-quality/code-metrics-maintainability-index-range-and-meaning) with cyclomatic score `G` and code lines `L`. Calculate `max(0, (171 − 5.2 ln(V) − 0.23 G − 16.2 ln(L)) × 100 / 171)`.
- The code-to-comment ratio is code lines divided by comment-only lines. Exclude blanks and count mixed lines as code. Keep both counts.
- Return an unavailable value with a reason for invalid logarithms or zero divisors. Never serialize infinity or NaN. Compare unrounded values and round only for display.

For the two assignments above on separate code lines with no callables, `V = 16`, `G = 1` and `L = 2` give an index of approximately 84.8675756253. Tests use an absolute tolerance of `1e-10`. The index is clamped to [0, 100]. `Measurement` is a result with a finite number or a typed reason. No code lines, empty vocabulary, zero volume, no operands and no comment-only lines are distinct cases. Volume zero is valid for a single-symbol vocabulary but cannot be used in a logarithm. Effort requires both volume and difficulty.

## Repository graph

**Graph version 1, implemented in F1–F2.** [`dependency_graph`](../../crates/symplex-analysis/src/graph.rs) accepts a collection of `(LogicalPath, &[u8])` pairs. Each supplied file is a node. Duplicate paths and parser errors return a path-specific `GraphError`. Check `coverage().inputs()` for ordered paths and outcomes, including failed and isolated files. A recovered file can contribute reliable links. Invalid UTF-8 contributes no outgoing facts. Incoming edges establish only that the target path was supplied.

### Resolution

Use the supplied case-sensitive logical paths and, for Go, C# and Python, any supplied project metadata. A confirmed edge points from importer to dependency. Order pairs by those two paths. Keep all distinct source sites in byte order, counting a shared specifier once per statement. Each site identifies the Rust module name, Rust use argument or a quoted JavaScript or TypeScript source. See the [resolution fixtures](../../crates/symplex-analysis/tests/graph.rs).

- **JavaScript, JSX, TypeScript and TSX.** Use static import and re-export sources, including TypeScript type-only imports. JavaScript also supplies literal CommonJS `require` sites. Normalize relative `.` and `..` segments within the supplied root. Match explicit `.ts`, `.tsx`, `.js`, `.jsx`, `.mjs` and `.cjs` paths exactly. For `./x`, try both `x` and `x/index` with all six extensions together. Directory-only paths try index files only. Multiple hits are ambiguous. Bare packages including `@scope/pkg` are external. Alias forms such as `@/`, `~/` and `#`, absolute paths, root escapes, escapes in strings and query suffixes are unsupported.
- **Rust modules.** For a file-level `mod x;`, try `x.rs` and `x/mod.rs`. Start beside `lib.rs`, `main.rs` and `mod.rs`, or under the importing file's stem for another Rust file. Inline modules create no file edge. Inline names and explicit path overrides rule out the corresponding conventional file targets, including for imports in other files. Nested file declarations and path overrides remain unsupported.
- **Rust uses.** Anchor `crate` at the nearest supplied `lib.rs` or `main.rs` directory, falling back to the importing directory. Anchor `self` at the module directory and each `super` one level higher, stopping at the crate root. Leave relative uses inside inline modules unresolved. Try the full written module path, then allow a final imported item if the full path is missing. Grouped and wildcard imports use their shared module prefix. Ignore aliases and comments. Absolute crate paths and `std`, `core` and `alloc` are external. Other unanchored names can be aliases and stay unresolved.

`external()` and `unresolved()` retain separate source locations. Missing, ambiguous and unsupported references remain outside `edges()`. An unresolved import alone does not change input coverage. The graph excludes speculative call targets and dynamic imports. It performs no package execution, filesystem lookup, manifest evaluation, macro expansion or type inference.

### Scores

`metrics().files` holds per-file scores over confirmed pairs. Fan-in counts distinct incoming neighbors and fan-out counts outgoing neighbors. Coupling counts their union excluding the node itself. A self-loop adds one to each directional count and zero to coupling. `unresolved` counts unresolved source sites per file and across the graph, separately from external packages.

`metrics().cycles` lists sorted strongly connected groups of two or more files and singleton self-loops, including loops within larger groups. Members are sorted by path. Collapse each group before measuring the longest outgoing path in edges to a leaf. All members share its depth. Leaves and isolated files have depth zero.

For `A → B`, `B → A`, `B → C`, file B has fan-in 1, fan-out 2, and coupling 2. The cycle contains A and B. Its collapsed depth is 1 and C has depth 0. Only compare like graph versions and equivalent input coverage. See the [decision record](../decisions/009-Dependency-Graph.md).

### C# projects

Use `scan` with `.csproj` and `.cs` paths for project context. `dependency_graph` takes source alone. A project file contributes to input coverage and has no source node. Match explicit type positions by namespace, containing type, name and generic arity. Resolve qualified names, namespace imports, aliases and project-scoped global imports. A direct call can link to a unique member in another part of a partial type. Never infer an edge solely from a namespace or project import.

SDK projects own source beneath their directory by default. Honor literal `Compile Include`, `Compile Remove`, disabled default compile items and unconditional direct `ProjectReference` paths within the supplied root. A reference with `ReferenceOutputAssembly=false` grants no visibility. Either path separator works. Do not infer transitive references, evaluate conditions or expand MSBuild properties, globs or imports. Unsupported settings, missing project references and overlapping membership can leave links unresolved. Standalone files can link to uniquely identified standalone declarations.

The resolver uses structural evidence. It does not infer arbitrary call targets, load assemblies or resolve packages. Fully qualified external `System` references may be classified as external. Other missing types can remain unresolved. Cycles and forbidden pairs use confirmed file edges.

### Go modules

Pass `go.mod` alongside source files to `scan`. Read a single literal `module` directive, optionally double quoted. Missing, duplicate or unsupported module paths fail metadata coverage. Other directives have no effect. Import paths use slash-separated components containing letters and digits in ASCII or `-._~+`, up to 4096 bytes. Empty components and navigation segments are unsupported.

The nearest supplied module scopes each file. Match the module path exactly or with a slash boundary. Imports outside the module and imports without module metadata count as external. Resolve the remaining suffix as a directory inside the same module. An import links to every supplied non-test Go source declaring the target package. Test files can import packages. A missing directory, nested module boundary or conflicting package names leave the site unresolved. Imported paths exclude quote delimiters. Expansion is bounded at 250,000 package links per scan. Sites exceeding the remaining budget are unresolved. See [decision 020](../decisions/020-Go.md) for build and platform limitations.

### Python projects

Use `scan` with `.py`, `.pyi` and optional `pyproject.toml` inputs. The nearest supplied project directory scopes imports. With no project, use the scan root. Search the project directory and `src/` by default. Explicit setuptools `package-dir` with an empty key or `packages.find.where` replaces those defaults. Accept up to 64 distinct literal roots of at most 4096 bytes each within the project. Malformed or unsupported root settings fail metadata coverage.

Resolve absolute and dotted relative imports to a module or package initializer. For `from package import name`, try the submodule before the parent. Prefer source over a stub with the same stem. Suppress same-file edges. Keep conflicting candidates, missing targets and out-of-package relative paths unresolved. Recognize common standard library modules as external when no local candidate exists. No runtime imports, path mutation, build hooks, package installation or cross-project guesses.
