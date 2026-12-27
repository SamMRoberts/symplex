use symplex_core::RuleId::*;

#[test]
fn local_rule_ids_are_stable() {
    let ids = [
        Cognitive,
        Cyclomatic,
        LogicalOperators,
        Nesting,
        Parameters,
        PhysicalLines,
        ConditionalState,
        Placeholder,
        Unwrap,
        ExplicitAny,
    ];
    assert_eq!(
        ids.map(|rule| rule.as_str()),
        [
            "quality.cognitive",
            "quality.cyclomatic",
            "quality.logical-operators",
            "quality.nesting",
            "quality.parameters",
            "quality.physical-lines",
            "react.conditional-state",
            "rust.placeholder",
            "rust.unwrap",
            "typescript.explicit-any",
        ]
    );
}
