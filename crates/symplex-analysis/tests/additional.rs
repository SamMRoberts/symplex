use symplex_analysis::*;

fn hits(file: &str, text: &str, id: &str, max: Option<u64>) -> Vec<Finding> {
    let mut policy = ScanPolicy::default();
    if let Some(rule) = builtin_rule(id) {
        match rule.setting_mut(&mut policy) {
            RuleSettingMut::Toggle(enabled) => *enabled = true,
            RuleSettingMut::Maximum(limit) => *limit = max,
            _ => panic!("unexpected setting"),
        }
    }
    let path = LogicalPath::new(file).unwrap();
    let result = check(path.clone(), text.as_bytes(), &policy.local).unwrap();
    let repo = scan([(path, ScanInput::Source(text.as_bytes()))], &policy).unwrap();
    let found: Vec<_> = result
        .findings
        .into_iter()
        .filter(|f| f.rule.as_str() == id)
        .collect();
    assert_eq!(
        repo.findings
            .iter()
            .filter(|f| f.rule.as_str() == id)
            .count(),
        found.len()
    );
    found
}

fn one(file: &str, text: &str, id: &str, site: &str) {
    let found = hits(file, text, id, None);
    assert_eq!(found.len(), 1, "{id} in {file}: {found:?}");
    assert_eq!(found[0].primary.span.slice(text).unwrap(), site, "{id}");
    let policy = ScanPolicy::default();
    let mut off = policy.clone();
    let RuleSettingMut::Toggle(on) = builtin_rule(id).unwrap().setting_mut(&mut off) else {
        panic!()
    };
    *on = false;
    assert!(
        !check(LogicalPath::new(file).unwrap(), text.as_bytes(), &off.local)
            .unwrap()
            .findings
            .iter()
            .any(|f| f.rule.as_str() == id)
    );
}

#[test]
fn local_self_assignment() {
    one(
        "a.ts",
        "function f(x:number){ x = x; x = y; obj.x=obj.x; z=z; }",
        "quality.self-assignment",
        "x = x",
    );
    one(
        "a.rs",
        "fn f(){let mut x = 3; x=x; x=x+1; a.x=a.x;}",
        "quality.self-assignment",
        "x=x",
    );
    assert!(
        hits(
            "a.ts",
            "function bad(){x=;}",
            "quality.self-assignment",
            None
        )
        .is_empty()
    );
}

const MEASUREMENTS: &[(&str, &str, &str, u64)] = &[
    (
        "a.ts",
        "function f(){if(x)return; return; run(()=>{return;});}",
        "quality.returns",
        2,
    ),
    (
        "a.rs",
        "fn f(){ if x {return;} let g=||{return;}; return; }",
        "quality.returns",
        2,
    ),
    (
        "a.ts",
        "function f(){switch(x){case 1:break;case 2:break;default:break;}}",
        "quality.cases",
        2,
    ),
    (
        "a.rs",
        "fn f(){ match x {1|2=>a(), _=>b()} }",
        "quality.cases",
        2,
    ),
    (
        "a.ts",
        "class A{a=1; static b=2; private c=3; m(){} }",
        "quality.instance-fields",
        2,
    ),
    (
        "a.rs",
        "struct A {a:i32, pub b:i32}",
        "quality.instance-fields",
        2,
    ),
    (
        "a.ts",
        "class C {a=1; private b=2; protected c=3; d(){} }",
        "quality.public-members",
        2,
    ),
    (
        "a.rs",
        "mod a {pub fn one(){} pub fn two(){} fn hidden(){}}",
        "quality.public-members",
        2,
    ),
    (
        "a.rs",
        "fn f(){loop{if ok {while x {run();}}}}",
        "quality.loop-nesting",
        2,
    ),
    (
        "a.ts",
        "function f(){for(;;){while(ok){ run(()=>{for(;;)break;}); }}}",
        "quality.loop-nesting",
        2,
    ),
];

#[test]
fn measured_maxima() {
    for &(file, source, id, value) in MEASUREMENTS {
        let h = hits(file, source, id, Some(value - 1));
        assert_eq!(h.len(), 1, "{id} in {file}");
        assert_eq!(
            h[0].evidence,
            Evidence::Measured {
                value,
                limit: value - 1,
                direction: Direction::Maximum
            }
        );
        for limit in [None, Some(value), Some(value + 1)] {
            assert!(hits(file, source, id, limit).is_empty())
        }
        assert!(!hits(file, source, id, Some(0)).is_empty());
    }
}

