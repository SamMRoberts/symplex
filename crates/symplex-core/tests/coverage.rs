use symplex_core::{
    ByteSpan, Coverage, Diagnostic, DiagnosticCode, DuplicateInput, InputCoverage, InputStatus,
    LogicalPath,
};

fn input(path: &str, status: InputStatus, diagnostics: Vec<Diagnostic>) -> InputCoverage {
    InputCoverage {
        path: LogicalPath::new(path).unwrap(),
        status,
        diagnostics,
    }
}

#[test]
fn mixed_inputs_keep_exclusions_and_spanless_failures_distinct_in_both_orders() {
    let valid = input("src/main.rs", InputStatus::Complete, vec![]);
    let skipped = input("generated/main.rs", InputStatus::Excluded, vec![]);
    let unreadable = Diagnostic {
        code: DiagnosticCode::Unreadable,
        span: None,
    };
    let failed = input("app/main.rs", InputStatus::Failed, vec![unreadable]);
    let inputs = [valid.clone(), skipped.clone(), failed.clone()];
    let forward = Coverage::new(inputs.clone()).unwrap();
    let reverse = Coverage::new(inputs.into_iter().rev()).unwrap();
    assert_eq!(forward, reverse);
    assert!(!forward.is_complete());
    assert_eq!(
        forward.diagnostics().collect::<Vec<_>>(),
        [(&failed.path, &unreadable)]
    );
    assert_eq!(forward.inputs(), [failed, skipped, valid]);
}

#[test]
fn exclusions_alone_do_not_reduce_coverage() {
    let valid = input("main.rs", InputStatus::Complete, vec![]);
    let skipped = input("generated.rs", InputStatus::Excluded, vec![]);
    let coverage = Coverage::new([skipped, valid]).unwrap();
    assert!(coverage.is_complete());
    assert_eq!(coverage.diagnostics().count(), 0);
}

#[test]
fn partial_input_retains_ordered_diagnostics_without_source_text() {
    let source = "private_content";
    let at = |start, end, code| Diagnostic {
        code,
        span: Some(ByteSpan::new(source, start, end).unwrap()),
    };
    let missing = at(0, 0, DiagnosticCode::MissingToken);
    let shorter = at(0, 1, DiagnosticCode::UnexpectedSyntax);
    let whole = at(0, source.len(), DiagnosticCode::UnexpectedSyntax);
    let later = at(2, 2, DiagnosticCode::MissingToken);
    let same_span = at(2, 2, DiagnosticCode::UnexpectedSyntax);
    let file = Diagnostic {
        code: DiagnosticCode::InvalidUtf8,
        span: None,
    };
    let damaged = |diagnostics| input("a.rs", InputStatus::Incomplete, diagnostics);
    let failed = input("z.rs", InputStatus::Failed, vec![file]);
    let expected = vec![missing, shorter, whole, later, same_span];
    let partial = damaged(expected.iter().rev().copied().collect());
    assert!(!Coverage::new([partial.clone()]).unwrap().is_complete());
    let coverage = Coverage::new([failed.clone(), partial]).unwrap();
    assert_eq!(
        coverage,
        Coverage::new([damaged(expected), failed]).unwrap()
    );
    let ordered: Vec<_> = coverage
        .diagnostics()
        .map(|(path, d)| (path.as_str(), *d))
        .collect();
    assert_eq!(
        ordered,
        [
            ("a.rs", missing),
            ("a.rs", shorter),
            ("a.rs", whole),
            ("a.rs", later),
            ("a.rs", same_span),
            ("z.rs", file),
        ]
    );
    assert!(!format!("{coverage:?}").contains(source));
}

#[test]
fn duplicate_paths_cannot_hide_a_failure() {
    let valid = input("one.rs", InputStatus::Complete, vec![]);
    let failed = input(
        "one.rs",
        InputStatus::Failed,
        vec![Diagnostic {
            code: DiagnosticCode::InvalidUtf8,
            span: None,
        }],
    );
    assert_eq!(
        Coverage::new([failed, valid.clone()]),
        Err(DuplicateInput(valid.path))
    );
}
