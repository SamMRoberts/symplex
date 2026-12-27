use symplex_analysis::{
    DependencyGraph, GraphError, InputStatus, LogicalPath, ParseError, UnresolvedReason,
    dependency_graph,
};

fn path(name: &str) -> LogicalPath {
    LogicalPath::new(name).unwrap()
}

fn graph(inputs: &[(&str, &str)]) -> DependencyGraph {
    dependency_graph(
        inputs
            .iter()
            .map(|(name, text)| (path(name), text.as_bytes())),
    )
    .unwrap()
}

fn connections(graph: &DependencyGraph) -> Vec<(&str, &str)> {
    graph
        .edges()
        .iter()
        .map(|e| (e.from.as_str(), e.to.as_str()))
        .collect()
}

#[test]
fn ts_edges_are_unique_and_keep_each_import_site_in_either_order() {
    let source = r#"import {a, b} from './data';
        import type {C} from "./data.ts";
        export * from './data';
        import '../shared';
        import 'react';
        import '@scope/pkg';
        import '@/alias';
        import './both';
        import './missing';
        import('../../dynamic');
        maybe.call();
    "#;
    let mut inputs = [
        ("src/view.tsx", source),
        ("src/data.ts", ""),
        ("shared/index.tsx", ""),
        ("src/both.ts", ""),
        ("src/both.tsx", ""),
        ("alias.ts", ""),
        ("dynamic.ts", ""),
    ];
    let result = graph(&inputs);
    inputs.reverse();
    assert_eq!(result, graph(&inputs));
    assert!(result.coverage().is_complete());
    assert_eq!(result.coverage().inputs().len(), inputs.len());
    assert_eq!(
        connections(&result),
        [
            ("src/view.tsx", "shared/index.tsx"),
            ("src/view.tsx", "src/data.ts")
        ]
    );
    let sites: Vec<_> = result.edges()[1]
        .sites
        .iter()
        .map(|s| s.span.slice(source).unwrap())
        .collect();
    assert_eq!(sites, ["'./data'", "\"./data.ts\"", "'./data'"]);
    let packages: Vec<_> = result
        .external()
        .iter()
        .map(|s| s.span.slice(source).unwrap())
        .collect();
    assert_eq!(packages, ["'react'", "'@scope/pkg'"]);
    let unknown: Vec<_> = result
        .unresolved()
        .iter()
        .map(|s| (s.source.span.slice(source).unwrap(), s.reason))
        .collect();
    assert_eq!(
        unknown,
        [
            ("'@/alias'", UnresolvedReason::Unsupported),
            ("'./both'", UnresolvedReason::Ambiguous),
            ("'./missing'", UnresolvedReason::Missing),
        ]
    );
}

#[test]
fn ts_resolution_respects_the_root_explicit_extensions_and_index_ambiguity() {
    let source = "import '../escape'; import './dir'; import './dir/index.tsx'; import './dir/../x'; import '#alias';";
    let result = graph(&[
        ("a.ts", source),
        ("dir.ts", ""),
        ("dir/index.tsx", ""),
        ("x.ts", ""),
        ("escape.ts", ""),
    ]);
    assert_eq!(
        connections(&result),
        [("a.ts", "dir/index.tsx"), ("a.ts", "x.ts")]
    );
    assert_eq!(result.unresolved().len(), 3);
    assert!(result.external().is_empty());
}

