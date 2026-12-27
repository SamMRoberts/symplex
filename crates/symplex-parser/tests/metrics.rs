use symplex_core::{InputStatus, LogicalPath};
use symplex_parser::{
    BooleanOperator, ControlKind, ParameterKind, TokenKind, extract, extract_with_metrics,
};

#[test]
fn metric_facts_retain_source_order_and_correct_condition_and_token_spans() {
    let source = "// café\r\nfunction f(this: T, a: boolean) { if (a && (b || c)) return '&&'; }";
    let path = LogicalPath::new("f.ts").unwrap();
    let (parsed, symbols, facts) = extract_with_metrics(path.clone(), source.as_bytes()).unwrap();
    assert_eq!((parsed, symbols), extract(path, source.as_bytes()).unwrap());
    let f = &facts.callables[0];
    assert_eq!((f.first_row, f.last_row), (1, 1));
    assert_eq!(
        f.parameters,
        [ParameterKind::TypeOnlyThis, ParameterKind::Value]
    );
    assert_eq!(f.flow.controls[0].kind, ControlKind::If);
    let tests: Vec<_> = f
        .flow
        .booleans
        .iter()
        .map(|b| (b.operator, b.condition.unwrap().slice(source).unwrap()))
        .collect();
    assert_eq!(
        tests,
        [
            (BooleanOperator::And, "(a && (b || c))"),
            (BooleanOperator::Or, "(a && (b || c))")
        ]
    );
    assert!(
        facts
            .tokens
            .windows(2)
            .all(|pair| pair[0].span.end() <= pair[1].span.start())
    );
    assert_eq!(facts.tokens[0].kind, TokenKind::Comment);
    let literals: Vec<_> = facts
        .tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Literal)
        .map(|t| t.span.slice(source).unwrap())
        .collect();
    assert_eq!(literals, ["'&&'"]);
}

#[test]
fn missing_and_unexpected_tokens_do_not_create_phantom_callables() {
    for (name, source) in [
        ("broken.rs", include_str!("fixtures/broken.rs")),
        ("broken.ts", include_str!("fixtures/broken.ts")),
        ("broken.tsx", include_str!("fixtures/broken.tsx")),
    ] {
        let (parsed, symbols, facts) =
            extract_with_metrics(LogicalPath::new(name).unwrap(), source.as_bytes()).unwrap();
        assert_eq!(parsed.coverage.status, InputStatus::Incomplete);
        assert_eq!(parsed.coverage.diagnostics.len(), 2);
        assert_eq!(facts.callables.len(), 1);
        assert_eq!(facts.callables[0].span, symbols.declarations[0].span);
        assert_eq!(
            symbols.declarations[0].name.slice(source).unwrap(),
            "neighbor"
        );
    }
}

#[test]
fn recovery_does_not_reassign_a_damaged_functions_controls_to_file_scope() {
    let source = "function damaged() { if (a && b) f(1; } function good() {}";
    let (parsed, _, facts) =
        extract_with_metrics(LogicalPath::new("damaged.ts").unwrap(), source.as_bytes()).unwrap();
    assert_eq!(parsed.coverage.status, InputStatus::Incomplete);
    assert_eq!(facts.callables.len(), 1);
    assert!(facts.top_level.controls.is_empty());
    assert!(facts.top_level.booleans.is_empty());
}
