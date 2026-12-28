use symplex_analysis::*;
fn path(s: &str) -> LogicalPath {
    LogicalPath::new(s).unwrap()
}
fn report(inputs: &[(&str, &str)], policy: &ScanPolicy) -> Report {
    scan(
        inputs
            .iter()
            .map(|(p, s)| (path(p), ScanInput::Source(s.as_bytes()))),
        policy,
    )
    .unwrap()
}

#[test]
fn declarations_bindings_and_receivers() {
    let text = r#"package demo
import h "example.com/app/helper"
type Café[T any] struct { Value T }
type Reader interface { Read() }
type ID = int
const A, B = 1, 2
var X, y int
func (c *Café[T]) Run(a, b bool, rest ...int) {
    f := func(v int) { if v > 0 { h.Print(v) } }
    if a && b { for _, n := range rest { f(n) } }
    c.Read()
}
"#;
    let m = analyze_with_metrics(path("a.go"), text.as_bytes()).unwrap();
    let a = &m.analysis;
    assert_eq!(a.coverage.status, InputStatus::Complete);
    assert_eq!(
        a.declarations
            .iter()
            .map(|d| d.name.slice(text).unwrap())
            .collect::<Vec<_>>(),
        [
            "demo", "Café", "Reader", "Read", "ID", "A", "B", "X", "y", "Run", "f", "n"
        ]
    );
    assert_eq!(a.declarations[1].kind, DeclarationKind::Struct);
    assert_eq!(a.declarations[3].scope, Some(a.declarations[2].span));
    assert_eq!(a.declarations[9].kind, DeclarationKind::Method);
    assert_eq!(
        a.imports[0].source.slice(text),
        Ok("example.com/app/helper")
    );
    assert_eq!(a.calls[0].kind, CallKind::Member);
    assert_eq!(
        a.calls[1].callee.target,
        Target::Binding(a.declarations[10].name)
    );
    assert_eq!(a.calls[2].callee.receiver.unwrap().slice(text), Ok("c"));
    for name in ["h", "v", "a", "b", "rest", "n", "c"] {
        assert!(
            a.references
                .iter()
                .any(|r| r.name.slice(text) == Ok(name) && matches!(r.target, Target::Binding(_))),
            "{name}"
        );
    }
    assert_eq!(
        m.metrics
            .callables
            .iter()
            .map(|f| (
                f.parameters,
                f.cyclomatic,
                f.cognitive,
                f.max_nesting,
                f.max_logical_operators
            ))
            .collect::<Vec<_>>(),
        [(3, 4, 4, 2, 1), (1, 2, 1, 1, 0)]
    );
}

#[test]
fn switch_select_and_conditions() {
    let src = b"package p\nfunc run(x any, ch chan bool, a,b bool) {\nfor a || b { break }\nswitch a {case true: f(); default: g()}\nswitch x.(type){case int,string: f(); case bool:g()}\nselect {case <-ch: f(); default: g()}\n}\n";
    let m = analyze_with_metrics(path("main.go"), src).unwrap();
    assert_eq!(m.analysis.coverage.status, InputStatus::Complete);
    let f = &m.metrics.callables[0];
    assert_eq!(
        (
            f.parameters,
            f.cyclomatic,
            f.cognitive,
            f.max_logical_operators
        ),
        (4, 7, 5, 1)
    );
}

#[test]
fn go_recovery() {
    let text = "package p\nfunc bad() { x := }\nfunc Good(){ work() }\n";
    let a = analyze(path("x.go"), text.as_bytes()).unwrap();
    assert_eq!(a.coverage.status, InputStatus::Incomplete);
    assert!(
        a.declarations
            .iter()
            .any(|d| d.name.slice(text) == Ok("Good"))
    );
    assert_eq!(
        analyze(path("x.go"), &[255]).unwrap().coverage.status,
        InputStatus::Failed
    );
    assert!(analyze(path("x.gox"), b"").is_err());
}

