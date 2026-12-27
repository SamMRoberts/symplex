use symplex_analysis::{Analysis, ByteSpan, InputStatus, LogicalPath, Target, analyze};

#[test]
fn member_candidates_aliases_repeated_uses_and_shadowing() {
    for (path, source) in [
        ("src/lib.rs", include_str!("fixtures/uses.rs")),
        ("src/lib.ts", include_str!("fixtures/uses.ts")),
        ("src/lib.tsx", include_str!("fixtures/uses.ts")),
    ] {
        let result = analyze(LogicalPath::new(path).unwrap(), source.as_bytes()).unwrap();
        assert_eq!(result.coverage.status, InputStatus::Complete);
        let alias = check_module_bindings(&result, source, path);
        check_calls(&result, source, alias);
        check_references(&result, source);
    }
}

fn check_module_bindings(result: &Analysis, source: &str, path: &str) -> ByteSpan {
    assert_eq!(result.imports.len(), 2);
    let import = result.imports[0];
    assert_eq!(import.name.unwrap().slice(source).unwrap(), "fetch");
    let alias = import.alias.unwrap();
    assert_eq!(alias.slice(source).unwrap(), "load");
    let export = result.exports[0];
    if path.ends_with(".rs") {
        assert_eq!(result.exports.len(), 2);
        assert_eq!(export.alias, Some(alias));
    } else {
        assert_eq!(import.source.slice(source).unwrap(), "\"./client\"");
        assert_eq!(export.name.unwrap().slice(source).unwrap(), "load");
        assert_eq!(export.alias.unwrap().slice(source).unwrap(), "read");
    }
    alias
}

fn check_calls(result: &Analysis, source: &str, alias: ByteSpan) {
    let calls = &result.calls;
    assert_eq!(calls.len(), 6);
    let run = result
        .declarations
        .iter()
        .find(|d| d.name.slice(source) == Ok("run"))
        .unwrap();
    assert!(
        calls
            .iter()
            .all(|call| call.callee.caller == Some(run.span))
    );
    for (call, receiver) in calls.iter().zip(["left", "right"]) {
        assert_eq!(
            call.callee.receiver.unwrap().slice(source).unwrap(),
            receiver
        );
        assert_eq!(call.callee.name.slice(source).unwrap(), "get");
        assert!(matches!(&call.callee.target,Target::Candidates(items) if items.len()==2));
    }
    assert_eq!(calls[2].span.slice(source).unwrap(), "load(id)");
    assert_ne!(calls[2].span, calls[3].span);
    for call in &calls[2..4] {
        assert_eq!(call.callee.target, Target::Binding(alias));
    }
    let shadow = source.find("load = other").unwrap();
    assert!(matches!(calls[4].callee.target, Target::Binding(name) if name.start()==shadow));
    assert_eq!(calls[5].callee.target, Target::Unknown);
}

fn check_references(result: &Analysis, source: &str) {
    let ids: Vec<_> = result
        .references
        .iter()
        .filter(|r| r.name.slice(source) == Ok("id"))
        .collect();
    assert_eq!(ids.len(), 5);
    assert!(
        ids.iter().all(
            |r| matches!(r.target,Target::Binding(s) if s.start()==source.find("id:").unwrap())
        )
    );
    assert!(result.references.windows(2).all(|w| w[0].name < w[1].name));
}

#[test]
fn recovery_excludes_broken_calls_and_resets_the_caller_at_callbacks() {
    let source = "function bad() { wrong(1; } function run() { list.map(x => get(x)); get(); }";
    let result = analyze(LogicalPath::new("test.ts").unwrap(), source.as_bytes()).unwrap();
    assert_eq!(result.coverage.status, InputStatus::Incomplete);
    let callers: Vec<_> = result
        .calls
        .iter()
        .map(|c| c.callee.caller.unwrap().slice(source).unwrap())
        .collect();
    let outer = "function run() { list.map(x => get(x)); get(); }";
    assert_eq!(callers, [outer, "x => get(x)", outer]);
}

#[test]
fn distinct_module_forms_and_qualified_calls() {
    let ts =
        "import './setup'; import Default, * as mod from 'pkg'; export * from 'other'; mod.go();";
    let result = analyze(LogicalPath::new("main.ts").unwrap(), ts.as_bytes()).unwrap();
    assert_eq!(result.imports.len(), 3);
    assert_eq!(
        result.exports[0].source.unwrap().slice(ts).unwrap(),
        "'other'"
    );
    assert_eq!(
        result.calls[0].callee.receiver.unwrap().slice(ts).unwrap(),
        "mod"
    );
    assert_eq!(result.calls[0].callee.target, Target::Unknown);
    let rs = "fn f() { use a::b as c; c(); a::b::<u8>(); }";
    let result = analyze(LogicalPath::new("main.rs").unwrap(), rs.as_bytes()).unwrap();
    assert_eq!(result.imports[0].caller, Some(result.declarations[0].span));
    assert_eq!(result.calls[1].callee.name.slice(rs).unwrap(), "b");
    assert_eq!(
        result.calls[1].callee.receiver.unwrap().slice(rs).unwrap(),
        "a"
    );
}

#[test]
fn damaged_function_parameters_never_shadow_neighboring_imports() {
    let ts = "import { load } from 'pkg'; function bad(load: Fn) { wrong(1; } function good() { load(); }";
    let result = analyze(LogicalPath::new("main.ts").unwrap(), ts.as_bytes()).unwrap();
    assert_eq!(result.coverage.status, InputStatus::Incomplete);
    let binding = result.imports[0].name.unwrap();
    assert_eq!(result.calls[0].callee.target, Target::Binding(binding));
    assert!(
        result
            .references
            .iter()
            .all(|r| r.name.slice(ts) != Ok("bad"))
    );
}

#[test]
fn rust_let_shadowing_starts_after_the_initializer_and_stops_at_block_end() {
    let source = "use a::read; fn run() { { let read = read(); read(); } read(); }";
    let a = analyze(LogicalPath::new("lib.rs").unwrap(), source.as_bytes()).unwrap();
    let import = a.imports[0].local_name().unwrap();
    assert_eq!(a.calls[0].callee.target, Target::Binding(import));
    assert!(
        matches!(a.calls[1].callee.target, Target::Binding(name) if name.start()==source.find("read =").unwrap())
    );
    assert_eq!(a.calls[2].callee.target, Target::Binding(import));
}
