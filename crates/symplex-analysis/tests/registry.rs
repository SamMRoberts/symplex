use symplex_analysis::*;

const EXPECTED_IDS: &[&str] = &[
    "architecture.cycle",
    "architecture.forbidden-import",
    "csharp.async-void",
    "csharp.broken-null-chain",
    "csharp.http-client-loop",
    "csharp.missing-disposal",
    "csharp.null-dereference",
    "csharp.rethrow",
    "csharp.return-disposed",
    "csharp.shared-lock",
    "go.defer-in-loop",
    "go.defer-time-since",
    "go.dot-import",
    "go.negative-channel-size",
    "go.negative-slice-bound",
    "go.panic-call",
    "go.print-call",
    "go.sleep-duration",
    "python.assert-tuple",
    "python.bare-except",
    "python.call-default",
    "python.literal-identity",
    "python.mutable-default",
    "python.print-call",
    "python.raise-not-implemented",
    "python.singleton-comparison",
    "quality.blocking-async",
    "quality.boolean-flag",
    "quality.busy-wait",
    "quality.cases",
    "quality.catch-all",
    "quality.cognitive",
    "quality.cyclomatic",
    "quality.duplicate-key",
    "quality.duplication",
    "quality.empty-branch",
    "quality.empty-handler",
    "quality.exception-control-flow",
    "quality.global-mutable-state",
    "quality.god-class",
    "quality.hardcoded-credentials",
    "quality.instance-fields",
    "quality.logical-operators",
    "quality.loop-nesting",
    "quality.loop-string-concat",
    "quality.magic-values",
    "quality.nested-ternary",
    "quality.nesting",
    "quality.overwritten-assignment",
    "quality.parameters",
    "quality.physical-lines",
    "quality.potentially-unused",
    "quality.public-members",
    "quality.redundant-conditional",
    "quality.return-in-finally",
    "quality.returns",
    "quality.self-assignment",
    "quality.shadowing",
    "quality.throw-in-finally",
    "quality.unbounded-recursion",
    "quality.unnecessary-else",
    "quality.unreachable",
    "quality.unused-parameter",
    "react.conditional-state",
    "rust.forced-unwrap",
    "rust.placeholder",
    "rust.unwrap",
    "typescript.explicit-any",
];
const OPTIONAL_TOGGLES: &[&str] = &[
    "go.panic-call",
    "go.print-call",
    "python.call-default",
    "python.print-call",
    "csharp.http-client-loop",
    "csharp.missing-disposal",
    "quality.boolean-flag",
    "quality.unnecessary-else",
    "quality.nested-ternary",
    "quality.shadowing",
    "quality.overwritten-assignment",
    "quality.catch-all",
    "quality.exception-control-flow",
    "rust.forced-unwrap",
    "quality.busy-wait",
    "quality.loop-string-concat",
];

#[test]
fn catalog_has_one_entry_per_stable_id_including_disabled_rules() {
    let mut ids: Vec<_> = builtin_rules().map(|rule| rule.id().as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, EXPECTED_IDS);
    assert!(builtin_rule("rust.unknown").is_none());
    for name in ids {
        let rule = builtin_rule(name).unwrap();
        assert_eq!(rule.id().as_str(), name);
        assert!(!rule.metadata().message.is_empty());
    }
}

fn default_maximum(id: ScanRule) -> Option<u64> {
    match id.as_str() {
        "quality.logical-operators" | "quality.nesting" => Some(3),
        "quality.physical-lines" => Some(50),
        _ => None,
    }
}

