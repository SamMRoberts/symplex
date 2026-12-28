use symplex_analysis::{DeclarationKind::*, InputStatus, LogicalPath, ParseError, analyze};

#[test]
fn rust_qualified_methods_signatures_and_recovery() {
    let source = include_str!("fixtures/items.rs");
    let path = LogicalPath::new("src/lib.rs").unwrap();
    let result = analyze(path.clone(), source.as_bytes()).unwrap();
    assert_eq!(result.coverage.path, path);
    assert_eq!(result.coverage.status, InputStatus::Incomplete);
    assert_eq!(result.coverage.diagnostics.len(), 1);
    let items = &result.declarations;
    let names: Vec<_> = items
        .iter()
        .map(|d| (d.kind, d.name.slice(source).unwrap()))
        .collect();
    assert_eq!(
        names,
        [
            (Module, "api"),
            (Struct, "First"),
            (Struct, "Second"),
            (Function, "été"),
            (Implementation, "First"),
            (Method, "run"),
            (Implementation, "Second"),
            (Method, "run"),
            (Function, "neighbor"),
        ]
    );
    assert_eq!(items[0].scope, None);
    assert_eq!(items[1].span.slice(source).unwrap(), "pub struct First;");
    assert_eq!(
        items[3].visibility.unwrap().slice(source).unwrap(),
        "pub(crate)"
    );
    assert_eq!(
        items[3].signature.unwrap().slice(source).unwrap(),
        "pub(crate) fn été<T>(x: T) -> T"
    );
    assert_eq!(items[3].name.start(), source.find("été").unwrap());
    assert_eq!(items[4].scope, Some(items[0].span));
    assert_eq!(items[5].scope, Some(items[4].span));
    assert_eq!(items[7].scope, Some(items[6].span));
    assert_ne!(items[5].name, items[7].name);
    assert_eq!(items[7].visibility, None);
    assert_eq!(items[8].scope, None);
}

#[test]
fn analysis_preserves_failures_and_isolates_inputs() {
    let path = LogicalPath::new("src/lib.rs").unwrap();
    let first = analyze(path.clone(), b"fn run() {}").unwrap();
    assert_eq!(first.declarations.len(), 1);
    assert_eq!(first.coverage.status, InputStatus::Complete);
    let failed = analyze(path.clone(), b"fn private() {}\xff").unwrap();
    assert_eq!(failed.coverage.status, InputStatus::Failed);
    assert!(failed.declarations.is_empty());
    assert_eq!(first, analyze(path, b"fn run() {}").unwrap());
    let other = LogicalPath::new("lib.rb").unwrap();
    assert_eq!(
        analyze(other.clone(), b""),
        Err(ParseError::UnsupportedExtension(other))
    );
}

#[test]
fn typescript_dialects_agree_on_exports_arrows_and_nested_methods() {
    let source = include_str!("fixtures/declarations.ts");
    for path in ["lib.ts", "lib.tsx"] {
        let result = analyze(LogicalPath::new(path).unwrap(), source.as_bytes()).unwrap();
        assert_eq!(result.coverage.status, InputStatus::Complete);
        let items = &result.declarations;
        let names: Vec<_> = items
            .iter()
            .map(|d| (d.kind, d.name.slice(source).unwrap()))
            .collect();
        assert_eq!(
            names,
            [
                (Interface, "Reader"),
                (Method, "read"),
                (Class, "Left"),
                (Method, "read"),
                (Function, "nested"),
                (Class, "Right"),
                (Method, "read"),
                (ArrowFunction, "read"),
                (Function, "outer"),
                (ArrowFunction, "read"),
                (Function, "nested"),
            ]
        );
        for (child, parent) in [(1, 0), (3, 2), (4, 3), (6, 5), (9, 8), (10, 9)] {
            assert_eq!(items[child].scope, Some(items[parent].span));
        }
        let exports: Vec<_> = items
            .iter()
            .filter(|d| d.export.is_some())
            .map(|d| d.name.slice(source).unwrap())
            .collect();
        assert_eq!(exports, ["Reader", "Left", "read", "outer"]);
        assert_eq!(
            items[3].visibility.unwrap().slice(source).unwrap(),
            "private"
        );
        assert_eq!(
            items[7].signature.unwrap().slice(source).unwrap(),
            "read = (id: number): number =>"
        );
        assert_eq!(
            items[7].export.unwrap().slice(source).unwrap(),
            "export const read = (id: number): number => id;"
        );
    }
}

#[test]
fn typescript_skips_damaged_declarations_and_anonymous_callbacks() {
    for path in ["lib.ts", "lib.tsx"] {
        let source = "function broken() { call(1; } run(() => 1); const good = () => 2;";
        let result = analyze(LogicalPath::new(path).unwrap(), source.as_bytes()).unwrap();
        assert_eq!(result.coverage.status, InputStatus::Incomplete);
        assert_eq!(result.declarations.len(), 1);
        assert_eq!(result.declarations[0].name.slice(source).unwrap(), "good");
    }
}

#[test]
fn a_broken_member_does_not_remove_the_scope_of_its_neighbor() {
    for (path, source) in [
        ("lib.rs", "impl A { fn broken() { f(1; } fn ok() {} }"),
        ("lib.ts", "class A { broken() { f(1; } ok() {} }"),
        ("lib.tsx", "class A { broken() { f(1; } ok() {} }"),
    ] {
        let a = analyze(LogicalPath::new(path).unwrap(), source.as_bytes()).unwrap();
        assert_eq!(a.coverage.status, InputStatus::Incomplete);
        let names: Vec<_> = a
            .declarations
            .iter()
            .map(|d| d.name.slice(source).unwrap())
            .collect();
        assert_eq!(names, ["A", "ok"]);
        assert_eq!(a.declarations[1].scope, Some(a.declarations[0].span));
    }
}
