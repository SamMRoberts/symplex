# 007 — Versioned single-input metrics

**Accepted for [D1–D5](../Development-Plan.md#d-complexity-and-maintainability).** A Rust caller needs comparable measurements alongside the symbols and coverage of one revision. Existing [symbol callers](006-Symbol-Analysis.md) can keep using `analyze` without the cost of collecting tokens and control flow.

Add `analyze_with_metrics(LogicalPath, &[u8]) -> Result<MeasuredAnalysis, ParseError>`. Its parser companion `extract_with_metrics` collects both sets of facts before dropping the same tree. The parser identifies callable spans, parameter forms, control structures, Boolean conditions and lexical tokens. Analysis owns the [counting conventions](../specifications/Metrics.md) and formulas. Dependencies and CLI behavior stay unchanged.

Use the callable span to associate measurements with a declaration or anonymous expression. Charge control flow and tokens to the innermost callable for a consistent local maintainability index. Calculate file totals independently to avoid double counting shared lines or nested tokens. Withhold the aggregate for partial or failed coverage. Preserve typed reasons for unavailable measurements.

Version 1 establishes the first scoring baseline. Earlier symbol-only results have no comparable scores. A changed counting rule, scope, token table or formula requires a version bump and compatibility review. Policy, findings and baseline storage belong to later milestones.
