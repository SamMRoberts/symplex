use super::*;
use std::fs;
use symplex_analysis::{RuleId, ScanRule, Severity};
use tempfile::tempdir;

#[test]
fn discovery_prunes_and_bounds_sources_inside_root() {
    let root = tempdir().unwrap();
    let dir = root.path();
    for name in [".git", "target", "node_modules", "dist", "src", "build"] {
        fs::create_dir(dir.join(name)).unwrap();
        fs::write(dir.join(name).join("file.ts"), b"1234").unwrap();
    }
    fs::write(dir.join("big.rs"), b"12345").unwrap();
    fs::write(dir.join("other.py"), b"1234").unwrap();
    fs::write(dir.join("src/test.tsx"), b"1234").unwrap();
    let scan = prepare(dir, &["--exclude", "**/test.tsx", "--max-bytes", "4"]).unwrap();
    let get = |name| &scan.inputs[&LogicalPath::new(name).unwrap()];
    assert_eq!(get("src/file.ts"), &Input::Source(b"1234".to_vec()));
    assert_eq!(get("big.rs"), &Input::TooLarge);
    for name in [
        ".git",
        "target",
        "node_modules",
        "dist",
        "build",
        "other.py",
        "src/test.tsx",
    ] {
        assert_eq!(get(name), &Input::Excluded);
    }
    assert_eq!(scan.inputs.len(), 9);
}

#[cfg(unix)]
#[test]
fn discovery_never_follows_links_even_for_configuration() {
    use std::os::unix::fs::symlink;
    let root = tempdir().unwrap();
    let other = tempdir().unwrap();
    let external = other.path().join("unsafe.rs");
    fs::write(&external, b"SECRET").unwrap();
    symlink(other.path(), root.path().join("outside")).unwrap();
    symlink(&external, root.path().join("linked.rs")).unwrap();
    let scan = prepare(root.path(), &[]).unwrap();
    assert_eq!(scan.inputs.len(), 2);
    assert!(scan.inputs.values().all(|i| *i == Input::Excluded));
    assert!(prepare(&root.path().join("outside"), &[]).is_err());
    symlink(&external, root.path().join("symplex.json")).unwrap();
    let message = prepare(root.path(), &[]).err().unwrap();
    assert!(message.contains("symplex.json") && !message.contains("SECRET"));
}

#[test]
fn settings_flags_override_repository_then_defaults() {
    let root = tempdir().unwrap();
    fs::write(
        root.path().join("symplex.json"),
        r#"{
        "schema_version":1, "include":["*.rs"], "max_bytes":1,
        "rules":["rust.unwrap=off","quality.parameters=3","architecture.cycle=on"],
        "forbid":["ui=db"],"severity":["typescript.explicit-any=info"], "format":"json"
    }"#,
    )
    .unwrap();
    for name in ["file.rs", "file.ts", "file.tsx"] {
        fs::write(root.path().join(name), b"12").unwrap();
    }
    let scan = prepare(
        root.path(),
        &[
            "--include",
            "*.ts",
            "--max-bytes",
            "2",
            "--rule",
            "quality.parameters=0",
            "--format",
            "text",
        ],
    )
    .unwrap();
    assert!(matches!(
        scan.inputs[&LogicalPath::new("file.ts").unwrap()],
        Input::Source(_)
    ));
    assert_eq!(
        scan.inputs
            .values()
            .filter(|i| matches!(i, Input::Source(_)))
            .count(),
        1
    );
    let policy = scan.settings.policy;
    assert!(!policy.local.unwrap && policy.local.placeholder);
    assert_eq!(policy.local.limits.parameters, Some(0));
    assert!(policy.architecture.cycles);
    assert_eq!(policy.architecture.forbidden[0].from.as_str(), "ui");
    assert_eq!(
        policy.severity[&ScanRule::Local(RuleId::ExplicitAny)],
        Severity::Info
    );
    assert_eq!(scan.settings.format, Format::Text);
}

