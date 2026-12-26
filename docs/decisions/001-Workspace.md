# 001 — One engine across four crates

**Accepted for the scaffold.** A Rust caller needs to analyze supplied inputs without invoking a binary. The CLI, CI, and agents also need identical rule behavior.

Keep shared types in core, grammar details in parser, policy and orchestration in analysis, and external I/O in CLI. Use one workspace lockfile and one set of lint settings. See the [dependency table](../Architecture.md).

A single library would make the parser boundary a convention. A crate per metric or rule would require public interfaces before the data flow is proven. Four members separate responsibilities while leaving implementation details inside their owner.

The analysis crate must provide a usable entry point independent of the CLI. Add a cross-interface parity test when the first end-to-end scan lands. Revisit crate boundaries if a concrete reuse need cannot fit this dependency direction.
