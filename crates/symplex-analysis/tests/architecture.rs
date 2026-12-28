use symplex_analysis::{
    ArchitecturePolicy, ArchitectureRule, Confidence, DependencyGraph, ForbiddenImport,
    LogicalPath, Severity, dependency_graph,
};

fn path(name: &str) -> LogicalPath {
    LogicalPath::new(name).unwrap()
}

fn graph(files: &[(&str, &str)]) -> DependencyGraph {
    dependency_graph(
        files
            .iter()
            .map(|(file, text)| (path(file), text.as_bytes())),
    )
    .unwrap()
}

fn forbid(from: &str, to: &str) -> ForbiddenImport {
    ForbiddenImport {
        from: path(from),
        to: path(to),
    }
}

#[test]
fn forbidden_directions_use_path_components_and_only_confirmed_edges() {
    let source = "import '../db/store'; import '../db/store'; import '../db2/other'; import '@/db/store'; import '../db/ambiguous'; import 'pkg';";
    let mut files = [
        ("ui/card.tsx", source),
        ("ui2/list.ts", "import '../db/store';"),
        ("db/store.ts", "import '../ui/card';"),
        ("db2/other.ts", ""),
        ("db/ambiguous.ts", ""),
        ("db/ambiguous.tsx", ""),
    ];
    let graph_one = graph(&files);
    assert_eq!(graph_one.unresolved().len(), 2);
    assert_eq!(graph_one.external().len(), 1);
    assert!(
        graph_one
            .check_architecture(&ArchitecturePolicy {
                cycles: false,
                ..Default::default()
            })
            .is_empty()
    );
    let mut policy = ArchitecturePolicy {
        forbidden: vec![forbid("ui", "db"), forbid("ui/card.tsx", "db/store.ts")],
        cycles: false,
    };
    let findings = graph_one.check_architecture(&policy);
    files.reverse();
    policy.forbidden.reverse();
    assert_eq!(findings, graph(&files).check_architecture(&policy));
    assert_eq!(findings.len(), 1);
    let finding = &findings[0];
    assert_eq!(finding.rule, ArchitectureRule::ForbiddenImport);
    assert_eq!(finding.rule.as_str(), "architecture.forbidden-import");
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(finding.confidence, Confidence::High);
    assert_eq!(finding.primary.path, path("ui/card.tsx"));
    assert_eq!(finding.primary.span.slice(source).unwrap(), "'../db/store'");
    assert_eq!(finding.edge.from, finding.primary.path);
    assert_eq!(finding.edge.to, path("db/store.ts"));
    assert_eq!(finding.edge.sites.len(), 2);
    assert_eq!(finding.edge.sites[0].span, finding.primary.span);
    assert!(!finding.message.is_empty());
}

#[test]
fn cycle_findings_identify_every_internal_edge_and_self_loop_but_no_bridge() {
    let files = [
        ("a.ts", "import './b'; import './missing';"),
        ("b.tsx", "import './a'; import './c';"),
        ("c.ts", "import './c'; import './d';"),
        ("d.ts", "import '@/a';"),
    ];
    let result = graph(&files);
    let policy = ArchitecturePolicy {
        cycles: true,
        forbidden: vec![],
    };
    let findings = result.check_architecture(&policy);
    let edges: Vec<_> = findings
        .iter()
        .map(|f| {
            assert_eq!(f.rule, ArchitectureRule::Cycle);
            assert_eq!(f.rule.as_str(), "architecture.cycle");
            assert_eq!(f.primary.path, f.edge.from);
            assert_eq!(f.primary.span, f.edge.sites[0].span);
            assert!(result.edges().contains(&f.edge));
            assert!(!f.message.is_empty());
            (f.edge.from.as_str(), f.edge.to.as_str())
        })
        .collect();
    assert_eq!(
        edges,
        [("a.ts", "b.tsx"), ("b.tsx", "a.ts"), ("c.ts", "c.ts")]
    );
}

#[test]
fn rust_boundaries_and_cycles_keep_the_callers_and_stable_primary_locations() {
    let source = "fn run() { use crate::b::go; go(); }";
    let result = graph(&[
        ("src/lib.rs", "mod a; mod b; mod absent;"),
        ("src/a.rs", source),
        ("src/b.rs", "pub use crate::a::run;"),
    ]);
    let policy = ArchitecturePolicy {
        cycles: true,
        forbidden: vec![forbid("src/a.rs", "src/b.rs")],
    };
    let findings = result.check_architecture(&policy);
    assert_eq!(findings.len(), 3);
    assert_eq!(findings[0].rule, ArchitectureRule::Cycle);
    assert_eq!(findings[1].rule, ArchitectureRule::ForbiddenImport);
    assert_eq!(findings[2].primary.path, path("src/b.rs"));
    assert_eq!(findings[0].primary, findings[1].primary);
    assert_eq!(findings[0].owner.unwrap().slice(source).unwrap(), source);
    assert_eq!(
        findings[0].primary.span.slice(source).unwrap(),
        "crate::b::go"
    );
}

#[test]
fn partial_inputs_preserve_architecture_evidence_without_inventing_missing_edges() {
    for file in ["view.ts", "view.tsx"] {
        let result = graph(&[
            (
                file,
                "import './store'; import '@/store'; function bad(){ x(; }",
            ),
            ("store.ts", ""),
        ]);
        assert!(!result.coverage().is_complete());
        let policy = ArchitecturePolicy {
            cycles: true,
            forbidden: vec![forbid(file, "store.ts")],
        };
        let findings = result.check_architecture(&policy);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].rule, ArchitectureRule::ForbiddenImport);
        assert_eq!(findings[0].edge.sites.len(), 1);
        assert_eq!(result.metrics().unresolved, 1);
    }
}
