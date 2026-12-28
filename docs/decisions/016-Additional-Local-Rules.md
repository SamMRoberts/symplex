# 016 Additional local rules

**Accepted for [AP14–AP41](../Development-Plan.md#ap-additional-local-rules).** Keep the [registry](014-Built-in-Rule-Registry.md), existing metric formulas, language set and dependency direction. The [catalog](../specifications/Rules.md#additional-local-checks) lists the 25 checks, their activation and known exclusions.

## Evidence and policy

Collect source spans and local structure during the existing parser walk. Restore enclosing function, loop and cleanup state at siblings. A nested function gets fresh control state. Analysis uses lexical targets where a rule needs binding evidence. No type checker, execution or cross-file inference is required. Skip uncertain matches. This favors precision over recall.

The five configurable counts apply to different units, including dispatches and classes. Register them as syntax rules with a maximum, measured evidence and a suggested value for explicit `on`. Keep the versioned callable metrics unchanged. The other additions use toggles. Use a separate Rust switch to preserve existing `rust.unwrap` behavior.

## Compatibility

The Rust API adds fields to `RuleOptions` and `LocalFacts`, variants to `RuleId` and a local `Evidence::Pattern` variant. Downstream exhaustive matches and struct literals may need updates. Prefer defaults with explicit overrides. Stable rule names and JSON schema v1 remain in use.

Keep the original twelve snapshot settings mandatory. A later addition can be absent only when its exact typed setting is disabled. The ten new defaults can change a CI verdict and require [migration](../specifications/Quality-Gates.md#upgrading-an-existing-baseline). An enabled review can block only when promoted. Preserve complexity-only isolation.

The credential rule identifies the sensitive name or API method. It never emits the literal or uses its value as identifying evidence. Tests check text, JSON, snapshots and comparison after changing only the value.
