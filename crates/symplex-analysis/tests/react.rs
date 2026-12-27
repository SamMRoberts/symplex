use symplex_analysis::{
    Analysis, BranchKind, HookEvidence, InputStatus, JsxKind, LogicalPath, Target, analyze,
};

const PROFILE: &str = include_str!("fixtures/profile.tsx");

fn scan(path: &str, source: &str) -> Analysis {
    analyze(LogicalPath::new(path).unwrap(), source.as_bytes()).unwrap()
}

#[test]
fn jsx_components_need_return_evidence_and_tags_keep_bindings() {
    let a = scan("profile.tsx", PROFILE);
    assert_eq!(a.coverage.status, InputStatus::Complete);
    let names: Vec<_> = a
        .components
        .iter()
        .map(|c| c.name.slice(PROFILE).unwrap())
        .collect();
    assert_eq!(names, ["Profile", "Page"]);
    let tags: Vec<_> = a
        .jsx
        .iter()
        .map(|j| j.name.slice(PROFILE).unwrap())
        .collect();
    assert_eq!(tags, ["div", "Card", "Unknown", "Profile"]);
    assert_eq!(a.jsx[0].kind, JsxKind::Intrinsic);
    assert_eq!(a.jsx[0].target, Target::Unknown);
    assert_eq!(a.jsx[1].kind, JsxKind::ComponentReference);
    assert_eq!(
        a.jsx[1].target,
        Target::Binding(a.imports[2].alias.unwrap())
    );
    assert_eq!(a.jsx[2].target, Target::Unknown);
    assert!(
        a.jsx[..3]
            .iter()
            .all(|j| j.component == Some(a.components[0].span))
    );
    assert_eq!(a.jsx[3].component, Some(a.components[1].span));
    assert_eq!(a.jsx[3].target, Target::Binding(a.components[0].name));
}

#[test]
fn hook_aliases_keep_import_and_branch_while_custom_calls_are_tentative() {
    let a = scan("profile.tsx", PROFILE);
    assert_eq!(a.calls.len(), 3);
    let state = &a.calls[0];
    assert_eq!(
        state.hook,
        Some(HookEvidence::ReactImport {
            binding: a.imports[0].alias.unwrap(),
            hook: a.imports[0].name.unwrap(),
        })
    );
    let branch = state.branch.unwrap();
    assert_eq!(branch.kind, BranchKind::Consequence);
    assert_eq!(branch.span.slice(PROFILE).unwrap(), "{ state(0); }");
    assert_eq!(a.calls[1].branch.unwrap().kind, BranchKind::Alternative);
    assert!(matches!(
        a.calls[1].hook,
        Some(HookEvidence::ReactImport { .. })
    ));
    assert_eq!(a.calls[2].hook, Some(HookEvidence::Tentative));
    assert_eq!(a.calls[2].branch, None);
}

#[test]
fn local_names_type_imports_and_other_modules_do_not_confirm_hooks() {
    let source = r#"
        import { useState as state } from 'react';
        import { useMemo } from 'other';
        import type { useEffect } from 'react';
        function read(state: Fn) { if (state()) useMemo(); useEffect(); user(); }
        function other() { const state = local; state(); }
        function nested({ state }: Props) { state(); }
    "#;
    for path in ["file.ts", "file.tsx"] {
        let a = scan(path, source);
        assert_eq!(a.coverage.status, InputStatus::Complete);
        assert_eq!(a.calls[0].branch, None);
        let hooks: Vec<_> = a.calls.iter().map(|c| c.hook).collect();
        let tentative = Some(HookEvidence::Tentative);
        assert_eq!(hooks, [None, tentative, tentative, None, None, None]);
    }
    let rust = scan("file.rs", "fn run() { useState(); }");
    assert_eq!(rust.calls[0].hook, None);
}

