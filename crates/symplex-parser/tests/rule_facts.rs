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
