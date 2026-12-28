//! Keep machine-readable codes and their human guidance together.
use symplex_analysis::DiagnosticCode;

pub struct Description {
    pub code: &'static str,
    pub guidance: &'static str,
}

pub fn describe(code: DiagnosticCode) -> Description {
    use DiagnosticCode::*;
    let (code, guidance) = match code {
        DuplicationLimit => (
            "duplication_limit",
            "Duplication analysis exceeded its budget. Narrow the scan or disable quality.duplication.",
        ),
        Grammar => ("grammar", "Cannot load grammar. Check the parser build."),
        InvalidSpan => (
            "invalid_span",
            "Parser returned an invalid range. Check the grammar version.",
        ),
        InvalidUtf8 => ("invalid_utf8", "Invalid UTF-8. Save the file as UTF-8."),
        MissingToken => (
            "missing_token",
            "Missing token. Check the syntax at this position.",
        ),
        NoTree => ("no_tree", "Parsing stopped. Review the file and retry."),
        Query => (
            "query",
            "Query initialization failed. Check grammar compatibility.",
        ),
        TooLarge => (
            "too_large",
            "Input exceeds the byte budget. Narrow the scan or adjust --max-bytes.",
        ),
        UnexpectedSyntax => (
            "unexpected_syntax",
            "Unexpected syntax. Review the indicated expression.",
        ),
        Unreadable => (
            "unreadable",
            "Cannot read input. Check file permissions and retry.",
        ),
        UnresolvedStateBinding => (
            "unresolved_state_binding",
            "Skipped conditional state check. Verify the React import and binding.",
        ),
        UnsupportedExtension => (
            "unsupported_extension",
            "Unsupported extension. Supply Rust, TypeScript or TSX.",
        ),
    };
    Description { code, guidance }
}
