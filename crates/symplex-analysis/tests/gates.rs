use GateMode::*;
use GateStatus::*;
use symplex_analysis::*;

fn report(name: &str, source: &str, policy: &ScanPolicy) -> Report {
    scan(
        [(
            LogicalPath::new(name).unwrap(),
            ScanInput::Source(source.as_bytes()),
        )],
        policy,
    )
    .unwrap()
}

fn metric(name: &str, count: usize) -> String {
    let params = (0..count)
        .map(|i| format!("_x{i}: i32"))
        .collect::<Vec<_>>()
        .join(",");
    format!("fn {name}({params}) {{}}")
}

fn measured(source: &str) -> Report {
    let mut policy = ScanPolicy::default();
    policy.local.limits.parameters = Some(10);
    report("lib.rs", source, &policy)
}

#[test]
fn gate_table_uses_individual_violations_and_inclusive_maxima() {
    for (prior, now, expected) in [
        (8, 10, [Pass, Pass, Pass, Pass]),
        (8, 11, [Pass, Fail, Fail, Fail]),
        (18, 18, [Pass, Fail, Pass, Pass]),
        (25, 18, [Pass, Fail, Pass, Pass]),
        (18, 22, [Pass, Fail, Pass, Fail]),
        (18, 8, [Pass, Pass, Pass, Pass]),
    ] {
        let before = measured(&metric("f", prior));
        let after = measured(&format!("\n\n{}", metric("f", now)));
        for (mode, decision) in [Advisory, Strict, Regression, Ratcheting]
            .into_iter()
            .zip(expected)
        {
            assert_eq!(
                after.compare(&before, mode).unwrap().decision,
                decision,
                "{prior}->{now} {mode:?}"
            );
        }
    }
}

#[test]
fn comparison_never_trades_a_fix_for_an_addition_or_a_different_owner() {
    let before = measured(&format!(
        "mod a {{ {} }} mod b {{ {} }}",
        metric("f", 18),
        metric("f", 8)
    ));
    let after = measured(&format!(
        "mod a {{ {} }} mod b {{ {} }}",
        metric("f", 8),
        metric("f", 18)
    ));
    let result = after.compare(&before, Regression).unwrap();
    assert_eq!(result.decision, Fail);
    assert_eq!(result.added, [0]);
    assert_eq!(result.removed, [0]);
}

#[test]
fn comparison_matches_repeated_calls_by_evidence_and_detects_ambiguity() {
    let mut policy = ScanPolicy::default();
    policy
        .severity
        .insert(ScanRule::Local(RuleId::Unwrap), Severity::Warning);
    policy.local.potentially_unused = false;
    let check = |text: &str| report("src/f.rs", text, &policy);
    let before = check("fn f() { x.unwrap(); y.unwrap(); }");
    let moved = check("\nfn f() {\n y.unwrap();\n x.unwrap(); }");
    assert_eq!(moved.compare(&before, Ratcheting).unwrap().decision, Pass);
    let replaced = check("fn f() { y.unwrap(); z.unwrap(); }");
    let changes = replaced.compare(&before, Regression).unwrap();
    assert_eq!(changes.added, [1]);
    assert_eq!(changes.removed, [0]);
    let duplicate = check("fn f() { x.unwrap(); x.unwrap(); }");
    assert_eq!(
        duplicate.compare(&before, Ratcheting),
        Err(ComparisonError::Ambiguous)
    );
    assert_eq!(
        before.compare(&duplicate, Regression),
        Err(ComparisonError::Ambiguous)
    );
    assert_eq!(
        duplicate.compare(&measured(""), Ratcheting),
        Err(ComparisonError::Incompatible)
    );
}

#[test]
fn gate_severity_increases_ratchet_and_review_is_advisory_by_default() {
    let policy = ScanPolicy::default();
    let review = report("lib.rs", "fn f(){todo!()}", &policy);
    assert_eq!(review.evaluate(Strict, None).unwrap().decision, Pass);
    let src = "function f(x:any) {useIt(x)}";
    let current = report("a.ts", src, &policy);
    let mut prior_policy = policy;
    prior_policy
        .severity
        .insert(ScanRule::Local(RuleId::ExplicitAny), Severity::Info);
    let prior = report("a.ts", src, &prior_policy);
    assert_eq!(current.compare(&prior, Regression).unwrap().decision, Pass);
    let result = current.compare(&prior, Ratcheting).unwrap();
    assert_eq!(result.decision, Fail);
    assert_eq!(result.worsened, [0]);
}

#[test]
fn gate_incomplete_or_incompatible_evidence_cannot_pass() {
    let ok = measured("");
    let damaged = measured("fn broken( {");
    assert_eq!(
        damaged.compare(&ok, Strict),
        Err(ComparisonError::CurrentIncomplete)
    );
    assert_eq!(
        ok.compare(&damaged, Advisory),
        Err(ComparisonError::BaselineIncomplete)
    );
    assert_eq!(
        ok.evaluate(Regression, None),
        Err(ComparisonError::BaselineRequired)
    );
    let mut old = ok.clone();
    old.files[0].metrics.version += 1;
    assert_eq!(
        ok.compare(&old, Ratcheting),
        Err(ComparisonError::Incompatible)
    );
}

#[test]
fn comparison_separates_anonymous_metrics_from_the_named_parent() {
    let mut policy = ScanPolicy::default();
    policy.local.limits.parameters = Some(0);
    policy.local.unused_parameter = false;
    policy.local.potentially_unused = false;
    let before = report("lib.rs", "fn f(x:X) { let read = || 1; }", &policy);
    let now = report("lib.rs", "fn f() { let read = |x:X| 1; }", &policy);
    let changed = now.compare(&before, Ratcheting).unwrap();
    assert_eq!(changed.added, [0]);
    assert_eq!(changed.removed, [0]);
    assert_eq!(changed.decision, Fail);
}

#[test]
fn comparison_repeated_annotations_follow_bindings_across_reordering() {
    let check = |text: &str| report("f.ts", text, &ScanPolicy::default());
    let before = check("function run(a:any,b:any) {useIt(a,b)}");
    let after = check("\nfunction run(b:any,c:any) {useIt(b,c)}");
    let result = after.compare(&before, Ratcheting).unwrap();
    assert_eq!(result.added, [1]);
    assert_eq!(result.removed, [0]);
}

#[test]
fn gate_failed_re_evaluation_clears_a_prior_pass() {
    let mut current = measured("");
    current.apply_gate(Strict, None).unwrap();
    assert_eq!(current.gate, Pass);
    assert_eq!(
        current.apply_gate(Ratcheting, None),
        Err(ComparisonError::BaselineRequired)
    );
    assert_eq!(current.gate, Unevaluated);
    assert_eq!(current.comparison, ComparisonStatus::Incomplete);
}

#[test]
fn gate_detached_local_finding_needs_scan_context_for_comparison() {
    let code = "const x:any = 1;";
    let mut current = report("a.ts", code, &ScanPolicy::default());
    let checked = check(
        LogicalPath::new("a.ts").unwrap(),
        code.as_bytes(),
        &RuleOptions::default(),
    )
    .unwrap();
    current.findings = checked
        .findings
        .into_iter()
        .map(ScanFinding::from)
        .collect();
    assert_eq!(current.findings.len(), 1);
    assert_eq!(current.evaluate(Strict, None).unwrap().decision, Fail);
    assert_eq!(current.baseline(), Err(ComparisonError::Incompatible));
}
