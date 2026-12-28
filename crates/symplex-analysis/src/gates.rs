//! Compare individual violations. No coordinates participate in matching.
use crate::{
    ComparisonStatus, Confidence, Evidence, GRAPH_VERSION, GateStatus, LogicalPath,
    MEASUREMENT_VERSION, REPORT_VERSION, Report, ScanEvidence, ScanPolicy, ScanRule, Severity,
};
use std::{cmp::Ordering, collections::BTreeMap};

/// Which current blocking findings fail the gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateMode {
    /// Report only.
    Advisory,
    /// All blocking findings.
    Strict,
    /// Newly introduced violations.
    Regression,
    /// New or worsening violations.
    Ratcheting,
}

/// A missing or unreliable comparison never produces a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComparisonError {
    CurrentIncomplete,
    BaselineIncomplete,
    BaselineRequired,
    Incompatible,
    Ambiguous,
}

/// Zero-based indices into ordered findings. Only removals index the baseline.
/// Without a comparison only the decision and blocking indices are populated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assessment {
    pub decision: GateStatus,
    pub added: Vec<usize>,
    pub removed: Vec<usize>,
    pub worsened: Vec<usize>,
    pub improved: Vec<usize>,
    pub blocking: Vec<usize>,
}

/// Compact, source-free evidence in report order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaselineFinding {
    pub rule: ScanRule,
    pub path: LogicalPath,
    pub fingerprint: [u8; 32],
    /// Measured maximum violations only.
    pub value: Option<u64>,
    pub severity: Severity,
}

/// A complete set of comparable violations under one policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Baseline {
    pub policy: ScanPolicy,
    pub findings: Vec<BaselineFinding>,
}

impl ScanPolicy {
    fn same_detection(&self, other: &Self) -> bool {
        self.duplication == other.duplication
            && self.local == other.local
            && self.architecture == other.architecture
    }
}

impl Report {
    /// Build a baseline only from a complete report with compatible measurements.
    pub fn baseline(&self) -> Result<Baseline, ComparisonError> {
        if !self.coverage.is_complete() {
            return Err(ComparisonError::BaselineIncomplete);
        }
        self.check_versions()?;
        let findings = self
            .findings
            .iter()
            .map(|f| {
                Ok(BaselineFinding {
                    rule: f.rule,
                    path: f.primary.path.clone(),
                    fingerprint: f.fingerprint.ok_or(ComparisonError::Incompatible)?,
                    value: match f.evidence {
                        ScanEvidence::Local(Evidence::Measured { value, .. }) => Some(value),
                        _ => None,
                    },
                    severity: f.severity,
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(Baseline {
            policy: self.policy.clone(),
            findings,
        })
    }

    fn check_versions(&self) -> Result<(), ComparisonError> {
        if self.schema_version != REPORT_VERSION
            || self.graph.metrics().version != GRAPH_VERSION
            || self
                .files
                .iter()
                .any(|f| f.metrics.version != MEASUREMENT_VERSION)
        {
            return Err(ComparisonError::Incompatible);
        }
        Ok(())
    }

    /// Compare two complete reports. Severity changes are ordered info then warning.
    pub fn compare(&self, prior: &Report, mode: GateMode) -> Result<Assessment, ComparisonError> {
        self.evaluate(mode, Some(&prior.baseline()?))
    }

    /// Apply a gate to this report. Replace any earlier decision, including
    /// when coverage or comparison is incomplete. Returns the individual changes.
    pub fn apply_gate(
        &mut self,
        mode: GateMode,
        prior: Option<&Baseline>,
    ) -> Result<Assessment, ComparisonError> {
        let result = self.evaluate(mode, prior);
        self.gate = result
            .as_ref()
            .map_or(GateStatus::Unevaluated, |r| r.decision);
        self.comparison = match (&result, prior) {
            (Ok(_), Some(_)) => ComparisonStatus::Complete,
            (Err(_), Some(_)) | (Err(ComparisonError::BaselineRequired), None) => {
                ComparisonStatus::Incomplete
            }
            _ => ComparisonStatus::NotRequested,
        };
        result
    }

    /// Evaluate current findings. Regression and ratcheting require a baseline.
    /// Review findings block only with an explicit warning override.
    pub fn evaluate(
        &self,
        mode: GateMode,
        prior: Option<&Baseline>,
    ) -> Result<Assessment, ComparisonError> {
        if !self.coverage.is_complete() {
            return Err(ComparisonError::CurrentIncomplete);
        }
        self.check_versions()?;
        let mut result = Assessment {
            decision: GateStatus::Pass,
            added: vec![],
            removed: vec![],
            worsened: vec![],
            improved: vec![],
            blocking: vec![],
        };
        if let Some(prior) = prior {
            if !prior.policy.same_detection(&self.policy) {
                return Err(ComparisonError::Incompatible);
            }
            result.match_findings(&self.baseline()?.findings, &prior.findings)?;
        } else if matches!(mode, GateMode::Regression | GateMode::Ratcheting) {
            return Err(ComparisonError::BaselineRequired);
        }
        for (index, f) in self.findings.iter().enumerate() {
            if f.severity == Severity::Warning
                && (f.confidence == Confidence::High || self.policy.severity.contains_key(&f.rule))
                && result.blocks(mode, index)
            {
                result.blocking.push(index);
            }
        }
        if !result.blocking.is_empty() {
            result.decision = GateStatus::Fail;
        }
        Ok(result)
    }
}

impl BaselineFinding {
    fn key(&self) -> (&LogicalPath, ScanRule, &[u8; 32]) {
        (&self.path, self.rule, &self.fingerprint)
    }

    fn change(&self, old: &Self) -> Result<Ordering, ComparisonError> {
        match (self.value, old.value) {
            (Some(now), Some(before)) => Ok(now.cmp(&before)),
            (None, None) => {
                Ok((self.severity == Severity::Warning).cmp(&(old.severity == Severity::Warning)))
            }
            _ => Err(ComparisonError::Incompatible),
        }
    }
}

impl Assessment {
    fn blocks(&self, mode: GateMode, index: usize) -> bool {
        match mode {
            GateMode::Advisory => false,
            GateMode::Strict => true,
            GateMode::Regression => self.added.binary_search(&index).is_ok(),
            GateMode::Ratcheting => {
                self.added.binary_search(&index).is_ok()
                    || self.worsened.binary_search(&index).is_ok()
            }
        }
    }

    fn match_findings(
        &mut self,
        now: &[BaselineFinding],
        prior: &[BaselineFinding],
    ) -> Result<(), ComparisonError> {
        let mut previous = BTreeMap::new();
        for (i, f) in prior.iter().enumerate() {
            previous
                .entry(f.key())
                .and_modify(|slot| *slot = None)
                .or_insert(Some(i));
        }
        let mut matched = vec![false; prior.len()];
        for (i, f) in now.iter().enumerate() {
            let Some(index) = previous.get(&f.key()) else {
                self.added.push(i);
                continue;
            };
            let Some(j) = *index else {
                return Err(ComparisonError::Ambiguous);
            };
            if matched[j] {
                return Err(ComparisonError::Ambiguous);
            }
            matched[j] = true;
            match f.change(&prior[j])? {
                Ordering::Greater => self.worsened.push(i),
                Ordering::Less => self.improved.push(i),
                Ordering::Equal => (),
            }
        }
        self.removed = matched
            .iter()
            .enumerate()
            .filter_map(|(i, seen)| (!seen).then_some(i))
            .collect();
        Ok(())
    }
}
