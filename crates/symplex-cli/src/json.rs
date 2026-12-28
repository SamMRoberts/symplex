//! Schema v1. Serialize explicit wire names independently of Rust debug output.
mod files;
mod graph;

use crate::inputs::Settings;
use serde_core::{Serialize, Serializer, ser::SerializeMap};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Write};
use symplex_analysis::*;

/// Stream large arrays so the renderer doesn't build a second repository in memory.
struct Rows<'a, T, U>(&'a [T], fn(&'a T) -> U);
impl<T, U: Serialize> Serialize for Rows<'_, T, U> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.0.iter().map(self.1))
    }
}

pub(crate) fn render(
    report: &Report,
    settings: &Settings,
    outcome: &crate::outcome::Outcome,
    mut out: impl Write,
) -> serde_json::Result<()> {
    let mut writer = serde_json::Serializer::new(&mut out);
    let mut doc = writer.serialize_map(None)?;
    doc.serialize_entry("schema_version", &report.schema_version)?;
    let mut effective = policy(&report.policy, settings);
    effective["mode"] = crate::outcome::mode(settings.effective_mode()).into();
    effective["ci"] = settings.ci.into();
    doc.serialize_entry("policy", &effective)?;
    doc.serialize_entry("coverage", &coverage(report))?;
    doc.serialize_entry("files", &Rows(&report.files, files::File))?;
    doc.serialize_entry("graph", &graph::Graph(&report.graph))?;
    doc.serialize_entry("findings", &Rows(&report.findings, finding))?;
    doc.serialize_entry("diagnostics", &Rows(&report.diagnostics, diagnostic))?;
    let s = report.summary;
    let summary = json!({
        "findings": s.findings,
        "diagnostics": report.diagnostics.len(),
        "edges": report.graph.edges().len(),
        "unresolved": report.graph.unresolved().len()
    });
    doc.serialize_entry("summary", &summary)?;
    doc.serialize_entry("comparison", crate::outcome::comparison(report.comparison))?;
    doc.serialize_entry("comparison_error", &outcome.error)?;
    doc.serialize_entry("baseline_source", &outcome.source)?;
    doc.serialize_entry("baseline_revision", &outcome.revision)?;
    if let Some(changes) = &outcome.assessment {
        doc.serialize_entry(
            "changes",
            &json!({
                "added":changes.added,"removed":changes.removed,
                "improved":changes.improved,"worsened":changes.worsened
            }),
        )?;
    }
    let blocking = outcome
        .assessment
        .as_ref()
        .map_or(&[][..], |a| a.blocking.as_slice());
    doc.serialize_entry("blocking", blocking)?;
    if let Some(b) = outcome.baseline_summary {
        doc.serialize_entry(
            "baseline_diagnostics",
            &Rows(&outcome.baseline_diagnostics, diagnostic),
        )?;
        doc.serialize_entry("baseline_coverage",&json!({
            "requested":b.requested,"analyzed":b.analyzed,"incomplete":b.incomplete,"failed":b.failed,
            "complete":b.incomplete==0 && b.failed==0
        }))?;
    }
    doc.serialize_entry("gate", crate::outcome::gate(report.gate))?;
    doc.end()
}

pub(crate) fn policy(policy: &ScanPolicy, settings: &Settings) -> Value {
    let overrides = policy
        .severity
        .iter()
        .map(|(rule, s)| (rule.as_str(), severity(*s)))
        .collect::<BTreeMap<_, _>>();
    let rules = builtin_rules()
        .map(|rule| {
            let value = match rule.setting(policy) {
                RuleSetting::Toggle(on) => Value::from(on),
                RuleSetting::Maximum(limit) => Value::from(limit),
                RuleSetting::Minimum(n) => {
                    n.map_or(Value::Null, |min| json!({"minimum":min.get()}))
                }
                RuleSetting::Class(pair) => pair.map_or(
                    Value::Null,
                    |p| json!({"methods":p.methods,"complexity":p.complexity}),
                ),
                RuleSetting::Forbidden(pairs) => Value::Array(
                    pairs
                        .iter()
                        .map(|b| json!({"from":b.from.as_str(),"to":b.to.as_str()}))
                        .collect(),
                ),
            };
            (rule.id().as_str(), value)
        })
        .collect::<BTreeMap<_, _>>();
    json!({
        "measurement_version":MEASUREMENT_VERSION,"graph_version":GRAPH_VERSION,
        "include":settings.include,"exclude":settings.exclude,"max_bytes":settings.max_bytes,
        "rules":rules,
        "severity":overrides
    })
}