#[test]
fn rust_file_modules_and_anchored_uses_share_edges_and_ignore_inline_bodies() {
    let root = "pub mod api; mod inline { pub fn go() {} } mod db; pub use crate::api::{read, write}; use std::fmt;";
    let api = "mod wire; use crate::db::Row as Data; use self::wire::send;";
    let mut inputs = [
        ("src/lib.rs", root),
        ("src/api.rs", api),
        ("src/db/mod.rs", "use super::api::read;"),
        ("src/api/wire.rs", ""),
        ("src/inline.rs", ""),
    ];
    let result = graph(&inputs);
    inputs.reverse();
    assert_eq!(result, graph(&inputs));
    assert_eq!(
        connections(&result),
        [
            ("src/api.rs", "src/api/wire.rs"),
            ("src/api.rs", "src/db/mod.rs"),
            ("src/db/mod.rs", "src/api.rs"),
            ("src/lib.rs", "src/api.rs"),
            ("src/lib.rs", "src/db/mod.rs"),
        ]
    );
    let sites: Vec<_> = result.edges()[3]
        .sites
        .iter()
        .map(|s| s.span.slice(root).unwrap())
        .collect();
    assert_eq!(sites, ["api", "crate::api::{read, write}"]);
    assert_eq!(result.external().len(), 1);
    assert_eq!(result.external()[0].span.slice(root).unwrap(), "std::fmt");
    assert!(result.unresolved().is_empty());
}

#[test]
fn rust_ambiguous_missing_and_overridden_modules_are_never_guessed() {
    let source =
        "mod both; mod absent; #[path = \"elsewhere.rs\"] mod alternate; use crate::missing::call;";
    let result = graph(&[
        ("lib.rs", source),
        ("both.rs", ""),
        ("both/mod.rs", ""),
        ("alternate.rs", ""),
    ]);
    assert!(result.edges().is_empty());
    let reasons: Vec<_> = result.unresolved().iter().map(|s| s.reason).collect();
    assert_eq!(
        reasons,
        [
            UnresolvedReason::Ambiguous,
            UnresolvedReason::Missing,
            UnresolvedReason::Unsupported,
            UnresolvedReason::Missing
        ]
    );
}

#[test]
fn recovery_keeps_reliable_imports_and_preserves_each_input_outcome() {
    let broken = b"import './ok'; function broken(){ f(; }";
    let result = dependency_graph([
        (path("b.ts"), &broken[..]),
        (path("bad.rs"), &[0xff]),
        (path("ok.ts"), b""),
    ])
    .unwrap();
    assert!(!result.coverage().is_complete());
    assert_eq!(result.coverage().inputs()[1].status, InputStatus::Failed);
    assert_eq!(result.coverage().diagnostics().count(), 2);
    assert_eq!(connections(&result), [("b.ts", "ok.ts")]);
    let empty = graph(&[]);
    assert!(empty.edges().is_empty() && empty.coverage().inputs().is_empty());
}

#[test]
fn duplicate_paths_and_unsupported_extensions_report_the_input() {
    let dup = dependency_graph([(path("a.ts"), &b""[..]), (path("a.ts"), b"x")]);
    assert!(matches!(dup, Err(GraphError::Duplicate(e)) if e.0 == path("a.ts")));
    let bad = dependency_graph([(path("x.txt"), &b""[..])]);
    assert!(
        matches!(bad, Err(GraphError::Parse(ParseError::UnsupportedExtension(p))) if p == path("x.txt"))
    );
}

#[test]
fn rust_uses_cannot_reintroduce_inline_or_redirected_file_targets() {
    let result = graph(&[
        (
            "src/lib.rs",
            "mod local {} #[path = \"custom.rs\"] mod routed; mod real;",
        ),
        (
            "src/a.rs",
            "use crate::local::X; use crate::routed::Y; use crate::real::Z;",
        ),
        ("src/local.rs", ""),
        ("src/routed/mod.rs", ""),
        ("src/real.rs", ""),
    ]);
    assert_eq!(
        connections(&result),
        [("src/a.rs", "src/real.rs"), ("src/lib.rs", "src/real.rs")]
    );
    assert_eq!(result.unresolved().len(), 3);
}

