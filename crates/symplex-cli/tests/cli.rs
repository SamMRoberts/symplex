use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use symplex_analysis::{LogicalPath, ScanInput, ScanPolicy, Severity, scan};
use tempfile::tempdir;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_symplex"))
        .args(args)
        .output()
        .expect("symplex should start")
}

#[test]
fn version_matches_package() {
    let output = run(&["--version"]);
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        concat!("symplex ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn missing_unknown_and_extra_arguments_are_rejected() {
    for args in [&[][..], &["unknown"], &["--version", "scan"]] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains("symplex --version"));
    }
}

fn invoke(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_symplex"))
        .current_dir(root)
        .env_remove("CI")
        .env_remove("GITHUB_BASE_REF")
        .args(["scan", "."])
        .args(args)
        .output()
        .unwrap()
}

const MIXED: [(&str, &str); 3] = [
    (
        "view.tsx",
        "import './api';\r\nexport function Card(é: any) {return <div/>}",
    ),
    ("lib.rs", "fn f() {\n\tx.unwrap();\n}"),
    ("api.ts", "export const read = () => 1;"),
];

fn write_files(root: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        fs::write(root.join(name), text).unwrap();
    }
}

#[test]
fn text_mixed_scan_matches_library_positions_severity_and_summary() {
    let root = tempdir().unwrap();
    write_files(root.path(), &MIXED);
    let output = invoke(root.path(), &[]);
    assert!(output.status.success(), "{:?}", output.stderr);
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    let report = scan(
        MIXED.map(|(p, s)| {
            (
                LogicalPath::new(p).unwrap(),
                ScanInput::Source(s.as_bytes()),
            )
        }),
        &ScanPolicy::default(),
    )
    .unwrap();
    assert_eq!(report.findings.len(), 2);
    let mut remaining = text.as_str();
    for f in &report.findings {
        let path = f.primary.path.as_str();
        let source = MIXED.iter().find(|x| x.0 == path).unwrap().1;
        let pos = f.primary.positions(source).unwrap().start;
        let severity = match f.severity {
            Severity::Info => "info",
            Severity::Warning => "warning",
        };
        let expected = format!(
            "{path}:{}:{} {severity} {} {}",
            pos.line,
            pos.column,
            f.rule.as_str(),
            f.message
        );
        remaining = remaining.split_once(&expected).unwrap().1;
    }
    assert!(text.contains("view.tsx:2:25 warning"));
    assert!(
        text.contains("3/3 analyzed") && text.contains("2 findings") && text.contains("complete")
    );
    assert!(text.contains("1 edge"));
}

#[test]
fn partial_scan_is_explicit_and_retains_neighbor_findings() {
    let root = tempdir().unwrap();
    fs::write(
        root.path().join("damage.rs"),
        "fn broken() { call(1; } fn ok(){ todo!() }",
    )
    .unwrap();
    fs::write(root.path().join("bad.ts"), b"SECRET\xff").unwrap();
    let output = invoke(root.path(), &[]);
    assert!(output.status.success());
    let out = String::from_utf8(output.stdout).unwrap();
    let err = String::from_utf8(output.stderr).unwrap();
    assert!(
        out.contains("partial") && out.contains("1/2 analyzed") && out.contains("gate unevaluated")
    );
    assert!(out.contains("rust.placeholder") && !out.contains("clean"));
    assert!(err.contains("bad.ts") && err.contains("UTF-8") && err.contains("damage.rs:1:21"));
    assert!(!err.contains("SECRET") && !out.contains("SECRET"));
}

#[test]
fn empty_and_failed_scans_are_distinct() {
    let root = tempdir().unwrap();
    let empty = invoke(root.path(), &[]);
    assert!(empty.status.success() && empty.stderr.is_empty());
    assert!(String::from_utf8_lossy(&empty.stdout).contains("0/0 analyzed"));
    fs::write(root.path().join("file.rs"), b"12").unwrap();
    let failed = invoke(root.path(), &["--max-bytes", "1"]);
    assert_eq!(failed.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&failed.stdout).contains("0/1 analyzed"));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("file.rs"));
}

