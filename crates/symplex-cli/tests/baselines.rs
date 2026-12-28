use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_symplex"))
        .current_dir(root)
        .args(["scan", ".", "--format", "json"])
        .args(args)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .output()
        .unwrap()
}

fn document(out: Output, code: i32) -> Value {
    assert_eq!(
        out.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}

const WRITE: [&str; 2] = ["--write-baseline", "review.json"];
const READ: [&str; 2] = ["--baseline", "review.json"];

#[test]
fn snapshot_round_trip_is_deterministic_and_comparison_never_writes() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let file = dir.join("review.json");
    let src = dir.join("ui.ts");
    fs::write(&src, "function SECRET(x:any) {return x}").unwrap();
    document(run(dir, &WRITE), 0);
    let bytes = fs::read(&file).unwrap();
    let snapshot: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(snapshot["snapshot_version"], 1);
    assert_eq!(snapshot["findings"][0]["rule"], "typescript.explicit-any");
    assert!(!snapshot.to_string().contains("SECRET"));
    document(run(dir, &WRITE), 0);
    assert_eq!(fs::read(&file).unwrap(), bytes);
    let same = document(run(dir, &READ), 0);
    assert_eq!(same["comparison"], "complete");
    assert_eq!(same["changes"]["added"], json!([]));
    fs::write(&src, "function different(x:any) {return x}").unwrap();
    let changed = document(run(dir, &READ), 0);
    assert_eq!(changed["changes"]["added"], json!([0]));
    assert_eq!(changed["changes"]["removed"], json!([0]));
    document(run(dir, &[]), 0);
    assert_eq!(fs::read(&file).unwrap(), bytes);
}

#[test]
fn snapshot_missing_malformed_incompatible_and_stale_never_pass() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join("a.ts"), "function f(x:any) {}").unwrap();
    let missing = document(run(dir, &READ), 3);
    assert_eq!(missing["comparison"], "incomplete");
    document(run(dir, &WRITE), 0);
    let file = dir.join("review.json");
    let bytes = fs::read(&file).unwrap();
    let snapshot: Value = serde_json::from_slice(&bytes).unwrap();
    let stale = document(
        run(
            dir,
            &[
                "--rule",
                "quality.parameters=1",
                "--baseline",
                "review.json",
            ],
        ),
        3,
    );
    assert_eq!(stale["comparison_error"], "incompatible_snapshot");
    assert_eq!(fs::read(&file).unwrap(), bytes);
    for pointer in [
        "/snapshot_version",
        "/report_version",
        "/policy/measurement_version",
        "/policy/graph_version",
        "/findings/0/fingerprint",
        "/complete",
    ] {
        let mut invalid = snapshot.clone();
        *invalid.pointer_mut(pointer).unwrap() = json!(99);
        fs::write(&file, invalid.to_string()).unwrap();
        let bad = document(run(dir, &READ), 3);
        assert_eq!(bad["gate"], "unevaluated");
        assert_eq!(fs::read_to_string(&file).unwrap(), invalid.to_string());
    }
    fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();
    document(run(dir, &READ), 3);
}

#[test]
fn snapshot_failed_generation_preserves_prior_data_and_requires_explicit_output() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let file = dir.join("review.json");
    document(run(dir, &WRITE), 0);
    let original = fs::read(&file).unwrap();
    fs::write(dir.join("bad.rs"), "fn bad( {").unwrap();
    let result = document(run(dir, &WRITE), 3);
    assert_eq!(result["coverage"]["complete"], false);
    assert_eq!(fs::read(&file).unwrap(), original);
    fs::write(
        dir.join("symplex.json"),
        r#"{"write_baseline":"review.json"}"#,
    )
    .unwrap();
    assert_eq!(run(dir, &[]).status.code(), Some(2));
    assert_eq!(fs::read(&file).unwrap(), original);
}

#[test]
fn snapshot_refuses_unsafe_paths_and_conflicting_sources() {
    let root = tempdir().unwrap();
    let dir = root.path();
    for path in [
        "../other.json",
        "symplex.json",
        "code.rs",
        ".git/refs/test.json",
    ] {
        assert_eq!(run(dir, &["--write-baseline", path]).status.code(), Some(2));
    }
    assert_eq!(run(dir, &[WRITE, READ].concat()).status.code(), Some(2));
    fs::write(dir.join("review.json"), b"unrelated").unwrap();
    document(run(dir, &WRITE), 3);
    assert_eq!(fs::read(dir.join("review.json")).unwrap(), b"unrelated");
}

#[cfg(unix)]
#[test]
fn snapshot_cannot_read_or_replace_through_symlinks() {
    use std::os::unix::fs::symlink;
    let root = tempdir().unwrap();
    let other = tempdir().unwrap();
    let outside = other.path().join("review.json");
    document(run(other.path(), &WRITE), 0);
    let saved = fs::read(&outside).unwrap();
    symlink(&outside, root.path().join("review.json")).unwrap();
    symlink(other.path(), root.path().join("linked")).unwrap();
    for flag in ["--baseline", "--write-baseline"] {
        for path in ["review.json", "linked/review.json"] {
            document(run(root.path(), &[flag, path]), 3);
        }
    }
    assert_eq!(fs::read(outside).unwrap(), saved);
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", root.join("absent-global"))
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "core.hooksPath=disabled",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?} failed");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn commit(root: &Path) -> String {
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "fixture"]);
    git(root, &["rev-parse", "HEAD"])
}

fn repository() -> tempfile::TempDir {
    let root = tempdir().unwrap();
    git(root.path(), &["init", "-q", "-b", "main"]);
    root
}

#[test]
fn complexity_only_uses_the_same_rules_for_git_and_reviewed_snapshots() {
    let root = repository();
    let dir = root.path();
    let file = dir.join("a.ts");
    fs::write(&file, "function f(x:any) { if (x) {} }").unwrap();
    commit(dir);
    let flags = ["--complexity-only", "--rule", "quality.cyclomatic=1"];
    document(run(dir, &WRITE), 0);
    let stale = document(run(dir, &[&flags[..], &READ].concat()), 3);
    assert_eq!(stale["comparison_error"], "incompatible_snapshot");
    document(run(dir, &[&flags[..], &WRITE].concat()), 0);

    fs::write(&file, "function f(x:string) { if (x) {} if (x) {} }").unwrap();
    for source in [READ, ["--git", "HEAD"]] {
        let args = [&flags[..], &source, &["--ci"]].concat();
        let doc = document(run(dir, &args), 1);
        assert_eq!(doc["comparison"], "complete");
        assert_eq!(doc["changes"]["removed"], json!([]));
        assert_eq!(doc["changes"]["worsened"], json!([0]));
        assert_eq!(doc["findings"][0]["rule"], "quality.cyclomatic");
    }
}