#[test]
fn cycle_depth_and_coupling_match_the_hand_drawn_graph() {
    use symplex_analysis::DependencyMetrics;
    let mut files = [
        ("a.ts", "import './b'; import './b';"),
        (
            "b.ts",
            "import './a'; import './c'; import '@/alias'; import 'pkg';",
        ),
        ("c.ts", ""),
        ("d.ts", "import './d';"),
        ("isolated.ts", ""),
    ];
    let result = graph(&files);
    files.reverse();
    assert_eq!(result.metrics(), graph(&files).metrics());
    let scores = result.metrics();
    assert_eq!(scores.version, 1);
    assert_eq!(scores.unresolved, 1);
    assert_eq!(
        scores.cycles,
        [vec![path("a.ts"), path("b.ts")], vec![path("d.ts")]]
    );
    let score = |fan_in, fan_out, coupling, depth, unresolved| DependencyMetrics {
        fan_in,
        fan_out,
        coupling,
        depth,
        unresolved,
    };
    assert_eq!(scores.files[&path("a.ts")], score(1, 1, 1, 1, 0));
    assert_eq!(scores.files[&path("b.ts")], score(1, 2, 2, 1, 1));
    assert_eq!(scores.files[&path("c.ts")], score(1, 0, 1, 0, 0));
    // A self-edge contributes once in each direction, but no other coupled file.
    assert_eq!(scores.files[&path("d.ts")], score(1, 1, 0, 0, 0));
    assert_eq!(scores.files[&path("isolated.ts")], score(0, 0, 0, 0, 0));
    assert_eq!(scores.files.len(), 5);
    let empty = graph(&[]);
    assert!(empty.metrics().files.is_empty() && empty.metrics().cycles.is_empty());
}

#[test]
fn collapsed_depth_uses_the_longest_branch_and_self_loops_remain_visible() {
    // start -> [a,b] -> [c,d] -> end, plus a shorter start -> end.
    let result = graph(&[
        ("start.ts", "import './end'; import './a';"),
        ("a.ts", "import './a'; import './b';"),
        ("b.ts", "import './a'; import './c';"),
        ("c.ts", "import './d';"),
        ("d.ts", "import './c'; import './end';"),
        ("end.ts", ""),
    ]);
    let scores = result.metrics();
    assert_eq!(
        scores.cycles,
        [
            vec![path("a.ts")],
            vec![path("a.ts"), path("b.ts")],
            vec![path("c.ts"), path("d.ts")],
        ]
    );
    for (file, depth) in [
        ("start.ts", 3),
        ("a.ts", 2),
        ("b.ts", 2),
        ("c.ts", 1),
        ("d.ts", 1),
        ("end.ts", 0),
    ] {
        assert_eq!(scores.files[&path(file)].depth, depth);
    }
}

#[test]
fn long_chain_depth_counts_edges_and_does_not_reuse_previous_scores() {
    let files: Vec<_> = (0..64)
        .map(|i| {
            let text = if i == 63 {
                String::new()
            } else {
                format!("import './n{}';", i + 1)
            };
            (format!("n{i}.ts"), text)
        })
        .collect();
    let result = dependency_graph(
        files
            .iter()
            .rev()
            .map(|(name, text)| (path(name), text.as_bytes())),
    )
    .unwrap();
    assert!(result.metrics().cycles.is_empty());
    for (i, (file, _)) in files.iter().enumerate() {
        assert_eq!(result.metrics().files[&path(file)].depth, 63 - i);
    }
}

#[test]
fn rust_relative_uses_inside_inline_modules_never_target_file_level_siblings() {
    let source = "mod nested { use self::other::Thing; use crate::real::Item; }";
    let result = graph(&[("lib.rs", source), ("other.rs", ""), ("real.rs", "")]);
    assert_eq!(connections(&result), [("lib.rs", "real.rs")]);
    assert_eq!(result.unresolved().len(), 1);
    assert_eq!(
        result.unresolved()[0].source.span.slice(source).unwrap(),
        "self::other::Thing"
    );
    assert_eq!(
        result.edges()[0].sites[0]
            .owner
            .unwrap()
            .slice(source)
            .unwrap(),
        source
    );
}

#[test]
fn grouped_and_aliased_rust_uses_respect_tokens_even_with_comments_and_newlines() {
    let source =
        "use crate :: data :: /* as ignored */ {Row, Col}; use crate::data::Row\n as Other;";
    let result = graph(&[("lib.rs", source), ("data.rs", "")]);
    assert_eq!(connections(&result), [("lib.rs", "data.rs")]);
    assert_eq!(result.edges()[0].sites.len(), 2);
    assert!(result.unresolved().is_empty());
}