fn coverage(report: &Report) -> Value {
    let s = report.summary;
    let inputs = report
        .coverage
        .inputs()
        .iter()
        .map(|input| {
            let status = match input.status {
                InputStatus::Complete => "complete",
                InputStatus::Excluded => "excluded",
                InputStatus::Failed => "failed",
                InputStatus::Incomplete => "incomplete",
            };
            json!({"path":input.path.as_str(),"status":status})
        })
        .collect::<Vec<_>>();
    json!({"complete":report.coverage.is_complete(),"requested":s.requested,"analyzed":s.analyzed,
        "incomplete":s.incomplete,"failed":s.failed,"excluded":s.excluded,"inputs":inputs})
}

fn diagnostic((path, d): &(LogicalPath, Diagnostic)) -> Value {
    let code = crate::diagnostic::describe(d.code).code;
    let mut record = json!({"path":path.as_str(),"code":code});
    if let Some(range) = d.span {
        record["span"] = span(range);
    }
    record
}

fn span(range: ByteSpan) -> Value {
    json!({"start":range.start(),"end":range.end()})
}

pub(crate) fn severity(value: Severity) -> &'static str {
    match value {
        Severity::Info => "info",
        Severity::Warning => "warning",
    }
}

fn finding(f: &ScanFinding) -> Value {
    let confidence = match f.confidence {
        Confidence::Review => "review",
        Confidence::High => "high",
    };
    json!({"path":f.primary.path.as_str(),"span":span(f.primary.span),"owner":f.owner.map(span),
        "rule":f.rule.as_str(),"severity":severity(f.severity),"confidence":confidence,"message":f.message,
        "evidence":evidence(&f.evidence)})
}

fn evidence(e: &ScanEvidence) -> Value {
    use ScanEvidence::Local;
    match e {
        ScanEvidence::Duplicate { tokens, peer } => {
            json!({"kind":"duplicate","tokens":tokens,"peer":{"path":peer.path.as_str(),"span":span(peer.span)}})
        }
        ScanEvidence::Edge(edge) => json!({"kind":"edge","edge":graph::edge(edge)}),
        Local(Evidence::Class {
            methods,
            complexity,
            max_methods,
            max_complexity,
        }) => {
            json!({"kind":"class","methods":methods,"complexity":complexity,"max_methods":max_methods,"max_complexity":max_complexity})
        }
        Local(Evidence::Repeated { locations, minimum }) => {
            json!({"kind":"repeated","count":locations.len(),"locations":locations.iter().copied().map(span).collect::<Vec<_>>(),"minimum":minimum})
        }
        Local(Evidence::Pattern) => json!({"kind":"pattern"}),
        Local(Evidence::EmptyHandler) => json!({"kind":"empty_handler"}),
        Local(Evidence::MutableBinding) => json!({"kind":"mutable_binding"}),
        Local(Evidence::Unreferenced) => json!({"kind":"unreferenced"}),
        Local(Evidence::Unreachable { exit }) => json!({"kind":"unreachable","exit":span(*exit)}),
        Local(Evidence::Measured {
            value,
            limit,
            direction: Direction::Maximum,
        }) => json!({"kind":"measured","value":value,"limit":limit,"direction":"maximum"}),
        Local(Evidence::Annotation { span: range }) => {
            json!({"kind":"annotation","span":span(*range)})
        }
        Local(Evidence::Method { receiver }) => json!({"kind":"method","receiver":span(*receiver)}),
        Local(Evidence::Placeholder { name }) => json!({"kind":"placeholder","name":span(*name)}),
        Local(Evidence::Hook {
            binding,
            hook,
            branch,
        }) => {
            json!({"kind":"hook","binding":span(*binding),"hook":span(*hook),"branch":files::branch(*branch)})
        }
    }
}