#[test]
fn git_pins_revision_and_preserves_head_index_and_dirty_source() {
    let root = repository();
    let dir = root.path();
    let src = dir.join("a file.ts");
    fs::write(&src, "function f(x:any) {return x}").unwrap();
    fs::write(
        dir.join("symplex.json"),
        r#"{"rules":["typescript.explicit-any=off"]}"#,
    )
    .unwrap();
    let first = commit(dir);
    fs::write(&src, "function f(x:string) {return x}").unwrap();
    fs::write(dir.join("symplex.json"), "{}").unwrap();
    let head = commit(dir);
    fs::write(&src, "function staged() {}").unwrap();
    git(dir, &["add", "."]);
    let dirty = "\nfunction f(x:any) {return x} function g(y:any) {return y}";
    fs::write(&src, dirty).unwrap();
    let index = fs::read(dir.join(".git/index")).unwrap();
    let prior = document(run(dir, &["--git", "HEAD~1"]), 0);
    assert_eq!(prior["baseline_revision"], first);
    assert_eq!(prior["comparison"], "complete");
    assert_eq!(prior["changes"]["added"], json!([1]));
    let next = document(run(dir, &["--git", "HEAD"]), 0);
    assert_eq!(next["baseline_revision"], head);
    assert_eq!(next["changes"]["added"], json!([0, 1]));
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), head);
    assert_eq!(fs::read(dir.join(".git/index")).unwrap(), index);
    assert_eq!(fs::read_to_string(&src).unwrap(), dirty);
    document(run(dir, &WRITE), 0);
    let snap: Value = serde_json::from_slice(&fs::read(dir.join("review.json")).unwrap()).unwrap();
    assert_eq!(snap["revision"], head);
}

#[test]
fn git_unavailable_or_damaged_target_never_falls_back() {
    let root = repository();
    let dir = root.path();
    fs::write(dir.join("lib.rs"), "fn broken( {").unwrap();
    let sha = commit(dir);
    fs::write(dir.join("lib.rs"), "fn good(){}").unwrap();
    document(run(dir, &WRITE), 0);
    let bad = document(run(dir, &["--git", "main"]), 3);
    assert_eq!(bad["baseline_revision"], sha);
    assert_eq!(bad["comparison_error"], "baseline_incomplete");
    assert_eq!(bad["coverage"]["complete"], true);
    let missing = document(run(dir, &["--git", "missing"]), 3);
    assert_eq!(missing["comparison_error"], "git_revision_unavailable");
    assert_eq!(missing["gate"], "unevaluated");
    for arg in ["--help", "-c", "--output=bad", "main:lib.rs"] {
        assert_eq!(run(dir, &["--git", arg]).status.code(), Some(2));
    }
    assert!(!dir.join("bad").exists());
}

#[test]
fn git_subdirectory_applies_current_filters_and_limits_to_both_trees() {
    let root = repository();
    let dir = root.path().join("sub");
    fs::create_dir(&dir).unwrap();
    fs::write(root.path().join("other.rs"), "fn broken( {").unwrap();
    fs::write(dir.join("a.ts"), "const n: any = 1;").unwrap();
    fs::create_dir(dir.join("dist")).unwrap();
    fs::write(dir.join("dist/x.ts"), "function bad(").unwrap();
    fs::write(dir.join("bad.rs"), "fn broken( {").unwrap();
    commit(root.path());
    fs::write(dir.join("a.ts"), "").unwrap();
    let result = document(run(&dir, &["--git", "main", "--include", "*.ts"]), 0);
    assert_eq!(result["changes"]["removed"], json!([0]));
    let partial = document(
        run(
            &dir,
            &["--git", "main", "--include", "*.ts", "--max-bytes", "4"],
        ),
        3,
    );
    assert_eq!(partial["comparison_error"], "baseline_incomplete");
}

#[test]
fn git_ambiguous_short_ref_requires_an_explicit_target() {
    let root = repository();
    let dir = root.path();
    fs::write(dir.join("lib.rs"), "fn x(){}").unwrap();
    let id = commit(dir);
    git(dir, &["tag", "main"]);
    let failed = document(run(dir, &["--git", "main"]), 3);
    assert_eq!(failed["comparison_error"], "git_revision_unavailable");
    let pinned = document(run(dir, &["--git", "refs/heads/main"]), 0);
    assert_eq!(pinned["baseline_revision"], id);
}

#[test]
fn enforcement_all_modes_distinguish_a_worse_score_from_a_new_violation() {
    let root = repository();
    let dir = root.path();
    let code = dir.join("lib.rs");
    fs::write(&code, "fn f(x:X){}").unwrap();
    fs::write(
        dir.join("symplex.json"),
        r#"{"rules":["quality.parameters=0","quality.potentially-unused=off","quality.unused-parameter=off"]}"#,
    )
    .unwrap();
    commit(dir);
    document(run(dir, &WRITE), 0);
    fs::write(&code, "fn f(x:X,y:Y){}").unwrap();
    for source in [READ, ["--git", "main"]] {
        for (mode, status) in [
            ("advisory", 0),
            ("strict", 1),
            ("regression", 0),
            ("ratcheting", 1),
        ] {
            let args = [source, ["--mode", mode]].concat();
            let result = document(run(dir, &args), status);
            assert_eq!(result["policy"]["mode"], mode);
            assert_eq!(result["gate"], if status == 0 { "pass" } else { "fail" });
            assert_eq!(result["changes"]["worsened"], json!([0]));
            assert_eq!(result["changes"]["added"], json!([]));
            assert_eq!(
                result["blocking"],
                if status == 0 { json!([]) } else { json!([0]) }
            );
        }
    }
    for source in [READ, ["--git", "main"]] {
        fs::write(&code, "fn g(x:X){}").unwrap();
        let new = document(run(dir, &[source, ["--mode", "regression"]].concat()), 1);
        assert_eq!(new["changes"]["added"], json!([0]));
        assert_eq!(new["changes"]["removed"], json!([0]));
        fs::write(&code, "fn f(){}").unwrap();
        let fixed = document(run(dir, &[source.as_slice(), &["--ci"]].concat()), 0);
        assert_eq!(fixed["changes"]["removed"], json!([0]));
        assert_eq!(fixed["gate"], "pass");
    }
}

#[test]
fn ci_defaults_to_ratchet_against_the_pr_target_and_honors_overrides() {
    let root = repository();
    let dir = root.path();
    let src = dir.join("file.ts");
    fs::write(&src, "").unwrap();
    let base = commit(dir);
    git(dir, &["update-ref", "refs/remotes/origin/main", &base]);
    fs::write(&src, "const x:any=0;").unwrap();
    let head = commit(dir);
    let pr = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_symplex"))
            .current_dir(dir)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("CI", "true")
            .env("GITHUB_BASE_REF", "main")
            .args(["scan", ".", "--format", "json"])
            .args(args)
            .output()
            .unwrap()
    };
    let result = document(pr(&[]), 1);
    assert_eq!(result["baseline_revision"], base);
    assert_eq!(result["policy"]["mode"], "ratcheting");
    assert_eq!(result["comparison"], "complete");
    assert_eq!(
        document(pr(&["--git", "HEAD"]), 0)["baseline_revision"],
        head
    );
    assert_eq!(document(pr(&["--local"]), 0)["comparison"], "not_requested");
    fs::write(
        dir.join("symplex.json"),
        r#"{"mode":"advisory","git":"HEAD"}"#,
    )
    .unwrap();
    assert_eq!(document(pr(&[]), 0)["policy"]["mode"], "advisory");
    assert_eq!(document(pr(&["--mode", "strict"]), 1)["gate"], "fail");
}

