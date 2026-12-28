use symplex_analysis::*;
fn path(s: &str) -> LogicalPath {
    LogicalPath::new(s).unwrap()
}
fn report(inputs: &[(&str, &str)], policy: &ScanPolicy) -> Report {
    scan(
        inputs
            .iter()
            .map(|(p, s)| (path(p), ScanInput::Source(s.as_bytes()))),
        policy,
    )
    .unwrap()
}

#[test]
fn python_symbols_and_metrics() {
    let text = "from .helpers import run as go\nclass Café:\n    @classmethod\n    async def load(cls, a: bool, /, *, b=True):\n        if a and b:\n            if a:\n                return await go(a)\n        return cls.make()\n";
    let m = analyze_with_metrics(path("pkg/main.py"), text.as_bytes()).unwrap();
    let a = &m.analysis;
    assert_eq!(a.coverage.status, InputStatus::Complete);
    assert_eq!(
        a.declarations
            .iter()
            .map(|d| d.name.slice(text).unwrap())
            .collect::<Vec<_>>(),
        ["Café", "load"]
    );
    assert_eq!(a.declarations[1].kind, DeclarationKind::Method);
    assert_eq!(a.declarations[1].scope, Some(a.declarations[0].span));
    assert_eq!(a.imports[0].source.slice(text).unwrap(), ".helpers");
    assert_eq!(
        a.calls[0].callee.target,
        Target::Binding(a.imports[0].alias.unwrap())
    );
    assert_eq!(a.calls[1].kind, CallKind::Member);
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
}

#[test]
fn python_callable_boundaries_and_recovery() {
    let metric = |s: &str| analyze_with_metrics(path("a.py"), s.as_bytes()).unwrap();
    let m = metric(
        "def outer(xs):\n    def inner(y): return 1 if y else 0\n    f = lambda n: n or 0\n    return [inner(x) for x in xs if f(x)]\n",
    );
    assert_eq!(
        m.metrics
            .callables
            .iter()
            .map(|c| c.cyclomatic)
            .collect::<Vec<_>>(),
        [3, 2, 2]
    );
    let m = metric(
        "def f(x):\n    match x:\n        case 1: return 1\n        case y if y: return 2\n        case _: return 0\n",
    );
    assert_eq!(m.metrics.callables[0].cyclomatic, 4);
    let m = metric("def broken():\n    x = )\ndef ok():\n    return 3\n");
    assert_eq!(m.analysis.coverage.status, InputStatus::Incomplete);
    assert!(m.analysis.declarations.iter().any(|d| {
        d.name
            .slice("def broken():\n    x = )\ndef ok():\n    return 3\n")
            == Ok("ok")
    }));
    assert_eq!(
        analyze(path("bad.py"), &[255]).unwrap().coverage.status,
        InputStatus::Failed
    );
    assert!(analyze(path("demo.ipynb"), b"").is_err());
}

#[test]
fn python_packages_and_projects() {
    let mut files = [
        (
            "one/pyproject.toml",
            "[tool.setuptools.package-dir]\n\"\" = \"lib\"",
        ),
        (
            "one/lib/pkg/main.py",
            "from . import other\nfrom pkg.model import A as B\nimport os, api\nimport pkg.support as s\n",
        ),
        ("one/lib/pkg/other.py", "from .main import run\n"),
        ("one/lib/pkg/model.py", "class A: pass"),
        ("one/lib/pkg/support/__init__.py", ""),
        ("one/lib/api.pyi", "def f(): ..."),
        ("two/pyproject.toml", "[project]\nname='other'"),
        ("two/src/pkg/model.py", "class A: pass"),
    ];
    let policy = ScanPolicy::default();
    let r = report(&files, &policy);
    assert!(r.coverage.is_complete());
    assert_eq!(r.graph.coverage().inputs().len(), 6);
    assert_eq!(r.graph.edges().len(), 5);
    assert_eq!(r.graph.external().len(), 1);
    assert_eq!(r.graph.metrics().cycles.len(), 1);
    assert_eq!(
        r.findings
            .iter()
            .filter(|f| f.rule.as_str() == "architecture.cycle")
            .count(),
        2
    );
    files.reverse();
    assert_eq!(r.graph, report(&files, &policy).graph);
}

#[test]
fn python_uncertain_modules_and_invalid_metadata() {
    let mut inputs = vec![
        ("src/a.py", "import b\nfrom .. import other\n"),
        ("src/b.py", ""),
        ("b.py", ""),
        ("other.py", ""),
    ];
    let r = report(&inputs, &ScanPolicy::default());
    assert!(r.graph.edges().is_empty());
    assert_eq!(r.graph.unresolved().len(), 2);
    inputs.push(("pyproject.toml", "[project"));
    let r = report(&inputs, &ScanPolicy::default());
    assert!(!r.coverage.is_complete());
    assert!(r.graph.edges().is_empty());
}

