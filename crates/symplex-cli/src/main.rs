//! Local and CI scans, baseline operations and version reporting.
mod inputs;
mod json;
mod outcome;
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
const USAGE: &str = "Usage: symplex --version | symplex scan ROOT [--include GLOB] [--exclude GLOB] [--max-bytes N] [--rule ID=VALUE] [--severity ID=LEVEL] [--forbid FROM=TO] [--format text|json] [--ci | --local] [--mode advisory|strict|regression|ratcheting] [--baseline PATH | --git REV | --write-baseline PATH]";

fn main() -> ExitCode {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    if args == ["--version"] {
        println!("symplex {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let prepared = match parse(&args) {
        Ok(prepared) => prepared,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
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
    let [command, root, flags @ ..] = args else {
        return Err("expected a command and scan root".into());
    };
    if command != "scan" || root.to_string_lossy().starts_with("--") {
        return Err("expected scan followed by a directory".into());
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
