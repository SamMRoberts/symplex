mod tokens;

use std::collections::BTreeMap;

pub use tokens::{Halstead, LineCounts, Measurement, Unavailable};

use symplex_core::{ByteSpan, InputStatus, SpanError};
use symplex_parser::{CallableSyntax, Control, ControlKind, Flow, MetricFacts, ParameterKind};

/// Initial metric conventions. A formula or counting change requires a new version.
pub const MEASUREMENT_VERSION: u32 = 1;

/// Complete file totals, including nested callables exactly once.
#[derive(Clone, Debug, PartialEq)]
pub struct FileMetrics {
    /// Sum of callable scores (at least one) plus file-level decisions.
    pub cyclomatic: usize,
    /// Normalized to 0–100 from this scope’s volume, code lines and cyclomatic score.
    pub maintainability_index: Measurement,
    pub halstead: Halstead,
    pub lines: LineCounts,
}

/// Measurements in source order for one input.
#[derive(Clone, Debug, PartialEq)]
pub struct Metrics {
    /// Compare only measurements with the same version.
    pub version: u32,
    /// Unavailable when input coverage is incomplete or failed.
    pub file: Result<FileMetrics, Unavailable>,
    pub callables: Vec<CallableMetrics>,
}

/// An executable function, method, arrow or closure, identified by its
/// declaration span where available and by its expression span otherwise.
#[derive(Clone, Debug, PartialEq)]
pub struct CallableMetrics {
    pub span: ByteSpan,
    pub halstead: Halstead,
    pub lines: LineCounts,
    /// Inclusive span length, counting blank lines and nested callables.
    pub physical_lines: usize,
    /// Value parameters, excluding Go and Rust receivers, Python method receivers and type-only TypeScript `this`.
    pub parameters: usize,
    /// Peak active control structures, with alternatives at the same depth.
    pub max_nesting: usize,
    /// One plus local decisions, including short-circuit operators.
    pub cyclomatic: usize,
    /// Normalized to 0–100 from this scope’s volume, code lines and cyclomatic score.
    pub maintainability_index: Measurement,
    /// Depth-weighted structures plus Boolean runs in explicit conditions.
    pub cognitive: u64,
    /// Maximum number of `&&` and `||` operators in one condition.
    pub max_logical_operators: usize,
}

pub(super) fn measure(
    syntax: MetricFacts,
    text: Option<&str>,
    status: InputStatus,
) -> Result<Metrics, SpanError> {
    let Some(source) = text else {
        return Ok(Metrics {
            version: MEASUREMENT_VERSION,
            callables: Vec::new(),
            file: Err(Unavailable::IncompleteInput),
        });
    };
    let (file, counts) = tokens::count(&syntax, source)?;
    let callables: Vec<_> = syntax
        .callables
        .into_iter()
        .zip(counts)
        .map(|(callable, counts)| measure_callable(callable, counts))
        .collect();
    let file = if status == InputStatus::Complete {
        let (halstead, lines) = file.finish();
        let cyclomatic = callables.iter().map(|c| c.cyclomatic).sum::<usize>().max(1)
            + decisions(&syntax.top_level);
        let maintainability_index = maintainability(&halstead, &lines, cyclomatic);
        Ok(FileMetrics {
            halstead,
            lines,
            cyclomatic,
            maintainability_index,
        })
    } else {
        Err(Unavailable::IncompleteInput)
    };
    Ok(Metrics {
        version: MEASUREMENT_VERSION,
        callables,
        file,
    })
}

fn measure_callable(c: CallableSyntax, counts: tokens::Counts<'_>) -> CallableMetrics {
    let (halstead, lines) = counts.finish();
    let cyclomatic = 1 + decisions(&c.flow);
    let maintainability_index = maintainability(&halstead, &lines, cyclomatic);
    let (max_nesting, penalties) = nesting(&c.flow.controls);
    let (max_logical_operators, runs) = conditions(&c.flow);
    CallableMetrics {
        span: c.span,
        halstead,
        maintainability_index,
        lines,
        physical_lines: c.last_row - c.first_row + 1,
        parameters: c
            .parameters
            .iter()
            .filter(|p| **p == ParameterKind::Value)
            .count(),
        max_nesting,
        cyclomatic,
        cognitive: penalties + runs,
        max_logical_operators,
    }
}

// Control spans are nested or disjoint. The current if replaces the
// previous arm of its chain, so only true ancestors add a penalty.
fn nesting(controls: &[Control]) -> (usize, u64) {
    let mut penalties = 0;
    let mut ends = Vec::new();
    let mut max = 0;
    for control in controls {
        while ends.last().is_some_and(|end| *end <= control.span.start()) {
            ends.pop();
        }
        if control.kind == ControlKind::ElseIf {
            ends.pop();
        }
        ends.push(control.span.end());
        max = max.max(ends.len());
        penalties += ends.len() as u64;
    }
    (max, penalties)
}

fn decisions(flow: &Flow) -> usize {
    let tests = flow
        .controls
        .iter()
        .filter(|c| !matches!(c.kind, ControlKind::Match | ControlKind::Switch))
        .count();
    tests + flow.cases.len() + flow.booleans.len()
}

fn conditions(flow: &Flow) -> (usize, u64) {
    let mut conditions = BTreeMap::new();
    let mut runs = 0;
    let mut max = 0;
    for boolean in &flow.booleans {
        let Some(span) = boolean.condition else {
            continue;
        };
        let (count, last) = conditions.entry(span).or_insert((0, None));
        *count += 1;
        max = max.max(*count);
        if last.replace(boolean.operator) != Some(boolean.operator) {
            runs += 1;
        }
    }
    (max, runs)
}

fn maintainability(halstead: &Halstead, lines: &LineCounts, cyclomatic: usize) -> Measurement {
    if lines.code == 0 {
        return Err(Unavailable::NoCodeLines);
    }
    let volume = halstead.volume?;
    if volume == 0.0 {
        return Err(Unavailable::ZeroVolume);
    }
    let raw =
        171.0 - 5.2 * volume.ln() - 0.23 * cyclomatic as f64 - 16.2 * (lines.code as f64).ln();
    Ok((raw * 100.0 / 171.0).clamp(0.0, 100.0))
}
