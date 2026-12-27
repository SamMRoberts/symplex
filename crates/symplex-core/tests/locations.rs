use symplex_core::{ByteSpan, LogicalPath, Position, SourceLocation, SpanError};

fn location(path: &str, source: &str, start: usize, end: usize) -> SourceLocation {
    SourceLocation {
        path: LogicalPath::new(path).unwrap(),
        span: ByteSpan::new(source, start, end).unwrap(),
    }
}

#[test]
fn positions_count_scalars_tabs_and_line_endings() {
    // Byte 7 starts CRLF. The next line contains two scalars (e and a combining mark).
    let source = "é\t🦀\r\ne\u{301}\n";
    let range = location("lib.rs", source, 3, 12);
    assert_eq!(
        range.positions(source),
        Ok(Position { line: 1, column: 3 }..Position { line: 2, column: 3 })
    );
    for (offset, line, column) in [(7, 1, 4), (8, 1, 4), (9, 2, 1), (13, 3, 1)] {
        let point = location("lib.rs", source, offset, offset);
        let expected = Position { line, column };
        assert_eq!(point.positions(source), Ok(expected..expected));
    }
}

#[test]
fn empty_source_starts_at_one() {
    let start = Position { line: 1, column: 1 };
    assert_eq!(
        location("empty.ts", "", 0, 0).positions(""),
        Ok(start..start)
    );
}

#[test]
fn locations_preserve_distinct_repository_paths_and_bytes() {
    let first = location("café/mod.rs", "aé\nx", 1, 3);
    let second = location("tests/mod.rs", "aé\nx", 1, 3);
    assert_ne!(first, second);
    assert_eq!(first.path.as_str(), "café/mod.rs");
    assert_eq!(second.path.as_str(), "tests/mod.rs");
    assert_eq!(first.span.slice("aé\nx"), Ok("é"));
}

#[test]
fn rejects_non_logical_paths_without_resolving_them() {
    for path in [
        "", "/a", "C:/a", r"dir\a", "./a", "a/../b", "a//b", "a/", "a\0b",
    ] {
        assert!(LogicalPath::new(path).is_err(), "{path:?}");
    }
}

#[test]
fn positions_validate_both_boundaries_against_the_buffer() {
    let range = location("lib.rs", "abc", 1, 2);
    assert_eq!(
        range.positions("é"),
        Err(SpanError::SplitCodePoint { offset: 1 })
    );
    assert_eq!(
        range.positions("aé"),
        Err(SpanError::SplitCodePoint { offset: 2 })
    );
    assert_eq!(
        range.positions("a"),
        Err(SpanError::OutOfBounds { offset: 2, len: 1 })
    );
}