#[test]
fn ci_rejects_incomplete_evidence_before_violations_and_local_keeps_diagnostics() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join("a.ts"), "const x:any=0;").unwrap();
    document(run(dir, &WRITE), 0);
    fs::write(dir.join("bad.rs"), "fn broken( {").unwrap();
    for args in [&[][..], &READ, &["--mode", "advisory"]] {
        let partial = document(run(dir, args), 0);
        assert_eq!(partial["gate"], "unevaluated");
        assert_eq!(partial["coverage"]["complete"], false);
        assert!(!partial["diagnostics"].as_array().unwrap().is_empty());
    }
    for args in [
        &["--ci"][..],
        &["--ci", "--mode", "strict"],
        &["--ci", "--mode", "advisory"],
        &["--mode", "strict"],
        &["--ci", "--baseline", "review.json"],
    ] {
        let failed = document(run(dir, args), 3);
        assert_eq!(failed["gate"], "unevaluated");
        assert_eq!(failed["findings"][0]["rule"], "typescript.explicit-any");
    }
}

#[test]
fn enforcement_missing_sources_invalid_settings_and_text_outcomes() {
    let root = tempdir().unwrap();
    let dir = root.path();
    for args in [
        &["--ci"][..],
        &["--mode", "regression"],
        &["--ci", "--baseline", "missing.json"],
        &["--baseline", "missing.json"],
    ] {
        let failed = document(run(dir, args), 3);
        assert_eq!(failed["comparison"], "incomplete");
        assert_eq!(failed["gate"], "unevaluated");
    }
    document(run(dir, &WRITE), 0);
    fs::write(dir.join("a.ts"), "const x:any=0;").unwrap();
    let text = Command::new(env!("CARGO_BIN_EXE_symplex"))
        .current_dir(dir)
        .args(["scan", ".", "--ci", "--baseline", "review.json"])
        .output()
        .unwrap();
    assert_eq!(text.status.code(), Some(1));
    let stdout = String::from_utf8(text.stdout).unwrap();
    for fragment in [
        "Snapshot comparison complete",
        "1 added",
        "QUALITY GATE FAILED",
        "ratcheting",
        "1 complete, 0 incomplete, 0 failed",
    ] {
        assert!(stdout.contains(fragment), "{stdout}");
    }
    for args in [
        &["--local", "--ci"][..],
        &["--mode", "invalid"],
        &["--mode", "strict", "--mode", "advisory"],
    ] {
        assert_eq!(run(dir, args).status.code(), Some(2));
    }
    fs::write(dir.join("symplex.json"), r#"{"mode":"invalid"}"#).unwrap();
    for args in [&[][..], &["--ci"]] {
        assert_eq!(run(dir, args).status.code(), Some(2));
    }
}

#[test]
fn git_damaged_target_preserves_its_own_diagnostics_and_coverage() {
    let root = repository();
    let dir = root.path();
    let path = dir.join("broken.rs");
    fs::write(&path, "fn broken() { call(1; }").unwrap();
    commit(dir);
    fs::write(&path, "fn ok() {}").unwrap();
    let result = document(run(dir, &["--ci", "--git", "main"]), 3);
    assert_eq!(result["baseline_coverage"]["incomplete"], 1);
    assert_eq!(result["baseline_diagnostics"][0]["path"], "broken.rs");
    assert_eq!(result["baseline_diagnostics"][0]["code"], "missing_token");
    assert_eq!(result["diagnostics"], json!([]));
    assert_eq!(result["coverage"]["complete"], true);
}

#[test]
fn ci_ambiguous_evidence_never_silently_passes() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join("x.rs"), "fn f(){ x.unwrap(); x.unwrap(); }").unwrap();
    document(run(dir, &WRITE), 0);
    let result = document(run(dir, &["--ci", "--baseline", "review.json"]), 3);
    assert_eq!(result["comparison_error"], "ambiguous");
    assert_eq!(result["comparison"], "incomplete");
    assert_eq!(result["gate"], "unevaluated");
}

#[test]
fn snapshot_rejects_inconsistent_records_even_with_valid_checksum() {
    use sha2::{Digest, Sha256};
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join("a.ts"), "function f(x:any) {}").unwrap();
    fs::write(
        dir.join("symplex.json"),
        r#"{"rules":["quality.parameters=0"]}"#,
    )
    .unwrap();
    document(run(dir, &WRITE), 0);
    let path = dir.join("review.json");
    let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    fs::write(dir.join("a.ts"), "").unwrap();
    for (key, value) in [
        ("/findings/0/value", Value::Null),
        ("/findings/0/value", json!(0)),
        ("/findings/1/value", json!(1)),
        ("/findings/1/rule", json!("quality.nesting")),
    ] {
        let mut bad = saved.clone();
        bad.as_object_mut().unwrap().remove("checksum");
        *bad.pointer_mut(key).unwrap() = value;
        use std::fmt::Write;
        let mut checksum = String::new();
        for b in Sha256::digest(bad.to_string().as_bytes()) {
            write!(checksum, "{b:02x}").unwrap();
        }
        bad["checksum"] = json!(checksum);
        fs::write(&path, bad.to_string()).unwrap();
        let report = document(run(dir, &["--ci", "--baseline", "review.json"]), 3);
        assert_eq!(report["comparison_error"], "invalid_snapshot");
    }
}

#[test]
fn enforcement_text_distinguishes_snapshot_writes_from_comparisons() {
    let root = tempdir().unwrap();
    let invoke = |args: &[&str], code| {
        let out = Command::new(env!("CARGO_BIN_EXE_symplex"))
            .current_dir(root.path())
            .args(["scan", "."])
            .args(args)
            .env_remove("GITHUB_BASE_REF")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code));
        String::from_utf8(out.stdout).unwrap()
    };
    let written = invoke(&WRITE, 0);
    assert!(written.contains("SNAPSHOT WRITTEN"));
    assert!(!written.contains("comparison"));
    let missing = invoke(&["--ci"], 3);
    assert!(missing.contains("COMPARISON INCOMPLETE"));
    let strict = invoke(&["--local", "--mode", "strict"], 0);
    assert!(!strict.contains("0 added"));
    assert!(strict.contains("Passed (strict)"));
}

