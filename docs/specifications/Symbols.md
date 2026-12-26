# Parsing and symbols

**Planned for A–C.** Use these contracts to write fixtures before introducing parser dependencies. [Architecture](../Architecture.md) defines the owners.

## Source locations

Use repository-relative logical paths and half-open UTF-8 byte ranges `[start, end)`. Permit an empty range at a valid character boundary, including end of file. Reject reversed ranges, offsets inside a code point, and offsets beyond the input. Keep byte offsets canonical across renderers. Display positions use one-based lines and one-based Unicode scalar columns. Count a tab as one scalar and CRLF as one line ending.

In `aé\nx` the span for `é` is `[1, 3)`. Byte 2 is invalid as a start. Byte 4 is line 2, column 1. A missing token can have a zero-width span. Invalid UTF-8 produces a file diagnostic with incomplete coverage.

## Language selection

| Extension | Grammar | Minimum fixture |
| --- | --- | --- |
| `.rs` | Rust | A generic function and two methods with the same name in different implementations |
| `.ts` | TypeScript | A type assertion such as `<User>value` and an exported arrow function |
| `.tsx` | TSX | A component returning `<User />` and a hook call |

The [TypeScript grammar crate](https://docs.rs/tree-sitter-typescript/latest/tree_sitter_typescript/) includes both dialects. Check grammar loading and query compilation for each supported language. Unsupported file types are outside discovery scope. An explicitly requested unsupported file needs an actionable diagnostic.

Check both unexpected syntax and inserted missing tokens during [Tree-sitter recovery](https://tree-sitter.github.io/tree-sitter/using-parsers/queries/1-syntax.html#the-missing-node). Keep unaffected declarations when reliable. Mark damaged regions and the file incomplete, and avoid definite claims about those regions.

## Extracted records

- A declaration carries its kind, name, path, enclosing scope, name and declaration spans, signature when available, and explicit visibility or export information. Distinguish declarations by scope and location within a scan.
- Record imports, exports, aliases, identifier references, and call sites separately. Include the enclosing callable, written name, and receiver text where relevant. Deduplicate identical captures while retaining distinct uses.
- In `store.get(id)`, the call to `get` is observed. The receiver could be a map or an application type. Represent unknown and multiple candidate targets explicitly. Keep candidates out of confirmed dependency counts.
- For React, recognize function and arrow component candidates, JSX tags, and hook calls. Distinguish intrinsic elements such as `div` from component references. Use import bindings where available. Label a naming heuristic as tentative. A component returning JSX and a helper merely starting with a capital letter need separate fixtures.

Compiler type checking, macro expansion, and dynamic dispatch resolution are outside this release. Do not erase unresolved uses from reports.
