use symplex_core::LogicalPath;
use symplex_parser::{extract_for_checks, extract_with_metrics};

#[test]
fn empty_dot_calls_keep_test_context_and_the_original_call_index() {
    let source = b"#[test] fn sample(){ x.run(); } fn f(){ X::run(); y.load(1); y.load(); }";
    let path = LogicalPath::new("a.rs").unwrap();
    let (parsed, symbols, metrics, local) = extract_for_checks(path.clone(), source).unwrap();
    assert_eq!(
        (parsed, symbols, metrics),
        extract_with_metrics(path, source).unwrap()
    );
    let calls: Vec<_> = local
        .empty_methods
        .iter()
        .map(|m| (m.call_index, m.in_test))
        .collect();
    assert_eq!(calls, [(0, true), (3, false)]);
}

#[test]
fn annotations_keep_nested_predefined_types_and_skip_unannotated_values() {
    let source = "let a: Array<string | any> = load(); let b = any;";
    for file in ["a.ts", "a.tsx"] {
        let (_, symbols, _, local) =
            extract_for_checks(LogicalPath::new(file).unwrap(), source.as_bytes()).unwrap();
        let types: Vec<_> = local
            .annotated_types
            .iter()
            .map(|t| {
                assert_eq!(t.owner, Some(symbols.declarations[0].span));
                assert_eq!(t.annotation.slice(source).unwrap(), ": Array<string | any>");
                t.span.slice(source).unwrap()
            })
            .collect();
        assert_eq!(types, ["string", "any"]);
    }
}

#[test]
fn sole_macro_invocations_preserve_non_placeholder_names_and_test_context() {
    let source = "fn run(){ log!(); } #[test] fn sample(){ todo!() } fn mixed(){ f(); log!(); }";
    let (_, symbols, _, local) =
        extract_for_checks(LogicalPath::new("a.rs").unwrap(), source.as_bytes()).unwrap();
    assert_eq!(local.macro_bodies.len(), 2);
    let plain = local.macro_bodies[0];
    assert_eq!(plain.owner, symbols.declarations[0].span);
    assert_eq!(plain.name.slice(source).unwrap(), "log");
    assert_eq!(plain.span.slice(source).unwrap(), "log!()");
    assert!(!plain.in_test);
    assert!(local.macro_bodies[1].in_test);
}

#[test]
fn duplicate_extraction_keeps_whole_tokens_and_skips_damaged_bodies() {
    for (path, source) in [
        (
            "x.ts",
            "function bad(){f(; } function f(price,tax){let total = price /*cost*/ * tax;}",
        ),
        (
            "x.tsx",
            "function f(price,tax){let total = price /*cost*/ * tax;}",
        ),
        (
            "x.rs",
            "fn f(price:i32,tax:i32){let total = price /*cost*/ * tax;}",
        ),
    ] {
        let file = symplex_core::LogicalPath::new(path).unwrap();
        let (_, _, _, local) =
            symplex_parser::extract_for_checks(file.clone(), source.as_bytes()).unwrap();
        assert!(local.duplicates.is_none());
        let (_, _, metrics, local) =
            symplex_parser::extract_selected(file, source.as_bytes(), true, false).unwrap();
        assert!(local.literals.is_none());
        let duplicates = local.duplicates.unwrap();
        assert_eq!(duplicates.blocks.len(), 1);
        let statement = duplicates.blocks[0].statements[0];
        let tokens = metrics.tokens.iter().filter(|t| {
            t.span.start() >= statement.start()
                && t.span.end() <= statement.end()
                && t.kind != symplex_parser::TokenKind::Comment
        });
        assert_eq!(tokens.count(), 7);
        assert_eq!(duplicates.bindings.len(), 3);
    }
}

#[test]
fn control_facts_isolate_callbacks_and_ignore_damaged_functions() {
    let source =
        "function bad(){return (; } function ok(){while(flag){run(()=>{return 3;});} return 1;}";
    let (parsed, _, _, local) =
        extract_for_checks(LogicalPath::new("a.ts").unwrap(), source.as_bytes()).unwrap();
    assert_eq!(
        parsed.coverage.status,
        symplex_core::InputStatus::Incomplete
    );
    let functions = local
        .additional
        .functions
        .iter()
        .map(|f| (f.span.slice(source).unwrap(), f.returns, f.depth))
        .collect::<Vec<_>>();
    assert_eq!(
        functions,
        [
            (
                "function ok(){while(flag){run(()=>{return 3;});} return 1;}",
                1,
                1
            ),
            ("()=>{return 3;}", 1, 0)
        ]
    );
}