#[test]
fn text_keeps_the_revision_for_comparisons_and_snapshot_writes() {
    let root = repository();
    fs::write(root.path().join("example.ts"), "const x = 0;").unwrap();
    let head = commit(root.path());
    for args in [&["--git", "HEAD"], &WRITE] {
        let result = Command::new(env!("CARGO_BIN_EXE_symplex"))
            .current_dir(root.path())
            .args(["scan", ".", "--local"])
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success());
        let text = String::from_utf8(result.stdout).unwrap();
        assert!(text.contains(&head), "{text}");
        if args[0] == "--git" {
            assert!(text.contains("Git comparison complete"));
            assert!(text.contains("Prior files 1 complete"));
        }
    }
}

// Captured before the registry migration. Keep the original checksum and fingerprints.
#[test]
fn all_builtin_rules_remain_compatible_with_pre_registry_snapshot() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let original = include_bytes!("fixtures/pre_registry.json");
    fs::write(dir.join("review.json"), original).unwrap();
    fs::write(
        dir.join("a.rs"),
        "fn f(x: X, y: Y) {\n if x && y { x.unwrap(); }\n}\nfn stub() { todo!() }",
    )
    .unwrap();
    fs::write(dir.join("b.ts"), "import './c'; let x: any;").unwrap();
    fs::write(
        dir.join("c.tsx"),
        "import './b'; import { useState } from 'react'; \
         function View() { if (x) useState(); return <div/> }",
    )
    .unwrap();
    fs::write(
        dir.join("symplex.json"),
        json!({
            "rules":["quality.cognitive=1","quality.cyclomatic=2","quality.nesting=0",
                "quality.logical-operators=0","quality.parameters=1","quality.physical-lines=2",
                "architecture.cycle=on","quality.unreachable=off","quality.empty-handler=off",
                "quality.global-mutable-state=off","quality.self-assignment=off","quality.empty-branch=off","quality.redundant-conditional=off","quality.unused-parameter=off","quality.duplicate-key=off","quality.return-in-finally=off","quality.throw-in-finally=off","quality.hardcoded-credentials=off","quality.blocking-async=off","quality.unbounded-recursion=off","quality.potentially-unused=off"],
            "forbid":["b.ts=c.tsx"]
        })
        .to_string(),
    )
    .unwrap();
    let report = document(run(dir, &READ), 0);
    assert_eq!(report["comparison"], "complete");
    assert_eq!(report["changes"]["added"], json!([]));
    assert_eq!(report["changes"]["removed"], json!([]));
    assert_eq!(report["summary"]["findings"], 14);
    for setting in ["quality.empty-handler=on", "rust.unwrap=off"] {
        let args = ["--rule", setting, "--baseline", "review.json"];
        let stale = document(run(dir, &args), 3);
        assert_eq!(stale["comparison_error"], "incompatible_snapshot");
        assert_eq!(fs::read(dir.join("review.json")).unwrap(), original);
    }
    document(run(dir, &WRITE), 0);
    assert_eq!(fs::read(dir.join("review.json")).unwrap(), original);
}

#[test]
fn default_checks_and_review_promotion_respect_overrides() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(
        dir.join("a.ts"),
        "export let a=0; try{}catch{} export function f(){ return; lost(); }",
    )
    .unwrap();
    let doc = document(run(dir, &["--mode", "strict"]), 1);
    assert_eq!(doc["summary"]["findings"], 3);
    for id in ["quality.empty-handler", "quality.global-mutable-state"] {
        let off = "quality.unreachable=off";
        document(run(dir, &["--mode", "strict", "--rule", off]), 0);
        document(
            run(
                dir,
                &[
                    "--mode",
                    "strict",
                    "--rule",
                    off,
                    "--severity",
                    &format!("{id}=warning"),
                ],
            ),
            1,
        );
    }
    let only = document(run(dir, &["--complexity-only"]), 0);
    assert_eq!(only["summary"]["findings"], 0);
}

fn matches_for(source: &str, rule: &str) -> Vec<Value> {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join("file.tsx"), source).unwrap();
    let doc = document(run(dir, &["--mode", "strict", "--rule", rule]), 0);
    let id = rule.split_once('=').unwrap().0;
    doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["rule"] == id)
        .cloned()
        .collect()
}

#[test]
fn god_class_requires_both_limits_and_only_direct_methods() {
    for (count, score, want) in [(20, 51, 0), (21, 50, 0), (21, 51, 1)] {
        let mut class = String::from("export class Big {");
        for i in 0..count {
            let decisions = (score - count + i) / count;
            class.push_str(&format!(
                "m{i}(){{ {} run(()=>{{if(x)f();}}); }}",
                "if(x)f();".repeat(decisions)
            ));
        }
        class.push('}');
        let hits = matches_for(&class, "quality.god-class=on");
        assert_eq!(hits.len(), want);
        if want > 0 {
            assert_eq!(hits[0]["evidence"]["methods"], 21);
            assert_eq!(hits[0]["evidence"]["complexity"], 51);
            assert_eq!(hits[0]["confidence"], "review");
        }
    }
    assert_eq!(
        matches_for("class A {a(){} b(){if(x)f()}}", "quality.god-class=1,2").len(),
        1
    );
}

#[test]
fn magic_groups_hide_literal_contents_and_ignore_nonlogic_sites() {
    let source = r#"export function f(x:string){
        if(x==="SECRET") call(42,1); if(x==="SECRET") call(42,0); if(x==="SECRET") call(42,0);
        if(x==="SECRET") call("42",0); console.log("message","message","message");
        const STATUS=42; return <p>message</p>;
    }"#;
    let hits = matches_for(source, "quality.magic-values=on");
    assert_eq!(hits.len(), 2);
    for (i, n) in [4, 3].into_iter().enumerate() {
        assert_eq!(
            hits[i]["evidence"]["locations"].as_array().unwrap().len(),
            n
        );
        assert_eq!(hits[i]["evidence"]["count"], n);
        assert!(!hits[i].to_string().contains("SECRET"));
    }
    assert_eq!(matches_for(source, "quality.magic-values=4").len(), 1);
    assert!(matches_for("call(88,88);", "quality.magic-values=on").is_empty());
}

#[test]
fn optional_settings_are_checked_and_round_trip() {
    let root = tempdir().unwrap();
    let dir = root.path();
    for bad in [
        "quality.magic-values=0",
        "quality.god-class=1",
        "quality.god-class=2,3,4",
        "quality.duplication=0",
    ] {
        assert_eq!(run(dir, &["--rule", bad]).status.code(), Some(2));
    }
    fs::write(
        dir.join("symplex.json"),
        r#"{"rules":["quality.god-class=1,2","quality.magic-values=2","quality.duplication=on"]}"#,
    )
    .unwrap();
    fs::write(
        dir.join("a.rs"),
        "struct A; impl A{fn f(){foo(42);} fn g(){if x {foo(42);}}} impl A {fn h(){}}",
    )
    .unwrap();
    let doc = document(run(dir, &WRITE), 0);
    assert_eq!(doc["summary"]["findings"], 2);
    document(run(dir, &READ), 0);
    for setting in [
        "quality.god-class=1,3",
        "quality.god-class=2,2",
        "quality.magic-values=3",
        "quality.duplication=51",
    ] {
        let stale = document(
            run(dir, &["--rule", setting, "--baseline", "review.json"]),
            3,
        );
        assert_eq!(stale["comparison_error"], "incompatible_snapshot");
    }
}

