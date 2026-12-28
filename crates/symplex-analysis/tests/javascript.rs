use symplex_analysis::*;

fn path(s: &str) -> LogicalPath {
    LogicalPath::new(s).unwrap()
}

fn report(files: &[(&str, &str)], policy: &ScanPolicy) -> Report {
    scan(
        files
            .iter()
            .map(|(name, text)| (path(name), ScanInput::Source(text.as_bytes()))),
        policy,
    )
    .unwrap()
}

#[test]
fn javascript_parsing_and_callable_scores() {
    let src = "export function café(a, b = 2) { if (a && b) { if (a) return b; } return 0; }";
    for file in ["lib.js", "lib.mjs", "lib.jsx", "lib.cjs"] {
        let m = analyze_with_metrics(path(file), src.as_bytes()).unwrap();
        assert_eq!(m.analysis.coverage.status, InputStatus::Complete);
        assert_eq!(m.analysis.exports.len(), 1);
        assert_eq!(m.analysis.declarations[0].name.slice(src).unwrap(), "café");
        let f = &m.metrics.callables[0];
        assert_eq!(
            (
                f.parameters,
                f.cyclomatic,
                f.cognitive,
                f.max_nesting,
                f.max_logical_operators
            ),
            (2, 4, 4, 2, 1)
        );
        for r in &m.analysis.references {
            assert!(
                matches!(r.target, Target::Binding(_)),
                "{}",
                r.name.slice(src).unwrap()
            );
        }
    }
}

#[test]
fn javascript_has_its_own_grammar_and_recovers() {
    let src = "function bad(x: any) { return x; }\nfunction ok(){return 1;}";
    let a = analyze(path("m.js"), src.as_bytes()).unwrap();
    assert_eq!(a.coverage.status, InputStatus::Incomplete);
    assert!(a.declarations.iter().any(|d| d.name.slice(src) == Ok("ok")));
    assert!(
        report(&[("m.js", src)], &ScanPolicy::default())
            .findings
            .iter()
            .all(|f| f.rule.as_str() != "typescript.explicit-any")
    );
    assert_eq!(
        analyze(path("m.ts"), src.as_bytes())
            .unwrap()
            .coverage
            .status,
        InputStatus::Complete
    );
    assert_eq!(
        analyze(path("bad.cjs"), &[255]).unwrap().coverage.status,
        InputStatus::Failed
    );
    assert!(analyze(path("lib.JS"), b"").is_err());
}

#[test]
fn jsx_reuses_react_checks_and_respects_shadowing() {
    let source = "import {useState as state} from 'react'; export const View = ({ready}) => { if (ready) state(1); return <div/>; }; function Other(state){if (ok) state(0); return <View/>;}";
    for file in ["ui.js", "ui.jsx", "ui.tsx"] {
        let a = analyze(path(file), source.as_bytes()).unwrap();
        assert_eq!(a.coverage.status, InputStatus::Complete);
        assert_eq!(a.components.len(), 2);
        assert_eq!(a.jsx[1].target, Target::Binding(a.components[0].name));
        let r = report(&[(file, source)], &ScanPolicy::default());
        assert_eq!(
            r.findings
                .iter()
                .filter(|f| f.rule.as_str() == "react.conditional-state")
                .count(),
            1
        );
    }
}

#[test]
fn javascript_shared_checks_and_fields() {
    let src = "class Store { #cache = {}; value = 1; static count = 0; save(arg) { try { log(); } catch(e) {} return 0; log(); } }";
    let policy = ScanPolicy {
        local: RuleOptions {
            instance_fields: Some(1),
            public_members: Some(2),
            ..Default::default()
        },
        ..Default::default()
    };
    let r = report(&[("m.js", src)], &policy);
    assert!(r.coverage.is_complete());
    for id in [
        "quality.instance-fields",
        "quality.public-members",
        "quality.empty-handler",
        "quality.unreachable",
        "quality.unused-parameter",
    ] {
        assert!(r.findings.iter().any(|f| f.rule.as_str() == id), "{id}");
    }
}

#[test]
fn javascript_and_typescript_share_module_graph() {
    let mut files = [
        (
            "View.jsx",
            "import {load} from './api.mjs'; export * from './parts'; import './types.ts'; import './ui'; import './both'; import 'react';",
        ),
        ("api.mjs", "import './View.jsx';"),
        ("parts/index.cjs", ""),
        ("types.ts", "import './api.mjs';"),
        ("ui.tsx", "import './logic';"),
        ("logic.js", ""),
        ("both.ts", ""),
        ("both.js", ""),
    ];
    let r = report(&files, &ScanPolicy::default());
    assert!(r.coverage.is_complete());
    assert_eq!(r.graph.edges().len(), 7);
    assert_eq!(r.graph.unresolved().len(), 1);
    assert_eq!(r.graph.unresolved()[0].reason, UnresolvedReason::Ambiguous);
    assert_eq!(r.graph.external().len(), 1);
    assert_eq!(r.graph.metrics().cycles.len(), 1);
    files.reverse();
    assert_eq!(r.graph, report(&files, &ScanPolicy::default()).graph);
}

