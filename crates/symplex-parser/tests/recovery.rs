use symplex_core::{ByteSpan, Coverage, Diagnostic, DiagnosticCode, InputStatus, LogicalPath};
use symplex_parser::parse;

const DAMAGED: [(&str, &str); 3] = [
    ("broken.rs", include_str!("fixtures/broken.rs")),
    ("broken.ts", include_str!("fixtures/broken.ts")),
    ("broken.tsx", include_str!("fixtures/broken.tsx")),
];

#[test]
fn missing_parenthesis_and_unexpected_token_have_exact_byte_spans() {
    for (path, source) in DAMAGED {
        let path = LogicalPath::new(path).unwrap();
        let parsed = parse(path.clone(), source.as_bytes()).unwrap();
        assert_eq!(parsed.coverage.path, path);
        assert_eq!(parsed.coverage.status, InputStatus::Incomplete);
        // The missing ')' sits immediately before the first semicolon.
        let missing = source.find(';').unwrap();
        let unexpected = source.find('%').unwrap();
        assert_eq!(
            parsed.coverage.diagnostics,
            [
                Diagnostic {
                    code: DiagnosticCode::MissingToken,
                    span: Some(ByteSpan::new(source, missing, missing).unwrap()),
                },
                Diagnostic {
                    code: DiagnosticCode::UnexpectedSyntax,
                    span: Some(ByteSpan::new(source, unexpected, unexpected + 1).unwrap()),
                },
            ],
            "{path:?}"
        );
    }
}

#[test]
fn invalid_utf8_fails_before_recovery_without_spans_or_source_text() {
    for (path, _) in DAMAGED {
        let path = LogicalPath::new(path).unwrap();
        let parsed = parse(path.clone(), b"private_content(\xff").unwrap();
        assert_eq!(parsed.coverage.path, path);
        assert_eq!(parsed.coverage.status, InputStatus::Failed);
        assert!(parsed.identifiers.is_empty());
        assert_eq!(
            parsed.coverage.diagnostics,
            [Diagnostic {
                code: DiagnosticCode::InvalidUtf8,
                span: None
            }]
        );
        assert!(!format!("{parsed:?}").contains("private_content"));
        assert!(!Coverage::new([parsed.coverage]).unwrap().is_complete());
    }
}

#[test]
fn damaged_inputs_do_not_affect_valid_neighbors_or_ordering() {
    let valid = || {
        parse(LogicalPath::new("ok.rs").unwrap(), b"fn ok() {}")
            .unwrap()
            .coverage
    };
    for (path, source) in DAMAGED {
        let broken = || {
            parse(LogicalPath::new(path).unwrap(), source.as_bytes())
                .unwrap()
                .coverage
        };
        let forward = Coverage::new([broken(), valid()]).unwrap();
        assert_eq!(forward, Coverage::new([valid(), broken()]).unwrap());
        assert!(!forward.is_complete());
        assert_eq!(forward.inputs()[1].status, InputStatus::Complete);
        assert!(forward.inputs()[1].diagnostics.is_empty());
    }
}

#[test]
fn recovery_keeps_the_neighboring_identifier_in_each_grammar() {
    for (path, source) in DAMAGED {
        let parsed = parse(LogicalPath::new(path).unwrap(), source.as_bytes()).unwrap();
        assert_eq!(parsed.coverage.status, InputStatus::Incomplete);
        let start = source.find("neighbor").unwrap();
        let neighbor = ByteSpan::new(source, start, start + "neighbor".len()).unwrap();
        assert!(parsed.identifiers.contains(&neighbor), "{path}");
        assert!(
            parsed
                .identifiers
                .iter()
                .all(|span| span.start() < span.end())
        );
    }
}
