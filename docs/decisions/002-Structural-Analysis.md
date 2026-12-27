# 002 — Structural analysis with Tree-sitter

**Accepted for the first release.** Developers and agents need declaration locations and relationships in Rust, TypeScript, and TSX, including partially edited files.

Use language-specific grammars and queries to capture syntax. Keep definitions, observed references, and possible targets distinct. A method name does not establish a receiver type. Compiler integration and full semantic resolution are outside the first release.

This permits analysis without building the scanned project. Macro expansion, dynamic dispatch, aliases, and incomplete syntax can limit coverage. Document unsupported cases and require fixtures for both valid and damaged syntax. See [symbol contracts](../specifications/Symbols.md).