fn copies(dir: &Path, setting: &str) -> Vec<Value> {
    let doc = document(run(dir, &["--rule", setting]), 0);
    doc["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["rule"] == "quality.duplication")
        .cloned()
        .collect()
}

#[test]
fn structural_duplication_counts_complete_token_runs() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let a = dir.join("a.ts");
    let b = dir.join("b.tsx");
    // Each call contributes five tokens. An expression statement can contribute four or six.
    for (suffix, n) in [("run();", 49), ("run(4);", 50), ("run(-4);", 51)] {
        fs::write(
            &a,
            format!(
                "export function a(x){{ {} {suffix} }}",
                "useIt(x);".repeat(9)
            ),
        )
        .unwrap();
        fs::write(
            &b,
            format!(
                "export function b(y){{ start(); /*gap*/ {} {suffix} end(); }}",
                "useIt(y);".repeat(9)
            ),
        )
        .unwrap();
        let hits = copies(dir, "quality.duplication=on");
        assert_eq!(hits.len(), if n < 50 { 0 } else { 2 });
        if n >= 50 {
            assert_eq!(hits[0]["evidence"]["tokens"], n);
        }
    }
}

#[test]
fn structural_duplication_respects_bindings_and_language() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let a = dir.join("a.ts");
    let b = dir.join("b.tsx");
    fs::write(&a, "export function a(x){let total=x+x; show(total,42);}").unwrap();
    for body in [
        "let sum=p+q; show(sum,42);",
        "let sum=p+p; show(sum,43);",
        "let sum=p+p; log(sum,42);",
    ] {
        fs::write(&b, format!("export function b(p,q){{ {body} }}")).unwrap();
        assert!(copies(dir, "quality.duplication=14").is_empty());
    }
    fs::write(&b, "export function b(p,q){let sum=p+p; show(sum,42);}").unwrap();
    fs::write(
        dir.join("other.rs"),
        "fn r(x:X){let total=x+x; show(total,42);}",
    )
    .unwrap();
    let hits = copies(dir, "quality.duplication=14");
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0]["evidence"]["tokens"], 14);
    document(
        run(
            dir,
            &[
                "--rule",
                "quality.duplication=14",
                "--mode",
                "strict",
                "--severity",
                "quality.duplication=warning",
            ],
        ),
        1,
    );
    let excluded = document(
        run(
            dir,
            &["--rule", "quality.duplication=14", "--exclude", "b.tsx"],
        ),
        0,
    );
    assert_eq!(excluded["summary"]["findings"], 1); // private Rust function only
}

#[test]
fn copies_are_stable_per_owner_after_a_third_copy_and_line_shifts() {
    let root = repository();
    let dir = root.path();
    let code = "pub fn f(x:i32){let total=x*3;} pub fn g(y:i32){let n=y*3;}";
    fs::write(dir.join("code.rs"), code).unwrap();
    fs::write(
        dir.join("symplex.json"),
        r#"{"rules":["quality.duplication=7","quality.potentially-unused=off"]}"#,
    )
    .unwrap();
    commit(dir);
    let doc = document(run(dir, &WRITE), 0);
    assert_eq!(doc["summary"]["findings"], 2);
    fs::write(dir.join("code.rs"), format!("\n\n{code}")).unwrap();
    fs::write(dir.join("a.rs"), "pub fn h(z:i32){let j=z*3;}").unwrap();
    for source in [READ, ["--git", "HEAD"]] {
        let changed = document(run(dir, &source), 0);
        assert_eq!(changed["changes"]["added"], json!([0]));
        assert_eq!(changed["changes"]["removed"], json!([]));
        assert_eq!(changed["summary"]["findings"], 3);
    }
}

#[test]
fn snapshots_reject_impossible_severity_and_missing_original_rules() {
    use sha2::{Digest, Sha256};
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join("a.ts"), "try{}catch{}").unwrap();
    document(run(dir, &WRITE), 0);
    let path = dir.join("review.json");
    let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for error in ["invalid_snapshot", "incompatible_snapshot"] {
        let mut bad = saved.clone();
        bad.as_object_mut().unwrap().remove("checksum");
        if error == "invalid_snapshot" {
            bad["findings"][0]["severity"] = json!("warning");
        } else {
            bad["policy"]["rules"]
                .as_object_mut()
                .unwrap()
                .remove("quality.parameters");
        }
        let mut checksum = String::new();
        use std::fmt::Write;
        for byte in Sha256::digest(bad.to_string().as_bytes()) {
            write!(checksum, "{byte:02x}").unwrap();
        }
        bad["checksum"] = json!(checksum);
        fs::write(&path, bad.to_string()).unwrap();
        let result = document(run(dir, &READ), 3);
        assert_eq!(result["comparison_error"], error);
        assert_eq!(fs::read_to_string(&path).unwrap(), bad.to_string());
    }
}

#[test]
fn duplication_exhaustion_cannot_overwrite_a_reviewed_baseline() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(
        dir.join("symplex.json"),
        r#"{"rules":["quality.duplication=4"]}"#,
    )
    .unwrap();
    document(run(dir, &WRITE), 0);
    let path = dir.join("review.json");
    let saved = fs::read(&path).unwrap();
    fs::write(
        dir.join("a.rs"),
        format!("pub fn f(){{ {} }}", "run();".repeat(3000)),
    )
    .unwrap();
    let failed = document(run(dir, &WRITE), 3);
    assert_eq!(failed["coverage"]["complete"], false);
    assert_eq!(failed["diagnostics"][0]["code"], "duplication_limit");
    assert_eq!(fs::read(&path).unwrap(), saved);
    document(run(dir, &["--ci", "--mode", "strict"]), 3);
    document(
        run(
            dir,
            &[
                "--ci",
                "--mode",
                "strict",
                "--rule",
                "quality.duplication=off",
            ],
        ),
        0,
    );
}

#[test]
fn additional_defaults_and_credential_privacy() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let code = |marker: &str| {
        fs::write(
            dir.join("test.ts"),
            format!("export function f(x:number){{x=x;}} export const password='{marker}';"),
        )
        .unwrap()
    };
    code("synthetic_marker_123");
    let doc = document(run(dir, &["--mode", "strict"]), 1);
    assert_eq!(doc["summary"]["findings"], 2);
    assert!(!doc.to_string().contains("synthetic_marker"));
    document(
        run(
            dir,
            &["--mode", "strict", "--rule", "quality.self-assignment=off"],
        ),
        0,
    );
    document(
        run(
            dir,
            &[
                "--mode",
                "strict",
                "--rule",
                "quality.self-assignment=off",
                "--severity",
                "quality.hardcoded-credentials=warning",
            ],
        ),
        1,
    );
    document(run(dir, &WRITE), 0);
    assert!(
        !fs::read_to_string(dir.join("review.json"))
            .unwrap()
            .contains("synthetic_marker")
    );
    code("synthetic_second_marker_456");
    let same = document(run(dir, &READ), 0);
    assert_eq!(same["changes"]["added"], json!([]));
    assert_eq!(same["changes"]["removed"], json!([]));
}

