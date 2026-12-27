use symplex_analysis::{InputStatus, LogicalPath, Metrics, analyze, analyze_with_metrics};

fn measure(file: &str, source: &str) -> Metrics {
    let result = analyze_with_metrics(LogicalPath::new(file).unwrap(), source.as_bytes()).unwrap();
    assert_eq!(result.analysis.coverage.status, InputStatus::Complete);
    result.metrics
}

#[test]
fn shape_counts_value_parameters_and_resets_at_callbacks() {
    // Rust lines 2–13, closure 6–8. Only the loop in the else-if reaches depth two.
    // TSX lines 1–8, callback 3–5. JSX wrappers contribute no depth.
    for (path, source, expected) in [
        (
            "view.rs",
            include_str!("fixtures/shape.rs"),
            [(12, 1, 2), (3, 1, 1)],
        ),
        (
            "view.tsx",
            include_str!("fixtures/shape.tsx"),
            [(8, 2, 1), (3, 1, 1)],
        ),
    ] {
        let path = LogicalPath::new(path).unwrap();
        let result = analyze_with_metrics(path.clone(), source.as_bytes()).unwrap();
        assert_eq!(result.analysis, analyze(path, source.as_bytes()).unwrap());
        assert_eq!(result.analysis.coverage.status, InputStatus::Complete);
        let calls = result.metrics.callables;
        let shapes: Vec<_> = calls
            .iter()
            .map(|c| (c.physical_lines, c.parameters, c.max_nesting))
            .collect();
        assert_eq!(shapes, expected);
        assert_eq!(
            calls[0].span,
            result
                .analysis
                .declarations
                .iter()
                .find(|d| matches!(
                    d.kind,
                    symplex_analysis::DeclarationKind::Method
                        | symplex_analysis::DeclarationKind::ArrowFunction
                ))
                .unwrap()
                .span
        );
    }
}

#[test]
fn shape_skips_signatures_and_type_only_this_and_counts_crlf_once() {
    let ts = "interface T { f(a: number): void }\r\nfunction f(this: T, x?: number) {\r\n  { work(); }\r\n}\r\n";
    let m = measure("view.ts", ts);
    assert_eq!(m.callables.len(), 1);
    let c = &m.callables[0];
    assert_eq!((c.physical_lines, c.parameters, c.max_nesting), (3, 1, 0));
}

#[test]
fn recovery_preserves_only_reliable_callable_metrics() {
    let path = LogicalPath::new("bad.rs").unwrap();
    let result = analyze_with_metrics(path.clone(), b"fn bad(){ f(1; } fn good() {}").unwrap();
    assert_eq!(result.analysis.coverage.status, InputStatus::Incomplete);
    assert_eq!(result.metrics.callables.len(), 1);
    assert_eq!(
        result.metrics.callables[0].span,
        result.analysis.declarations[0].span
    );
    let invalid = analyze_with_metrics(path, b"\xff").unwrap();
    assert_eq!(invalid.analysis.coverage.status, InputStatus::Failed);
    assert!(invalid.metrics.callables.is_empty());
}

#[test]
fn decisions_and_condition_maxima_are_local_to_each_callable() {
    for (path, source, expected) in [
        ("f.rs", "fn f() { work()?; }", (1, 0)),
        ("f.ts", "function f() { return user?.id ?? 0; }", (1, 0)),
        ("f.rs", "fn f() { if a && b { if c { work() } } }", (4, 1)),
        (
            "f.ts",
            "function f() { if (a && b) { if (c) { work(); } } }",
            (4, 1),
        ),
        // Two tested arms, wildcard fallback, one guard and one Boolean.
        (
            "f.rs",
            "fn f() { match x { 0 => a(), 1 if b && c => b(), _ => d() } }",
            (5, 1),
        ),
        (
            "f.ts",
            "function f() { switch (x) { case 1: case 2: return; default: break; } }",
            (3, 0),
        ),
        // Loop, catch, ternary, and three Boolean operators across two conditions.
        (
            "f.ts",
            "function f() { while ((a && b) || c) { try { f(); } catch { return d && e ? 1 : 0; } } }",
            (7, 2),
        ),
        (
            "f.tsx",
            "const View = () => <div>{ok && <Card/>}</div>;",
            (2, 0),
        ),
        ("f.rs", "fn f() { let _p = &&x; log!(a && b); }", (1, 0)),
    ] {
        let m = measure(path, source);
        let c = &m.callables[0];
        assert_eq!((c.cyclomatic, c.max_logical_operators), expected, "{path}");
    }
}

