# Built-in rule design

**Planned for E and F.** Start with high-confidence local checks, then add findings that depend on a repository graph. These are candidate examples for the first fixtures. Additional rules need their own tests and review.

| Category | Example trigger | Counterexample or limit |
| --- | --- | --- |
| General quality | Function nesting exceeds a configured limit | A score equal to the limit passes |
| Rust | A call spelled `.unwrap()` outside a test | A string containing the same text is inert. A method name alone cannot prove a panic |
| TypeScript | Explicit `any` in a type annotation | A property named `any` has no bearing on this rule |
| React | An imported React `useState` call inside a component's conditional branch | Conditional `use` is permitted. An unrelated shadowing binding must not trigger the same finding |
| Architecture | A confirmed import crosses a configured forbidden boundary | An unresolved alias cannot establish a breach |
| Patterns in agent-generated code | An entire production function body is a placeholder such as `todo!()` | Documentation describing an unfinished example is not a stub. Never infer authorship |

See [React's hook rule](https://react.dev/reference/eslint-plugin-react-hooks/lints/rules-of-hooks) for the conditional `use` exception. A syntactic match is evidence of a pattern. A claim about runtime behavior requires additional evidence.

## Rule contract

Give each rule a stable ID, category, supported languages, default severity, explicit prerequisites, and a short explanation of the risk. Document known false positives and a useful remediation. Require positive, negative, and boundary fixtures for each supported dialect.

A finding includes rule ID, path, primary span, enclosing symbol when present, severity, confidence, supporting evidence, and an actionable message. Include measured value, threshold, and direction for metric violations. Keep severity independent of confidence. Mark heuristic findings for review and exclude them from blocking defaults.

For example, identify the span of a conditional hook call and describe the enclosing branch. If the binding cannot be identified, downgrade the claim or skip the rule with a diagnostic. Do not invent a React import.

Rules read existing facts and measurements. Keep filesystem access, terminal formatting, and process exit decisions outside individual checks. Match [baseline identities](Quality-Gates.md) independently of localized wording or line numbers.
