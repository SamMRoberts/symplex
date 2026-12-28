use symplex_analysis::*;

fn report(files: &[(&str, &str)], policy: &ScanPolicy) -> Report {
    scan(
        files.iter().map(|(name, text)| {
            (
                LogicalPath::new(name).unwrap(),
                ScanInput::Source(text.as_bytes()),
            )
        }),
        policy,
    )
    .unwrap()
}

#[test]
fn original_policy_is_order_independent_with_a_damaged_neighbor() {
    let mut policy = ScanPolicy::default();
    policy.local.potentially_unused = false;
    policy.local.global_mutable_state = false;
    policy.local.empty_handler = false;
    policy.local.unreachable = false;
    policy.local.limits = Limits {
        physical_lines: Some(2),
        logical_operators: Some(0),
        nesting: Some(0),
        parameters: Some(1),
        cyclomatic: Some(2),
        cognitive: Some(1),
    };
    policy.architecture.cycles = true;
    policy.architecture.forbidden.push(ForbiddenImport {
        from: LogicalPath::new("b.ts").unwrap(),
        to: LogicalPath::new("c.tsx").unwrap(),
    });
    let mut files = [
        (
            "a.rs",
            "fn f(x: X, y: Y) {\n if x && y { x.unwrap(); }\n}\nfn stub() { todo!() }",
        ),
        ("b.ts", "import './c'; let x: any;"),
        (
            "c.tsx",
            "import './b'; import { useState } from 'react'; function View() { if (x) useState(); return <div/> }",
        ),
        ("bad.rs", "fn bad(){ f(; }"),
    ];
    let before = report(&files, &policy);
    files.reverse();
    assert_eq!(before, report(&files, &policy));
    assert_eq!(before.summary.incomplete, 1);
    assert_eq!(before.findings.len(), 14);
    assert_eq!(
        before
            .findings
            .iter()
            .map(|f| f.rule)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        12
    );
    assert!(before.findings.iter().all(|f| f.fingerprint.is_some()));
}

fn sites<'a>(file: &str, text: &'a str, id: &str) -> Vec<&'a str> {
    let policy = ScanPolicy::default();
    let result = report(&[(file, text)], &policy);
    let local = check(
        LogicalPath::new(file).unwrap(),
        text.as_bytes(),
        &policy.local,
    )
    .unwrap();
    let hits = result
        .findings
        .iter()
        .filter(|f| f.rule.as_str() == id)
        .collect::<Vec<_>>();
    assert_eq!(
        hits.len(),
        local
            .findings
            .iter()
            .filter(|f| f.rule.as_str() == id)
            .count()
    );
    for hit in &hits {
        let review = matches!(
            id,
            "quality.empty-handler" | "quality.global-mutable-state" | "quality.potentially-unused"
        );
        assert_eq!(
            hit.confidence,
            if review {
                Confidence::Review
            } else {
                Confidence::High
            }
        );
        assert_eq!(
            hit.severity,
            if review {
                Severity::Info
            } else {
                Severity::Warning
            }
        );
    }
    hits.iter()
        .map(|f| f.primary.span.slice(text).unwrap())
        .collect()
}

#[test]
fn engineering_targets_are_inclusive() {
    for n in 2..=4 {
        let lines = format!("pub fn f() {{\n{}}}", "// line\n".repeat(n + 45));
        let ops = format!("pub fn f() {{ if {}z {{}} }}", "x && ".repeat(n));
        let nesting = format!("pub fn f() {{ {}{} }}", "if x {".repeat(n), "}".repeat(n));
        for (source, rule) in [
            (lines, "quality.physical-lines"),
            (ops, "quality.logical-operators"),
            (nesting, "quality.nesting"),
        ] {
            assert_eq!(
                sites("lib.rs", &source, rule).len(),
                usize::from(n == 4),
                "{rule}"
            );
        }
    }
}

#[test]
fn confirmed_cycles_include_self_imports_only_once_per_edge() {
    let files = [
        (
            "a.ts",
            "import './a'; import './b'; import './b'; import './missing'",
        ),
        ("b.ts", "import './a'"),
    ];
    let mut policy = ScanPolicy::default();
    let result = report(&files, &policy);
    assert_eq!(result.findings.len(), 3);
    assert_eq!(
        result.evaluate(GateMode::Strict, None).unwrap().blocking,
        [0, 1, 2]
    );
    policy.architecture.cycles = false;
    assert!(report(&files, &policy).findings.is_empty());
}