#[test]
fn conditional_structure() {
    one(
        "a.ts",
        "function f(flag:boolean, other:boolean){if(flag)go(); use(other);}",
        "quality.boolean-flag",
        "flag",
    );
    one(
        "a.rs",
        "fn f(flag:bool){ if !flag { go() } }",
        "quality.boolean-flag",
        "flag",
    );
    one(
        "a.tsx",
        "function f(){if(a){ /* todo */ }else{work()} }",
        "quality.empty-branch",
        "{ /* todo */ }",
    );
    one(
        "a.rs",
        "fn f(){ if x {run(1);} else {run(2);} if y { go(); } else {go();/*x*/} }",
        "quality.redundant-conditional",
        "if y { go(); } else {go();/*x*/}",
    );
    one(
        "a.ts",
        "function f(){ if(a){if(b)return;}else{go()} if(c){throw err;}else{run()} }",
        "quality.unnecessary-else",
        "else{run()}",
    );
    one(
        "a.tsx",
        "const x=a? (b?c:d):e; const y=a?()=>b?c:d:e;",
        "quality.nested-ternary",
        "b?c:d",
    );
}

#[test]
fn data_flow() {
    one(
        "a.rs",
        "fn f(){let x=1; let x=x+1; if x>0 {let x=2;use_it(x);} }",
        "quality.shadowing",
        "x",
    );
    one(
        "a.ts",
        "function f(x:number){ {let x=1;useIt(x)} }",
        "quality.shadowing",
        "x",
    );
    one(
        "a.tsx",
        "function Card(dead:string, name:string, id:string,_skip:number){run(()=>id);return <div>{name}</div>}",
        "quality.unused-parameter",
        "dead",
    );
    one(
        "a.rs",
        r#"fn f(lost:i32,x:i32,_unused:i32){println!("{x}");}"#,
        "quality.unused-parameter",
        "lost",
    );
    one(
        "a.ts",
        "function f(){let x=1; x=2; useIt(x); x=3; if(test) x=4; x=x+1;}",
        "quality.overwritten-assignment",
        "x=1",
    );
    one(
        "a.ts",
        "const obj={a:1,'a':2, [b]:3, get c(){return 1}, set c(v){}};",
        "quality.duplicate-key",
        "'a'",
    );
    one(
        "a.rs",
        r#"fn f(){let m=std::collections::HashMap::from([("a",1),("a",2)]);}"#,
        "quality.duplicate-key",
        r#""a""#,
    );
}

#[test]
fn exceptions() {
    one(
        "a.ts",
        "try{}catch{} try{}catch(e){throw e} try{}catch(e){log(e)}",
        "quality.catch-all",
        "catch(e){log(e)}",
    );
    one(
        "a.ts",
        "try{if(done)throw 'stop'}catch(e){if(e==='stop')stop()} try{throw new Error()}catch(e){log(e)}",
        "quality.exception-control-flow",
        "throw 'stop'",
    );
    one(
        "a.ts",
        "function f(){try{}finally{run(()=>{return;});return 3;}}",
        "quality.return-in-finally",
        "return 3;",
    );
    one(
        "a.ts",
        "try{}finally{try{throw 1;}catch{} throw err;}",
        "quality.throw-in-finally",
        "throw err;",
    );
    let src = r#"fn f(){a.unwrap(); a.unwrap_err(); a.expect("x"); a.expect_err("x"); b.unwrap_or(0); b.expect();} #[test] fn test(){a.expect("x");}"#;
    assert_eq!(hits("a.rs", src, "rust.forced-unwrap", None).len(), 3);
}

#[test]
fn credentials() {
    one(
        "a.ts",
        "const password='synthetic_marker_123'; const token=env.TOKEN; const secret='placeholder';",
        "quality.hardcoded-credentials",
        "password",
    );
    one(
        "a.rs",
        r#"fn f(){client.bearer_auth("synthetic_marker_123");}"#,
        "quality.hardcoded-credentials",
        "bearer_auth",
    );
}

#[test]
fn performance() {
    one(
        "a.ts",
        "function f(){while(!ready){} for(let i=0;i<4;i++){} while(x){wait();}}",
        "quality.busy-wait",
        "while(!ready){}",
    );
    one(
        "a.rs",
        "async fn f(){std::thread::sleep(t); tokio::time::sleep(t).await;} fn sync(){std::thread::sleep(t);}",
        "quality.blocking-async",
        "std::thread::sleep(t)",
    );
    one(
        "a.ts",
        "import {readFileSync as read} from 'node:fs'; async function f(){read(p);readFileSync(p)} async function g(read:Fn){read(p)}",
        "quality.blocking-async",
        "read(p)",
    );
    one(
        "a.ts",
        "function f(){let s='';let n=0;for(const x of xs){s+=x;n+=x;}s+='x';}",
        "quality.loop-string-concat",
        "s+=x",
    );
    one(
        "a.rs",
        "fn f(){f();} fn g(){if done{return;}g();} fn h(){other();}",
        "quality.unbounded-recursion",
        "f()",
    );
    one(
        "a.ts",
        "function f(){return f()} function g(x:number){return x?g(x-1):0}",
        "quality.unbounded-recursion",
        "f()",
    );
}

