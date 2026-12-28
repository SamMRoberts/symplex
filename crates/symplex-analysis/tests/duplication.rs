use symplex_analysis::*;

fn scan_copies(files: &[(&str, &str)], minimum: u64) -> Report {
    let mut policy = ScanPolicy::default();
    policy.local.unused_parameter = false;
    let rule = builtin_rule("quality.duplication").expect("registered");
    let RuleSettingMut::Minimum(value, _) = rule.setting_mut(&mut policy) else {
        panic!()
    };
    *value = std::num::NonZeroU64::new(minimum);
    scan(
        files.iter().map(|(name, src)| {
            (
                LogicalPath::new(name).unwrap(),
                ScanInput::Source(src.as_bytes()),
            )
        }),
        &policy,
    )
    .unwrap()
}
#[test]
fn nested_duplicates_suppress_submatches_and_keep_binding_roles() {
    let mut files = [
        ("a.ts", "export function f(x){if(x){let y=x; work(y,x);}}"),
        ("b.tsx", "export function g(a){if(a){let b=a; work(b,a);}}"),
    ];
    let first = scan_copies(&files, 5);
    files.reverse();
    assert_eq!(first, scan_copies(&files, 5));
    assert_eq!(first.findings.len(), 2);
    assert_eq!(
        first.findings[0].primary.span.slice(files[1].1).unwrap(),
        "if(x){let y=x; work(y,x);}"
    );
    assert!(
        scan_copies(
            &[("a.ts", "export function f(x,y){call(x,x);call(x,y);}")],
            7
        )
        .findings
        .is_empty()
    );
}
#[test]
fn overlapping_runs_do_not_match_themselves() {
    let files = [("a.rs", "pub fn f(){a();a();a();}")];
    assert!(scan_copies(&files, 8).findings.is_empty());
    let recovered = scan_copies(
        &[(
            "a.rs",
            "fn bad(){f(; } pub fn a(x:i32){let total=x*2;} pub fn b(y:i32){let sum=y*2;}",
        )],
        7,
    );
    assert!(!recovered.coverage.is_complete());
    assert_eq!(recovered.findings.len(), 2);
}
#[test]
fn excessive_repetition_is_incomplete_and_cannot_create_a_baseline() {
    let body = format!("pub fn f(){{ {} }}", "run();".repeat(3000));
    let result = scan_copies(&[("a.rs", &body)], 4);
    assert_eq!(result.summary.incomplete, 1);
    assert_eq!(
        result.diagnostics[0].1.code,
        DiagnosticCode::DuplicationLimit
    );
    assert_eq!(result.baseline(), Err(ComparisonError::BaselineIncomplete));
    assert_eq!(
        result.evaluate(GateMode::Strict, None),
        Err(ComparisonError::CurrentIncomplete)
    );
}

#[test]
fn shadowed_bindings_and_nested_callback_roles_remain_distinct() {
    let outer = "export function a(x){src.map(y=>{let z=y; useIt(x,z);});}";
    let copy = "export function b(p){src.map(q=>{let r=q; useIt(p,r);});}";
    let shadow = "export function b(p){src.map(p=>{let r=p; useIt(p,r);});}";
    let files = [("a.ts", outer), ("b.tsx", copy)];
    assert_eq!(scan_copies(&files, 17).findings.len(), 2);
    assert!(
        scan_copies(&[("a.ts", outer), ("b.tsx", shadow)], 17)
            .findings
            .is_empty()
    );
}