#[test]
fn only_empty_error_handlers_are_reviewed() {
    for file in ["a.ts", "a.tsx"] {
        let src = "try {} catch {} try {} catch(e) { /*ignore*/ } try {} catch(e) { log(e) } try {} catch(e) { throw e }";
        assert_eq!(
            sites(file, src, "quality.empty-handler"),
            ["{}", "{ /*ignore*/ }"]
        );
    }
    let src = "fn bad(){f(; } fn f(){match x { Ok(_) => {}, Err(_) => { /*empty*/ }, Err(e) => log(e), Err(_) => 0, } let _ = x.ok(); }";
    assert_eq!(
        sites("a.rs", src, "quality.empty-handler"),
        ["{ /*empty*/ }"]
    );
}

#[test]
fn globals_are_explicit_declarations_only() {
    for file in ["a.ts", "a.tsx"] {
        let src = "export let a=1,b=2; var c; const obj={}; obj.x=2; {let d=0;} function f(){let a=3; var g=2;}";
        assert_eq!(
            sites(file, src, "quality.global-mutable-state"),
            ["a", "b", "c"]
        );
    }
    assert_eq!(
        sites(
            "a.rs",
            "static mut A:i32=0; static B:Cell<i32>=Cell::new(0); fn f(){let mut a=1;}",
            "quality.global-mutable-state"
        ),
        ["A"]
    );
}

#[test]
fn unreachable_sequences_stop_at_block_boundaries() {
    let ts="function f(x){ if(x){return;} else if(y) throw x; else return; function h(){} dead(); also(); }
    function g(){if(x) return; ok(); run(()=>{return;}); ok(); while(x){break; lost();} ok(); switch(x){case 1: break; case 2: live();}}";
    assert_eq!(
        sites("a.tsx", ts, "quality.unreachable"),
        ["dead();", "lost();"]
    );
    let rs = "fn bad(){ f(; } fn f(){foo()?; panic!(); live(); if x {return;} else {return;} gone(); } fn g(){#[cfg(test)] return; live(); loop{continue; lost();} live();}";
    assert_eq!(
        sites("a.rs", rs, "quality.unreachable"),
        ["gone();", "lost();"]
    );
}

#[test]
fn unused_is_conservative_about_visibility_and_references() {
    let ts = "function helper(){} function Exported(){} export {Exported}; function Card(){return <div/>} export function Main(){const spare=3; let x=1; {let x=2; log(x);} log(x); return <Card/>;}";
    assert_eq!(
        sites("a.tsx", ts, "quality.potentially-unused"),
        ["helper", "spare"]
    );
    let rs = "fn helper(){} pub fn api(){let spare=1; let seen=2; let _ignore=3; show!(seen); used();} fn used(){} #[test] fn example(){} fn main(){}";
    assert_eq!(
        sites("a.rs", rs, "quality.potentially-unused"),
        ["helper", "spare"]
    );
    assert!(
        sites(
            "a.rs",
            "fn broken(){lost(; } fn lost(){}",
            "quality.potentially-unused"
        )
        .is_empty()
    );
}

#[test]
fn implicit_rust_format_arguments_veto_unused_suggestions() {
    let text =
        r#"pub fn show(){let unused=1; let label=2; let count=3; println!("{label} {count:?}");}"#;
    assert_eq!(
        sites("a.rs", text, "quality.potentially-unused"),
        ["unused"]
    );
}

#[test]
fn branch_exits_can_follow_work_but_uninitialized_var_is_hoisted() {
    let text = "function f(x){if(x){log(); return;}else{cleanup(); throw x;} var hoisted; lost();}";
    assert_eq!(sites("a.ts", text, "quality.unreachable"), ["lost();"]);
    let text = "pub fn f(){if x {log(); return;}else{cleanup(); return;} lost();}";
    assert_eq!(sites("a.rs", text, "quality.unreachable"), ["lost();"]);
}

