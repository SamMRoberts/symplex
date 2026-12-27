//! Read-only Git plumbing with no inherited repository overrides, pager or lazy fetch.
use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(30);

pub(super) fn run(root: &Path, args: &[&str], input: &[u8], limit: u64) -> io::Result<Vec<u8>> {
    let mut child = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "--no-pager",
            "--no-replace-objects",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.warnAmbiguousRefs=true",
        ])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().expect("piped Git stdin");
    let stdout = child.stdout.take().expect("piped Git stdout");
    let stderr = child.stderr.take().expect("piped Git stderr");
    thread::scope(|scope| {
        let send = scope.spawn(move || stdin.write_all(input));
        let read = scope.spawn(move || bounded(stdout, limit));
        // Even a successful rev-parse can warn about ambiguous names.
        let errors = scope.spawn(move || bounded(stderr, 0));
        if let Err(error) = wait(&mut child) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        send.join()
            .map_err(|_| io::Error::other("Git input failed"))??;
        errors
            .join()
            .map_err(|_| io::Error::other("Git diagnostic failed"))??;
        read.join()
            .map_err(|_| io::Error::other("Git output failed"))?
    })
}

fn bounded(pipe: impl Read, limit: u64) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    pipe.take(limit + 1).read_to_end(&mut data)?;
    if data.len() as u64 > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(data)
}

fn wait(child: &mut Child) -> io::Result<()> {
    let start = Instant::now();
    while start.elapsed() < TIMEOUT {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(io::Error::other("Git failed"))
            };
        }
        thread::sleep(Duration::from_millis(5));
    }
    Err(io::ErrorKind::TimedOut.into())
}
