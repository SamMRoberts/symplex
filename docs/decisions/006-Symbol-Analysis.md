# 006 — Single-input symbol analysis

**Accepted for [C1–C4](../Development-Plan.md#c-symbol-extraction-and-structural-relationships).** Callers need to connect declarations, uses and imports while retaining coverage for partially edited files.

Add `symplex_analysis::analyze(LogicalPath, &[u8]) -> Result<Analysis, ParseError>`. Analysis depends directly on core and parser and re-exports the caller-facing contracts. The existing [parser entry point](005-Parser-Results.md) remains available. Its companion `extract` walks the same tree used for diagnostics and identifier captures, then releases it. All syntax handles stay in the parser.

Group checked byte spans under the input path in coverage. This keeps source text out of owned results and avoids a copy of every enclosing scope on each nested declaration. Consumers need the matching buffer to read the written names and signatures. The parent declaration span and the immediate caller span serve different purposes when a callback has no declaration.

The parser records lexical extents, calls, branch context and JSX returns. Analysis uses those facts to associate local bindings and distinguish [tentative React evidence](../specifications/Symbols.md#react-evidence) from explicit imports. Method candidates remain separate from lexical bindings. No filesystem access, dependency graph or rule execution is required.
