# 019 JavaScript and JSX

[JS1–JS4](../Development-Plan.md#js--javascript-and-jsx) extend the TypeScript analysis path. Use the MIT-licensed Tree-sitter JavaScript grammar for `.js`, `.jsx`, `.mjs` and `.cjs`. Its bundled parser and scanner build with the workspace C toolchain. Keep explicit language tags so consumers can distinguish JavaScript, JSX, TypeScript and TSX. Rust clients with exhaustive matches on `Language` need arms for `JavaScript` and `Jsx`.

Share declaration extraction, React analysis, [quality rules](../specifications/Rules.md#javascript-and-jsx) and the duplication group. Only the TypeScript grammars collect explicit type annotation evidence. The parser records syntax and lexical shadowing for simple CommonJS forms. Analysis resolves [static dependencies](../specifications/Metrics.md#resolution) using supplied logical paths. Multiple candidates remain ambiguous. Dynamic imports, computed requires, package manifests, path aliases and runtime module resolution remain outside this contract. Scans require no Node.js runtime or package installation.

The [snapshot marker](../specifications/Quality-Gates.md#javascript-snapshots) keeps old baselines usable when no JavaScript inputs are selected. [Generated JavaScript](../specifications/Reporting.md#discovery-limits) follows the context-only convention introduced in decision 017.