#[test]
fn package_edges_and_cycles() {
    let mut files = [
        ("one/go.mod", "module example.org/demo // local\ngo 1.24\n"),
        (
            "one/app/main.go",
            "package app\nimport (\nh \"example.org/demo/lib\"\n_ \"example.org/demo/gen\"\n\"fmt\"\n)\n",
        ),
        (
            "one/lib/a.go",
            "package lib\nimport \"example.org/demo/app\"\n",
        ),
        ("one/lib/b.go", "package lib\n"),
        (
            "one/lib/a_test.go",
            "package lib_test\nimport \"example.org/demo/lib\"\n",
        ),
        ("one/gen/x.go", "package gen\n"),
        ("two/go.mod", "module example.org/other\n"),
        ("two/lib/x.go", "package lib\n"),
    ];
    let r = report(&files, &ScanPolicy::default());
    assert!(r.coverage.is_complete());
    assert_eq!(r.graph.coverage().inputs().len(), 6);
    assert_eq!(r.graph.edges().len(), 6);
    assert_eq!(r.graph.metrics().cycles.len(), 1);
    assert_eq!(r.graph.external().len(), 1);
    assert!(r.graph.unresolved().is_empty());
    assert!(
        !r.graph
            .edges()
            .iter()
            .any(|e| e.to.as_str().ends_with("_test.go"))
    );
    files.reverse();
    assert_eq!(r.graph, report(&files, &ScanPolicy::default()).graph);
}

#[test]
fn module_boundaries_and_failures() {
    let mut inputs = vec![
        ("go.mod", "module \"example.com/app\"\n"),
        (
            "m.go",
            "package m\nimport \"example.com/app/nested\"\nimport \"example.com/app/missing\"\nimport \"example.com/app2\"\n",
        ),
        ("nested/go.mod", "module nested\n"),
        ("nested/m.go", "package nested\n"),
    ];
    let r = report(&inputs, &ScanPolicy::default());
    assert!(r.graph.edges().is_empty());
    assert_eq!(r.graph.unresolved().len(), 2);
    assert_eq!(r.graph.external().len(), 1);
    inputs[0].1 = "module ../bad\n";
    assert!(
        !report(&inputs, &ScanPolicy::default())
            .coverage
            .is_complete()
    );
}

#[test]
fn ambiguous_and_missing_package_evidence() {
    let r = report(
        &[
            ("go.mod", "module x"),
            ("main.go", "package main\nimport \"x/lib\"\n"),
            ("lib/a.go", "package a\n"),
            ("lib/b.go", "package b\n"),
        ],
        &ScanPolicy::default(),
    );
    assert!(r.graph.edges().is_empty());
    assert_eq!(r.graph.unresolved()[0].reason, UnresolvedReason::Ambiguous);
    for src in [
        "func f() {}\n",
        "package a\npackage b\n",
        "package p\nwork()\n",
    ] {
        assert_eq!(
            analyze(path("file.go"), src.as_bytes())
                .unwrap()
                .coverage
                .status,
            InputStatus::Incomplete
        );
    }
}

fn hits(text: &str, id: &str) -> usize {
    let mut policy = ScanPolicy::default();
    if let Some(rule) = builtin_rule(id)
        && let RuleSettingMut::Toggle(active) = rule.setting_mut(&mut policy)
    {
        *active = true
    }
    let r = report(&[("main.go", &format!("package p\n{text}\n"))], &policy);
    assert!(r.coverage.is_complete(), "{id} {:?}", r.diagnostics);
    r.findings.iter().filter(|f| f.rule.as_str() == id).count()
}

#[test]
fn go_specific_rules() {
    for (id, yes, no) in [
        (
            "defer-in-loop",
            "func f(){for { defer closeFile() }}",
            "func f(){for { func(){defer closeFile()}() }}",
        ),
        (
            "defer-time-since",
            "import t \"time\"\nfunc f(){defer log(t.Since(start))}",
            "import \"time\"\nfunc f(){defer func(){log(time.Since(start))}()}",
        ),
        ("dot-import", "import . \"fmt\"", "import _ \"fmt\""),
        (
            "negative-channel-size",
            "func f(){ ch:=make(chan int,-1) }",
            "func f(){ ch:=make(chan int,0) }",
        ),
        (
            "negative-slice-bound",
            "func f(){use(a[:-1])}",
            "func f(){use(a[-1])}",
        ),
        (
            "panic-call",
            "func f(){panic(x)}",
            "func f(panic func(int)){panic(1)}",
        ),
        (
            "print-call",
            "func f(){println(x)}",
            "func f(){logger.println(x)}",
        ),
        (
            "sleep-duration",
            "import \"time\"\nfunc f(){time.Sleep(100)}",
            "import \"time\"\nfunc f(){time.Sleep(100*time.Second)}",
        ),
    ] {
        let id = format!("go.{id}");
        assert_eq!(hits(yes, &id), 1, "{id}");
        assert_eq!(hits(no, &id), 0, "{id}");
    }
}

