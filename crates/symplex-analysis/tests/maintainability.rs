use symplex_analysis::{
    Halstead, InputStatus, LogicalPath, Metrics, Unavailable, analyze_with_metrics,
};

fn measure(path: &str, source: &str) -> Metrics {
    let result = analyze_with_metrics(LogicalPath::new(path).unwrap(), source.as_bytes()).unwrap();
    assert_eq!(result.analysis.coverage.status, InputStatus::Complete);
    result.metrics
}

fn counts(h: &Halstead) -> (usize, usize, usize, usize) {
    (
        h.distinct_operators,
        h.distinct_operands,
        h.operators,
        h.operands,
    )
}

#[test]
fn halstead_example_and_mixed_comment_lines() {
    // Operators = + =, operands a b a b a. Mixed line 2 belongs only to code.
    let source = "// header\r\na = b + a; /* mixed */\r\n\r\nb = a;\r\n";
    for path in ["f.rs", "f.ts", "f.tsx"] {
        let file = measure(path, source).file.unwrap();
        let h = &file.halstead;
        assert_eq!(counts(h), (2, 2, 3, 5));
        assert_eq!((h.vocabulary(), h.length()), (4, 8));
        assert_eq!(
            (h.volume, h.difficulty, h.effort),
            (Ok(16.0), Ok(2.5), Ok(40.0))
        );
        assert_eq!((file.lines.code, file.lines.comment_only), (2, 1));
        assert_eq!(file.lines.code_to_comment, Ok(2.0));
    }
}

#[test]
fn token_tables_count_literals_and_dialect_operators() {
    for (path, source, expected) in [
        ("f.rs", "fn f() { let x = x + 1; x?; }", (5, 3, 5, 5)),
        ("f.ts", "foo?.x ?? \"//text\";", (2, 3, 2, 3)),
        (
            "f.tsx",
            "const view = <Card id={1}>Hello</Card>;",
            (5, 5, 7, 6),
        ),
        ("f.rs", "let x = r#\"//literal\"#;", (2, 2, 2, 2)),
        ("f.ts", "x = /abc/g; x = /abc/g;", (1, 2, 2, 4)),
    ] {
        let file = measure(path, source).file.unwrap();
        assert_eq!(counts(&file.halstead), expected, "{path}");
        assert_eq!((file.lines.code, file.lines.comment_only), (1, 0));
        assert_eq!(file.lines.code_to_comment, Err(Unavailable::NoCommentLines));
    }
}

#[test]
fn blank_comment_and_multiline_boundaries_preserve_undefined_reasons() {
    for path in ["f.rs", "f.ts", "f.tsx"] {
        let file = measure(path, "// only\n\n/* comment\n   more */\n")
            .file
            .unwrap();
        assert_eq!((file.lines.code, file.lines.comment_only), (0, 3));
        assert_eq!(file.lines.code_to_comment, Ok(0.0));
        assert_eq!(counts(&file.halstead), (0, 0, 0, 0));
        assert_eq!(file.halstead.volume, Err(Unavailable::EmptyVocabulary));
        assert_eq!(file.halstead.difficulty, Err(Unavailable::NoOperands));
        assert!(file.halstead.effort.is_err());
    }
    let file = measure("f.ts", "  \n\t").file.unwrap();
    assert_eq!(file.lines.code_to_comment, Err(Unavailable::NoCommentLines));
    let file = measure("f.ts", "/* start\n\nend */ x; // mixed\n")
        .file
        .unwrap();
    assert_eq!((file.lines.code, file.lines.comment_only), (1, 1));
    assert_eq!(file.halstead.volume, Ok(0.0));
}

#[test]
fn nested_callable_tokens_and_lines_belong_to_the_innermost_owner() {
    let source =
        "function f() {\n  // outside\n  const g = x => {\n    // inside\n    return x;\n  };\n}";
    let m = measure("f.ts", source);
    let outer = &m.callables[0];
    let inner = &m.callables[1];
    // Outer tokens: function f const. Inner: g = x => return x.
    assert_eq!(counts(&outer.halstead), (2, 1, 2, 1));
    assert_eq!(counts(&inner.halstead), (3, 2, 3, 3));
    assert_eq!((outer.lines.code, outer.lines.comment_only), (4, 1));
    assert_eq!((inner.lines.code, inner.lines.comment_only), (3, 1));
    let file = m.file.unwrap();
    assert_eq!(counts(&file.halstead), (5, 3, 5, 4));
    assert_eq!((file.lines.code, file.lines.comment_only), (5, 2));
}

