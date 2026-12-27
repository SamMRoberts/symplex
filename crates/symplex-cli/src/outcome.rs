use crate::inputs::{Prepared, Source, git, snapshot};
use symplex_analysis::{
    Assessment, Baseline, ComparisonError, ComparisonStatus, GateMode, GateStatus, Report, Summary,
};

#[derive(Default)]
pub(crate) struct Outcome {
    pub source: Option<&'static str>,
    pub baseline_diagnostics: Vec<(symplex_analysis::LogicalPath, symplex_analysis::Diagnostic)>,
    pub baseline_summary: Option<Summary>,
    pub revision: Option<String>,
    pub assessment: Option<Assessment>,
    pub error: Option<&'static str>,
}

impl Outcome {
    pub fn run(prepared: &Prepared, report: &mut Report) -> Self {
        let mut result = Self::default();
        if let Err(reason) = result.evaluate(prepared, report) {
            report.gate = GateStatus::Unevaluated;
            if result.source.is_some() {
                report.comparison = ComparisonStatus::Incomplete;
            }
            result.error = Some(reason);
        }
        result
    }

    fn evaluate(&mut self, prepared: &Prepared, report: &mut Report) -> Result<(), &'static str> {
        let settings = &prepared.settings;
        if let Some(Source::Write(path)) = &settings.source {
            self.source = Some("write_baseline");
            self.revision = git::resolve(&prepared.root, "HEAD").ok();
            return snapshot::write(prepared, path, report, self.revision.as_deref());
        }
        // Preserve the plain local scan contract when no gate is requested.
        if !settings.ci && settings.mode.is_none() && settings.source.is_none() {
            return Ok(());
        }
        let baseline = self.load(prepared)?;
        let mode = settings.effective_mode();
        match report.apply_gate(mode, baseline.as_ref()) {
            Ok(assessment) => self.assessment = Some(assessment),
            Err(ComparisonError::CurrentIncomplete)
                if !settings.ci && mode == GateMode::Advisory => {}
            Err(error) => return Err(reason(error)),
        }
        Ok(())
    }

    fn load(&mut self, prepared: &Prepared) -> Result<Option<Baseline>, &'static str> {
        match &prepared.settings.source {
            None | Some(Source::Write(_)) => Ok(None),
            Some(Source::Git(target)) => {
                self.source = Some("git");
                let commit = git::resolve(&prepared.root, target)?;
                self.revision = Some(commit.clone());
                let prior = git::scan(prepared, &commit)?;
                self.baseline_summary = Some(prior.summary);
                let baseline = prior.baseline();
                self.baseline_diagnostics = prior.diagnostics;
                baseline.map(Some).map_err(reason)
            }
            Some(Source::Snapshot(path)) => {
                self.source = Some("snapshot");
                let (baseline, revision) = snapshot::load(prepared, path)?;
                self.revision = revision;
                Ok(Some(baseline))
            }
        }
    }
}

pub fn comparison(status: ComparisonStatus) -> &'static str {
    match status {
        ComparisonStatus::Complete => "complete",
        ComparisonStatus::Incomplete => "incomplete",
        ComparisonStatus::NotRequested => "not_requested",
    }
}
pub fn gate(status: GateStatus) -> &'static str {
    match status {
        GateStatus::Pass => "pass",
        GateStatus::Fail => "fail",
        GateStatus::Unevaluated => "unevaluated",
    }
}
pub fn mode(mode: GateMode) -> &'static str {
    match mode {
        GateMode::Advisory => "advisory",
        GateMode::Strict => "strict",
        GateMode::Regression => "regression",
        GateMode::Ratcheting => "ratcheting",
    }
}

fn reason(e: ComparisonError) -> &'static str {
    match e {
        ComparisonError::Ambiguous => "ambiguous",
        ComparisonError::Incompatible => "incompatible",
        ComparisonError::BaselineRequired => "baseline_required",
        ComparisonError::CurrentIncomplete => "current_incomplete",
        ComparisonError::BaselineIncomplete => "baseline_incomplete",
    }
}
