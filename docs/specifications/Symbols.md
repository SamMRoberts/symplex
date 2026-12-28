# Parsing and symbols

**Implemented through C4.** [Architecture](../Architecture.md) defines the owners.

## Source locations

Use repository-relative logical paths and half-open UTF-8 byte ranges `[start, end)`. Permit an empty range at a valid character boundary, including end of file. Reject reversed ranges, offsets inside a code point, and offsets beyond the input. Keep byte offsets canonical across renderers. Display positions use one-based lines and one-based Unicode scalar columns. Count a tab as one scalar and CRLF as one line ending.

In `aé\nx` the span for `é` is `[1, 3)`. Byte 2 is invalid as a start. Byte 4 is line 2, column 1. A missing token can have a zero-width span. The boundary between CR and LF displays at the end of the preceding line. After LF, the next line begins at column 1, even at EOF.

`LogicalPath` preserves spelling and compares names case-sensitively. Supply UTF-8 names separated by `/`, without drive prefixes, backslashes, NULs, or empty, `.` or `..` components. This check performs no filesystem access. `SourceLocation::positions` and `ByteSpan::slice` recheck offsets against the supplied text.

Invalid UTF-8 produces a file-level `InvalidUtf8` diagnostic before span construction. The file has `Failed` status and no captures, so aggregate coverage is incomplete.

## Language selection

| Extension | Grammar | Minimum fixture |
| --- | --- | --- |
| `.rs` | Rust | A generic function and two methods with the same name in different implementations |
| `.js`, `.mjs`, `.cjs` | JavaScript | ES modules, CommonJS, methods and destructuring |
| `.jsx` | JavaScript with JSX | React components, nested elements and hooks |
| `.ts` | TypeScript | A type assertion such as `<User>value` and an exported arrow function |
| `.go` | Go | Functions, methods, interfaces, generics, package imports, range variables and function literals |
| `.py`, `.pyi` | Python | Decorated async methods, aliases, relative imports, comprehensions, lambdas and type stubs |
| `.cs` | C# | File-scoped namespaces, partial classes, records, local functions and lambdas |
| `.tsx` | TSX | A component returning `<User />` and a hook call |

