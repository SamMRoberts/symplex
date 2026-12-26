# Configuration and reports

**Planned for G and H.** The current executable only supports `--version`. The following is an illustrative design for the future scan command. It is not an active configuration file or a stable wire format.

## Inputs and policy

The library accepts explicit source inputs and typed options. The CLI maps user input to those options. Proposed precedence from lowest to highest is mode defaults, repository configuration, then explicit CLI flags. Use the same effective rules, thresholds, and measurement versions for both sides of a comparison.

Expose scan inclusion and exclusion patterns, rule enablement, severity, thresholds, enforcement mode, baseline source, and output format. Validate unknown keys, conflicting baseline sources, unsupported schema versions, and invalid ranges before scanning. Report the key and reason. Avoid echoing file contents or sensitive values.

Paths are relative to an explicit root. Process only supported files within that root. Avoid symlink traversal, generated output, and hidden VCS data. Record what was intentionally excluded separately from files that failed to load.

## Shared result

Return the same findings, symbol records, measurements, coverage, and diagnostics to library callers and renderers. Include a schema version, effective policy, comparison status, and summary counts. Order records by logical path, byte range, kind, and stable ID, with a deterministic tie-breaker. Keep wall-clock timing and machine-specific paths out of reproducible output.

The following excerpt illustrates an incomplete local scan with two requested files and no findings from the one readable file.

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

Human output should name the relevant path, line, column, reason, and next action. In JSON mode, stdout contains one machine-readable document. Send progress and human diagnostics to stderr. Retain diagnostic records in the document so agents can identify incomplete coverage.

Verify byte-stable JSON across input permutations and consistency with [source spans](Symbols.md) and [quality decisions](Quality-Gates.md). Explicitly version incompatible changes and reject unsupported snapshot formats.
