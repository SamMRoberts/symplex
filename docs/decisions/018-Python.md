# 018 Python source, stubs and imports

[PY1–PY6](../Development-Plan.md#py--python-parsing-and-analysis) extend the approach in [decision 017](017-CSharp.md). Use the MIT-licensed Tree-sitter Python grammar with the workspace runtime and compile its bundled parser and scanner through the existing C toolchain. The CLI provides source and metadata bytes from one revision. Analysis reads TOML with the Rust `toml` crate using the parser and Serde features. No host interpreter, environment lookup or package execution participates in analysis.

The [resolver](../specifications/Metrics.md#python-projects) uses a static subset of Python package conventions. Dynamic imports, runtime path manipulation, custom import machinery, type inference and compiler validation remain outside the contract. Name binding is structural. Decorators, global and nonlocal declarations, class namespaces, wildcard imports and dynamic attributes can affect runtime lookup. Static evidence cannot establish every runtime target.

Stubs and generated code supply symbols, measurements, diagnostics and graph context. Findings anchored there and duplication candidates are suppressed. Record Python support separately in the [snapshot policy](../specifications/Quality-Gates.md#python-snapshots).

Rust consumers matching `Language` and `RuleId` exhaustively must handle new variants. Initialize additional `RuleOptions` fields explicitly or use `..Default::default()`. The CLI schema version stays unchanged.
