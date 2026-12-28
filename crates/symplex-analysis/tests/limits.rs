use symplex_analysis::{
    Confidence, Direction, Evidence, InputStatus, Limits, LogicalPath, RuleId, RuleOptions,
    Severity, Unavailable, check,
};

fn limits(offset: i64) -> Limits {
    let cap = |n: i64| Some((n + offset) as u64);
    Limits {
        cyclomatic: cap(4),
        cognitive: cap(4),
        nesting: cap(2),
        physical_lines: cap(3),
        parameters: cap(2),
        logical_operators: cap(1),
    }
}

#[test]
fn each_callable_limit_is_inclusive_in_every_dialect() {
    use RuleId::*;
    let rust = "pub fn f(a: bool, b: bool) {\n if a && b { if c { run() } }\n}";
    let ts = "function f(a: boolean, b: boolean) {\n if (a && b) { if (c) run(); }\n}";
    for (file, source) in [("a.rs", rust), ("a.ts", ts), ("a.tsx", ts)] {
        let path = LogicalPath::new(file).unwrap();
        let run = |limits| {
            check(
                path.clone(),
                source.as_bytes(),
                &RuleOptions {
                    limits,
                    ..Default::default()
                },
            )
            .unwrap()
        };
        for allowed in [limits(1), limits(0), Limits::default()] {
            let result = run(allowed);
            assert_eq!(
                result.measured.analysis.coverage.status,
                InputStatus::Complete
            );
            assert!(result.findings.is_empty());
        }
        let result = run(limits(-1));
        let owner = result.measured.analysis.declarations[0].span;
        assert_eq!(owner.slice(source).unwrap(), source);
        let expected = [
            (Cognitive, 4),
            (Cyclomatic, 4),
            (LogicalOperators, 1),
            (Nesting, 2),
            (Parameters, 2),
            (PhysicalLines, 3),
        ];
        assert_eq!(result.findings.len(), expected.len());
        for (finding, (rule, value)) in result.findings.iter().zip(expected) {
            assert_eq!(finding.rule, rule);
            assert_eq!(finding.owner, Some(owner));
            assert_eq!(finding.primary.path, path);
            assert_eq!(finding.primary.span, owner);
            assert_eq!(finding.confidence, Confidence::High);
            assert_eq!(finding.severity, Severity::Warning);
            assert!(!finding.message.is_empty());
            assert_eq!(
                finding.evidence,
                Evidence::Measured {
                    value,
                    limit: value - 1,
                    direction: Direction::Maximum,
                }
            );
        }
    }
}

#[test]
fn disabled_limits_and_unavailable_scores_never_create_violations() {
    let options = RuleOptions {
        limits: Limits {
            cyclomatic: Some(1),
            ..Default::default()
        },
        ..Default::default()
    };
    let run = |source: &[u8]| check(LogicalPath::new("a.rs").unwrap(), source, &options).unwrap();
    let result = run(b"fn bad() { if x { broken(; } } fn good(a: i32) { if x {go(a);} }");
    assert_eq!(
        result.measured.analysis.coverage.status,
        InputStatus::Incomplete
    );
    assert_eq!(
        result.measured.metrics.file,
        Err(Unavailable::IncompleteInput)
    );
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].rule, RuleId::Cyclomatic);
    assert_eq!(
        result.findings[0].owner,
        Some(result.measured.analysis.declarations[0].span)
    );
    let failed = run(&[0xff]);
    assert_eq!(
        failed.measured.analysis.coverage.status,
        InputStatus::Failed
    );
    assert!(failed.findings.is_empty());
}

#[test]
fn a_callback_violation_belongs_to_the_callback_and_scans_are_isolated() {
    let source = "function outer() { run((a,b) => a+b); }";
    let options = RuleOptions {
        limits: Limits {
            parameters: Some(1),
            ..Default::default()
        },
        ..Default::default()
    };
    let run =
        |text: &str| check(LogicalPath::new("a.ts").unwrap(), text.as_bytes(), &options).unwrap();
    let result = run(source);
    assert_eq!(result.findings.len(), 1);
    let finding = &result.findings[0];
    assert_eq!(finding.rule.as_str(), "quality.parameters");
    assert_eq!(finding.primary.span.slice(source).unwrap(), "(a,b) => a+b");
    assert_eq!(finding.owner, Some(finding.primary.span));
    assert!(run("").findings.is_empty());
    assert_eq!(run(source), result);
}