#[test]
fn commonjs_static_dependencies_and_aliases() {
    let s = r#"const React = require('react');
 const {useState: state} = require("react");
 const {get} = require('./db');
 exports.fetch = get;
 function Page(ok){ if(ok) state(0); if(ok) React.useState(1); return <div/>; }
 module.exports.Page = Page;
 require('./db');
 function custom(require) { return require('./fake.js'); }
 require(dynamic);
 other.require('./fake.js');"#;
    let a = analyze(path("m.cjs"), s.as_bytes()).unwrap();
    assert_eq!(a.coverage.status, InputStatus::Complete);
    assert_eq!(a.imports.len(), 4);
    assert_eq!(a.exports.len(), 2);
    let r = report(
        &[
            ("m.cjs", s),
            ("db.js", "module.exports = {};"),
            ("fake.js", ""),
        ],
        &ScanPolicy::default(),
    );
    assert_eq!(r.graph.edges().len(), 1);
    assert_eq!(r.graph.edges()[0].sites.len(), 2);
    assert_eq!(r.graph.edges()[0].to, path("db.js"));
    assert_eq!(r.graph.external().len(), 2);
    assert_eq!(
        r.findings
            .iter()
            .filter(|f| f.rule.as_str() == "react.conditional-state")
            .count(),
        2
    );
}

#[test]
fn javascript_module_boundaries() {
    let s = "function custom(module, exports) { module.exports = foo; exports.bar = foo; } require('./foo'); const require = loader; import('./foo');";
    let a = analyze(path("m.js"), s.as_bytes()).unwrap();
    assert!(a.imports.is_empty() && a.exports.is_empty());
    let r = report(&[("m.js", s), ("foo.js", "")], &ScanPolicy::default());
    assert!(r.graph.edges().is_empty());
}

#[test]
fn javascript_duplicate_blocks_match_typescript() {
    let p = ScanPolicy {
        duplication: std::num::NonZeroU64::new(10),
        ..Default::default()
    };
    let a = "function f(x){ const result = work(x); return result + 1; }";
    let b = "function g(y){ const value = work(y); return value + 1; }";
    let copies = |src: &str| {
        report(&[("a.jsx", a), ("b.ts", src)], &p)
            .findings
            .iter()
            .filter(|f| f.rule.as_str() == "quality.duplication")
            .count()
    };
    assert!(copies(b) > 0);
    assert_eq!(copies(&b.replace("work", "read")), 0);
}

#[test]
fn generated_javascript_provides_context_and_diagnostics() {
    let code = "module.exports = function run(){ return 0; bad(); }";
    for (file, prefix) in [
        ("client.generated.mjs", ""),
        ("client.js", "// @generated\n"),
        ("client.jsx", "/* <auto-generated/> */\n"),
    ] {
        let src = format!("{prefix}{code}");
        let user = format!("import './{file}';");
        let r = report(&[(file, &src), ("user.ts", &user)], &ScanPolicy::default());
        assert!(r.coverage.is_complete());
        assert!(r.findings.is_empty(), "{file}");
        assert_eq!(r.graph.edges().len(), 1);
    }
    let normal = format!("const tag='@generated'; {code}");
    let r = report(&[("client.cjs", &normal)], &ScanPolicy::default());
    assert!(
        r.findings
            .iter()
            .any(|f| f.rule.as_str() == "quality.unreachable")
    );
    let bad = report(
        &[("client.generated.js", "function bad( {")],
        &ScanPolicy::default(),
    );
    assert!(!bad.coverage.is_complete());
}

#[test]
fn javascript_async_and_module_evidence() {
    let s = "const {readFileSync: read} = require('node:fs'); async function work(p){ return read(p); } async function skip(read){ return read('p'); }";
    let r = report(&[("m.cjs", s)], &ScanPolicy::default());
    assert_eq!(
        r.findings
            .iter()
            .filter(|f| f.rule.as_str() == "quality.blocking-async")
            .count(),
        1
    );
    let s = "const {useState} = require('react'); function Card(ok) { if (ok) useState(0); return <div/>; }";
    let r = report(&[("card.jsx", s)], &ScanPolicy::default());
    assert_eq!(
        r.findings
            .iter()
            .filter(|f| f.rule.as_str() == "react.conditional-state")
            .count(),
        1
    );
}
