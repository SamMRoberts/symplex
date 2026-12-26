//! Command-line entry point. Only version reporting is available in the scaffold.

use std::{env, process::ExitCode};

const USAGE_ERROR: u8 = 2;

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    if args.next().as_deref() == Some("--version".as_ref()) && args.next().is_none() {
        println!("symplex {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    eprintln!("Scanning is unavailable in this build. Usage: symplex --version");
    ExitCode::from(USAGE_ERROR)
}
