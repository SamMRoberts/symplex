//! Local and CI scans, baseline operations and version reporting.
mod diagnostic;
mod help;
mod inputs;
mod json;
mod outcome;
mod style;
mod text;

use inputs::{Format, Prepared};
use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};
use symplex_analysis::GateStatus;

const USAGE_ERROR: u8 = 2;
const SCAN_ERROR: u8 = 3;

fn main() -> ExitCode {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    if args == ["--version"] {
        println!("symplex {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if args == ["--help"] || args == ["scan", "--help"] {
        return match help::show(args.len() == 2) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("Cannot display help: {error}");
                ExitCode::from(SCAN_ERROR)
            }
        };
    }
    let prepared = match parse(&args) {
        Ok(prepared) => prepared,
        Err(e) => {
            help::usage_error(&e, &args);
            return ExitCode::from(USAGE_ERROR);
        }
    };
    match run(&prepared) {
        Ok(status) => status,
        Err(e) => {
            eprintln!("Cannot complete scan: {e}");
            ExitCode::from(SCAN_ERROR)
        }
    }
}

fn parse(args: &[OsString]) -> Result<Prepared, String> {
    let [command, rest @ ..] = args else {
        return Err("Missing command".into());
    };
    if command != "scan" {
        return Err("Expected scan, --help or --version".into());
    }
    let [root, flags @ ..] = rest else {
        return Err("Missing scan directory".into());
    };
    if root.to_string_lossy().starts_with("--") {
        return Err("Missing scan directory before the options".into());
    }
    let flags = flags
        .iter()
        .map(|s| s.to_str())
        .collect::<Option<Vec<_>>>()
        .ok_or("scan options must be UTF-8")?;
    inputs::prepare(Path::new(root), &flags)
}

fn run(prepared: &Prepared) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let mut report = inputs::analyze(&prepared.inputs, &prepared.settings)?;
    let outcome = outcome::Outcome::run(prepared, &mut report);
    let mut out = io::BufWriter::new(io::stdout().lock());
    match prepared.settings.format {
        Format::Text => text::render(&report, prepared, &outcome, &mut out, io::stderr().lock())?,
        Format::Json => json::render(&report, &prepared.settings, &outcome, &mut out)?,
    }
    out.flush()?;
    Ok(
        if outcome.error.is_some() || (report.summary.analyzed == 0 && report.summary.failed > 0) {
            ExitCode::from(SCAN_ERROR)
        } else if report.gate == GateStatus::Fail {
            ExitCode::from(1)
        } else {
            ExitCode::SUCCESS
        },
    )
}