#[test]
fn setting_access_changes_only_the_selected_rule() {
    let defaults = ScanPolicy::default();
    let mut policy = defaults.clone();
    let pair = ForbiddenImport {
        from: LogicalPath::new("ui").unwrap(),
        to: LogicalPath::new("db").unwrap(),
    };
    for (i, rule) in builtin_rules().enumerate() {
        let max = Some(i as u64);
        let expected = match rule.setting_mut(&mut policy) {
            RuleSettingMut::Toggle(value) => {
                assert_eq!(*value, !OPTIONAL_TOGGLES.contains(&rule.id().as_str()));
                *value = !*value;
                RuleSetting::Toggle(*value)
            }
            RuleSettingMut::Maximum(value) => {
                assert_eq!(*value, default_maximum(rule.id()));
                *value = max;
                RuleSetting::Maximum(max)
            }
            RuleSettingMut::Minimum(value, default) => {
                assert_eq!(*value, None);
                *value = Some(default);
                RuleSetting::Minimum(*value)
            }
            RuleSettingMut::Class(value) => {
                assert_eq!(*value, None);
                *value = Some(ClassLimits::default());
                RuleSetting::Class(*value)
            }
            RuleSettingMut::Forbidden(pairs) => {
                assert!(pairs.is_empty());
                pairs.push(pair.clone());
                RuleSetting::Forbidden(std::slice::from_ref(&pair))
            }
        };
        assert_eq!(rule.setting(&policy), expected);
        for other in builtin_rules().filter(|other| other.id() != rule.id()) {
            assert_eq!(other.setting(&policy), other.setting(&defaults));
        }
        policy = defaults.clone();
    }
    assert_eq!(
        builtin_rule("rust.unwrap").unwrap().metadata().confidence,
        Confidence::Review
    );
}

#[test]
fn registered_unwrap_drives_both_entry_points() {
    let rule = builtin_rule("rust.unwrap").unwrap();
    let path = LogicalPath::new("lib.rs").unwrap();
    let source = b"fn bad(){ x.unwrap(; }
        fn ok(){ y.unwrap(); y.unwrap_err(); }
        #[test] fn test(){ z.unwrap(); }";
    let mut policy = ScanPolicy::default();
    for enabled in [true, false] {
        let RuleSettingMut::Toggle(value) = rule.setting_mut(&mut policy) else {
            panic!()
        };
        *value = enabled;
        let local = check(path.clone(), source, &policy.local).unwrap();
        let report = scan([(path.clone(), ScanInput::Source(source))], &policy).unwrap();
        assert_eq!(report.summary.incomplete, 1);
        assert_eq!(local.findings.len(), usize::from(enabled));
        assert_eq!(report.findings.len(), local.findings.len());
        if enabled {
            let found = &report.findings[0];
            assert_eq!(found.rule, rule.id());
            assert_eq!(found.primary, local.findings[0].primary);
            assert_eq!(found.severity, rule.metadata().severity);
            assert_eq!(found.confidence, rule.metadata().confidence);
            assert_eq!(found.message, rule.metadata().message);
            assert_eq!(
                found.message,
                "Review this .unwrap() call. The receiver type is unknown. Handle a possible failure explicitly."
            );
        }
    }
}

#[test]
fn syntax_settings_select_only_their_own_findings_and_diagnostics() {
    let files = [
        ("a.rs", "fn a(){ x.unwrap(); } fn b(){ todo!() }"),
        ("b.tsx", "import {useState} from 'react'; function View(x:any){ if (x) useState(); return <div/> }"),
        ("c.ts", "import './b'; if(x) useState();"),
    ].map(|(file,text)| (LogicalPath::new(file).unwrap(),ScanInput::Source(text.as_bytes())));
    for name in [
        "rust.unwrap",
        "rust.placeholder",
        "typescript.explicit-any",
        "react.conditional-state",
        "none",
    ] {
        let mut policy = ScanPolicy::default();
        for rule in builtin_rules() {
            if let RuleSettingMut::Toggle(enabled) = rule.setting_mut(&mut policy) {
                *enabled = rule.id().as_str() == name;
            }
        }
        let report = scan(files.clone(), &policy).unwrap();
        assert_eq!(report.graph.edges().len(), 1);
        assert_eq!(report.files[0].metrics.callables.len(), 2);
        assert_eq!(
            report.diagnostics.len(),
            usize::from(name == "react.conditional-state")
        );
        assert_eq!(report.findings.len(), usize::from(name != "none"));
        for finding in report.findings {
            assert_eq!(finding.rule.as_str(), name);
            assert_eq!(
                finding.message,
                builtin_rule(name).unwrap().metadata().message
            );
        }
    }
}

