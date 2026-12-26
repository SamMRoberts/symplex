use symplex_core::{ByteSpan, SpanError};

#[test]
fn slices_exact_half_open_utf8_range() {
    let source = "aé\n";
    let span = ByteSpan::new(source, 1, 3).unwrap();
    assert_eq!((span.start(), span.end()), (1, 3));
    assert_eq!(span.slice(source), Ok("é"));
}

#[test]
fn accepts_empty_input_and_zero_width_boundaries() {
    for (source, offset) in [("", 0), ("aé\n", 1), ("aé\n", 4)] {
        let span = ByteSpan::new(source, offset, offset).unwrap();
        assert_eq!(span.slice(source), Ok(""));
    }
}

#[test]
fn rejects_reversed_split_and_out_of_bounds_ranges() {
    let source = "aé\n";
    let cases = [
        (3, 1, SpanError::Reversed { start: 3, end: 1 }),
        (2, 3, SpanError::SplitCodePoint { offset: 2 }),
        (1, 2, SpanError::SplitCodePoint { offset: 2 }),
        (2, 2, SpanError::SplitCodePoint { offset: 2 }),
        (0, 5, SpanError::OutOfBounds { offset: 5, len: 4 }),
        (5, 5, SpanError::OutOfBounds { offset: 5, len: 4 }),
    ];
    for (start, end, expected) in cases {
        assert_eq!(ByteSpan::new(source, start, end), Err(expected));
    }
}

#[test]
fn slicing_rechecks_the_supplied_buffer() {
    let span = ByteSpan::new("abc", 1, 3).unwrap();
    assert_eq!(
        span.slice("éx"),
        Err(SpanError::SplitCodePoint { offset: 1 })
    );
    assert_eq!(
        span.slice("a"),
        Err(SpanError::OutOfBounds { offset: 3, len: 1 })
    );
    assert_eq!(span.slice("xyz"), Ok("yz"));
}
