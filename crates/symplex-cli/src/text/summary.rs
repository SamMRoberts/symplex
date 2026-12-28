//! Human descriptions of the existing scan, comparison and gate decisions.
use crate::{
    inputs::{Settings, Source},
    outcome::{self, Outcome},
    style::{Style, Tone},
};
use std::io::{self, Write};
use symplex_analysis::{ComparisonStatus, GateStatus, Report, Summary};

pub(super) struct Verdict {
    title: String,
    action: &'static str,
}

impl Verdict {
    pub fn new(report: &Report, outcome: &Outcome, style: Style) -> Self {
        let (title, color, action) = match outcome.source {
            Some("write_baseline") if outcome.error.is_some() => (
                "SNAPSHOT WRITE FAILED",
                Tone::Error,
                "Resolve the snapshot error and retry.",
            ),
            Some("write_baseline") => (
                "SNAPSHOT WRITTEN",
                Tone::Success,
                "Review the snapshot before using it.",
            ),
            _ if report.summary.analyzed == 0 && report.summary.failed > 0 => (
                "SCAN FAILED",
                Tone::Error,
                "Check the input errors and retry.",
            ),
            _ if !report.coverage.is_complete() && outcome.error.is_some() => (
                "ANALYSIS INCOMPLETE",
                Tone::Error,
                "Required check failed. See diagnostics.",
            ),
            _ if !report.coverage.is_complete() => (
                "ANALYSIS INCOMPLETE",
                Tone::Warning,
                "Partial results. See diagnostics.",
            ),
            _ if outcome.error.is_some() => (
                "COMPARISON INCOMPLETE",
                Tone::Error,
                "Fix the comparison error and retry.",
            ),
            _ if report.summary.requested == 0 => (
                "NO MATCHING FILES",
                Tone::Warning,
                "Check the directory and file filters.",
            ),
            _ => Self::complete(report),
        };
        Self {
            title: style.label(color, title),
            action,
        }
    }

    fn complete(report: &Report) -> (&'static str, Tone, &'static str) {
        match report.gate {
            GateStatus::Fail => (
                "QUALITY GATE FAILED",
                Tone::Error,
                "Fix marked warnings and rerun the scan.",
            ),
            GateStatus::Pass => (
                "QUALITY GATE PASSED",
                Tone::Success,
                "No blocking findings.",
            ),
            GateStatus::Unevaluated if report.summary.findings > 0 => (
                "FINDINGS DETECTED",
                Tone::Warning,
                "Review the findings above.",
            ),
            GateStatus::Unevaluated => ("SCAN COMPLETE", Tone::Success, "No findings."),
        }
    }

    pub fn open(&self, report: &Report, outcome: &Outcome, mut out: impl Write) -> io::Result<()> {
        let detail = match &outcome.assessment {
            Some(a) if !a.blocking.is_empty() => count(a.blocking.len(), "blocking warning"),
            _ => count(report.summary.findings, "finding"),
        };
        writeln!(out, "{}  ·  {detail}\n", self.title)?;
        out.flush()
    }

    pub fn close(&self, mut out: impl Write) -> io::Result<()> {
        writeln!(out, "\n{}  {}", self.title, self.action)
    }
}

pub(super) fn count(n: usize, noun: &str) -> String {
    let suffix = if n == 1 { "" } else { "s" };
    format!("{n} {noun}{suffix}")
}

fn files(s: Summary) -> String {
    format!(
        "{} complete, {} incomplete, {} failed, {} excluded",
        s.analyzed - s.incomplete,
        s.incomplete,
        s.failed,
        s.excluded
    )
}

pub(super) fn render(
    report: &Report,
    outcome: &Outcome,
    settings: &Settings,
    style: Style,
    mut out: impl Write,
) -> io::Result<()> {
    writeln!(out, "{}", style.label(Tone::Heading, "Summary"))?;
    writeln!(out, "  Files       {}", files(report.summary))?;
    write!(
        out,
        "  Results     {}",
        count(report.summary.findings, "finding")
    )?;
    if let Some(a) = &outcome.assessment {
        write!(out, ", {} blocking", a.blocking.len())?;
    }
    writeln!(out)?;
    writeln!(
        out,
        "  Graph       {}, {}",
        count(report.graph.edges().len(), "edge"),
        count(report.graph.unresolved().len(), "unresolved reference")
    )?;
    if let Some(Source::Write(path)) = &settings.source {
        writeln!(out, "  Snapshot    {}", path.as_str().escape_debug())?;
    } else {
        gate(report, outcome, settings, &mut out)?;
        comparison(report, outcome, &mut out)?;
    }
    if let Some(revision) = &outcome.revision {
        writeln!(out, "  Revision    {revision}")?;
    }
    Ok(())
}

fn gate(
    report: &Report,
    outcome: &Outcome,
    settings: &Settings,
    mut out: impl Write,
) -> io::Result<()> {
    let gate = match report.gate {
        GateStatus::Pass => "Passed",
        GateStatus::Fail => "Failed",
        GateStatus::Unevaluated if outcome.error.is_none() && report.coverage.is_complete() => {
            "Not requested"
        }
        GateStatus::Unevaluated => "Not evaluated",
    };
    writeln!(
        out,
        "  Gate        {gate} ({})",
        outcome::mode(settings.effective_mode())
    )?;
    Ok(())
}

fn comparison(report: &Report, outcome: &Outcome, mut out: impl Write) -> io::Result<()> {
    let label = match outcome.source {
        Some("git") => "Git comparison",
        Some("snapshot") => "Snapshot comparison",
        _ if report.comparison == ComparisonStatus::Incomplete => "Comparison",
        _ => return Ok(()),
    };
    writeln!(
        out,
        "  Baseline    {label} {}",
        outcome::comparison(report.comparison)
    )?;
    if let Some(summary) = outcome.baseline_summary {
        writeln!(out, "  Prior files {}", files(summary))?;
    }
    if report.comparison == ComparisonStatus::Complete
        && let Some(changes) = &outcome.assessment
    {
        writeln!(
            out,
            "  Changes     {} added, {} removed, {} worsened, {} improved",
            changes.added.len(),
            changes.removed.len(),
            changes.worsened.len(),
            changes.improved.len()
        )?;
    }
    Ok(())
}
