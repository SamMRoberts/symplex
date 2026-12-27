use symplex_core::{InputStatus, LogicalPath};
use symplex_parser::parse;

#[test]
fn each_grammar_captures_exact_unicode_identifier_bytes_in_source_order() {
    // Offsets count UTF-8 bytes including the multibyte comment and CRLF.
    assert_captures(
        "name.rs",
        "// café\r\nfn été() { été(); }",
        &[(13, 18, "été"), (23, 28, "été")],
    );
    assert_captures(
        "name.ts",
        "// café\r\nfunction été() { été(); }",
        &[(19, 24, "été"), (29, 34, "été")],
    );
    // Both TSX tags are identifiers too.
    assert_captures(
        "name.tsx",
        "// café\r\nfunction été() { return <div>{été()}</div>; }",
        &[
            (19, 24, "été"),
            (37, 40, "div"),
            (42, 47, "été"),
            (52, 55, "div"),
        ],
    );
}

fn assert_captures(path: &str, source: &str, expected: &[(usize, usize, &str)]) {
    let parsed = parse(LogicalPath::new(path).unwrap(), source.as_bytes()).unwrap();
    assert_eq!(parsed.coverage.status, InputStatus::Complete);
    let captures: Vec<_> = parsed
        .identifiers
        .iter()
        .map(|span| (span.start(), span.end(), span.slice(source).unwrap()))
        .collect();
    assert_eq!(captures, expected, "{path}");
}

#[test]
fn successful_queries_can_have_no_matches_and_never_reuse_old_captures() {
    for name in ["same.rs", "same.ts", "same.tsx"] {
        let path = LogicalPath::new(name).unwrap();
        let first = parse(path.clone(), b"foo();").unwrap();
        assert_eq!(first.identifiers.len(), 1);
        for source in ["// foo()", ""] {
            let next = parse(path.clone(), source.as_bytes()).unwrap();
            assert_eq!(next.coverage.status, InputStatus::Complete);
            assert!(next.identifiers.is_empty());
        }
    }
}