#[test]
fn namespace_hooks_reset_branches_in_callbacks_and_keep_short_circuit_evidence() {
    let source = r#"import * as R from 'react';
        function App() {
            if (ok) run(() => R.useEffect());
            ok && R.useState(1);
            return ok ? <R.Fragment /> : null;
        }
        function local(R: Other) { R.useState(2); }
    "#;
    let a = scan("app.tsx", source);
    assert_eq!(a.coverage.status, InputStatus::Complete);
    assert!(matches!(
        a.calls[1].hook,
        Some(HookEvidence::ReactImport { .. })
    ));
    assert_eq!(a.calls[1].branch, None);
    assert_eq!(a.calls[2].branch.unwrap().kind, BranchKind::ShortCircuit);
    assert!(matches!(
        a.calls[2].hook,
        Some(HookEvidence::ReactImport { .. })
    ));
    assert_eq!(a.calls[3].hook, Some(HookEvidence::Tentative));
    assert_eq!(
        a.jsx[0].target,
        Target::Binding(a.imports[0].local_name().unwrap())
    );
    assert_eq!(a.jsx[0].component, Some(a.components[0].span));
}

#[test]
fn damaged_and_nested_jsx_cannot_turn_an_outer_helper_into_a_component() {
    let source =
        "function Broken() { call(1; } function Helper() { const Child = () => <b/>; return 0; }";
    let a = scan("app.tsx", source);
    assert_eq!(a.coverage.status, InputStatus::Incomplete);
    assert_eq!(a.components.len(), 1);
    assert_eq!(a.components[0].name.slice(source).unwrap(), "Child");
    assert_eq!(a.jsx[0].component, Some(a.components[0].span));
}

#[test]
fn jsx_in_list_callbacks_keeps_the_outer_component_and_local_binding() {
    let source = "function List() { return <ul>{items.map(Card => <Card/>)}</ul>; }";
    let a = scan("list.tsx", source);
    assert_eq!(a.jsx.len(), 2);
    assert_eq!(a.jsx[1].component, Some(a.components[0].span));
    assert!(
        matches!(a.jsx[1].target,Target::Binding(name) if name.start()==source.find("Card =>").unwrap())
    );
}

#[test]
fn function_scoped_var_and_duplicate_imports_do_not_confirm_a_hook() {
    let source = "import { useState as state } from 'react'; function run() { if (ok) { var state = other; } state(); }";
    let a = scan("a.ts", source);
    assert_eq!(a.calls[0].hook, None);
    let ambiguous =
        "import { useState } from 'react'; import { useState } from 'other'; useState();";
    let b = scan("b.ts", ambiguous);
    assert!(matches!(&b.calls[0].callee.target,Target::Candidates(names) if names.len()==2));
    assert_eq!(b.calls[0].hook, Some(HookEvidence::Tentative));
}

#[test]
fn default_react_binding_is_restored_after_a_shadowing_block() {
    let source = r#"import React from "react";
        function App() {
            { const React = other; React.useState(); }
            React.useState();
            useFactory()();
            return <></>;
        }"#;
    let a = scan("app.tsx", source);
    assert_eq!(a.coverage.status, InputStatus::Complete);
    assert_eq!(a.components.len(), 1);
    assert!(a.jsx.is_empty());
    assert_eq!(a.calls[0].hook, Some(HookEvidence::Tentative));
    assert!(matches!(
        a.calls[1].hook,
        Some(HookEvidence::ReactImport { .. })
    ));
    assert_eq!(a.calls.iter().filter(|c| c.hook.is_some()).count(), 3);
}

#[test]
fn constructors_are_not_hook_calls() {
    let a = scan(
        "app.ts",
        "import { useState } from 'react'; new useState();",
    );
    assert_eq!(a.calls.len(), 1);
    assert_eq!(a.calls[0].hook, None);
}

#[test]
fn intrinsic_tags_do_not_reference_similarly_named_locals() {
    let source = "const div = 1; function View() { return <div>{div}</div>; }";
    let a = scan("view.tsx", source);
    let uses: Vec<_> = a
        .references
        .iter()
        .filter(|r| r.name.slice(source) == Ok("div"))
        .collect();
    assert_eq!(uses.len(), 1);
    assert_eq!(uses[0].name.start(), source.find("{div}").unwrap() + 1);
    assert_eq!(uses[0].target, Target::Binding(a.declarations[0].name));
}
