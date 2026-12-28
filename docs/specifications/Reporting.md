# Configuration and reports

**Implemented in G1–G4, H1–H4 and [CLI1–CLI5](../Development-Plan.md#cli-terminal-reports-and-help).** Run `symplex scan ROOT --local` for local defaults. Supply an explicit directory. `symplex --version` prints the package version. See [comparisons and quality gates](Quality-Gates.md) for enforcement examples.

## Input coverage

Supply one `InputCoverage` per [logical path](Symbols.md#source-locations) to `Coverage::new`. Duplicate paths return `DuplicateInput`. A `Complete` input finished processing and an `Excluded` input was deliberately skipped. An `Incomplete` input can retain useful facts. A `Failed` input has no usable results. Either of the latter two makes `is_complete()` false. Callers must account for every input, including unreadable files.

`Coverage::diagnostics()` pairs each diagnostic with its path, ordered by path, byte start, byte end, then diagnostic code. File-level diagnostics precede spans within a path. A diagnostic carries a typed code and an optional byte span. It retains no source buffer or excerpt.

## Inputs and policy

Start with local or CI defaults, apply the optional `symplex.json` in the scan root, then apply explicit CLI flags. Each layer must be valid. Rule and severity assignments override individual IDs. Other supplied options replace the corresponding setting, including the entire list for a repeated flag. No parent directory or user settings are consulted.

| Config key | CLI flag | Value and default |
| --- | --- | --- |
| `schema_version` | — | Optional integer 1 |
| `include` | `--include GLOB` | Array of file globs. Empty selects all supported files |
| `exclude` | `--exclude GLOB` | Array of file or directory globs. Exclusion wins, empty by default |
| `max_bytes` | `--max-bytes N` | Per-file bytes from 1 through 16777216, default 1048576 |
| — | `--complexity-only` | Check only cyclomatic and cognitive complexity for this invocation |
| `rules` | `--rule ID=VALUE` | Array of assignments. Use `on` or `off` for toggles. Callable maxima take an unsigned 64-bit integer or `off`. Optional reviews also accept positive minima or paired maxima as documented in the [rule table](Rules.md#anti-pattern-policy) |
| `severity` | `--severity ID=LEVEL` | Array of overrides, `info` or `warning`. Defaults follow the [rule table](Rules.md). Severity alone never enables a rule |
| `forbid` | `--forbid FROM=TO` | Array of logical path pairs for [forbidden imports](Rules.md#architecture-checks). Empty disables this rule |
| `mode` | `--mode MODE` | `advisory` locally, `ratcheting` in CI. Also accepts `strict`, `regression` (alias `regression-based`) |
| `git` | `--git REV` | Single locally available Git commit revision |
| `baseline` | `--baseline PATH` | Read a reviewed snapshot relative to the scan root |
| — | `--write-baseline PATH` | Explicit snapshot generation only |
| — | `--ci` or `--local` | Override CI detection for this invocation |
| `format` | `--format FORMAT` | `text` by default, or `json` |

Standard scans include the [anti-pattern policy](Rules.md#anti-pattern-policy) and [additional local checks](Rules.md#additional-local-checks). The five additional maxima also accept `on` for their suggested limits. Repeat a list flag once per entry. Unknown keys, duplicate keys, duplicate scalar flags, repeated assignments to the same ID within one list, invalid values and unsupported versions fail before discovery. Choose at most one baseline source or write operation per layer. A CLI selection replaces the repository selection. Only the command line can request a write.

For example, in a repository with `ui` and `db` directories, this configuration warns about direct UI imports of database code and callables with more than four parameters.

```json
{
  "schema_version": 1,
  "include": ["ui/**/*.tsx", "db/**/*.ts"],
  "exclude": ["**/*.test.ts"],
  "rules": ["quality.parameters=4", "architecture.cycle=on"],
  "severity": ["typescript.explicit-any=info"],
  "forbid": ["ui=db"],
  "format": "json"
}
```

Running `symplex scan . --rule quality.parameters=6 --format text` keeps the path filters, cycle check, severity and forbidden boundary, changes the maximum to six and prints text.

### Complexity-only scans

`symplex scan . --complexity-only` sets inclusive defaults of 10 for `quality.cyclomatic` and 15 for `quality.cognitive`. Project settings override these defaults. Explicit `--rule` and `--severity` assignments take precedence regardless of flag order. Use `off` to disable either limit.

Symplex validates all settings, then discards unrelated rules, severity overrides and forbidden imports before analysis. Only the selected complexity violations appear as findings or affect the gate. Coverage, diagnostics, raw JSON measurements and graph data remain available.

Git comparisons apply the same policy to both revisions. A snapshot with a different effective policy is incompatible. Write a new snapshot with matching settings before comparing.

### Discovery limits

- Match case-sensitive slash-separated paths relative to the root. Use `*` within a component and `**` across directories. Regular `.rs`, `.go`, `.ts`, `.tsx`, `.js`, `.jsx`, `.mjs`, `.cjs`, `.cs`, `.py` and `.pyi` files supply source bytes. JSON uses `csharp` as the C# language tag. Never execute source or plugins.
- Prune `.git`, `.hg`, `.svn`, `node_modules`, `target`, `dist`, `build`, `coverage`, `.next` and `out`. Record each pruned directory once. Unsupported files, links, special files and filtered paths count as exclusions. A linked root or configuration file is an error. Unix traversal opens children relative to directory handles with no-follow checks. On other systems keep the tree stable during a scan because path checks and opens are separate.
- Limit configuration to 64 KiB, discovery to 50,000 entries and descent to 64 directories below the root. Invalid logical names or exceeding a traversal limit aborts the invocation. Narrow the root or exclude a directory to avoid descending into it.
- Visit sorted entries depth first. Retain up to 64 MiB of source bytes across files. A file exceeding the remaining budget or per-file limit fails with `too_large`. Read failures produce `unreadable`. Never analyze a truncated prefix.

The JSON language tag is `javascript` for `.js`, `.mjs` and `.cjs`, and `jsx` for `.jsx`. A JavaScript filename ending in `.generated` before the extension, or a leading line or block comment in the first 16 lines containing `@generated`, `<auto-generated` or both `generated` and `do not edit`, marks generated code. Keep coverage, diagnostics, measurements and graph context. Suppress findings anchored there and exclude it from duplicate matching.

Go sources use the JSON tag `go`. Local and Git discovery skip Go sources and module metadata under `vendor`. Include [go.mod metadata](Metrics.md#go-modules) when Go is selected, subject to exclusions and byte limits. A leading `// Code generated … DO NOT EDIT.` line before source marks context-only code. Keep symbols, diagnostics, metrics and graph edges. Suppress findings anchored there and omit the file from duplication. Missing or repeated package clauses and standalone top-level statements make coverage incomplete.

Python sources use the JSON language tag `python`. Local and Git discovery skip `.venv`, `venv`, `site-packages`, `.tox`, `.nox`, `__pycache__`, `.pytest_cache`, `.mypy_cache` and `.ruff_cache`. Include [project metadata](Metrics.md#python-projects) when Python is selected, subject to explicit exclusions and byte limits. Stubs, `_pb2.py`, `_pb2_grpc.py` and `.generated.py` files provide context only. A leading comment in the first 16 lines containing `@generated`, `<auto-generated` or both `generated` and `do not edit` has the same effect. Parse diagnostics still count toward coverage.

C# scans read bounded `.csproj` metadata even with a source include such as `**/*.cs`. Explicit exclusions win. Skip C# sources and metadata under `bin` and `obj` while retaining other languages, including Rust `src/bin`. Invalid project XML, excessive nesting or unreadable metadata prevents a complete comparison. The XML reader rejects DTDs and limits documents to 50,000 nodes and 64 levels. Git reads each revision’s own files.

Generated C# sources remain visible in coverage, symbols, measurements and dependencies. Recognize `.g.cs`, `.g.i.cs`, `.generated.cs`, `.Designer.cs` and a leading `<auto-generated` comment within the first 16 lines. Exclude them from duplication and suppress findings anchored there. A malformed generated input still affects coverage.

## Shared result

[`symplex_analysis::scan`](../../crates/symplex-analysis/src/report.rs) accepts pairs of `LogicalPath` and `ScanInput` plus a borrowed `ScanPolicy`. Use `Source(&[u8])`, `Excluded`, `Unreadable` or `TooLarge`. Each scan owns its results and performs no I/O. Duplicate paths reject the scan. Other failures remain in the report alongside usable files. The [library tests](../../crates/symplex-analysis/tests/report.rs) exercise input permutations and empty follow-up scans.

### Terminal reports and help

`symplex --help` gives a quick start. `symplex scan --help` groups options by task. Both exact commands print to stdout and exit 0 before reading project settings. A missing directory, unexpected arguments and invalid option values such as `--git --help` still produce an error on stderr and exit 2.

The first and last lines of each text report give the same verdict. Symplex flushes the opening line before writing diagnostics to stderr. It shows every finding once under its escaped path, in report order. Each entry gives a one-based Unicode line and column, severity, stable rule ID and next action. Measured findings include the score and maximum. Architecture findings identify the target. Only indices in the engine's `blocking` list receive the `[BLOCKING]` label.

The summary counts fully checked files (`analyzed - incomplete`), incomplete files and failed files separately. These three counts add up to `requested`. Exclusions are separate. The report also shows finding and graph totals, the gate and mode for scans, and comparison details when available. Snapshot writes show the destination and any known revision.

| Verdict | Interpretation |
| --- | --- |
| `SCAN COMPLETE` or `FINDINGS DETECTED` | A plain local scan finished without requesting a gate. |
| `NO MATCHING FILES` | No inputs matched. Check the directory and filters. |
| `QUALITY GATE PASSED` or `QUALITY GATE FAILED` | The engine made a decision. A passing report can include warnings. |
| `ANALYSIS INCOMPLETE` | Usable findings remain visible. The final line distinguishes tolerated partial results from a failed required check. |
| `SCAN FAILED` | All requested inputs failed. |
| `COMPARISON INCOMPLETE` | The current scan completed but the comparison could not produce a decision. |
| `SNAPSHOT WRITTEN` or `SNAPSHOT WRITE FAILED` | The requested write succeeded or failed. No gate ran. |

Color and emphasis depend on the terminal attached to each stream. Set `NO_COLOR` to disable styling. Redirected output, JSON and version responses stay plain. Scripts that parse the previous layout should use the versioned JSON report.

### JSON schema version 1

In JSON mode stdout contains exactly one document for a scan, including partial and entirely failed reports. Invocation errors produce only stderr. The [CLI tests](../../crates/symplex-cli/tests/cli.rs) check byte stability across roots and creation orders. No timestamps, absolute machine paths or source excerpts appear in the document.

| Field | Interpretation |
| --- | --- |
| `schema_version` | Integer 1. Version incompatible changes separately from measurement and graph conventions |
| `policy` | Effective `mode`, Boolean `ci`, measurement and graph versions, effective filters, per-file budget, rules and severity overrides. Rule values include booleans, numeric maxima, an array of forbidden pairs, objects with `minimum` or with `methods` and `complexity`, and null for disabled limits |
| `coverage` | Ordered `inputs` with path and status. `requested` excludes intentional skips. `analyzed` counts complete plus incomplete files. Check `complete`, `incomplete`, `failed` and `excluded` separately |
| `files` | Usable files ordered by path, with language, [symbol records](Symbols.md#extracted-records) and [versioned metrics](Metrics.md). Missing measurements carry an `unavailable` reason |
| `graph` | Confirmed edges and sites, external and unresolved references, and [graph metrics](Metrics.md#repository-graph). Failed inputs remain nodes. Exclusions do not participate |
| `findings` | [Rule ID](Rules.md), path, primary span, optional owner, effective severity, confidence, actionable message and typed evidence. Order by path, start, end, ID and then target |
| `diagnostics` | Path, code and optional span in coverage order. Includes `unresolved_state_binding` for a skipped rule check, which leaves parse coverage unchanged |
| `summary` | Counts of findings, diagnostics, edges and unresolved references |
| `comparison`, `gate` | Comparison is `not_requested`, `complete` or `incomplete`. Gate is `unevaluated`, `pass` or `fail` |
| `comparison_error` | Failure code or null. Also check coverage for tolerated local failures |
| `baseline_source`, `baseline_revision` | `git`, `snapshot`, `write_baseline` or null, and the full commit ID when known |
| `baseline_coverage`, `baseline_diagnostics` | Present after a Git target scan. Target counts, completeness and path-specific diagnostics are independent of the current scan |
| `changes` | Present after evaluation. `added`, `worsened` and `improved` index current findings. `removed` indexes baseline findings. Indices start at zero. Lists are empty without a comparison |
| `blocking` | Zero-based current finding indices responsible for a failed gate. An empty list alone does not establish a pass |

Additional syntax findings use `pattern` for evidence at the primary span and `measured` for numeric maxima. Credential spans identify the sensitive name or method. Other AP findings add `empty_handler`, `mutable_binding`, `unreferenced`, `unreachable` (exit span), `class` (both counts and maxima), `repeated` (count, minimum and locations) and `duplicate` (token count and peer path and span) evidence. The text report includes related positions. Literal contents stay out of reports and snapshots. A `duplication_limit` diagnostic marks incomplete coverage.

Spans use zero-based, half-open UTF-8 byte offsets `{"start":0,"end":3}`. Names, signatures and receivers are spans into the same source revision. A report without findings can still be partial. For example, this excerpt omits the input list and other sections of a two-file report.

```json
{
  "schema_version": 1,
  "coverage": { "requested": 2, "analyzed": 1, "complete": false },
  "findings": [],
  "diagnostics": [
    { "path": "src/view.tsx", "code": "unreadable" }
  ],
  "gate": "unevaluated"
}
```

### Exit codes

A completed passing or advisory run returns 0, including an empty local directory or a local advisory partial scan with usable input. A failed gate returns 1. Invalid invocation, root, configuration or discovery limits return 2. Required coverage or baseline failures, failed scans without usable files and output failures return 3. Agents must inspect coverage even on exit 0. See [failure precedence](Quality-Gates.md#incomplete-results).