#[test]
fn python_module_preference_and_namespace() {
    let g = report(
        &[
            (
                "src/a.py",
                "import lib\nfrom util import x\nimport missing\n",
            ),
            ("src/lib.py", ""),
            ("src/lib.pyi", ""),
            ("src/util/x.py", ""),
        ],
        &ScanPolicy::default(),
    )
    .graph;
    assert_eq!(
        g.edges().iter().map(|e| e.to.as_str()).collect::<Vec<_>>(),
        ["src/lib.py", "src/util/x.py"]
    );
    assert_eq!(g.unresolved().len(), 1);
}

fn hits(s: &str, id: &str) -> usize {
    let mut p = ScanPolicy::default();
    if let Some(rule) = builtin_rule(id)
        && let RuleSettingMut::Toggle(t) = rule.setting_mut(&mut p)
    {
        *t = true;
    }
    let r = report(&[("m.py", s)], &p);
    assert!(r.coverage.is_complete(), "{id} {:?}", r.diagnostics);
    r.findings.iter().filter(|f| f.rule.as_str() == id).count()
}

#[test]
fn python_idioms() {
    for (id, yes, no) in [
        (
            "assert-tuple",
            "assert (ok, 'failed')",
            "assert ok, 'failed'",
        ),
        ("literal-identity", "ok = x is not 42", "ok = x is not None"),
        (
            "raise-not-implemented",
            "raise NotImplemented",
            "raise NotImplementedError()",
        ),
        (
            "bare-except",
            "try: f()\nexcept: pass",
            "try: f()\nexcept ValueError: pass",
        ),
        (
            "mutable-default",
            "def f(v: list=[]): return v",
            "def f(v=None): return v",
        ),
        (
            "singleton-comparison",
            "if x == None: pass",
            "if x is None: pass",
        ),
        ("print-call", "print(1)", "def f(print): print(1)"),
        (
            "call-default",
            "def f(t=now()): return t",
            "def f(t=now): return t",
        ),
    ] {
        let id = format!("python.{id}");
        assert_eq!(hits(yes, &id), 1, "{id}");
        assert_eq!(hits(no, &id), 0, "{id}");
    }
}

#[test]
fn python_shared_rules() {
    for (id, yes, no) in [
        (
            "empty-handler",
            "try: f()\nexcept OSError: pass",
            "try: f()\nexcept OSError: raise",
        ),
        (
            "blocking-async",
            "import time as t\nasync def f(): t.sleep(1)",
            "import time as t\ndef f(): t.sleep(1)",
        ),
        (
            "blocking-async",
            "from time import sleep as wait\nasync def f(): wait(1)",
            "from asyncio import sleep\nasync def f(): await sleep(1)",
        ),
        (
            "hardcoded-credentials",
            "password = 'fixtureValue912'",
            "name = 'fixtureValue912'",
        ),
        (
            "unreachable",
            "def f():\n    raise ValueError()\n    work()",
            "def f(x):\n    if x: raise ValueError()\n    work()",
        ),
        (
            "potentially-unused",
            "def f():\n    temp = 42",
            "def f():\n    temp = 42\n    return temp",
        ),
        ("self-assignment", "def f(x): x = x", "def f(x): x = 2"),
        ("global-mutable-state", "CACHE = {}", "CACHE = ()"),
        (
            "catch-all",
            "try: f()\nexcept Exception: log()",
            "try: f()\nexcept OSError: log()",
        ),
        (
            "unbounded-recursion",
            "def f(): return f()",
            "def f(x): return x and f(x)",
        ),
    ] {
        let id = format!("quality.{id}");
        assert_eq!(hits(yes, &id), 1, "{id}");
        assert_eq!(hits(no, &id), 0, "{id}");
    }
}

#[test]
fn python_generated_and_stub_context() {
    let src = "import other\ndef f(x=[]):\n    assert (x, 1)\n";
    for (name, marker) in [
        ("m.pyi", ""),
        ("m_pb2.py", ""),
        ("m.py", "# Code generated by tool. DO NOT EDIT.\n"),
    ] {
        let s = format!("{marker}{src}");
        let r = report(&[(name, &s), ("other.py", "")], &ScanPolicy::default());
        assert!(r.findings.is_empty(), "{name}");
        assert_eq!(r.graph.edges().len(), 1);
    }
    let r = report(
        &[(
            "m.py",
            "s = '# Generated by tool. DO NOT EDIT.'\nassert (s, 1)",
        )],
        &ScanPolicy::default(),
    );
    assert_eq!(r.findings.len(), 1);
}

#[test]
fn python_duplicate_blocks() {
    let p = ScanPolicy {
        duplication: std::num::NonZeroU64::new(8),
        ..Default::default()
    };
    let a = "def f(x):\n    result = work(x)\n    return result + 1\n";
    let b = "def g(y):\n    value = work(y)\n    return value + 1\n";
    let copies = |other: &str| {
        report(&[("first.py", a), (other, b)], &p)
            .findings
            .iter()
            .filter(|f| f.rule.as_str() == "quality.duplication")
            .count()
    };
    assert!(copies("second.py") > 0);
    assert_eq!(copies("second.pyi"), 0);
}

