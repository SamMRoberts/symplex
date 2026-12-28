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
        "import './api';\r\nexport function Card(é: any) {return <div>{é}</div>}",
    ),
    ("lib.rs", "pub fn f() {\n\tx.unwrap();\n}"),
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
            Severity::Info => "INFO",
            Severity::Warning => "WARNING",
        };
        let expected = format!(
            "{path}  ·  1 finding\n  {}:{}  {severity}  {}\n    {}",
            pos.line,
            pos.column,
            f.rule.as_str(),
            f.message.replace(". ", ".\n    ")
        );
        remaining = remaining.split_once(&expected).unwrap().1;
    }
    assert!(text.contains("view.tsx  ·  1 finding\n  2:25  WARNING"));
    assert!(
        text.contains("3 complete, 0 incomplete, 0 failed, 0 excluded")
            && text.contains("2 findings")
            && text.contains("complete")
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
        out.contains("ANALYSIS INCOMPLETE")
            && out.contains("0 complete, 1 incomplete, 1 failed")
            && out.contains("Not evaluated")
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
    assert!(String::from_utf8_lossy(&empty.stdout).contains("0 complete, 0 incomplete, 0 failed"));
    fs::write(root.path().join("file.rs"), b"12").unwrap();
    let failed = invoke(root.path(), &["--max-bytes", "1"]);
    assert_eq!(failed.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&failed.stdout).contains("0 complete, 0 incomplete, 1 failed"));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("file.rs"));
}

#[test]
fn invalid_options_and_settings_never_print_scan_results() {
    let root = tempdir().unwrap();
    for args in [
        &["--bad"][..],
        &["--rule", "rust.unwrap=wrong"],
        &["--complexity-only", "--rule", "rust.unwrap=wrong"],
        &["--complexity-only", "--complexity-only"],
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
    assert!(err.contains("Correct symplex.json") && !err.contains("To scan the current directory"));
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
fn complexity_only_reports_violations_above_inclusive_defaults() {
    let root = tempdir().unwrap();
    let dir = root.path();
    // Five pairs of nested tests score 11 cyclomatic and 15 cognitive.
    let pairs = "if a { if b {} }".repeat(5);
    let flat = "if a {}".repeat(9);
    let deep = "if a { if b { if c { if d { if e {} } } } } if f {}";
    let source = format!(
        "fn paths() {{ {pairs} x.unwrap(); }}
         fn limit() {{ {flat} }}
         fn depth() {{ {deep} }}"
    );
    fs::write(dir.join("lib.rs"), source).unwrap();
    let normal = invoke(dir, &[]);
    let normal = String::from_utf8(normal.stdout).unwrap();
    assert!(normal.contains("rust.unwrap") && normal.contains("quality.nesting"));
    assert!(!normal.contains("quality.cognitive") && !normal.contains("quality.cyclomatic"));
    let flags = ["--complexity-only", "--mode", "strict"];
    let text = invoke(dir, &flags);
    assert_eq!(
        text.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&text.stderr)
    );
    let out = String::from_utf8(text.stdout).unwrap();
    assert!(out.contains("quality.cyclomatic") && out.contains("quality.cognitive"));
    assert!(!out.contains("rust.unwrap"));

    let result = json_scan(dir, &flags);
    assert_eq!(result.status.code(), Some(1));
    let doc: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(doc["summary"]["findings"], 2);
    let findings = &doc["findings"];
    assert_eq!(findings[0]["rule"], "quality.cyclomatic");
    assert_eq!(findings[0]["evidence"]["value"], 11);
    assert_eq!(findings[0]["evidence"]["limit"], 10);
    assert_eq!(findings[1]["rule"], "quality.cognitive");
    assert_eq!(findings[1]["evidence"]["value"], 16);
    assert_eq!(findings[1]["evidence"]["limit"], 15);
}

#[test]
fn complexity_only_respects_overrides_and_excludes_unrelated_rules_from_strict_gates() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let config = r#"{
        "rules":["quality.cognitive=off","quality.cyclomatic=1",
                 "quality.parameters=0","architecture.cycle=on"],
        "severity":["typescript.explicit-any=warning","quality.cyclomatic=info"],
        "forbid":["a.ts=b.ts"]
    }"#;
    write_files(
        dir,
        &[
            (
                "a.ts",
                "import './b'; function f(x: any) { if (x) useState(); }",
            ),
            ("b.ts", "import './a';"),
            ("symplex.json", config),
        ],
    );
    let result = json_scan(dir, &["--complexity-only"]);
    assert!(result.status.success());
    let doc: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(doc["summary"]["findings"], 1);
    assert_eq!(doc["findings"][0]["rule"], "quality.cyclomatic");
    assert_eq!(doc["findings"][0]["severity"], "info");
    assert_eq!(
        doc["policy"]["severity"],
        json!({"quality.cyclomatic":"info"})
    );
    let rules = &doc["policy"]["rules"];
    assert_eq!(rules["quality.cognitive"], Value::Null);
    assert_eq!(rules["quality.cyclomatic"], 1);
    assert_eq!(rules["quality.parameters"], Value::Null);
    assert_eq!(rules["architecture.cycle"], false);
    assert_eq!(rules["architecture.forbidden-import"], json!([]));
    assert_eq!(doc["diagnostics"], json!([]));
    assert_eq!(doc["graph"]["edges"].as_array().unwrap().len(), 2);
    assert_eq!(doc["files"][0]["metrics"]["callables"][0]["cognitive"], 1);

    let flags = [
        "--rule",
        "quality.cyclomatic=2",
        "--complexity-only",
        "--rule",
        "quality.nesting=0",
        "--mode",
        "strict",
    ];
    let result = json_scan(dir, &flags);
    assert!(result.status.success());
    let doc: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(doc["findings"], json!([]));
    assert_eq!(doc["gate"], "pass");
}