#[test]
fn settings_reject_unknown_conflicting_or_invalid_values_without_echoing_them() {
    let root = tempdir().unwrap();
    for (config, key) in [
        (r#"{"typo":"SECRET"}"#, "typo"),
        (r#"{"schema_version":2}"#, "schema_version"),
        (r#"{"max_bytes":0}"#, "max_bytes"),
        (r#"{"max_bytes":1,"max_bytes":2}"#, "max_bytes"),
        (r#"{"rules":["quality.nesting=-1"]}"#, "quality.nesting"),
        (r#"{"rules":["rust.unwrap=SECRET"]}"#, "rust.unwrap"),
        (r#"{"format":"SECRET"}"#, "format"),
        (r#"{"include":["../*.ts"]}"#, "include"),
        (r#"{"exclude":["["]}"#, "exclude"),
        (r#"{"forbid":["../a=b"]}"#, "forbid"),
        (r#"{"baseline":"SECRET","git":"main"}"#, "baseline"),
        (r#"{"rules":["unknown=off"]}"#, "unknown"),
        (r#"{"severity":["rust.unwrap=SECRET"]}"#, "severity"),
        (r#"{"SECRET""#, "symplex.json"),
    ] {
        fs::write(root.path().join("symplex.json"), config).unwrap();
        let msg = prepare(root.path(), &[]).err().unwrap();
        assert!(msg.contains(key) && !msg.contains("SECRET"), "{msg}");
    }
    fs::write(root.path().join("symplex.json"), "{}").unwrap();
    for args in [
        &["--rule", "rust.unwrap=on", "--rule", "rust.unwrap=off"][..],
        &["--format", "text", "--format", "json"],
        &["--max-bytes", "999999999"],
        &["--include"],
        &["--git", "main", "--baseline", "path"],
        &["--unknown", "x"],
    ] {
        assert!(prepare(root.path(), args).is_err(), "{args:?}");
    }
}

#[test]
fn discovery_rejects_excessive_depth_and_bounds_configuration_reads() {
    let root = tempdir().unwrap();
    let mut dir = root.path().to_owned();
    for _ in 0..=MAX_DEPTH {
        dir.push("d");
        fs::create_dir(&dir).unwrap();
    }
    assert!(prepare(root.path(), &[]).err().unwrap().contains("depth"));
    fs::write(
        root.path().join(CONFIG),
        vec![b' '; CONFIG_LIMIT as usize + 1],
    )
    .unwrap();
    assert!(prepare(root.path(), &[]).err().unwrap().contains("exceeds"));
}

#[cfg(unix)]
#[test]
fn discovery_rejects_a_link_root_with_a_trailing_separator() {
    let root = tempdir().unwrap();
    let outside = tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), root.path().join("link")).unwrap();
    assert!(prepare(&root.path().join("link/"), &[]).is_err());
}

#[test]
fn every_registered_setting_round_trips_through_cli_and_json() {
    use serde_json::json;
    use symplex_analysis::{RuleSetting, ScanPolicy, builtin_rules};
    let defaults = ScanPolicy::default();
    for rule in builtin_rules() {
        let name = rule.id().as_str();
        let (flag, argument, expected) = match rule.setting(&defaults) {
            RuleSetting::Toggle(true) => ("--rule", format!("{name}=off"), json!(false)),
            RuleSetting::Toggle(false) => ("--rule", format!("{name}=on"), json!(true)),
            RuleSetting::Maximum(_) => ("--rule", format!("{name}=23"), json!(23)),
            RuleSetting::Minimum(_) => ("--rule", format!("{name}=7"), json!({"minimum":7})),
            RuleSetting::Class(_) => (
                "--rule",
                format!("{name}=2,9"),
                json!({"methods":2,"complexity":9}),
            ),
            RuleSetting::Forbidden(_) => {
                ("--forbid", "ui=db".into(), json!([{"from":"ui","to":"db"}]))
            }
        };
        let settings = Settings::parse(None, &[flag, &argument]).unwrap();
        let policy = crate::json::policy(&settings.policy, &settings);
        assert_eq!(policy["rules"][name], expected);
        assert_eq!(
            policy["rules"].as_object().unwrap().len(),
            builtin_rules().count()
        );
        let severity = Settings::parse(None, &["--severity", &format!("{name}=info")]).unwrap();
        assert_eq!(severity.policy.severity[&rule.id()], Severity::Info);
        assert_eq!(rule.setting(&severity.policy), rule.setting(&defaults));
    }
    assert!(Settings::parse(None, &["--rule", "architecture.forbidden-import=on"]).is_err());
    assert!(
        Settings::parse(
            None,
            &["--complexity-only", "--rule", "rust.unwrap=invalid"]
        )
        .is_err()
    );
}