const NEGATIVE_CASES: &[(&str, &str, &str)] = &[
    (
        "a.ts",
        "function f(x:number){return 1; f(x);}",
        "quality.unbounded-recursion",
    ),
    (
        "a.ts",
        "function f(){try{work()}catch(e){ if (e instanceof Error) recover(e); else throw e; }}",
        "quality.catch-all",
    ),
    (
        "a.ts",
        "function f(){try{throw 's'}catch(e){log(e==='s')}}",
        "quality.exception-control-flow",
    ),
    (
        "a.ts",
        "function f(x:number){let y=x; y=y+1; y=read(y)}",
        "quality.overwritten-assignment",
    ),
    (
        "a.ts",
        "function f(){let x=0; x+=x; x*=x;}",
        "quality.self-assignment",
    ),
    (
        "a.ts",
        "function f(flag:boolean){if(check(flag)) act()}",
        "quality.boolean-flag",
    ),
    (
        "a.ts",
        "function f(){let x=0; if(ok) {var x=2;}}",
        "quality.shadowing",
    ),
    (
        "a.ts",
        "function f(){while(ok){let s=''; s+='x';}}",
        "quality.loop-string-concat",
    ),
    ("a.ts", "while (false) {}", "quality.busy-wait"),
    (
        "a.ts",
        "function f(x:string){if(x)return 1; else return 2;}",
        "quality.redundant-conditional",
    ),
    (
        "a.ts",
        "function f(){try{}finally{run(()=>{throw err})}}",
        "quality.throw-in-finally",
    ),
    (
        "a.ts",
        "const password='${SECRET}'; const apiKey=env.KEY;",
        "quality.hardcoded-credentials",
    ),
    (
        "a.rs",
        "fn f(){let y=if ok{return;}else{1};}",
        "quality.unnecessary-else",
    ),
    ("a.rs", "fn f(){let x=1; let x=x+1;}", "quality.shadowing"),
    (
        "a.rs",
        "fn bad(a:i32) {if a { broken(; } }",
        "quality.unused-parameter",
    ),
    (
        "a.rs",
        "fn f(){a.expect(); a.unwrap_or_else(f); a.expect_err(1,2);}",
        "rust.forced-unwrap",
    ),
    ("a.ts", "const x={a:1,[a]:2};", "quality.duplicate-key"),
];

#[test]
fn conservative_boundaries() {
    for &(file, text, id) in NEGATIVE_CASES {
        assert!(hits(file, text, id, None).is_empty(), "{id} in {file}");
    }
}

#[test]
fn async_import_chains_and_loop_boundaries() {
    one(
        "a.ts",
        "import fs from 'node:fs'; async function f(){fs.readFileSync(p).toString(); run(()=>fs.readFileSync(p));}",
        "quality.blocking-async",
        "fs.readFileSync(p)",
    );
    one(
        "a.rs",
        "use std::thread::sleep as delay; async fn a(){ delay(t); }",
        "quality.blocking-async",
        "delay(t)",
    );
    one(
        "a.rs",
        "fn f(){let mut s=String::new(); for x in xs {s+=x;}}",
        "quality.loop-string-concat",
        "s+=x",
    );
    one(
        "a.rs",
        "fn f(){while !ready {continue;} loop{std::thread::yield_now();}}",
        "quality.busy-wait",
        "while !ready {continue;}",
    );
    one(
        "a.rs",
        "fn f(){let mut n=1; n=2; use_it(n);}",
        "quality.overwritten-assignment",
        "let mut n=1;",
    );
}

#[test]
fn direct_flag_references_only() {
    one(
        "a.ts",
        "function f(a:boolean,b:boolean){if(a && ready)foo(); if(check(b))bar();}",
        "quality.boolean-flag",
        "a",
    );
}

#[test]
fn additional_default_severities_match_the_catalog() {
    let policy = ScanPolicy::default();
    let mut defaults = vec![];
    for rule in builtin_rules() {
        if rule.setting(&policy) == RuleSetting::Toggle(true) {
            defaults.push((rule.id().as_str(), rule.metadata().severity));
        }
    }
    for id in [
        "self-assignment",
        "duplicate-key",
        "redundant-conditional",
        "return-in-finally",
        "throw-in-finally",
    ] {
        assert!(defaults.contains(&(format!("quality.{id}").as_str(), Severity::Warning)));
    }
    for id in [
        "hardcoded-credentials",
        "unused-parameter",
        "blocking-async",
        "empty-branch",
        "unbounded-recursion",
    ] {
        assert!(defaults.contains(&(format!("quality.{id}").as_str(), Severity::Info)));
    }
}