#[test]
fn complexity_only_preserves_incomplete_coverage_in_ci() {
    let root = tempdir().unwrap();
    write_files(root.path(), &[("bad.rs", "fn broken( {")]);
    let result = json_scan(
        root.path(),
        &["--complexity-only", "--ci", "--mode", "strict"],
    );
    assert_eq!(result.status.code(), Some(3));
    let doc: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(doc["coverage"]["complete"], false);
    assert!(!doc["diagnostics"].as_array().unwrap().is_empty());
    assert_eq!(doc["gate"], "unevaluated");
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
        ("skip.rb", "SECRET"),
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
                if p.ends_with(".rb") {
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
        assert_eq!(
            wire["severity"],
            if f.severity == Severity::Info {
                "info"
            } else {
                "warning"
            }
        );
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
        &[
            ("a.ts", "import './b'; export const x: any = 0;"),
            ("b.ts", ""),
        ],
    );
    let output = invoke(root.path(), &[]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("1 finding\n") && text.contains("1 edge,"));
}

#[test]
fn redirected_output_is_plain_even_with_a_color_terminal() {
    let root = tempdir().unwrap();
    write_files(root.path(), &[("view.ts", "const x: any = 0;")]);
    fs::write(root.path().join("bad.ts"), b"\xff").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_symplex"))
        .current_dir(root.path())
        .args(["scan", ".", "--local"])
        .env("TERM", "xterm-256color")
        .env_remove("NO_COLOR")
        .output()
        .unwrap();
    assert!(result.status.success());
    for stream in [result.stdout, result.stderr] {
        let text = String::from_utf8(stream).unwrap();
        assert!(text.contains("WARNING"), "{text}");
        assert!(!text.contains('\x1b'));
    }
}

fn check_verdict(output: Output, code: i32, verdict: &str) -> String {
    assert_eq!(output.status.code(), Some(code));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with(verdict), "{text}");
    assert!(text.lines().last().unwrap().starts_with(verdict), "{text}");
    assert!(text.contains("\nSummary\n"));
    text
}