#[test]
fn conservative_go_evidence() {
    for (id, src) in [
        (
            "defer-time-since",
            "import \"time\"\nfunc f(time clock){defer log(time.Since(start))}",
        ),
        (
            "defer-time-since",
            "import \"local/time\"\nfunc f(){defer log(time.Since(start))}",
        ),
        (
            "sleep-duration",
            "import \"time\"\nfunc f(){time:=custom();time.Sleep(2)}",
        ),
        ("sleep-duration", "import \"time\"\nfunc f(){time.Sleep(0)}"),
        ("negative-channel-size", "func f(){make([]int,-1)}"),
        ("negative-slice-bound", "func f(){use(a[-0:])}"),
        ("print-call", "func f(){/* println(x) */ s:=\"println(x)\"}"),
    ] {
        assert_eq!(hits(src, &format!("go.{id}")), 0, "{id}");
    }
    let r = report(
        &[(
            "m.go",
            "package p\nfunc bad(){use(a[:-2]);x:=}\nfunc ok(){use(a[:-1])}\n",
        )],
        &ScanPolicy::default(),
    );
    assert!(!r.coverage.is_complete());
    assert_eq!(
        r.findings
            .iter()
            .filter(|f| f.rule.as_str() == "go.negative-slice-bound")
            .count(),
        1
    );
}

#[test]
fn shared_go_checks() {
    for (id, yes, no) in [
        (
            "self-assignment",
            "func f(a,b int){b=b}",
            "func f(a,b int){b=a}",
        ),
        (
            "self-assignment",
            "func f(){x:=1;x=x}",
            "func f(){x:=1;x+=x}",
        ),
        (
            "unreachable",
            "func f(){return;work()}",
            "func f(){if ok{return};work()}",
        ),
        (
            "hardcoded-credentials",
            "var password=\"fixtureValue912\"",
            "var message=\"fixtureValue912\"",
        ),
        ("global-mutable-state", "var cache=1", "const cache=1"),
        (
            "unbounded-recursion",
            "func f(){f()}",
            "func f(){switch x {case 1:f()}}",
        ),
        (
            "unused-parameter",
            "func f(a,b bool){use(a)}",
            "func f(a,b bool){use(a,b)}",
        ),
    ] {
        let id = format!("quality.{id}");
        assert_eq!(hits(yes, &id), 1, "{id}");
        assert_eq!(hits(no, &id), 0, "{id}");
    }
}

#[test]
fn generated_context_and_defaults() {
    let src = "package p\nimport . \"x/lib\"\nfunc run(){panic(1); print(2); use(a[:-1])}\n";
    let generated = format!("// Code generated by tool. DO NOT EDIT.\n{src}");
    for (s, n) in [(src, 2), (&generated, 0)] {
        let r = report(
            &[
                ("go.mod", "module x"),
                ("main.go", s),
                ("lib/f.go", "package lib\n"),
            ],
            &ScanPolicy::default(),
        );
        assert_eq!(r.graph.edges().len(), 1);
        assert_eq!(r.findings.len(), n);
        if n > 0 {
            assert_eq!(r.findings[0].severity, Severity::Info);
            assert_eq!(r.findings[1].severity, Severity::Warning);
        }
    }
}

#[test]
fn go_duplication_and_limits() {
    let p = ScanPolicy {
        duplication: std::num::NonZeroU64::new(8),
        local: RuleOptions {
            instance_fields: Some(1),
            public_members: Some(1),
            ..Default::default()
        },
        ..Default::default()
    };
    let first = "package p\ntype A struct{X,Y int}\nfunc F(a int) int{v:=work(a);return v+1}\n";
    let second = "package p\nfunc G(b int) int{w:=work(b);return w+1}\n";
    let r = report(&[("a.go", first), ("b.go", second)], &p);
    for id in [
        "quality.instance-fields",
        "quality.public-members",
        "quality.duplication",
    ] {
        assert!(r.findings.iter().any(|f| f.rule.as_str() == id), "{id}");
    }
    let generated = format!("// Code generated by tool. DO NOT EDIT.\n{second}");
    let r = report(&[("a.go", first), ("b.go", &generated)], &p);
    assert!(
        !r.findings
            .iter()
            .any(|f| f.rule.as_str() == "quality.duplication")
    );
}

