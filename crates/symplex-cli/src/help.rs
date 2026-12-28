//! Help is available before discovery, even when the project cannot be read.
use crate::style::{Style, Tone};
use std::io::{self, Write};

const EXAMPLES: &str = "  symplex scan . --local
  symplex scan . --mode strict --rule quality.parameters=4
  symplex scan . --ci --git HEAD";

const OPTIONS: &[(&str, &str)] = &[
    (
        "Files",
        "  JavaScript includes .js, .jsx, .mjs and .cjs.
  TypeScript includes .ts and .tsx.
  --include GLOB       Select matching files, e.g. '**/*.rs'
  --exclude GLOB       Skip matching files or directories
  --max-bytes N        1 to 16777216 bytes per file
                       Default 1048576 (1 MiB)",
    ),
    (
        "Rules",
        "  --complexity-only    Check only cyclomatic and cognitive
                       complexity (default limits 10 and 15)
  --rule ID=VALUE      Set a limit or switch a check on/off
  --severity ID=LEVEL  Set info or warning for a rule
  --forbid FROM=TO     Block imports between relative paths",
    ),
    (
        "Anti-patterns",
        "  Standard warnings
    quality.physical-lines=50    quality.nesting=3
    quality.logical-operators=3  architecture.cycle=on
    quality.unreachable=on       quality.self-assignment=on
    quality.duplicate-key=on
    quality.redundant-conditional=on
    quality.return-in-finally=on quality.throw-in-finally=on
  Standard reviews
    quality.potentially-unused=on  quality.empty-handler=on
    quality.global-mutable-state=on
    quality.empty-branch=on    quality.unused-parameter=on
    quality.blocking-async=on
    quality.hardcoded-credentials=on
    quality.unbounded-recursion=on
  Optional reviews (use on for these defaults)
    quality.god-class=20,50    Methods and complexity
    quality.magic-values=3     Minimum uses per file
    quality.duplication=50     Minimum tokens per copy
    quality.returns=5          Explicit returns per function
    quality.cases=10           Cases per switch or match
    quality.instance-fields=10 Fields per class or struct
    quality.public-members=20  Members per class or module
    quality.loop-nesting=3     Loop depth per function
  Optional switches (enable with ID=on)
    quality.boolean-flag       quality.unnecessary-else
    quality.nested-ternary     quality.shadowing
    quality.overwritten-assignment
    quality.catch-all       quality.exception-control-flow
    quality.busy-wait          quality.loop-string-concat
    rust.forced-unwrap
  Go warnings
    go.defer-time-since=on     go.negative-channel-size=on
    go.negative-slice-bound=on
  Go reviews
    go.defer-in-loop=on        go.dot-import=on
    go.sleep-duration=on
  Optional Go reviews
    go.panic-call              go.print-call
  Python warnings
    python.assert-tuple=on     python.literal-identity=on
    python.raise-not-implemented=on
  Python reviews
    python.bare-except=on      python.mutable-default=on
    python.singleton-comparison=on
  Optional Python reviews
    python.call-default        python.print-call
  C# warnings
    csharp.rethrow=on          csharp.return-disposed=on
    csharp.null-dereference=on
  C# reviews
    csharp.async-void=on       csharp.shared-lock=on
    csharp.broken-null-chain=on
  Optional C# reviews
    csharp.missing-disposal    csharp.http-client-loop
  Set a rule to off to disable it. Promote a review
  with --severity ID=warning after enabling the rule.
  If settings change, review a fresh --write-baseline
  snapshot or compare both revisions with --git.",
    ),
    (
        "Quality gates",
        "  --local              Use local defaults (advisory)
  --ci                 Use CI defaults (ratcheting)
  --mode MODE          Choose how warnings affect the gate

    advisory           Report without blocking
    strict             Block all qualifying warnings
    regression         Block new qualifying warnings
    ratcheting         Also block worsening warnings",
    ),
    (
        "Baselines",
        "  --git REV              Compare with a local Git revision
  --baseline PATH        Compare with a reviewed snapshot
  --write-baseline PATH  Save a snapshot and skip the gate

  Choose one source. Regression and ratcheting need one.
  Snapshot paths are relative to the scan directory.",
    ),
    (
        "Output",
        "  --format text|json   Use text (default) or JSON
  symplex scan --help  Show this guide",
    ),
];

pub fn show(scan: bool) -> io::Result<()> {
    let style = Style::detect(io::stdout());
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "{}  ·  Rust, Go, JavaScript, TypeScript, C# and Python",
        style.label(Tone::Info, "Symplex")
    )?;
    writeln!(
        out,
        "\n{}\n  symplex scan <directory> [options]",
        style.label(Tone::Heading, "Usage")
    )?;
    if scan {
        writeln!(out, "\nOverride CI detection with --local or --ci.")?;
        writeln!(
            out,
            "Repeat --include, --exclude, --rule, --severity or --forbid."
        )?;
        for (title, body) in OPTIONS {
            writeln!(out, "\n{}\n{body}", style.label(Tone::Heading, title))?;
        }
    } else {
        writeln!(
            out,
            "  symplex scan --help    Explore scan options and gates"
        )?;
        writeln!(out, "  symplex --version      Print the installed version")?;
        writeln!(out, "  symplex --help         Show this guide")?;
    }
    writeln!(
        out,
        "\n{}\n{EXAMPLES}",
        style.label(Tone::Heading, "Examples")
    )
}

pub fn usage_error(message: &str, args: &[std::ffi::OsString]) {
    let error = Style::detect(io::stderr()).label(Tone::Error, "ERROR");
    eprintln!("{error}  {message}");
    if args.first().is_some_and(|arg| arg == "scan") {
        if args
            .get(1)
            .is_none_or(|root| root.to_string_lossy().starts_with("--"))
        {
            eprintln!("  To scan the current directory, run symplex scan .");
        }
        eprintln!("  For scan options, run symplex scan --help");
    } else {
        eprintln!("  Try symplex scan . or symplex --version");
        eprintln!("  For commands, run symplex --help");
    }
}
