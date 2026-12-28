use symplex_analysis::{
    CheckedAnalysis, Confidence, Evidence, InputStatus, LogicalPath, RuleId, RuleOptions, Severity,
    check,
};

fn scan(path: &str, source: &str, mut options: RuleOptions) -> CheckedAnalysis {
    // Exercise the original syntax checks independently from AP3–AP6.
    options.unused_parameter = false;
    options.potentially_unused = false;
    options.global_mutable_state = false;
    options.empty_handler = false;
    options.unreachable = false;
    check(LogicalPath::new(path).unwrap(), source.as_bytes(), &options).unwrap()
}

#[test]
fn unwrap_is_a_review_of_a_written_empty_method_call_only() {
    let source = r#"
        fn load() {
            let note = "x.unwrap()";
            let _ = x.unwrap;
            unwrap(); X::unwrap(); x.unwrap_or(1); x.unwrap(1);
            // ignored.unwrap()
            read().unwrap(/* intentionally empty */);
        }
        #[test]
        fn example() { x.unwrap(); }
    "#;
    let result = scan("src/lib.rs", source, RuleOptions::default());
    assert_eq!(
        result.measured.analysis.coverage.status,
        InputStatus::Complete
    );
    assert_eq!(result.findings.len(), 1);
    let f = &result.findings[0];
    assert_eq!(f.rule, RuleId::Unwrap);
    assert_eq!(f.confidence, Confidence::Review);
    assert_eq!(f.severity, Severity::Info);
    assert_eq!(f.owner, Some(result.measured.analysis.declarations[0].span));
    assert_eq!(f.primary.path.as_str(), "src/lib.rs");
    assert_eq!(
        f.primary.span.slice(source).unwrap(),
        "read().unwrap(/* intentionally empty */)"
    );
    let Evidence::Method { receiver } = f.evidence else {
        panic!()
    };
    assert_eq!(receiver.slice(source).unwrap(), "read()");
    assert!(f.message.contains(".unwrap()") && f.message.contains("unknown"));
    assert!(!f.message.contains("panic"));
    assert!(
        scan(
            "lib.rs",
            source,
            RuleOptions {
                unwrap: false,
                ..Default::default()
            }
        )
        .findings
        .is_empty()
    );
    assert!(
        scan("a.ts", "x.unwrap()", RuleOptions::default())
            .findings
            .is_empty()
    );
}