#[test]
fn incomplete_inputs_withhold_file_totals_but_keep_neighbor_counts() {
    let result = analyze_with_metrics(
        LogicalPath::new("bad.ts").unwrap(),
        b"function bad(){ f(1; } function good() {}",
    )
    .unwrap();
    assert_eq!(result.metrics.file, Err(Unavailable::IncompleteInput));
    assert_eq!(counts(&result.metrics.callables[0].halstead), (1, 1, 1, 1));
}

const TOLERANCE: f64 = 1e-10;

fn assert_index(result: symplex_analysis::Measurement, expected: f64) {
    let index = result.unwrap();
    assert!(index.is_finite() && (0.0..=100.0).contains(&index));
    assert!(
        (index - expected).abs() <= TOLERANCE,
        "{index} vs {expected}"
    );
}

#[test]
fn index_uses_unrounded_volume_and_code_lines_from_the_same_scope() {
    // V=16, G=1, L=2. ln(16)=2.772588722239781, ln(2)=0.6931471805599453.
    let file = measure("f.ts", "a = b + a;\n// excluded\nb = a;")
        .file
        .unwrap();
    assert_index(file.maintainability_index, 84.86757562531112);
    let source =
        "function f() {\n  // outside\n  const g = x => {\n    // inside\n    return x;\n  };\n}";
    let m = measure("f.ts", source);
    // Outer V=3 log2(3), G=1, L=4. Inner V=6 log2(5), G=1, L=3.
    assert_index(m.callables[0].maintainability_index, 81.99083716851001);
    assert_index(m.callables[1].maintainability_index, 81.44728802389772);
    // Whole file V=9 log2(8)=27, G=2, L=5.
    let file = m.file.unwrap();
    assert_eq!(file.cyclomatic, 2);
    assert_index(file.maintainability_index, 74.46125971657606);
}

#[test]
fn index_reports_zero_terms_and_clamps_negative_scores() {
    for input in ["", "// comment\n", "\n\n"] {
        let file = measure("zero.rs", input).file.unwrap();
        assert_eq!(file.maintainability_index, Err(Unavailable::NoCodeLines));
    }
    let file = measure("zero.ts", "x;").file.unwrap();
    assert_eq!(file.maintainability_index, Err(Unavailable::ZeroVolume));
    let file = measure("zero.ts", ";").file.unwrap();
    assert_eq!(
        file.maintainability_index,
        Err(Unavailable::EmptyVocabulary)
    );
    // 801 * 0.23 alone exceeds 171.
    let source = format!("fn f() {{ {} }}", "if x {} ".repeat(800));
    let m = measure("large.rs", &source);
    assert_eq!(m.callables[0].cyclomatic, 801);
    assert_eq!(m.callables[0].maintainability_index, Ok(0.0));
    assert_eq!(m.file.unwrap().maintainability_index, Ok(0.0));
}

#[test]
fn scoring_version_and_values_are_independent_of_scan_order() {
    let first = measure("lib.rs", "fn f() {}");
    let second = measure(
        "lib.ts",
        "if (a && b) work(); function f() { if (x) work(); }",
    );
    assert_eq!(first.version, 1);
    assert_eq!(second.version, first.version);
    assert_eq!(second.file.as_ref().unwrap().cyclomatic, 4);
    assert_index(first.callables[0].maintainability_index, 97.75768108835572);
    assert_eq!(
        second,
        measure(
            "lib.ts",
            "if (a && b) work(); function f() { if (x) work(); }"
        )
    );
    assert_eq!(first, measure("lib.rs", "fn f() {}"));
    let empty = measure("lib.rs", "");
    assert!(empty.callables.is_empty());
    assert_eq!(empty.version, first.version);
}
