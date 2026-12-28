use symplex_core::{InputStatus, LogicalPath};
use symplex_parser::parse;
#[test]
fn csharp_grammar_and_recovery() {
    let read = |path: &str, src: &[u8]| parse(LogicalPath::new(path).unwrap(), src);
    let text = "class Café {}\r\n";
    let file = read("a.cs", text.as_bytes()).unwrap();
    assert_eq!(file.coverage.status, InputStatus::Complete);
    assert_eq!(file.identifiers[0].slice(text).unwrap(), "Café");
    assert!(read("a.csx", b"").is_err());
    assert_eq!(
        read("a.cs", &[255]).unwrap().coverage.status,
        InputStatus::Failed
    );
    let damaged = read("a.cs", b"class C { void Bad(){ int x = ; } void Ok(){} }").unwrap();
    assert_eq!(damaged.coverage.status, InputStatus::Incomplete);
    assert!(!damaged.coverage.diagnostics.is_empty());
}