#[test]
fn complexity_only_suppresses_additional_defaults_and_maxima() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join("x.ts"), "function f(x:number){x=x;return x}").unwrap();
    let only = document(
        run(dir, &["--complexity-only", "--rule", "quality.returns=0"]),
        0,
    );
    assert_eq!(only["summary"]["findings"], 0);
}

#[test]
fn new_limits_support_on_and_explicit_promotion() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(
        dir.join("test.ts"),
        "export function f(){if(a)return;if(b)return;if(c)return;if(d)return;if(e)return;return;}",
    )
    .unwrap();
    for (id, limit) in [
        ("returns", 5),
        ("cases", 10),
        ("instance-fields", 10),
        ("public-members", 20),
        ("loop-nesting", 3),
    ] {
        let key = format!("quality.{id}");
        let doc = document(run(dir, &["--rule", &format!("{key}=on")]), 0);
        assert_eq!(doc["policy"]["rules"][&key], limit);
    }
    let args = ["--mode", "strict", "--rule", "quality.returns=on"];
    let d = document(run(dir, &args), 0);
    assert_eq!(d["findings"][0]["evidence"]["value"], 6);
    document(
        run(
            dir,
            &[&args[..], &["--severity", "quality.returns=warning"]].concat(),
        ),
        1,
    );
    document(run(dir, &[&args[..], &WRITE].concat()), 0);
    document(run(dir, &[&args[..], &READ].concat()), 0);
    document(run(dir, &READ), 3);
}

#[test]
fn csharp_snapshot_scope_and_generated_files() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("lib.rs"), "fn a(){}").unwrap();
    document(run(root, &WRITE), 0);
    let file = root.join("review.json");
    let original = fs::read(&file).unwrap();
    fs::write(root.join("Demo.cs"), "class C {}").unwrap();
    assert_eq!(
        document(run(root, &READ), 3)["comparison_error"],
        "incompatible_snapshot"
    );
    assert_eq!(original, fs::read(&file).unwrap());
    document(run(root, &WRITE), 0);
    document(run(root, &READ), 0);
    fs::remove_file(root.join("Demo.cs")).unwrap();
    document(run(root, &READ), 0);
    fs::create_dir(root.join("obj")).unwrap();
    fs::write(root.join("obj/A.cs"), "bad {").unwrap();
    fs::create_dir_all(root.join("src/bin")).unwrap();
    fs::write(root.join("src/bin/run.rs"), "fn main(){}").unwrap();
    fs::write(root.join("C.g.cs"), "class C { void F(){if(true){}} }").unwrap();
    let r = document(
        run(
            root,
            &["--complexity-only", "--rule", "quality.cyclomatic=0"],
        ),
        0,
    );
    assert_eq!(r["findings"].as_array().unwrap().len(), 2);
}

#[test]
fn csharp_git_uses_each_revisions_project_files() {
    let root = repository();
    let dir = root.path();
    let sdk = r#"<Project Sdk="Microsoft.NET.Sdk"/>"#;
    for name in ["App", "Live", "Mock"] {
        fs::create_dir(dir.join(name)).unwrap();
        fs::write(dir.join(format!("{name}/P.csproj")), sdk).unwrap();
    }
    for name in ["Live", "Mock"] {
        fs::write(
            dir.join(format!("{name}/Customer.cs")),
            "namespace N { public class Customer {} }",
        )
        .unwrap();
    }
    fs::write(
        dir.join("App/View.cs"),
        "class View { N.Customer customer; }",
    )
    .unwrap();
    let config = |project: &str| {
        format!(
            r#"<Project Sdk="Microsoft.NET.Sdk"><ItemGroup><ProjectReference Include="../{project}/P.csproj"/></ItemGroup></Project>"#
        )
    };
    let file = dir.join("App/P.csproj");
    fs::write(&file, config("Mock")).unwrap();
    let before = commit(dir);
    fs::write(&file, config("Live")).unwrap();
    let args = [
        "--git",
        "HEAD",
        "--mode",
        "regression",
        "--include",
        "**/*.cs",
        "--forbid",
        "App=Live",
    ];
    let doc = document(run(dir, &args), 1);
    assert_eq!(doc["blocking"], json!([0]));
    assert_eq!(doc["findings"][0]["rule"], "architecture.forbidden-import");
    assert_eq!(doc["changes"]["added"], json!([0]));
    assert_eq!(git(dir, &["rev-parse", "HEAD"]), before);
    assert_eq!(fs::read_to_string(file).unwrap(), config("Live"));
}

#[test]
fn csharp_policy_and_snapshot_isolation() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(
        dir.join("C.cs"),
        "class C { void F(){ try { G(); } catch (Exception e){throw e;} lock(this){} } }",
    )
    .unwrap();
    let strict = document(run(dir, &["--mode", "strict"]), 1);
    assert_eq!(strict["blocking"], json!([0]));
    assert_eq!(strict["files"][0]["language"], "csharp");
    assert_eq!(strict["findings"][0]["rule"], "csharp.rethrow");
    assert_eq!(strict["findings"][1]["rule"], "csharp.shared-lock");
    document(
        run(dir, &["--mode", "strict", "--rule", "csharp.rethrow=off"]),
        0,
    );
    document(
        run(
            dir,
            &[
                "--mode",
                "strict",
                "--rule",
                "csharp.rethrow=off",
                "--severity",
                "csharp.shared-lock=warning",
            ],
        ),
        1,
    );
    let focused = document(run(dir, &["--complexity-only", "--mode", "strict"]), 0);
    assert_eq!(focused["findings"], json!([]));
    document(run(dir, &WRITE), 0);
    let stale = document(
        run(
            dir,
            &["--baseline", "review.json", "--rule", "csharp.rethrow=off"],
        ),
        3,
    );
    assert_eq!(stale["comparison_error"], "incompatible_snapshot");
}

#[test]
fn csharp_overloads_survive_moves_and_ratcheting() {
    let temp = repository();
    let dir = temp.path();
    let file = dir.join("M.cs");
    fs::write(
        &file,
        "class C { void F(int x){if(x>0) G();} void F(string s){if(s!=null) H();} }",
    )
    .unwrap();
    commit(dir);
    fs::write(
        &file,
        "class C {\nvoid F(string s){if(s!=null) H();}\nvoid F(int x){if(x>0) G();} }",
    )
    .unwrap();
    let args = [
        "--mode",
        "ratcheting",
        "--git",
        "HEAD",
        "--complexity-only",
        "--rule",
        "quality.cyclomatic=1",
    ];
    let r = document(run(dir, &args), 0);
    assert_eq!(r["changes"]["added"], json!([]));
    assert_eq!(r["changes"]["removed"], json!([]));
    fs::write(
        &file,
        "class C {\nvoid F(string s){if(s!=null) H();}\nvoid F(int x){if(x>0 && Ready()) G();} }",
    )
    .unwrap();
    let r = document(run(dir, &args), 1);
    assert_eq!(r["changes"]["worsened"], json!([1]));
    assert_eq!(r["blocking"], json!([1]));
}

