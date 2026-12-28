mod summary;
use crate::inputs::{Input, Prepared};
use crate::style::{Style, Tone};
use std::io::Write;
use symplex_analysis::{
    ByteSpan, Evidence, LogicalPath, Report, ScanEvidence, ScanFinding, Severity, SourceLocation,
};

type Error = Box<dyn std::error::Error>;

pub(crate) fn render(
    report: &Report,
    prepared: &Prepared,
    outcome: &crate::outcome::Outcome,
    mut out: impl Write,
    mut err: impl Write,
) -> Result<(), Error> {
    let style = Style::detect(std::io::stdout());
    let errors = Style::detect(std::io::stderr());
    let verdict = summary::Verdict::new(report, outcome, style);
    verdict.open(report, outcome, &mut out)?;
    diagnostics(prepared, report, outcome, errors, &mut err)?;
    let blocking = outcome.assessment.as_ref().map_or(&[][..], |a| &a.blocking);
    findings(prepared, &report.findings, blocking, style, &mut out)?;
    summary::render(report, outcome, &prepared.settings, style, &mut out)?;
    verdict.close(out)?;
    Ok(())
}

fn findings(
    prepared: &Prepared,
    findings: &[ScanFinding],
    blocking: &[usize],
    style: Style,
    mut out: impl Write,
) -> Result<(), Error> {
    // Both lists use the engine's original order across all file groups.
    let mut blockers = blocking.iter().copied().peekable();
    let mut index = 0;
    for group in findings.chunk_by(|a, b| a.primary.path == b.primary.path) {
        let path = group[0].primary.path.as_str().escape_debug().to_string();
        writeln!(
            out,
            "{}  ·  {}",
            style.label(Tone::Heading, &path),
            summary::count(group.len(), "finding")
        )?;
        for finding in group {
            let blocked = blockers.next_if_eq(&index).is_some();
            let location = position(prepared, &finding.primary.path, finding.primary.span)?;
            finding_row(finding, &location, blocked, style, &mut out)?;
            related_locations(prepared, finding, &mut out)?;
            index += 1;
        }
        writeln!(out)?;
    }
    Ok(())
}

fn related_locations(
    prepared: &Prepared,
    finding: &ScanFinding,
    mut out: impl Write,
) -> Result<(), Error> {
    match &finding.evidence {
        ScanEvidence::Duplicate { tokens, peer } => writeln!(
            out,
            "    {tokens} tokens also at {}:{}",
            peer.path.as_str().escape_debug(),
            position(prepared, &peer.path, peer.span)?
        )?,
        ScanEvidence::Local(Evidence::Repeated { locations, .. }) => {
            for &span in locations.iter().skip(1) {
                writeln!(
                    out,
                    "    Also at {}",
                    position(prepared, &finding.primary.path, span)?
                )?;
            }
        }
        ScanEvidence::Local(Evidence::Unreachable { exit }) => writeln!(
            out,
            "    Control exits at {}",
            position(prepared, &finding.primary.path, *exit)?
        )?,
        _ => {}
    }
    Ok(())
}

fn finding_row(
    finding: &ScanFinding,
    location: &str,
    blocked: bool,
    style: Style,
    mut out: impl Write,
) -> std::io::Result<()> {
    let severity = match finding.severity {
        Severity::Info => style.label(Tone::Info, "INFO"),
        Severity::Warning => style.warning(),
    };
    write!(out, "  {location}  {severity}  {}", finding.rule.as_str())?;
    if blocked {
        write!(out, "  {}", style.label(Tone::Error, "[BLOCKING]"))?;
    }
    writeln!(out)?;
    match &finding.evidence {
        ScanEvidence::Local(Evidence::Measured { value, limit, .. }) => {
            writeln!(out, "    Value {value}, maximum {limit}")?
        }
        ScanEvidence::Local(Evidence::Class {
            methods,
            complexity,
            max_methods,
            max_complexity,
        }) => writeln!(
            out,
            "    Methods {methods}, maximum {max_methods}. Combined complexity {complexity}, maximum {max_complexity}"
        )?,
        ScanEvidence::Local(Evidence::Repeated { locations, minimum }) => writeln!(
            out,
            "    {} occurrences, minimum {minimum}",
            locations.len()
        )?,
        ScanEvidence::Edge(edge) => {
            writeln!(out, "    Target  {}", edge.to.as_str().escape_debug())?
        }
        _ => (),
    }
    for line in finding.message.split_inclusive(". ") {
        writeln!(out, "    {}", line.trim_end())?;
    }
    Ok(())
}

