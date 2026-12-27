//! Reviewed snapshots are bounded, source-free and independent of output format.
use super::{Directory, Kind, Prepared, Settings, config::RULES, read};
use crate::json;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io;
use symplex_analysis::{Baseline, BaselineFinding, LogicalPath, REPORT_VERSION, Report, Severity};

const VERSION: u32 = 1;
const MAX_SIZE: u64 = 16 * 1024 * 1024;
const INVALID: &str = "invalid_snapshot";
const STALE: &str = "incompatible_snapshot";
const READ_ERROR: &str = "cannot_read_snapshot";
const WRITE_ERROR: &str = "cannot_write_snapshot";

fn parent<'a>(prepared: &Prepared, path: &'a LogicalPath) -> io::Result<(Directory, &'a str)> {
    let mut dir = Directory::root(&prepared.root)?;
    let mut parts = path.as_str().split('/');
    let name = parts.next_back().ok_or(io::ErrorKind::InvalidInput)?;
    for component in parts {
        dir = dir.child(component)?;
    }
    Ok((dir, name))
}

fn policy(settings: &Settings) -> Value {
    json::policy(&settings.policy, settings)
}

pub(crate) fn write(
    prepared: &Prepared,
    path: &LogicalPath,
    report: &Report,
    revision: Option<&str>,
) -> Result<(), &'static str> {
    let baseline = report.baseline().map_err(|_| "current_incomplete")?;
    let (dir, name) = parent(prepared, path).map_err(|_| WRITE_ERROR)?;
    match dir.kind(name) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Ok(Kind::File) => {
            // Never replace unrelated files, including through a configured path.
            let old = read_document(&dir, name)?;
            if old["snapshot_version"] != VERSION {
                return Err(STALE);
            }
        }
        _ => return Err(WRITE_ERROR),
    }
    let findings = baseline.findings.iter().map(encode).collect::<Vec<_>>();
    let mut doc = json!({
        "snapshot_version":VERSION,"report_version":REPORT_VERSION,
        "revision":revision,"complete":true,"policy":policy(&prepared.settings),
        "findings":findings,
    });
    doc["checksum"] = Value::String(checksum(&doc));
    let bytes = serde_json::to_vec_pretty(&doc).map_err(|_| WRITE_ERROR)?;
    if bytes.len() as u64 > MAX_SIZE {
        return Err("snapshot_too_large");
    }
    dir.replace(name, &bytes).map_err(|_| WRITE_ERROR)
}

fn checksum(value: &Value) -> String {
    hex(&Sha256::digest(value.to_string().as_bytes()))
}

fn read_document(dir: &Directory, name: &str) -> Result<Value, &'static str> {
    if !matches!(dir.kind(name), Ok(Kind::File)) {
        return Err(READ_ERROR);
    }
    let bytes = read(dir, name, MAX_SIZE)
        .map_err(|_| READ_ERROR)?
        .ok_or("snapshot_too_large")?;
    let mut doc: Value = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    let saved = doc
        .as_object_mut()
        .and_then(|m| m.remove("checksum"))
        .ok_or(INVALID)?;
    if saved != checksum(&doc) || doc["complete"] != true {
        return Err(INVALID);
    }
    Ok(doc)
}

pub(crate) fn load(
    prepared: &Prepared,
    path: &LogicalPath,
) -> Result<(Baseline, Option<String>), &'static str> {
    let (dir, name) = parent(prepared, path).map_err(|_| READ_ERROR)?;
    let doc = read_document(&dir, name)?;
    if doc["snapshot_version"] != VERSION
        || doc["report_version"] != REPORT_VERSION
        || doc["policy"] != policy(&prepared.settings)
    {
        return Err(STALE);
    }
    let revision = match doc.get("revision") {
        Some(Value::Null) => None,
        Some(Value::String(s))
            if matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit()) =>
        {
            Some(s.clone())
        }
        _ => return Err(INVALID),
    };
    let findings = doc["findings"]
        .as_array()
        .ok_or(INVALID)?
        .iter()
        .map(|v| decode(v, &doc["policy"]["rules"]))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((
        Baseline {
            policy: prepared.settings.policy.clone(),
            findings,
        },
        revision,
    ))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(result, "{b:02x}").expect("writing to a String cannot fail");
    }
    result
}

fn encode(f: &BaselineFinding) -> Value {
    let fingerprint = hex(&f.fingerprint);
    json!({"path":f.path.as_str(),"rule":f.rule.as_str(),"fingerprint":fingerprint,
           "severity":json::severity(f.severity),"value":f.value})
}

fn decode(value: &Value, rules: &Value) -> Result<BaselineFinding, &'static str> {
    let path = LogicalPath::new(value["path"].as_str().ok_or(INVALID)?).map_err(|_| INVALID)?;
    let rule = RULES
        .into_iter()
        .find(|r| value["rule"] == r.as_str())
        .ok_or(INVALID)?;
    let severity = match value["severity"].as_str() {
        Some("info") => Severity::Info,
        Some("warning") => Severity::Warning,
        _ => return Err(INVALID),
    };
    let hex = value["fingerprint"]
        .as_str()
        .filter(|s| s.len() == 64 && s.is_ascii())
        .ok_or(INVALID)?;
    let mut fingerprint = [0; 32];
    for (i, b) in fingerprint.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| INVALID)?;
    }
    let record = BaselineFinding {
        rule,
        path,
        fingerprint,
        severity,
        value: value["value"].as_u64(),
    };
    // Even removed findings must have been possible under the saved policy.
    let valid = match &rules[rule.as_str()] {
        Value::Number(limit) => record
            .value
            .zip(limit.as_u64())
            .is_some_and(|(v, max)| v > max),
        Value::Bool(true) => record.value.is_none(),
        Value::Array(pairs) => !pairs.is_empty() && record.value.is_none(),
        _ => false,
    };
    if !valid || encode(&record) != *value {
        return Err(INVALID);
    }
    Ok(record)
}