#[test]
fn csharp_mixed_output_and_redaction() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(
        dir.join("Form.cs"),
        "partial class Form { void M(){string password=\"FixtureMarker7390\"; Start();} }",
    )
    .unwrap();
    fs::write(
        dir.join("Form.Designer.cs"),
        "partial class Form {void Start(){lock(this){}}}",
    )
    .unwrap();
    fs::write(
        dir.join("F.csproj"),
        r#"<Project Sdk="Microsoft.NET.Sdk"/>"#,
    )
    .unwrap();
    fs::write(dir.join("lib.rs"), "pub fn ok(){}").unwrap();
    fs::write(dir.join("ui.tsx"), "export const node = <header/>;").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_symplex"))
        .current_dir(dir)
        .env_clear()
        .env("PATH", "")
        .args(["scan", ".", "--local"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("quality.hardcoded-credentials"));
    assert!(!text.contains("FixtureMarker7390") && !text.contains("csharp.shared-lock"));
    let doc = document(run(dir, &WRITE), 0);
    assert!(!doc.to_string().contains("FixtureMarker7390"));
    assert!(
        !fs::read_to_string(dir.join("review.json"))
            .unwrap()
            .contains("FixtureMarker7390")
    );
    assert_eq!(doc["files"].as_array().unwrap().len(), 4);
    assert_eq!(doc["summary"]["edges"], 1);
    fs::write(dir.join("F.csproj"), "<Project>").unwrap();
    let partial = document(run(dir, &["--mode", "strict"]), 3);
    assert_eq!(partial["gate"], "unevaluated");
    document(
        run(dir, &["--mode", "strict", "--exclude", "**/*.csproj"]),
        0,
    );
}

#[test]
fn csharp_complexity_only_thresholds_and_migration() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let baseline = ["--complexity-only", "--write-baseline", "review.json"];
    document(run(dir, &baseline), 0);
    let file = dir.join("Threshold.cs");
    let body = |n| {
        format!(
            "class C {{void M(bool a){{ {} }} }}",
            "if(a) Work();".repeat(n)
        )
    };
    fs::write(&file, body(9)).unwrap();
    let read = ["--complexity-only", "--baseline", "review.json"];
    document(run(dir, &read), 3);
    document(run(dir, &baseline), 0);
    for (n, expected) in [(9, 0), (10, 1), (15, 1), (16, 2)] {
        fs::write(&file, body(n)).unwrap();
        let d = document(run(dir, &["--complexity-only", "--local"]), 0);
        assert_eq!(d["findings"].as_array().unwrap().len(), expected);
    }
}

#[test]
fn python_snapshot_compatibility_is_independent_of_csharp() {
    let t = tempdir().unwrap();
    let root = t.path();
    fs::write(root.join("A.cs"), "class A{}").unwrap();
    document(run(root, &WRITE), 0);
    let file = root.join("review.json");
    let original = fs::read(&file).unwrap();
    fs::write(root.join("model.pyi"), "class Model: ...").unwrap();
    assert_eq!(
        document(run(root, &READ), 3)["comparison_error"],
        "incompatible_snapshot"
    );
    assert_eq!(fs::read(&file).unwrap(), original);
    document(run(root, &WRITE), 0);
    document(run(root, &READ), 0);
    fs::remove_file(root.join("model.pyi")).unwrap();
    document(run(root, &READ), 0);
    document(
        run(
            root,
            &[
                "--baseline",
                "review.json",
                "--rule",
                "python.mutable-default=off",
            ],
        ),
        3,
    );
}

#[test]
fn python_mixed_selection_and_gates() {
    let t = tempdir().unwrap();
    let root = t.path();
    fs::write(
        root.join("test.py"),
        "def f(x=[]):\n    assert (x, 'PrivateFixture')\n",
    )
    .unwrap();
    for name in [".venv", "__pycache__", "venv", ".tox", "site-packages"] {
        fs::create_dir(root.join(name)).unwrap();
        fs::write(root.join(name).join("bad.py"), "class :").unwrap();
    }
    let doc = document(run(root, &["--mode", "strict"]), 1);
    assert_eq!(doc["files"][0]["language"], "python");
    assert_eq!(doc["findings"][0]["rule"], "python.mutable-default");
    assert_eq!(doc["findings"][1]["rule"], "python.assert-tuple");
    assert_eq!(doc["blocking"], json!([1]));
    assert!(!doc.to_string().contains("PrivateFixture"));
    document(
        run(
            root,
            &["--mode", "strict", "--rule", "python.assert-tuple=off"],
        ),
        0,
    );
    document(
        run(
            root,
            &[
                "--mode",
                "strict",
                "--rule",
                "python.assert-tuple=off",
                "--severity",
                "python.mutable-default=warning",
            ],
        ),
        1,
    );
    let d = document(
        run(
            root,
            &["--complexity-only", "--rule", "quality.cyclomatic=0"],
        ),
        0,
    );
    assert_eq!(d["findings"].as_array().unwrap().len(), 1);
    assert_eq!(d["findings"][0]["rule"], "quality.cyclomatic");
    fs::write(root.join("pyproject.toml"), "[invalid").unwrap();
    document(run(root, &WRITE), 3);
    document(
        run(
            root,
            &[
                "--write-baseline",
                "review.json",
                "--exclude",
                "pyproject.toml",
            ],
        ),
        0,
    );
}

#[test]
fn python_git_compares_each_revisions_source_roots() {
    let t = repository();
    let root = t.path();
    for dir in ["live", "mock"] {
        fs::create_dir(root.join(dir)).unwrap();
        fs::write(root.join(dir).join("model.py"), "class Item: pass").unwrap();
    }
    fs::write(root.join("view.py"), "from model import Item\n").unwrap();
    let meta = root.join("pyproject.toml");
    let project = |dir: &str| format!("[tool.setuptools.packages.find]\nwhere=['{dir}']\n");
    fs::write(&meta, project("mock")).unwrap();
    let before = commit(root);
    fs::write(&meta, project("live")).unwrap();
    let doc = document(
        run(
            root,
            &[
                "--git",
                "HEAD",
                "--include",
                "**/*.py",
                "--mode",
                "regression",
                "--forbid",
                "view.py=live",
            ],
        ),
        1,
    );
    assert_eq!(doc["changes"]["added"], json!([0]));
    assert_eq!(git(root, &["rev-parse", "HEAD"]), before);
    assert_eq!(fs::read_to_string(meta).unwrap(), project("live"));
}

