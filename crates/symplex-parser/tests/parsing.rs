use symplex_core::{InputStatus, LogicalPath};
use symplex_parser::{Language, parse};

fn assert_complete(path: &str, source: &[u8], language: Language) {
    let path = LogicalPath::new(path).unwrap();
    let parsed = parse(path.clone(), source).unwrap();
    assert_eq!(parsed.language, language);
    assert_eq!(parsed.coverage.path, path);
    assert_eq!(parsed.coverage.status, InputStatus::Complete);
    assert!(parsed.coverage.diagnostics.is_empty());
}

#[test]
fn rust_function_empty_file_and_second_buffer_are_independent() {
    assert_complete("first.rs", b"fn first() {}", Language::Rust);
    assert_complete("empty.rs", b"", Language::Rust);
    assert_complete("second.rs", b"fn second() {}", Language::Rust);
}

#[test]
fn rust_accepts_generics_and_same_named_methods() {
    assert_complete(
        "lib.rs",
        include_bytes!("fixtures/valid.rs"),
        Language::Rust,
    );
}

const TS: &[u8] = include_bytes!("fixtures/valid.ts");
const TSX: &[u8] = include_bytes!("fixtures/valid.tsx");

#[test]
fn typescript_accepts_angle_bracket_assertions() {
    assert_complete("src/read.ts", TS, Language::TypeScript);
}

#[test]
fn tsx_accepts_jsx_elements() {
    assert_complete("src/Profile.tsx", TSX, Language::Tsx);
}

#[test]
fn wrong_dialect_does_not_trigger_a_fallback() {
    for (path, source) in [("read.tsx", TS), ("Profile.ts", TSX)] {
        let parsed = parse(LogicalPath::new(path).unwrap(), source).unwrap();
        assert_eq!(parsed.coverage.status, InputStatus::Incomplete);
    }
}

#[test]
fn explicit_unsupported_inputs_reject_even_valid_rust() {
    for name in ["test.js", "test.RS", "dir.rs/test", "src/.ts"] {
        let path = LogicalPath::new(name).unwrap();
        assert_eq!(
            parse(path.clone(), b"fn main() {}"),
            Err(symplex_parser::ParseError::UnsupportedExtension(path))
        );
    }
}