#[test]
fn verdicts_distinguish_coverage_from_enforcement() {
    let root = tempdir().unwrap();
    let scan = |args: &[&str]| invoke(root.path(), args);
    check_verdict(scan(&[]), 0, "NO MATCHING FILES");
    write_files(root.path(), &[("view.ts", "const value = 0;")]);
    let clean = check_verdict(scan(&[]), 0, "SCAN COMPLETE");
    assert!(clean.contains("Not requested") && !clean.contains("PASSED"));
    write_files(root.path(), &[("view.ts", "const value: any = 0;")]);
    let local = check_verdict(scan(&[]), 0, "FINDINGS DETECTED");
    assert!(local.contains("1 finding") && !local.contains("PASSED"));
    let advisory = check_verdict(scan(&["--mode", "advisory"]), 0, "QUALITY GATE PASSED");
    assert!(advisory.contains("1 finding") && advisory.contains("Passed (advisory)"));
    let strict = check_verdict(scan(&["--mode", "strict"]), 1, "QUALITY GATE FAILED");
    assert!(
        strict
            .lines()
            .next()
            .unwrap()
            .contains("1 blocking warning")
    );
    fs::write(root.path().join("bad.rs"), b"\xff").unwrap();
    for (flags, code) in [(&[][..], 0), (&["--mode", "strict"][..], 3)] {
        let partial = check_verdict(scan(flags), code, "ANALYSIS INCOMPLETE");
        assert!(partial.contains("1 complete, 0 incomplete, 1 failed"));
        let status = if code == 0 {
            "Partial results"
        } else {
            "Required check failed"
        };
        assert!(
            partial.lines().last().unwrap().contains(status),
            "{partial}"
        );
        assert!(partial.contains("Not evaluated") && !partial.contains("PASSED"));
    }
    check_verdict(scan(&["--include", "bad.rs"]), 3, "SCAN FAILED");
}

#[test]
fn snapshot_verdict_never_implies_a_gate_decision() {
    let root = tempdir().unwrap();
    let scan = |args: &[&str]| invoke(root.path(), args);
    let written = check_verdict(
        scan(&["--write-baseline", "review.json"]),
        0,
        "SNAPSHOT WRITTEN",
    );
    assert!(written.contains("review.json") && !written.contains("PASSED"));
    check_verdict(
        scan(&["--write-baseline", "missing/file.json"]),
        3,
        "SNAPSHOT WRITE FAILED",
    );
    check_verdict(
        scan(&["--baseline", "missing.json"]),
        3,
        "COMPARISON INCOMPLETE",
    );
}

#[test]
fn groups_keep_all_findings_and_mark_only_engine_blockers() {
    let root = tempdir().unwrap();
    write_files(
        root.path(),
        &[
            ("a.rs", "fn stub() { todo!() }\nfn add(_x: i32) {}"),
            ("b.ts", "import './c'; const x: any = 1;"),
            ("c.ts", ""),
        ],
    );
    let flags = [
        "--mode",
        "strict",
        "--rule",
        "quality.parameters=0",
        "--rule",
        "quality.potentially-unused=off",
        "--forbid",
        "b.ts=c.ts",
    ];
    let text = check_verdict(invoke(root.path(), &flags), 1, "QUALITY GATE FAILED");
    let json: Value = serde_json::from_slice(&json_scan(root.path(), &flags).stdout).unwrap();
    assert_eq!(text.matches("a.rs  ·  2 findings").count(), 1, "{text}");
    assert_eq!(text.matches("b.ts  ·  2 findings").count(), 1);
    let rows: Vec<_> = text
        .lines()
        .filter(|line| line.contains("WARNING  "))
        .collect();
    let findings = json["findings"].as_array().unwrap();
    let blocking = json["blocking"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows.len(), findings.len());
    assert!(!blocking.contains(&json!(0)) && blocking.contains(&json!(1)));
    for (index, row) in rows.iter().enumerate() {
        assert!(row.contains(findings[index]["rule"].as_str().unwrap()));
        assert_eq!(row.contains("[BLOCKING]"), blocking.contains(&json!(index)));
    }
    assert!(text.contains("Value 1, maximum 0") && text.contains("Target  c.ts"));
    assert!(text.contains("Group related inputs."));
    assert!(text.split_once("Summary").unwrap().1.contains("3 blocking"));
}

