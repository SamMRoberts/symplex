use crate::inputs::{Input, Prepared};
use std::io::Write;
use symplex_analysis::{
    ByteSpan, DiagnosticCode, Evidence, LogicalPath, Report, ScanEvidence, Severity, SourceLocation,
};

type Error = Box<dyn std::error::Error>;

pub(crate) fn render(
    report: &Report,
    prepared: &Prepared,
    mut out: impl Write,
    mut err: impl Write,
) -> Result<(), Error> {
    for finding in &report.findings {
        let source = &finding.primary;
        let location = location(prepared, &source.path, Some(source.span))?;
        let severity = match finding.severity {
            Severity::Info => "info",
            Severity::Warning => "warning",
        };
        write!(
            out,
            "{location} {severity} {} {}",
            finding.rule.as_str(),
            finding.message
        )?;
        match &finding.evidence {
            ScanEvidence::Local(Evidence::Measured { value, limit, .. }) => {
                write!(out, " (value {value}, maximum {limit})")?
            }
            ScanEvidence::Edge(edge) => {
                write!(out, " (target {})", edge.to.as_str().escape_debug())?
            }
            _ => (),
        }
        writeln!(out)?;
    }
    for (path, diagnostic) in &report.diagnostics {
        let location = location(prepared, path, diagnostic.span)?;
        writeln!(err, "{location} warning: {}", reason(diagnostic.code))?;
    }
    summary(report, out)?;
    Ok(())
}

fn summary(report: &Report, mut out: impl Write) -> std::io::Result<()> {
    let coverage = if report.coverage.is_complete() {
        "complete"
    } else {
        "partial"
    };
    let s = report.summary;
    let edges = report.graph.edges().len();
    let finding_suffix = if s.findings == 1 { "" } else { "s" };
    let edge_suffix = if edges == 1 { "" } else { "s" };
    writeln!(
        out,
        "{coverage}: {}/{} analyzed, {} incomplete, {} failed, {} excluded, {} finding{finding_suffix}, {edges} edge{edge_suffix}, {} unresolved, gate unevaluated",
        s.analyzed,
        s.requested,
        s.incomplete,
        s.failed,
        s.excluded,
        s.findings,
        report.graph.unresolved().len()
    )
}

fn location(
    prepared: &Prepared,
    path: &LogicalPath,
    span: Option<ByteSpan>,
) -> Result<String, Error> {
    let mut label = path.as_str().escape_debug().to_string();
    if let Some(span) = span {
        let Some(Input::Source(bytes)) = prepared.inputs.get(path) else {
            return Err("missing revision for a source location".into());
        };
        let pos = SourceLocation {
            path: path.clone(),
            span,
        }
        .positions(str::from_utf8(bytes)?)?
        .start;
        label.push_str(&format!(":{}:{}", pos.line, pos.column));
    }
    Ok(label)
}

fn reason(code: DiagnosticCode) -> &'static str {
    match code {
        DiagnosticCode::InvalidUtf8 => "Invalid UTF-8. Save the file as UTF-8.",
        DiagnosticCode::MissingToken => "Missing token. Check the syntax at this position.",
        DiagnosticCode::UnexpectedSyntax => "Unexpected syntax. Review the indicated expression.",
        DiagnosticCode::Unreadable => "Cannot read input. Check file permissions and retry.",
        DiagnosticCode::TooLarge => {
            "Input exceeds the byte budget. Narrow the scan or adjust --max-bytes."
        }
        DiagnosticCode::UnresolvedStateBinding => {
            "Skipped conditional state check. Verify the React import and binding."
        }
        DiagnosticCode::UnsupportedExtension => {
            "Unsupported extension. Supply Rust, TypeScript or TSX."
        }
        DiagnosticCode::Grammar => "Cannot load grammar. Check the parser build.",
        DiagnosticCode::NoTree => "Parsing stopped. Review the file and retry.",
        DiagnosticCode::Query => "Query initialization failed. Check grammar compatibility.",
        DiagnosticCode::InvalidSpan => {
            "Parser returned an invalid range. Check the grammar version."
        }
    }
}
