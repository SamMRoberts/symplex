# 017 C# in mixed repositories

[CS1–CS28](../Development-Plan.md#cs-c-parsing-and-analysis) extend the language set in decision 016. Keep the workspace dependency direction. Use a C# grammar in the parser, supply bounded project inputs from the CLI, and resolve structural relationships in analysis. No SDK, MSBuild evaluation, source execution or external XML resolution. Keep uncertain targets out of architecture checks.

Generated declarations participate in binding and graph analysis. Suppress findings originating in generated code. Preserve incomplete coverage and keep explicitly excluded inputs outside the graph. Scope new baseline policy to C# so historical Rust and TypeScript snapshots remain usable.

## Library compatibility

The existing `scan` signature accepts project files alongside source inputs. Rust callers with exhaustive matches on `Language` or `RuleId` must cover the new variants. Callers constructing `RuleOptions` with every field must supply the new toggles or use `..Default::default()`.

## Rule applicability

Reuse the six numeric limits, graph and duplication rules. Apply shared control flow, local binding, class and literal rules where C# syntax provides matching evidence. Reuse empty handlers, catch-all, escaping throws, blocking async and credential checks. Skip uncertain partial members. Keep Rust, TypeScript and React rules language specific. Do not infer TS object keys, literal exceptions or returns from finally in C#. Reserve distinct C# rules for direct rethrows, async void, resource return and cleanup, null access and propagation, shared lock targets and repeated HTTP clients. See the [catalog](../specifications/Rules.md) for defaults.