#[test]
fn groups_keep_the_end_of_a_long_report_visible() {
    let root = tempdir().unwrap();
    let many = (0..60)
        .map(|i| format!("const x{i}: any = 0;\n"))
        .collect::<String>();
    fs::write(root.path().join("多.ts"), many).unwrap();
    let text = check_verdict(invoke(root.path(), &[]), 0, "FINDINGS DETECTED");
    assert_eq!(text.matches("多.ts  ·  60 findings").count(), 1);
    assert_eq!(text.matches("typescript.explicit-any").count(), 60);
    assert!(text.contains("60:12  WARNING"));
    assert!(!text.contains("[BLOCKING]"));
}

#[test]
fn help_works_without_a_root_and_never_loads_project_settings() {
    let root = tempdir().unwrap();
    write_files(root.path(), &[("symplex.json", "SECRET")]);
    for args in [&["--help"][..], &["scan", "--help"]] {
        let result = Command::new(env!("CARGO_BIN_EXE_symplex"))
            .current_dir(root.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "{result:?}"
        );
        let help = String::from_utf8(result.stdout).unwrap();
        assert!(
            help.lines()
                .all(|line| !line.starts_with("--") && !line.starts_with("symplex ")),
            "{help}"
        );
        for example in ["symplex scan . --local", "--mode strict", "--ci --git HEAD"] {
            assert!(help.contains(example), "{help}");
        }
        assert!(!help.contains('\x1b') && !help.contains("SECRET"));
        if args.len() == 1 {
            assert!(help.contains("symplex scan --help") && help.contains("symplex --version"));
        } else {
            for item in [
                "Files",
                "Rules",
                "Quality gates",
                "Baselines",
                "Output",
                "--include",
                "--exclude",
                "--max-bytes",
                "--complexity-only",
                "--rule",
                "--severity",
                "--forbid",
                "--ci",
                "--local",
                "--mode",
                "--baseline",
                "--write-baseline",
                "--git",
                "--format",
            ] {
                assert!(help.contains(item), "{item}");
            }
        }
    }
}