#[test]
fn invalid_options_and_settings_never_print_scan_results() {
    let root = tempdir().unwrap();
    for args in [
        &["--bad"][..],
        &["--rule", "rust.unwrap=wrong"],
        &["--format"],
    ] {
        let bad = invoke(root.path(), args);
        assert_eq!(bad.status.code(), Some(2));
        assert!(bad.stdout.is_empty() && !bad.stderr.is_empty());
    }
    fs::write(root.path().join("symplex.json"), r#"{"unknown":"SECRET"}"#).unwrap();
    let bad = invoke(root.path(), &[]);
    assert_eq!(bad.status.code(), Some(2));
    let err = String::from_utf8_lossy(&bad.stderr);
    assert!(bad.stdout.is_empty() && err.contains("unknown") && !err.contains("SECRET"));
}

fn json_scan(root: &Path, flags: &[&str]) -> Output {
    let output = invoke(root, &[&["--format", "json"][..], flags].concat());
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let _: Value = serde_json::from_slice(&output.stdout).unwrap();
    output
}

#[test]
fn json_is_one_stable_document_across_roots_and_creation_orders() {
    let root = tempdir().unwrap();
    let second = tempdir().unwrap();
    let files = [
        (
            "工具.tsx",
            "import './store'; import {useState} from 'react'; export function Card(x: any) { if(x) useState(); return <div/> }",
        ),
        ("store.ts", "import './工具'; export const data = 1;"),
        ("f.rs", "fn f(x: X) { x.unwrap(); }"),
        ("skip.py", "SECRET"),
    ];
    write_files(root.path(), &files);
    let mut reversed = files;
    reversed.reverse();
    write_files(second.path(), &reversed);
    let flags = [
        "--rule",
        "architecture.cycle=on",
        "--rule",
        "quality.parameters=0",
        "--severity",
        "rust.unwrap=warning",
    ];
    let first = json_scan(root.path(), &flags);
    assert!(first.status.success());
    assert_eq!(first.stdout, json_scan(root.path(), &flags).stdout);
    assert_eq!(first.stdout, json_scan(second.path(), &flags).stdout);
    let doc: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(doc["schema_version"], 1);
    assert_eq!(doc["gate"], "unevaluated");
    assert_eq!(doc["comparison"], "not_requested");
    assert_eq!(doc["coverage"]["complete"], true);
    assert_eq!(doc["coverage"]["excluded"], 1);
    assert_eq!(doc["policy"]["rules"]["quality.parameters"], 0);
    assert_eq!(doc["policy"]["severity"]["rust.unwrap"], "warning");
    let text = invoke(root.path(), &flags);
    assert!(text.status.success());
    assert_finding_parity(&doc, &text, files);
    assert_repository_facts(&doc);
    assert!(!doc.to_string().contains("SECRET"));
}

fn assert_finding_parity(doc: &Value, text: &Output, files: [(&str, &str); 4]) {
    let mut policy = ScanPolicy::default();
    policy.architecture.cycles = true;
    policy.local.limits.parameters = Some(0);
    policy.severity.insert(
        symplex_analysis::ScanRule::Local(symplex_analysis::RuleId::Unwrap),
        Severity::Warning,
    );
    let report = scan(
        files.map(|(p, s)| {
            (
                LogicalPath::new(p).unwrap(),
                if p.ends_with(".py") {
                    ScanInput::Excluded
                } else {
                    ScanInput::Source(s.as_bytes())
                },
            )
        }),
        &policy,
    )
    .unwrap();
    let mut human = std::str::from_utf8(&text.stdout).unwrap();
    let findings = doc["findings"].as_array().unwrap();
    assert_eq!(findings.len(), report.findings.len());
    assert_eq!(doc["summary"]["findings"], report.findings.len());
    for (wire, f) in findings.iter().zip(&report.findings) {
        assert_eq!(wire["path"], f.primary.path.as_str());
        assert_eq!(
            wire["span"],
            json!({"start":f.primary.span.start(),"end":f.primary.span.end()})
        );
        assert_eq!(wire["rule"], f.rule.as_str());
        assert_eq!(wire["message"], f.message);
        assert_eq!(wire["severity"], "warning");
        assert!(wire["evidence"].is_object());
        human = human.split_once(f.rule.as_str()).unwrap().1;
    }
    assert_eq!(findings[0]["evidence"]["value"], 1);
    assert_eq!(findings[0]["evidence"]["limit"], 0);
}

fn assert_repository_facts(doc: &Value) {
    assert_eq!(
        doc["graph"]["metrics"]["cycles"],
        json!([["store.ts", "工具.tsx"]])
    );
    assert_eq!(doc["graph"]["edges"].as_array().unwrap().len(), 2);
    let view = &doc["files"][2];
    assert_eq!(view["path"], "工具.tsx");
    assert_eq!(view["symbols"]["components"][0]["kind"], "function");
    assert_eq!(view["symbols"]["jsx"][0]["kind"], "intrinsic");
    assert_eq!(view["metrics"]["callables"][0]["cyclomatic"], 2);
    assert_eq!(
        view["metrics"]["version"],
        symplex_analysis::MEASUREMENT_VERSION
    );
}

#[test]
fn json_partial_coverage_matches_every_library_input_and_diagnostic() {
    let root = tempdir().unwrap();
    let files: [(&str, &[u8]); 4] = [
        ("a.rs", b"fn broken() { call(1; } fn ok(){ todo!() }"),
        ("bad.ts", b"SECRET\xff"),
        (
            "missing.ts",
            b"function f(x: boolean) { if(x) useState(); }",
        ),
        ("empty.tsx", b""),
    ];
    for (name, bytes) in files {
        fs::write(root.path().join(name), bytes).unwrap();
    }
    let result = json_scan(root.path(), &[]);
    assert!(result.status.success());
    let doc: Value = serde_json::from_slice(&result.stdout).unwrap();
    let report = scan(
        files.map(|(p, b)| (LogicalPath::new(p).unwrap(), ScanInput::Source(b))),
        &ScanPolicy::default(),
    )
    .unwrap();
    let coverage = &doc["coverage"];
    assert_eq!(coverage["complete"], report.coverage.is_complete());
    assert_eq!(coverage["requested"], 4);
    assert_eq!(coverage["analyzed"], 3);
    assert_eq!(coverage["failed"], 1);
    assert_eq!(coverage["incomplete"], 1);
    assert_eq!(
        coverage["inputs"].as_array().unwrap().len(),
        report.coverage.inputs().len()
    );
    for (wire, r) in coverage["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .zip(report.coverage.inputs())
    {
        assert_eq!(wire["path"], r.path.as_str());
        assert_eq!(wire["status"], format!("{:?}", r.status).to_lowercase());
    }
    assert_eq!(
        doc["diagnostics"],
        json!([
            {"path":"a.rs","code":"missing_token","span":{"start":20,"end":20}},
            {"path":"bad.ts","code":"invalid_utf8"},
            {"path":"missing.ts","code":"unresolved_state_binding","span":{"start":31,"end":41}}
        ])
    );
    assert_eq!(
        doc["files"][0]["metrics"]["file"]["unavailable"],
        "incomplete_input"
    );
    assert_eq!(doc["findings"][0]["rule"], "rust.placeholder");
    assert!(!doc.to_string().contains("SECRET"));
    let failed = json_scan(root.path(), &["--include", "bad.ts"]);
    assert_eq!(failed.status.code(), Some(3));
    assert_eq!(
        serde_json::from_slice::<Value>(&failed.stdout).unwrap()["coverage"]["failed"],
        1
    );
}

#[test]
fn text_summary_uses_singular_counts_for_one_finding_and_one_edge() {
    let root = tempdir().unwrap();
    write_files(
        root.path(),
        &[("a.ts", "import './b'; const x: any = 0;"), ("b.ts", "")],
    );
    let output = invoke(root.path(), &[]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 finding, 1 edge,"));
}