#[test]
fn python_fields_assignments_and_limits() {
    let src = "from __future__ import annotations\nCOUNT = 5\nclass A:\n    def __init__(self: A, value):\n        self.x = value\n        self.y = value\n        self.x = 3\n    def one(self): return self.x\n    def two(self): return self.y\n";
    let m = analyze_with_metrics(path("m.py"), src.as_bytes()).unwrap();
    assert_eq!(m.metrics.callables[0].parameters, 1);
    assert_eq!(
        m.analysis.imports[0].source.slice(src).unwrap(),
        "__future__"
    );
    assert!(
        m.analysis
            .declarations
            .iter()
            .any(|d| d.kind == DeclarationKind::Variable && d.name.slice(src) == Ok("COUNT"))
    );
    let p = ScanPolicy {
        local: RuleOptions {
            instance_fields: Some(1),
            public_members: Some(1),
            ..Default::default()
        },
        ..Default::default()
    };
    let r = report(&[("m.py", src)], &p);
    assert_eq!(r.graph.external().len(), 1);
    for id in ["quality.instance-fields", "quality.public-members"] {
        assert_eq!(
            r.findings.iter().filter(|f| f.rule.as_str() == id).count(),
            1,
            "{id}"
        );
    }
    let m = analyze_with_metrics(path("m.py"), b"a=1\nb=2\n")
        .unwrap()
        .metrics
        .file
        .unwrap();
    assert_eq!(
        (
            m.halstead.operators,
            m.halstead.operands,
            m.halstead.distinct_operators,
            m.halstead.distinct_operands
        ),
        (2, 4, 1, 4)
    );
    assert!(m.maintainability_index.is_ok());
}

#[test]
fn python_confidence_and_recovery() {
    for (s, id, n) in [
        ("x={'a':1,\"a\":2}", "quality.duplicate-key", 1),
        ("x={'1':1,1:2}", "quality.duplicate-key", 0),
        ("x={f'{v}':1,f'{v}':2}", "quality.duplicate-key", 0),
        ("def f(a=list()): return a", "python.mutable-default", 1),
        ("def f(a=list()): return a", "python.call-default", 0),
        (
            "def f(NotImplemented): raise NotImplemented",
            "python.raise-not-implemented",
            0,
        ),
        (
            "def f():\n    try: run()\n    finally: return 0",
            "quality.return-in-finally",
            1,
        ),
        (
            "import time\nasync def f(time): time.sleep(1)",
            "quality.blocking-async",
            0,
        ),
        (
            "def f(x):\n    if x: return 1\n    elif x == 2: return 2\n    else: return 0",
            "quality.unnecessary-else",
            0,
        ),
        (
            "def f():\n    x = 1\n    x = 2\n    return x",
            "quality.overwritten-assignment",
            1,
        ),
    ] {
        assert_eq!(hits(s, id), n, "{id}")
    }
    let r = report(
        &[(
            "m.py",
            "def bad(x=[]):\n    x = )\ndef good(y={}): return y\n",
        )],
        &ScanPolicy::default(),
    );
    assert!(!r.coverage.is_complete());
    assert_eq!(
        r.findings
            .iter()
            .filter(|f| f.rule.as_str() == "python.mutable-default")
            .count(),
        1
    );
}

#[test]
fn python_missing_suites_prevent_clean_coverage() {
    for source in [
        "def unfinished():\n",
        "if True:\n    # todo\n",
        "class C:\n",
    ] {
        let r = report(&[("empty.py", source)], &ScanPolicy::default());
        assert!(!r.coverage.is_complete());
        assert!(!r.coverage.inputs()[0].diagnostics.is_empty());
    }
    assert!(
        report(&[("m.py", "def ok(): pass\n")], &ScanPolicy::default())
            .coverage
            .is_complete()
    );
}

#[test]
fn python_root_and_rule_isolation() {
    let src = "import model\n";
    let r = report(
        &[
            ("lib/api.py", src),
            ("model.py", ""),
            (
                "lib/pyproject.toml",
                "[tool.setuptools.package-dir]\n''='../'",
            ),
        ],
        &ScanPolicy::default(),
    );
    assert!(!r.coverage.is_complete());
    assert!(r.graph.edges().is_empty());
    let r = report(
        &[("m.py", "def f(x=[]):\n    assert (x, 'a')\n    print(x)\n")],
        &ScanPolicy::default(),
    );
    assert_eq!(
        r.findings
            .iter()
            .map(|f| f.rule.as_str())
            .collect::<Vec<_>>(),
        ["python.mutable-default", "python.assert-tuple"]
    );
    assert_eq!(r.findings[0].severity, Severity::Info);
    assert_eq!(r.findings[1].severity, Severity::Warning);
}
