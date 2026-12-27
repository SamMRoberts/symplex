# 005 — Single-input parser results

**Accepted for [B1–B4](../Development-Plan.md#b-tree-sitter-integration).** A caller needs to distinguish a successful query with no matches, partial syntax and a failure to initialize the parser or query.

Use `parse(LogicalPath, &[u8]) -> Result<ParsedInput, ParseError>`. Select the grammar from the path and compile the identifier query against that grammar. Use one tree for diagnostics and captures. Return only owned facts so callers can release the source and the parser can drop the tree.

Keep source diagnostics in [input coverage](../specifications/Reporting.md#input-coverage). Invalid UTF-8 leaves no usable facts. A recovered tree can still yield identifiers. Keep unsupported paths, oversized inputs, initialization failures, missing trees and invalid parser ranges in a typed parser error. Callers must account for these failed inputs when aggregating coverage. This keeps Tree-sitter details inside the parser and preserves the [shared contracts](004-Shared-Contracts.md).