#[test]
fn javascript_discovery_and_policy() {
    let t = tempdir().unwrap();
    let dir = t.path();
    for (name, src) in [
        ("a.js", "function f(x){return x;log();}"),
        (
            "b.jsx",
            "import {useState} from 'react'; export function App(ok){if(ok) useState(0); return <div/>;}",
        ),
        ("c.mjs", "export const count = 1;"),
        ("d.cjs", "module.exports = require('./a.js');"),
        ("ignored.JS", "syntax error #"),
    ] {
        fs::write(dir.join(name), src).unwrap();
    }
    let d = document(run(dir, &["--mode", "strict"]), 1);
    let files = d["files"].as_array().unwrap();
    assert_eq!(
        files
            .iter()
            .map(|f| f["language"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["javascript", "jsx", "javascript", "javascript"]
    );
    assert_eq!(d["coverage"]["complete"], true);
    assert_eq!(d["findings"][0]["rule"], "quality.unreachable");
    assert_eq!(d["findings"][1]["rule"], "react.conditional-state");
    let filtered = document(
        run(
            dir,
            &[
                "--include",
                "**/*.jsx",
                "--rule",
                "react.conditional-state=off",
            ],
        ),
        0,
    );
    assert_eq!(filtered["files"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["findings"], json!([]));
    let focused = document(
        run(
            dir,
            &["--complexity-only", "--rule", "quality.cyclomatic=1"],
        ),
        0,
    );
    assert_eq!(focused["findings"].as_array().unwrap().len(), 1);
    assert_eq!(focused["findings"][0]["rule"], "quality.cyclomatic");
}

#[test]
fn javascript_snapshot_tracks_only_selected_inputs() {
    let t = tempdir().unwrap();
    let dir = t.path();
    fs::write(dir.join("a.ts"), "export const n = 1;").unwrap();
    document(run(dir, &WRITE), 0);
    let snap = dir.join("review.json");
    let prior = fs::read(&snap).unwrap();
    let file = dir.join("b.mjs");
    fs::write(&file, "export const b = 1;").unwrap();
    assert_eq!(
        document(run(dir, &READ), 3)["comparison_error"],
        "incompatible_snapshot"
    );
    assert_eq!(fs::read(&snap).unwrap(), prior);
    document(run(dir, &WRITE), 0);
    document(run(dir, &READ), 0);
    fs::remove_file(file).unwrap();
    document(run(dir, &READ), 0);
    fs::write(&snap, &prior).unwrap();
    document(run(dir, &READ), 0);
}

#[test]
fn javascript_git_resolves_mixed_sources() {
    let t = repository();
    let root = t.path();
    let view = root.join("app.jsx");
    fs::write(root.join("model.ts"), "export const data=1;").unwrap();
    fs::write(&view, "export const View=()=> <div/>;").unwrap();
    let before = commit(root);
    fs::write(
        &view,
        "import {data} from './model'; export const View=()=> <div>{data}</div>;",
    )
    .unwrap();
    let doc = document(
        run(
            root,
            &[
                "--git",
                "HEAD",
                "--mode",
                "regression",
                "--forbid",
                "app.jsx=model.ts",
            ],
        ),
        1,
    );
    assert_eq!(doc["changes"]["added"], json!([0]));
    assert_eq!(doc["findings"][0]["rule"], "architecture.forbidden-import");
    assert_eq!(git(root, &["rev-parse", "HEAD"]), before);
}

#[test]
fn go_selection_and_policy() {
    let t = tempdir().unwrap();
    let root = t.path();
    fs::write(
        root.join("scan_test.go"),
        "package p\nfunc F(){for {defer cleanup();use(privateName[:-1]);break}}\n",
    )
    .unwrap();
    fs::create_dir(root.join("vendor")).unwrap();
    fs::write(root.join("vendor/bad.go"), "invalid").unwrap();
    let doc = document(run(root, &["--mode", "strict"]), 1);
    assert_eq!(doc["files"].as_array().unwrap().len(), 1);
    assert_eq!(doc["files"][0]["language"], "go");
    assert_eq!(doc["findings"][0]["rule"], "go.defer-in-loop");
    assert_eq!(doc["findings"][1]["rule"], "go.negative-slice-bound");
    assert_eq!(doc["blocking"], json!([1]));
    assert!(!doc.to_string().contains("privateName"));
    document(
        run(
            root,
            &["--mode", "strict", "--rule", "go.negative-slice-bound=off"],
        ),
        0,
    );
    document(
        run(
            root,
            &[
                "--mode",
                "strict",
                "--rule",
                "go.negative-slice-bound=off",
                "--severity",
                "go.defer-in-loop=warning",
            ],
        ),
        1,
    );
    let doc = document(
        run(
            root,
            &["--complexity-only", "--rule", "quality.cyclomatic=1"],
        ),
        0,
    );
    assert_eq!(doc["findings"].as_array().unwrap().len(), 1);
    assert_eq!(doc["findings"][0]["rule"], "quality.cyclomatic");
    fs::write(root.join("go.mod"), "module ../broken").unwrap();
    document(run(root, &WRITE), 3);
    document(
        run(
            root,
            &["--write-baseline", "review.json", "--exclude", "go.mod"],
        ),
        0,
    );
}

#[test]
fn go_snapshot_only_when_selected() {
    let t = tempdir().unwrap();
    let root = t.path();
    fs::write(root.join("m.py"), "pass\n").unwrap();
    fs::write(root.join("go.mod"), "module example.com/demo\n").unwrap();
    document(run(root, &WRITE), 0);
    let snap = root.join("review.json");
    let prior = fs::read(&snap).unwrap();
    let file = root.join("generated.go");
    fs::write(
        &file,
        "// Code generated by tool. DO NOT EDIT.\npackage demo\n",
    )
    .unwrap();
    assert_eq!(
        document(run(root, &READ), 3)["comparison_error"],
        "incompatible_snapshot"
    );
    assert_eq!(fs::read(&snap).unwrap(), prior);
    document(run(root, &WRITE), 0);
    document(run(root, &READ), 0);
    fs::remove_file(file).unwrap();
    document(run(root, &READ), 0);
    fs::write(&snap, &prior).unwrap();
    document(run(root, &READ), 0);
}

#[test]
fn go_git_uses_each_revisions_module() {
    let t = repository();
    let root = t.path();
    fs::create_dir(root.join("lib")).unwrap();
    fs::write(root.join("lib/a.go"), "package lib\n").unwrap();
    fs::write(
        root.join("m.go"),
        "package m\nimport _ \"example.org/new/lib\"\n",
    )
    .unwrap();
    let meta = root.join("go.mod");
    fs::write(&meta, "module example.org/old\n").unwrap();
    let before = commit(root);
    fs::write(&meta, "module example.org/new\n").unwrap();
    let doc = document(
        run(
            root,
            &[
                "--git",
                "HEAD",
                "--include",
                "**/*.go",
                "--mode",
                "regression",
                "--forbid",
                "m.go=lib",
            ],
        ),
        1,
    );
    assert_eq!(doc["changes"]["added"], json!([0]));
    assert_eq!(doc["findings"][0]["rule"], "architecture.forbidden-import");
    assert_eq!(git(root, &["rev-parse", "HEAD"]), before);
}