#[test]
fn individual_maxima_select_the_corresponding_callable_measurement() {
    let source = b"pub fn f(x: bool, y: bool) {\n if x && y {go();}\n}";
    for (name, value) in [
        ("quality.cognitive", 2),
        ("quality.cyclomatic", 3),
        ("quality.nesting", 1),
        ("quality.logical-operators", 1),
        ("quality.parameters", 2),
        ("quality.physical-lines", 3),
    ] {
        let rule = builtin_rule(name).unwrap();
        let mut policy = ScanPolicy::default();
        let RuleSettingMut::Maximum(maximum) = rule.setting_mut(&mut policy) else {
            panic!()
        };
        *maximum = Some(0);
        let result = check(LogicalPath::new("lib.rs").unwrap(), source, &policy.local).unwrap();
        assert_eq!(result.findings.len(), 1);
        let f = &result.findings[0];
        assert_eq!(f.rule.as_str(), name);
        assert_eq!(
            f.evidence,
            Evidence::Measured {
                value,
                limit: 0,
                direction: Direction::Maximum
            }
        );
    }
}

#[test]
fn graph_settings_drive_the_same_confirmed_edges_in_both_apis() {
    let a = LogicalPath::new("a.ts").unwrap();
    let b = LogicalPath::new("b.ts").unwrap();
    let files = [
        (a.clone(), "import './b'; import './b'; import './missing'"),
        (b.clone(), "import './a';"),
    ];
    let graph = dependency_graph(files.iter().map(|(p, s)| (p.clone(), s.as_bytes()))).unwrap();
    let mut policy = ScanPolicy::default();
    let RuleSettingMut::Forbidden(pairs) = builtin_rule("architecture.forbidden-import")
        .unwrap()
        .setting_mut(&mut policy)
    else {
        panic!()
    };
    pairs.push(ForbiddenImport { from: a, to: b });
    let RuleSettingMut::Toggle(cycles) = builtin_rule("architecture.cycle")
        .unwrap()
        .setting_mut(&mut policy)
    else {
        panic!()
    };
    *cycles = true;
    let report = scan(
        files.map(|(p, s)| (p, ScanInput::Source(s.as_bytes()))),
        &policy,
    )
    .unwrap();
    let edges = graph.check_architecture(&policy.architecture);
    assert_eq!(edges.len(), 3);
    assert_eq!(report.findings.len(), edges.len());
    for (edge, f) in edges.iter().zip(report.findings) {
        assert_eq!(f.rule, ScanRule::Architecture(edge.rule));
        assert_eq!(f.primary, edge.primary);
        assert_eq!(f.evidence, ScanEvidence::Edge(edge.edge.clone()));
        assert_eq!(
            f.message,
            builtin_rule(f.rule.as_str()).unwrap().metadata().message
        );
    }
}

#[test]
fn catalog_distinguishes_execution_stages_even_for_disabled_rules() {
    use RuleCategory::*;
    for rule in builtin_rules() {
        let expected = match rule.id() {
            ScanRule::Duplication => Repository,
            ScanRule::Architecture(_) => Architecture,
            ScanRule::Local(
                RuleId::Returns
                | RuleId::Cases
                | RuleId::InstanceFields
                | RuleId::PublicMembers
                | RuleId::LoopNesting,
            ) => Syntax,
            ScanRule::Local(_)
                if matches!(
                    rule.setting(&ScanPolicy::default()),
                    RuleSetting::Maximum(_)
                ) =>
            {
                Metric
            }
            ScanRule::Local(_) => Syntax,
        };
        assert_eq!(rule.category(), expected, "{}", rule.id().as_str());
    }
}