The JavaScript grammar accepts JSX in all four JavaScript extensions. TypeScript annotations in JavaScript can produce recovery diagnostics. The [TypeScript grammar crate](https://docs.rs/tree-sitter-typescript/latest/tree_sitter_typescript/) includes both dialects. [The parser](../../crates/symplex-parser/src/lib.rs) selects by exact, case-sensitive extension. Unsupported file types are outside discovery scope. An unsupported explicit path returns `ParseError::UnsupportedExtension`. Inputs larger than `u32::MAX` bytes exceed Tree-sitter's byte range and return `ParseError::InputTooLarge`.

The parser compiles `(identifier) @identifier` separately against each selected grammar. It returns the checked byte ranges of non-missing matches in source order. A successful query can yield an empty vector. A query compilation failure returns `ParseError::Query` with the path and language.

During [Tree-sitter recovery](https://tree-sitter.github.io/tree-sitter/using-parsers/queries/1-syntax.html#the-missing-node), error nodes produce `UnexpectedSyntax` and inserted tokens produce zero-width `MissingToken` diagnostics. Coverage is `Incomplete` even when the tree yields identifiers. Preserve reliable neighboring facts and avoid definite claims about damaged regions.

## Extracted records

Use [`symplex_analysis::analyze(LogicalPath, &[u8])`](../../crates/symplex-analysis/src/lib.rs) for single-input analysis. The returned `Analysis` owns ordered facts, language and coverage. Pair each span with `coverage.path` and use `span.slice(source)` on the matching revision for exact text. Unsupported inputs and parser failures retain the [parser error contract](../decisions/005-Parser-Results.md). Invalid UTF-8 leaves all fact lists empty.

### Declarations and scopes

The declaration span identifies a declaration within one input. Follow `scope` to the enclosing declaration span to reconstruct the qualified name. Rust implementations use the written type as their name, so `impl A` and `impl B` can both declare `run`. The signature ends before the body, with trailing whitespace removed. Bodyless items use the entire declaration. Visibility records explicit Rust, C# and TypeScript modifiers.

Go records the package clause as a module, named types, aliases, interface methods, receiver methods, functions and individual variable and constant names. Uppercase initial letters mark exports. Grouped bindings use individual name spans and share the statement signature. Track parameters, receivers, local declarations, short declarations and range bindings structurally. Selector calls record a receiver. Import aliases bind explicitly. Without an alias the last path segment is a lexical candidate, which can differ from the declared package name. No type inference or cross-file binding is assumed. See [Go modules](Metrics.md#go-modules).

Python records classes, functions, methods and first simple assignment declarations. Decorated methods keep their class scope. Function and lambda scopes contain parameter and local bindings across branches. Comprehensions have a separate lexical extent. Calls record direct, attribute and dynamic forms. An import records each specifier with its module and optional alias. Future features introduce no local binding. See [Python projects](Metrics.md#python-projects) for import resolution.

C# maps namespaces to modules, records to classes, fields and properties to variable records, and constructors and operators to methods. Explicit accessors, local functions and lambdas retain their own execution boundaries. A `using` directive records the target and optional alias. Method overloads may share a name. Binding candidates alone do not identify a runtime target. See [project resolution](Metrics.md#c-projects).

Rust covers modules, structs, enums, unions, traits, implementations, type aliases, constants, statics, functions and methods. JavaScript and JSX cover classes, functions, methods, simple variables and bound arrow functions. Both TypeScript dialects cover named modules, classes, interfaces, enums, type aliases, functions, methods and simple variable declarators. A directly bound arrow or function expression uses its variable name and declarator range. For `export const run = () => read();`, the signature is `run = () =>` and the separate export range covers the full statement.

A damaged callable is skipped along with its parameters and body. A module, implementation, trait, class or interface with an intact header can still scope reliable siblings of a broken member. Always inspect coverage before interpreting missing records.

### References, calls and module syntax

- Record each use and call once per source occurrence, including repeated calls at distinct locations. A call carries the callee, full invocation range, enclosing callable and optional receiver. Anonymous callbacks use their own callable span. File-level uses have no caller.
- Rust `use` leaves retain the shared use argument, including grouped paths. Explicitly visible uses also produce re-exports. JavaScript and TypeScript record static named, default, namespace and side-effect imports, direct exports, export lists and re-exports. Aliases have their own name ranges.
- For JavaScript, recognize a direct `require` call with one string literal, including simple variable bindings and named object destructuring with aliases. Record direct `exports.name`, `module.exports` and `module.exports.name` assignments. Suppress CommonJS evidence where a local binding shadows the corresponding name.
- `Target::Binding` points to a local name span, including a visible parameter, variable or import alias. Type-only imports do not bind runtime calls. Rust `let` shadowing begins after the initializer. JavaScript and TypeScript `var` use the function scope. Multiple bindings in the same scope remain candidates.
- In `store.get(id)`, the written receiver is `store`. Even a single matching method is only a candidate. With no supported target evidence, the observed use remains `Target::Unknown`.

### React evidence

Uppercase functions and bound arrows returning JSX are component candidates. A capitalized helper returning a number is excluded. Each named opening or self-closing tag has one JSX use. Fragments can establish a JSX return without adding a name. Lowercase and hyphenated simple tags are intrinsic. Component references retain the root identifier's lexical binding when available, the immediate caller and the enclosing component candidate, including across a nested callback.

A hook-shaped name (`use` or `use` followed by an uppercase letter or digit) provides tentative evidence. A named import from `react`, including an alias, or a hook accessed on a default or namespace React import supplies binding evidence. This describes the written import only. A shadowed import cannot establish that evidence. Calls retain the nearest enclosing conditional arm, short-circuit right operand, switch case or loop body. A new callable resets this context. [E4](Rules.md#syntax-checks) uses the import and branch evidence for conditional state findings.

### Limits

The symbol entry point provides structural, single-input analysis. It does not evaluate code, expand macros, follow re-exports across files, infer receiver types, or model all destructuring, type namespaces, dynamic imports and control flow. Binding evidence and component candidates cannot establish runtime behavior. Preserve unresolved uses in reports and exclude candidates from confirmed dependency counts. See the [decision record](../decisions/006-Symbol-Analysis.md). A separate [dependency graph](Metrics.md#repository-graph) resolves supported file links without inferring symbol or call targets.