#[test]
fn rust_test_context_is_inherited_and_ends_at_the_next_item() {
    let source = r#"
        #[cfg( test )]
        mod checks { fn helper() { x.unwrap(); } }
        #[tokio::test]
        // stacked attributes
        #[ignore]
        async fn example() { run(|| x.unwrap()); }
        mod more { #![cfg(test)] fn helper() { x.unwrap(); } }
        #[cfg(not(test))]
        fn production() { y.unwrap(); }
    "#;
    let result = scan("a.rs", source, RuleOptions::default());
    assert_eq!(
        result.measured.analysis.coverage.status,
        InputStatus::Complete
    );
    assert_eq!(result.findings.len(), 1);
    assert_eq!(
        result.findings[0].primary.span.slice(source).unwrap(),
        "y.unwrap()"
    );
    assert!(
        scan(
            "a.rs",
            "#![cfg(test)] fn helper(){ x.unwrap(); }",
            RuleOptions::default()
        )
        .findings
        .is_empty()
    );
}

#[test]
fn damaged_rust_calls_do_not_hide_reliable_neighbors() {
    let source = "fn bad(){ x.unwrap(; } fn ok(){ y.unwrap(); }";
    let result = scan("a.rs", source, RuleOptions::default());
    assert_eq!(
        result.measured.analysis.coverage.status,
        InputStatus::Incomplete
    );
    assert_eq!(result.findings.len(), 1);
    assert_eq!(
        result.findings[0].primary.span.slice(source).unwrap(),
        "y.unwrap()"
    );
}

#[test]
fn explicit_any_matches_only_type_tokens_in_annotations_in_both_dialects() {
    let source = r#"// café
        const object = { any: "any" };
        function infer(any) { return object.any; }
        function f(x: any, y: "any"): Array<any> { return [x]; }
        interface Options { any: string; data?: any[]; }
        const other: unknown = object.any;
    "#;
    let starts = [
        source.find("any, y").unwrap(),
        source.find("any>").unwrap(),
        source.find("any[]").unwrap(),
    ];
    for file in ["a.ts", "a.tsx"] {
        let result = scan(file, source, RuleOptions::default());
        assert_eq!(
            result.measured.analysis.coverage.status,
            InputStatus::Complete
        );
        assert_eq!(result.findings.len(), 3);
        for (f, start) in result.findings.iter().zip(starts) {
            assert_eq!(f.rule, RuleId::ExplicitAny);
            assert_eq!(f.confidence, Confidence::High);
            assert_eq!(f.primary.path.as_str(), file);
            assert_eq!(f.primary.span.start(), start);
            assert_eq!(f.primary.span.slice(source).unwrap(), "any");
            let Evidence::Annotation { span } = f.evidence else {
                panic!()
            };
            assert!(span.start() < start && span.end() >= start + 3);
        }
        assert!(
            scan(
                file,
                source,
                RuleOptions {
                    explicit_any: false,
                    ..Default::default()
                }
            )
            .findings
            .is_empty()
        );
        let partial = scan(
            file,
            "function broken(p: any){ oops(; } let good: any;",
            RuleOptions::default(),
        );
        assert_eq!(
            partial.measured.analysis.coverage.status,
            InputStatus::Incomplete
        );
        assert_eq!(partial.findings.len(), 1);
    }
}

#[test]
fn tsx_prop_annotations_keep_the_component_owner_and_skip_jsx_attributes() {
    let source = r#"const Card = ({ title }: { title: any }) => <p any="any">{title}</p>;"#;
    let result = scan("card.tsx", source, RuleOptions::default());
    assert_eq!(
        result.measured.analysis.coverage.status,
        InputStatus::Complete
    );
    assert_eq!(result.findings.len(), 1);
    let f = &result.findings[0];
    assert_eq!(f.owner, Some(result.measured.analysis.components[0].span));
    assert_eq!(f.rule, RuleId::ExplicitAny);
    assert_eq!(f.primary.span.start(), source.find("any").unwrap());
    let Evidence::Annotation { span } = f.evidence else {
        panic!()
    };
    assert_eq!(span.slice(source).unwrap(), ": any");
}

#[test]
fn only_conditional_imported_state_matches_including_aliases_and_namespaces() {
    use symplex_analysis::BranchKind::*;
    let source = r#"import React, { useState, useState as state, use, useEffect } from 'react';
        import * as R from 'react';
        function useExample() {
            useState(0);
            if (ok) { useState(1); use(value); useEffect(fn); } else state(2);
            ready && R.useState(3);
            const result = ok ? React.useState(4) : null;
            if (ready) run(() => state(5));
            { const useState = other; if (ok) useState(6); }
        }
        function shadow(state, R) { if (ok) { state(7); R.useState(8); } }
    "#;
    for path in ["a.ts", "a.tsx"] {
        let result = scan(path, source, RuleOptions::default());
        assert_eq!(
            result.measured.analysis.coverage.status,
            InputStatus::Complete
        );
        let expected = [
            ("useState(1)", "useState", Consequence),
            ("state(2)", "state", Alternative),
            ("R.useState(3)", "R", ShortCircuit),
            ("React.useState(4)", "React", Consequence),
        ];
        assert_eq!(result.findings.len(), expected.len());
        for (f, (call, alias, kind)) in result.findings.iter().zip(expected) {
            assert_eq!(f.rule, RuleId::ConditionalState);
            assert_eq!(f.primary.span.slice(source).unwrap(), call);
            assert_eq!(f.owner, Some(result.measured.analysis.declarations[0].span));
            let Evidence::Hook {
                binding,
                hook,
                branch,
            } = f.evidence
            else {
                panic!()
            };
            assert_eq!(hook.slice(source).unwrap(), "useState");
            assert_eq!(binding.slice(source).unwrap(), alias);
            assert_eq!(branch.kind, kind);
            assert!(branch.span.slice(source).unwrap().contains(call));
            assert!(f.message.contains("top level"));
        }
        assert!(result.rule_diagnostics.is_empty());
        let disabled = scan(
            path,
            source,
            RuleOptions {
                conditional_state: false,
                ..Default::default()
            },
        );
        assert!(disabled.findings.is_empty() && disabled.rule_diagnostics.is_empty());
    }
}

#[test]
fn jsx_component_retains_the_branch_and_permits_conditional_use() {
    let source = include_str!("fixtures/profile.tsx");
    let result = scan("profile.tsx", source, RuleOptions::default());
    assert_eq!(result.findings.len(), 1);
    let f = &result.findings[0];
    assert_eq!(f.owner, Some(result.measured.analysis.components[0].span));
    assert_eq!(f.primary.span.slice(source).unwrap(), "state(0)");
    let Evidence::Hook { branch, .. } = f.evidence else {
        panic!()
    };
    assert_eq!(branch.span.slice(source).unwrap(), "{ state(0); }");
}

#[test]
fn unconfirmed_state_binding_is_diagnostic_only_and_local_bindings_are_clear() {
    use symplex_analysis::RuleDiagnostic;
    for file in ["a.ts", "a.tsx"] {
        for imports in [
            "",
            "import { useState } from 'react'; import { useState } from 'other';",
        ] {
            let source = format!("{imports} function f() {{ if (x) useState(0); }}");
            let result = scan(file, &source, RuleOptions::default());
            assert!(result.findings.is_empty());
            assert_eq!(
                result.rule_diagnostics,
                [RuleDiagnostic::UnresolvedStateBinding {
                    call: result.measured.analysis.calls[0].span
                }]
            );
        }
        let source = "import { useState } from 'other'; if (x) useState(0);";
        let other = scan(file, source, RuleOptions::default());
        assert!(other.findings.is_empty() && other.rule_diagnostics.is_empty());
    }
}

#[test]
fn only_whole_production_placeholder_bodies_need_review() {
    let source = r#"
        /// Example: `fn example() { todo!() }`
        fn implemented() -> u8 { 1 }
        fn comment() { /* todo!() */ }
        fn literal() { let _ = "todo!()"; }
        fn partial() { log(); todo!(); }
        fn branch() { if x { todo!() } }
        fn other() { custom::todo!(); }
        fn error() { panic!("error"); }
        #[test]
        fn sample() { todo!() }
        #[cfg(test)]
        mod fixtures { fn helper() { unimplemented!(); } }
        fn missing() -> u8 { todo!() }
        impl Thing { fn load(&self) { /* later */ unimplemented!("load"); } }
        fn pending() { std::todo!(); }
    "#;
    let result = scan("a.rs", source, RuleOptions::default());
    assert_eq!(
        result.measured.analysis.coverage.status,
        InputStatus::Complete
    );
    let expected = [
        ("todo!()", "fn missing", "todo"),
        ("unimplemented!(\"load\")", "fn load", "unimplemented"),
        ("std::todo!()", "fn pending", "std::todo"),
    ];
    assert_eq!(result.findings.len(), expected.len());
    for (f, (body, owner, name)) in result.findings.iter().zip(expected) {
        assert_eq!(f.rule, RuleId::Placeholder);
        assert_eq!(f.confidence, Confidence::Review);
        assert_eq!(f.primary.span.slice(source).unwrap(), body);
        assert!(f.owner.unwrap().slice(source).unwrap().starts_with(owner));
        let Evidence::Placeholder { name: token } = f.evidence else {
            panic!()
        };
        assert_eq!(token.slice(source).unwrap(), name);
        assert_eq!(
            f.message,
            "Review this placeholder body. Implement the missing behavior or remove the unused function."
        );
    }
    let disabled = RuleOptions {
        placeholder: false,
        ..Default::default()
    };
    assert!(scan("a.rs", source, disabled).findings.is_empty());
}

#[test]
fn malformed_macros_preserve_neighboring_stub_evidence_and_diagnostics() {
    let source = "fn broken(){ todo!(; } fn next(){ todo!(); }";
    let result = scan("a.rs", source, RuleOptions::default());
    assert_eq!(
        result.measured.analysis.coverage.status,
        InputStatus::Incomplete
    );
    assert!(!result.measured.analysis.coverage.diagnostics.is_empty());
    assert_eq!(result.findings.len(), 1);
    assert_eq!(
        result.findings[0].primary.span.start(),
        source.rfind("todo!").unwrap()
    );
}

#[test]
fn test_only_statements_are_excluded_and_constant_initializers_have_owners() {
    let source = r#"
        const VALUE: i32 = item.unwrap();
        fn run() {
            #[cfg(test)]
            let check = other.unwrap();
            #[cfg(test)]
            mock.unwrap();
            live.unwrap();
        }
    "#;
    let result = scan("a.rs", source, RuleOptions::default());
    assert_eq!(
        result.measured.analysis.coverage.status,
        InputStatus::Complete
    );
    let calls: Vec<_> = result
        .findings
        .iter()
        .map(|f| f.primary.span.slice(source).unwrap())
        .collect();
    assert_eq!(calls, ["item.unwrap()", "live.unwrap()"]);
    assert_eq!(
        result.findings[0].owner,
        Some(result.measured.analysis.declarations[0].span)
    );
}

#[test]
fn mixed_checks_preserve_measurements_order_and_scope_across_scans() {
    use symplex_analysis::{Limits, analyze_with_metrics};
    let inputs = [
        (
            "a.tsx",
            "import {useState} from 'react'; function App(x: any){ if(x) useState(0); return <i/>; }",
        ),
        ("b.rs", "fn run(x: X){ x.unwrap(); } fn next(){ todo!() }"),
    ];
    let options = RuleOptions {
        limits: Limits {
            parameters: Some(0),
            ..Default::default()
        },
        ..Default::default()
    };
    let results = inputs.map(|(file, source)| scan(file, source, options));
    for ((file, source), result) in inputs.into_iter().zip(&results).rev() {
        assert_eq!(scan(file, source, options), *result);
        let measured =
            analyze_with_metrics(LogicalPath::new(file).unwrap(), source.as_bytes()).unwrap();
        assert_eq!(result.measured, measured);
        assert_eq!(result.findings.len(), 3);
        assert!(
            result
                .findings
                .windows(2)
                .all(|pair| pair[0].primary.span < pair[1].primary.span)
        );
    }
    assert!(scan("a.tsx", "", options).findings.is_empty());
}

#[test]
fn a_conditional_hook_without_a_caller_keeps_its_enclosing_declaration() {
    let source =
        "import { useState } from 'react'; const s = ok && useState(1); if (ok) useState(2);";
    let result = scan("a.ts", source, RuleOptions::default());
    assert_eq!(result.findings.len(), 2);
    assert_eq!(
        result.findings[0].owner,
        Some(result.measured.analysis.declarations[0].span)
    );
    assert_eq!(result.findings[1].owner, None);
}