#[test]
fn callbacks_do_not_add_decisions_to_enclosing_conditions() {
    for (path, source) in [
        ("f.rs", "fn f() { list.map(|x| { if x { work() } }); }"),
        (
            "f.ts",
            "function f() { list.map(x => { if (x) work(); }); }",
        ),
    ] {
        let m = measure(path, source);
        let scores: Vec<_> = m.callables.iter().map(|c| c.cyclomatic).collect();
        assert_eq!(scores, [1, 2]);
    }
    let m = measure(
        "f.ts",
        "function f() { if (ok && list.some(x => x.a && x.b || x.c)) work(); }",
    );
    let scores: Vec<_> = m
        .callables
        .iter()
        .map(|c| (c.cyclomatic, c.max_logical_operators))
        .collect();
    assert_eq!(scores, [(3, 1), (3, 0)]);
}

#[test]
fn cognitive_penalizes_nesting_but_keeps_else_if_and_returns_flat() {
    for (rust, ts, score, depth) in [
        ("return;", "return;", 0, 0),
        (
            "if a { return; } if b { return; }",
            "if (a) return; if (b) return;",
            2,
            1,
        ),
        (
            "if a { if b { return; } }",
            "if (a) { if (b) return; }",
            3,
            2,
        ),
        (
            "if a && b { if c { work() } }",
            "if (a && b) { if (c) work(); }",
            4,
            2,
        ),
        (
            "if a {} else if b {} else if c {} else {}",
            "if (a) {} else if (b) {} else if (c) {} else {}",
            3,
            1,
        ),
        // One loop, two tests at depth one and an inner test at depth two.
        (
            "while x { if a {} else if b { if c {} } }",
            "while (x) { if (a) {} else if (b) { if (c) {} } }",
            8,
            3,
        ),
        (
            "match x { 1 => { if b {} }, 2 => (), _ => () }",
            "switch(x) {case 1: if (b) {} break; case 2: break; default: break;}",
            3,
            2,
        ),
    ] {
        for (path, source) in [
            ("f.rs", format!("fn f() {{ {rust} }}")),
            ("f.ts", format!("function f() {{ {ts} }}")),
        ] {
            let m = measure(path, &source);
            let c = &m.callables[0];
            assert_eq!((c.cognitive, c.max_nesting), (score, depth), "{path}");
        }
    }
}

#[test]
fn cognitive_counts_boolean_runs_in_source_order_per_condition() {
    // Four operators, three runs (&&, ||, &&). The second if starts a new run.
    for (path, source) in [
        (
            "f.rs",
            "fn f() { if a && (b && c || d) && e {} if a && b {} }",
        ),
        (
            "f.ts",
            "function f() { if (a && (b && c || d) && e) {} if (a && b) {} }",
        ),
    ] {
        let m = measure(path, source);
        let c = &m.callables[0];
        assert_eq!(
            (c.cognitive, c.cyclomatic, c.max_logical_operators),
            (6, 8, 4)
        );
    }
}

#[test]
fn cognitive_callbacks_reset_nesting_and_ignore_jsx_short_circuit_runs() {
    let m = measure(
        "f.tsx",
        "const List = () => { if (ok) return <div>{ok && list.map(x => x && y ? a : b)}</div>; };",
    );
    let scores: Vec<_> = m.callables.iter().map(|c| c.cognitive).collect();
    assert_eq!(scores, [1, 2]);
    let m = measure(
        "f.rs",
        "fn f() { if ok { list.map(|x| { if x && y {} }); } }",
    );
    let scores: Vec<_> = m.callables.iter().map(|c| c.cognitive).collect();
    assert_eq!(scores, [1, 2]);
}

#[test]
fn typed_receivers_loop_conditions_and_closure_delimiters_are_distinct() {
    let rust = "impl T { fn run(self: Box<Self>, a: bool) { while a && b { let f = || true; } } }";
    let m = measure("lib.rs", rust);
    let values: Vec<_> = m
        .callables
        .iter()
        .map(|c| {
            (
                c.parameters,
                c.cyclomatic,
                c.cognitive,
                c.max_logical_operators,
            )
        })
        .collect();
    assert_eq!(values, [(1, 3, 2, 1), (0, 1, 0, 0)]);
    let ts = "class A { run(this: A, {a, b}: Pair, ...items: number[]) { for (; a && b; ) { if (ok) continue; } } }";
    let m = measure("lib.ts", ts);
    let c = &m.callables[0];
    assert_eq!(
        (
            c.parameters,
            c.cyclomatic,
            c.cognitive,
            c.max_logical_operators
        ),
        (2, 4, 4, 1)
    );
}

#[test]
fn rust_let_chains_and_guards_retain_each_boolean_condition() {
    let rust = "fn f() { if let Some(y) = x && y && z {} match v { _ if a || b => (), _ => () } }";
    // Baseline + if + two && + guard + ||. The guard is nested in the match.
    let m = measure("f.rs", rust);
    let c = &m.callables[0];
    assert_eq!(
        (
            c.cyclomatic,
            c.cognitive,
            c.max_nesting,
            c.max_logical_operators
        ),
        (6, 6, 2, 2)
    );
}
