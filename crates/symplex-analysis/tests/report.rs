use symplex_analysis::*;

fn path(name: &str) -> LogicalPath {
    LogicalPath::new(name).unwrap()
}

#[test]
fn mixed_report_is_order_independent_and_scan_scoped() {
    let files = [
        (path("z.rs"), ScanInput::Source(b"pub fn f() { todo!() }")),
        (
            path("view.tsx"),
            ScanInput::Source(
                b"import './a'; export function Card(x: any) { if (x) useState(); return <div/> }",
            ),
        ),
        (path("a.ts"), ScanInput::Source(b"import './view';")),
        (
            path("bad.rs"),
            ScanInput::Source(b"fn broken(){ f(1; } fn ok() { x.unwrap(); }"),
        ),
    ];
    let mut policy = ScanPolicy::default();
    policy.architecture.cycles = true;
    policy
        .severity
        .insert(ScanRule::Local(RuleId::Unwrap), Severity::Warning);
    let report = scan(files.clone(), &policy).unwrap();
    assert_eq!(report, scan(files.into_iter().rev(), &policy).unwrap());
    assert_eq!(report.schema_version, 1);
    assert_eq!(report.policy, policy);
    assert_eq!(report.summary.analyzed, 4);
    assert_eq!(report.summary.incomplete, 1);
    assert!(!report.coverage.is_complete());
    assert_eq!(report.files[2].analysis.components.len(), 1);
    assert_eq!(report.files[2].metrics.callables[0].cyclomatic, 2);
    assert_eq!(
        report.graph.metrics().cycles,
        [vec![path("a.ts"), path("view.tsx")]]
    );
    assert_eq!(
        report
            .findings
            .iter()
            .map(|f| f.rule.as_str())
            .collect::<Vec<_>>(),
        [
            "architecture.cycle",
            "rust.unwrap",
            "architecture.cycle",
            "typescript.explicit-any",
            "rust.placeholder"
        ]
    );
    assert_eq!(report.findings[1].severity, Severity::Warning);
    assert_eq!(
        report
            .diagnostics
            .iter()
            .map(|(p, d)| (p.as_str(), d.code))
            .collect::<Vec<_>>(),
        [
            ("bad.rs", DiagnosticCode::MissingToken),
            ("view.tsx", DiagnosticCode::UnresolvedStateBinding)
        ]
    );
    assert!(report.files[2].analysis.coverage.diagnostics.is_empty());
    assert_eq!(report.gate, GateStatus::Unevaluated);
    assert_eq!(report.comparison, ComparisonStatus::NotRequested);
    let empty = scan([], &ScanPolicy::default()).unwrap();
    assert!(empty.files.is_empty() && empty.findings.is_empty() && empty.diagnostics.is_empty());
    assert!(empty.graph.edges().is_empty() && empty.graph.metrics().files.is_empty());
    assert_eq!(empty.summary.requested, 0);
    assert!(empty.coverage.inputs().is_empty());
}

#[test]
fn failed_and_excluded_paths_remain_visible_without_inventing_symbols() {
    let inputs = [
        (path("none.rs"), ScanInput::Unreadable),
        (path("skip.ts"), ScanInput::Excluded),
        (path("bad.txt"), ScanInput::Source(b"SECRET")),
        (path("large.rs"), ScanInput::TooLarge),
        (path("invalid.rs"), ScanInput::Source(b"SECRET\xff")),
        (path("ok.ts"), ScanInput::Source(b"import './skip';")),
    ];
    let report = scan(inputs.clone(), &ScanPolicy::default()).unwrap();
    assert_eq!(report.summary.requested, 5);
    assert_eq!(report.summary.excluded, 1);
    assert_eq!(report.summary.failed, 4);
    assert_eq!(report.summary.analyzed, 1);
    assert_eq!(report.graph.unresolved().len(), 1);
    assert!(!report.graph.coverage().is_complete());
    assert_eq!(
        report
            .diagnostics
            .iter()
            .map(|(_, d)| d.code)
            .collect::<Vec<_>>(),
        [
            DiagnosticCode::UnsupportedExtension,
            DiagnosticCode::InvalidUtf8,
            DiagnosticCode::TooLarge,
            DiagnosticCode::Unreadable
        ]
    );
    assert!(!format!("{report:?}").contains("SECRET"));
    assert_eq!(
        scan(
            [inputs[0].clone(), (path("none.rs"), ScanInput::Excluded)],
            &ScanPolicy::default()
        ),
        Err(DuplicateInput(path("none.rs")))
    );
}

#[test]
fn unreadable_and_oversized_files_cannot_turn_ambiguous_imports_into_violations() {
    let mut policy = ScanPolicy::default();
    policy.architecture.forbidden.push(ForbiddenImport {
        from: path("app.ts"),
        to: path("store.ts"),
    });
    for failure in [ScanInput::TooLarge, ScanInput::Unreadable] {
        let report = scan(
            [
                (path("app.ts"), ScanInput::Source(b"import './store';")),
                (path("store.ts"), ScanInput::Source(b"")),
                (path("store.tsx"), failure),
            ],
            &policy,
        )
        .unwrap();
        assert!(report.findings.is_empty());
        assert_eq!(
            report.graph.unresolved()[0].reason,
            UnresolvedReason::Ambiguous
        );
    }
}