fn diagnostics(
    prepared: &Prepared,
    report: &Report,
    outcome: &crate::outcome::Outcome,
    style: Style,
    mut err: impl Write,
) -> Result<(), Error> {
    let warning = style.warning();
    for (path, diagnostic) in &report.diagnostics {
        let mut location = path.as_str().escape_debug().to_string();
        if let Some(span) = diagnostic.span {
            location.push(':');
            location.push_str(&position(prepared, path, span)?);
        }
        writeln!(
            err,
            "{location} {warning}: {}",
            crate::diagnostic::describe(diagnostic.code).guidance
        )?;
    }
    for (path, d) in &outcome.baseline_diagnostics {
        let at = d
            .span
            .map_or(String::new(), |s| format!(" byte {}", s.start()));
        writeln!(
            err,
            "baseline {}{at} {warning}: {}",
            path.as_str().escape_debug(),
            crate::diagnostic::describe(d.code).guidance
        )?;
    }
    if let Some(error) = outcome.error {
        writeln!(
            err,
            "{}  {}",
            style.label(Tone::Error, "ERROR"),
            recovery(error)
        )?;
    }
    Ok(())
}

fn recovery(error: &str) -> &'static str {
    match error {
        "baseline_required" => "This mode needs a baseline. Supply --git REV or --baseline PATH.",
        "git_revision_unavailable" => {
            "Cannot resolve the Git revision. Check that Git and the commit are available locally."
        }
        "git_tree_unavailable" => {
            "Cannot read the Git tree. Check the checkout and local Git objects."
        }
        "git_tree_too_large" | "git_tree_too_deep" => {
            "Git tree exceeds scan limits. Choose a smaller scan directory."
        }
        "cannot_read_snapshot" => {
            "Cannot read the snapshot. Check the snapshot path and file permissions."
        }
        "cannot_write_snapshot" => {
            "Cannot write the snapshot. Choose an existing, writable parent directory."
        }
        "snapshot_too_large" => {
            "Snapshot exceeds 16 MiB. Narrow the scan and review a smaller snapshot."
        }
        "invalid_snapshot" => {
            "Invalid snapshot. Check the file or use an intact reviewed snapshot."
        }
        "incompatible_snapshot" | "incompatible" => {
            "Incompatible baseline. Restore matching versions, rules and filters or review a new --write-baseline snapshot."
        }
        "ambiguous" => {
            "Cannot match repeated findings reliably. Review duplicate findings in both revisions."
        }
        "current_incomplete" => {
            "Current analysis is incomplete. Resolve the input diagnostics and retry."
        }
        "baseline_incomplete" => {
            "Baseline analysis is incomplete. Review the baseline diagnostics."
        }
        _ => "Evaluation could not finish. Check the baseline and input files.",
    }
}

fn position(prepared: &Prepared, path: &LogicalPath, span: ByteSpan) -> Result<String, Error> {
    let Some(Input::Source(bytes)) = prepared.inputs.get(path) else {
        return Err("missing revision for a source location".into());
    };
    let pos = SourceLocation {
        path: path.clone(),
        span,
    }
    .positions(str::from_utf8(bytes)?)?
    .start;
    Ok(format!("{}:{}", pos.line, pos.column))
}