#[test]
fn usage_errors_offer_a_correction_without_running_help() {
    let root = tempdir().unwrap();
    for (args, reason) in [
        (&["scan"][..], "Missing scan directory"),
        (&["scan", "--help", "extra"], "Missing scan directory"),
        (&["scan", ".", "--git", "--help"], "--git requires a value"),
        (
            &["scan", "./nonexistent-dir", "--local"],
            "cannot open scan root",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_symplex"))
            .current_dir(root.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let err = String::from_utf8(output.stderr).unwrap();
        assert!(output.stdout.is_empty() && err.contains(reason), "{err}");
        assert!(err.contains("symplex scan --help") && !err.contains("[--include"));
        if args.len() > 2 && args[1] == "." {
            assert!(!err.contains("To scan the current directory"));
        }
        if args == ["scan"] {
            assert!(err.contains("symplex scan ."));
        }
    }
}

#[test]
fn operation_errors_give_specific_recovery_steps() {
    let root = tempdir().unwrap();
    for (args, hint) in [
        (&["--ci"][..], "--git REV or --baseline PATH"),
        (&["--git", "absent"], "available locally"),
        (&["--baseline", "missing.json"], "snapshot path"),
        (&["--write-baseline", "missing/new.json"], "writable"),
    ] {
        let output = invoke(root.path(), args);
        assert_eq!(output.status.code(), Some(3));
        let err = String::from_utf8(output.stderr).unwrap();
        assert!(
            err.contains(hint) && !err.contains("Evaluation incomplete ("),
            "{err}"
        );
    }
}

#[test]
fn narrow_terminals_keep_help_and_closing_verdicts_in_view() {
    for args in [&["--help"][..], &["scan", "--help"]] {
        let help = String::from_utf8(run(args).stdout).unwrap();
        for line in help.lines() {
            assert!(line.chars().count() <= 60, "{line}");
        }
    }
    let root = tempdir().unwrap();
    write_files(root.path(), &[("view.ts", "const x: any = 0;")]);
    let strict = check_verdict(
        invoke(root.path(), &["--mode", "strict"]),
        1,
        "QUALITY GATE FAILED",
    );
    assert!(strict.lines().last().unwrap().chars().count() <= 60);
    fs::write(root.path().join("bad.ts"), b"\xff").unwrap();
    let partial = check_verdict(invoke(root.path(), &[]), 0, "ANALYSIS INCOMPLETE");
    assert!(partial.lines().last().unwrap().chars().count() <= 60);
}

#[cfg(unix)]
#[test]
fn file_names_cannot_inject_terminal_styles_or_verdicts() {
    let root = tempdir().unwrap();
    write_files(
        root.path(),
        &[("x\nPASSED\x1b[32m.ts", "const x: any = 0;")],
    );
    let text = check_verdict(invoke(root.path(), &[]), 0, "FINDINGS DETECTED");
    assert!(text.contains(r"x\nPASSED\u{1b}[32m.ts"), "{text}");
    assert!(!text.contains('\x1b') && !text.contains("\nPASSED"));
}

#[test]
fn anti_pattern_help_and_reports_describe_new_evidence() {
    let help = String::from_utf8(run(&["scan", "--help"]).stdout).unwrap();
    for setting in [
        "quality.physical-lines=50",
        "quality.nesting=3",
        "quality.logical-operators=3",
        "architecture.cycle=on",
        "quality.god-class=20,50",
        "quality.magic-values=3",
        "quality.duplication=50",
        "--write-baseline",
    ] {
        assert!(help.contains(setting), "{setting}");
    }
    let root = tempdir().unwrap();
    let src = "export class C{ a(x){if(x)run(99);logIt(99);} b(y){if(y)run(99);logIt(99);} }";
    write_files(root.path(), &[("a.ts", src)]);
    let flags = [
        "--rule",
        "quality.god-class=1,1",
        "--rule",
        "quality.magic-values=on",
        "--rule",
        "quality.duplication=7",
    ];
    let doc: Value = serde_json::from_slice(&json_scan(root.path(), &flags).stdout).unwrap();
    let text = String::from_utf8(invoke(root.path(), &flags).stdout).unwrap();
    assert_eq!(doc["summary"]["findings"], 4);
    assert!(text.contains("Methods 2, maximum 1") && text.contains("4 occurrences, minimum 3"));
    assert!(text.contains("tokens also at a.ts:1:"));
    for hit in doc["findings"].as_array().unwrap() {
        assert_eq!(hit["confidence"], "review");
        assert!(text.contains(hit["rule"].as_str().unwrap()));
    }
    let only = json_scan(
        root.path(),
        &[flags.as_slice(), &["--complexity-only"]].concat(),
    );
    let filtered: Value = serde_json::from_slice(&only.stdout).unwrap();
    assert_eq!(filtered["summary"]["findings"], 0);
    for id in [
        "quality.god-class",
        "quality.magic-values",
        "quality.duplication",
    ] {
        assert_eq!(filtered["policy"]["rules"][id], Value::Null);
    }
}

#[test]
fn additional_help_and_redaction() {
    let root = tempdir().unwrap();
    write_files(
        root.path(),
        &[("a.ts", "export const apiKey='synthetic_marker_123';")],
    );
    let output = invoke(root.path(), &[]);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("quality.hardcoded-credentials"));
    assert!(!text.contains("synthetic_marker"));
    assert!(output.stderr.is_empty());
    let help = String::from_utf8(run(&["scan", "--help"]).stdout).unwrap();
    for id in [
        "quality.returns=5",
        "quality.loop-nesting=3",
        "rust.forced-unwrap",
        "quality.self-assignment",
    ] {
        assert!(help.contains(id), "{id}");
    }
}