#[test]
fn constructor_parameter_properties_and_visible_surface() {
    let source = "class C { constructor(public a: string, private b: number, readonly c: string){} private d=0; static e=1; }";
    for (id, maximum) in [
        ("quality.instance-fields", 4),
        ("quality.public-members", 3),
    ] {
        assert_eq!(hits("a.ts", source, id, Some(maximum - 1)).len(), 1);
        assert!(hits("a.ts", source, id, Some(maximum)).is_empty());
    }
    assert!(hits("a.ts", source, "quality.unused-parameter", None).is_empty());
    let module = "export const a=1,b=2; export function f(){} export * from './other';";
    let h = hits("a.ts", module, "quality.public-members", Some(2));
    assert_eq!(h.len(), 1);
    assert!(hits("a.ts", module, "quality.public-members", Some(3)).is_empty());
}

#[test]
fn matching_uses_are_not_reclassified_as_unused() {
    for (file, src) in [
        ("a.tsx", "function View(Panel:Widget){return <Panel/>}"),
        ("a.rs", "fn f(x:u32){let _y=|| x+1;}"),
        ("a.ts", "function f(x:string){return {x}}"),
    ] {
        assert!(
            hits(file, src, "quality.unused-parameter", None).is_empty(),
            "{file}"
        );
    }
}

#[test]
fn additional_checks_do_not_depend_on_input_order() {
    let a = LogicalPath::new("a.ts").unwrap();
    let b = LogicalPath::new("b.rs").unwrap();
    let mut inputs = [
        (a, ScanInput::Source(b"export function f(x:number){x=x;}")),
        (b, ScanInput::Source(b"pub fn g(){g();}")),
    ];
    let policy = ScanPolicy::default();
    let first = scan(inputs.clone(), &policy).unwrap();
    assert_eq!(first.findings.len(), 2);
    inputs.reverse();
    assert_eq!(scan(inputs, &policy).unwrap(), first);
}

#[test]
fn rust_map_keys_require_a_known_map() {
    let source = "struct HashMap; fn f(){let m=HashMap::from([(1,2),(1,3)]);}";
    assert!(hits("a.rs", source, "quality.duplicate-key", None).is_empty());
    one(
        "a.rs",
        "use std::collections::HashMap; fn f(){let m=HashMap::from([(1,2),(1,3)]);}",
        "quality.duplicate-key",
        "1",
    );
}

#[test]
fn explicit_conditions_inside_loops() {
    one(
        "a.rs",
        "fn run(flag:bool){while flag {work();}}",
        "quality.boolean-flag",
        "flag",
    );
    one(
        "a.ts",
        "function f(ok:boolean){while(ok){work();}}",
        "quality.boolean-flag",
        "ok",
    );
}

#[test]
fn standalone_assignment_facts_ignore_compound_writes() {
    one(
        "a.ts",
        "function f(){let x=0; x+=x; x=x;}",
        "quality.self-assignment",
        "x=x",
    );
    one(
        "a.rs",
        "fn f(){let mut x=0; x+=x; x=x;}",
        "quality.self-assignment",
        "x=x",
    );
}

#[test]
fn var_has_function_scope_and_ternaries_preserve_values() {
    one(
        "a.ts",
        "function f(){var x=2; x=x; obj.x=obj.x;}",
        "quality.self-assignment",
        "x=x",
    );
    one(
        "a.tsx",
        "const a=flag ? run(1) : run(2); const b=flag ? run(3) : run(3);",
        "quality.redundant-conditional",
        "flag ? run(3) : run(3)",
    );
    one(
        "a.ts",
        "function f(){try{run()}catch(e){return null}} function g(){try{run()}catch(e){return Promise.reject(e)}}",
        "quality.catch-all",
        "catch(e){return null}",
    );
    one(
        "a.ts",
        "function f(){for(;;){} while(ready){break;}}",
        "quality.busy-wait",
        "for(;;){}",
    );
}

#[test]
fn shared_secret_sites_are_redacted_and_named_by_binding() {
    let mut p = ScanPolicy::default();
    p.local.potentially_unused = false;
    let make = |source: &str| {
        scan(
            [(
                LogicalPath::new("a.ts").unwrap(),
                ScanInput::Source(source.as_bytes()),
            )],
            &p,
        )
        .unwrap()
    };
    let before = make("const api_key='synthetic_secret_first';");
    let after = make("const api_key='synthetic_secret_second';");
    assert_eq!(before.findings.len(), 1);
    assert_eq!(
        before.findings[0].fingerprint,
        after.findings[0].fingerprint
    );
    assert!(!format!("{:?}", before.findings).contains("synthetic_secret"));
}
