# 012 — Terminal reports and help

**Accepted for [CLI1–CLI5](../Development-Plan.md#cli-terminal-reports-and-help).** A long list of findings can push the result off screen. A successful local exit can also hide incomplete coverage. People need to see what happened, which warnings matter and what to do next.

The CLI derives one verdict from the [shared report](010-Local-Scans.md) and [gate outcome](011-Quality-Gates.md). It prints the verdict before diagnostics and again after the summary. Group adjacent findings by path without changing their indices. Use the engine's blocking indices directly so the renderer never decides which rules fail a gate.

Keep color optional and local to each stream. Give every state a readable label and escape untrusted paths. Handle explicit help before loading project settings so users can recover even when configuration is broken.

The [human-readable layout](../specifications/Reporting.md#terminal-reports-and-help) changes. Automation should consume JSON. Existing scan exit codes, version output, the JSON schema and stored snapshots remain compatible.