#[test]
fn default_and_optional_reviews_only_block_when_promoted() {
    let files = [(
        "a.ts",
        "export let counter=0; function helper(){} export function f(){try{}catch{} foo(23,23,23);} export class C{a(){ if(x) y(); }}",
    )];
    let mut policy = ScanPolicy::default();
    let names = [
        "quality.potentially-unused",
        "quality.empty-handler",
        "quality.global-mutable-state",
        "quality.god-class",
        "quality.magic-values",
    ];
    for name in names {
        policy
            .severity
            .insert(builtin_rule(name).unwrap().id(), Severity::Warning);
    }
    let standard = report(&files, &policy);
    assert_eq!(standard.findings.len(), 3);
    let strict = standard.evaluate(GateMode::Strict, None).unwrap();
    assert_eq!(strict.blocking.len(), 3);
    policy.local.god_class = Some(ClassLimits {
        methods: 0,
        complexity: 1,
    });
    policy.local.magic_values = std::num::NonZeroU64::new(3);
    let promoted = report(&files, &policy);
    assert_eq!(promoted.findings.len(), names.len());
    let clean = report(&[], &policy);
    for (mode, expected) in [
        (GateMode::Ratcheting, 5),
        (GateMode::Regression, 5),
        (GateMode::Strict, 5),
        (GateMode::Advisory, 0),
    ] {
        let result = promoted.compare(&clean, mode).unwrap();
        assert_eq!(result.blocking.len(), expected);
    }
    policy.severity.clear();
    let advisory = report(&files, &policy);
    let decision = advisory.evaluate(GateMode::Strict, None).unwrap();
    assert_eq!(decision.decision, GateStatus::Pass);
    let change = promoted.compare(&advisory, GateMode::Ratcheting).unwrap();
    assert_eq!(change.worsened.len(), names.len());
    let moved = report(&[("a.ts", &format!("\n{}", files[0].1))], &policy);
    let shifted = moved.compare(&advisory, GateMode::Ratcheting).unwrap();
    assert!(shifted.added.is_empty());
}

#[test]
fn separate_impl_blocks_signatures_and_callbacks_do_not_inflate_method_totals() {
    let mut policy = ScanPolicy::default();
    policy.local.god_class = Some(ClassLimits {
        methods: 1,
        complexity: 2,
    });
    let files = [
        ("a.rs", "impl A {fn a(){if x{go();}}} impl A{fn b(){}}"),
        (
            "b.ts",
            "abstract class B{ abstract f():void; g(){run(()=>{if(x)f()})} h(){} }",
        ),
    ];
    let result = report(&files, &policy);
    assert!(result.coverage.is_complete());
    assert!(result.findings.is_empty());
}

#[test]
fn magic_groups_stay_in_one_file_and_skip_damaged_callables() {
    let mut policy = ScanPolicy::default();
    policy.local.magic_values = std::num::NonZeroU64::new(3);
    let files = [
        ("a.ts", "foo(12,12);"),
        ("b.ts", "foo(12,12);"),
        (
            "c.rs",
            "fn broken(){f(23,23,23;} pub fn intact(){f(34,34,34);}",
        ),
    ];
    let outcome = report(&files, &policy);
    assert_eq!(outcome.summary.incomplete, 1);
    assert_eq!(outcome.findings.len(), 1);
    assert_eq!(
        outcome.findings[0].primary.span.slice(files[2].1).unwrap(),
        "34"
    );
}

#[test]
fn default_checks_can_be_disabled_independently() {
    let text =
        "export let a=1; function helper(){} export function f(){try {} catch {} return; lost();}";
    let files = [("a.ts", text)];
    let standard = report(&files, &ScanPolicy::default());
    assert_eq!(standard.findings.len(), 4);
    for hit in &standard.findings {
        let mut policy = ScanPolicy::default();
        let rule = builtin_rule(hit.rule.as_str()).unwrap();
        let RuleSettingMut::Toggle(on) = rule.setting_mut(&mut policy) else {
            panic!()
        };
        *on = false;
        let result = report(&files, &policy);
        assert_eq!(result.findings.len(), 3);
        assert!(!result.findings.contains(hit));
    }
}

#[test]
fn jsx_labels_and_module_specifiers_are_not_magic_values() {
    let mut policy = ScanPolicy::default();
    policy.local.magic_values = std::num::NonZeroU64::new(2);
    let source = r#"export {a} from './lib'; export {b} from './lib';
        export function View(){return <div>{'label'}{'label'}</div>}"#;
    let result = report(&[("view.tsx", source)], &policy);
    assert!(result.coverage.is_complete());
    assert!(result.findings.is_empty());
}