#[test]
fn reachable_go_labels() {
    let src = "func f(x bool){ if x { goto done }; return; done: finish() }";
    assert_eq!(hits(src, "quality.unreachable"), 0);
    let src = "func f(x bool){ if x { goto done }; return; done: finish(); return; finish() }";
    assert_eq!(hits(src, "quality.unreachable"), 1);
}

#[test]
fn go_binding_extents() {
    let text = "package p\nfunc f(a any) { switch x := a.(type) {case int: use(x)};use(x) }\n";
    let a = analyze(path("p.go"), text.as_bytes()).unwrap();
    let uses: Vec<_> = a
        .references
        .iter()
        .filter(|r| r.name.slice(text) == Ok("x"))
        .collect();
    assert_eq!(uses.len(), 2);
    assert!(matches!(uses[0].target, Target::Binding(_)));
    assert_eq!(uses[1].target, Target::Unknown);
}

#[test]
fn go_generated_notice_must_precede_source() {
    let header = format!(
        "{}// Code generated by build. DO NOT EDIT.\n",
        "// copyright\n".repeat(20)
    );
    let body = "func f(){use(x[:-1])}\n";
    for (src, count) in [
        (format!("{header}package p\n{body}"), 0),
        (format!("package p\n{header}{body}"), 1),
        (
            format!("/* Code generated by build. DO NOT EDIT. */\npackage p\n{body}"),
            1,
        ),
    ] {
        let r = report(&[("f.go", &src)], &ScanPolicy::default());
        assert_eq!(r.findings.len(), count);
    }
}

#[test]
fn go_bound_and_time_false_positives() {
    for (id, text) in [
        ("negative-slice-bound", "func f(){use(s[-0b0:])}"),
        ("negative-channel-size", "func f(){make(chan bool,-0b0)}"),
        (
            "sleep-duration",
            "import \"time\"\nfunc f(){time.Sleep(0b0)}",
        ),
    ] {
        assert_eq!(hits(text, &format!("go.{id}")), 0);
    }
}

#[test]
fn go_token_counts_and_local_names() {
    let m =
        analyze_with_metrics(path("sample.go"), b"package p\nvar a = 1\nvar b = \"xy\"\n").unwrap();
    let f = m.metrics.file.unwrap();
    assert_eq!(
        (
            f.halstead.distinct_operators,
            f.halstead.distinct_operands,
            f.halstead.operators,
            f.halstead.operands
        ),
        (3, 5, 5, 5)
    );
    assert!(f.maintainability_index.is_ok());
    assert_eq!(hits("func f(){temp:=1}", "quality.potentially-unused"), 1);
    assert_eq!(
        hits("func f(){temp:=1;use(temp)}", "quality.potentially-unused"),
        0
    );
    assert_eq!(hits("var temp = 1", "quality.potentially-unused"), 0);
}

#[test]
fn time_binding_survives_unrelated_callback_parameters() {
    assert_eq!(
        hits(
            "import \"time\"\nfunc f(cb func(time int)){defer work(time.Since(start));cb(1)}",
            "go.defer-time-since"
        ),
        1
    );
}

#[test]
fn go_module_root_and_errors() {
    let files = [
        ("go.mod", "module example.org/app"),
        ("root.go", "package app\n"),
        (
            "cmd/main.go",
            "package main\nimport _ \"example.org/app\"\n",
        ),
    ];
    let r = report(&files, &ScanPolicy::default());
    assert_eq!(r.graph.edges()[0].to.as_str(), "root.go");
    for content in ["", "module x\nmodule y", "module ", "module /absolute"] {
        let r = report(
            &[("go.mod", content), files[1], files[2]],
            &ScanPolicy::default(),
        );
        assert!(!r.coverage.is_complete());
        assert!(r.graph.edges().is_empty());
        assert_eq!(
            r.graph.unresolved()[0].reason,
            UnresolvedReason::Unsupported
        );
    }
}
