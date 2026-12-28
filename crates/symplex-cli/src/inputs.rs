mod config;
pub(crate) mod git;
#[cfg(not(unix))]
mod portable;
pub(crate) mod snapshot;
#[cfg(unix)]
mod unix;
#[cfg(not(unix))]
use portable::Directory;
#[cfg(unix)]
use unix::Directory;

pub(crate) use config::{Format, Settings, Source};
use std::{
    collections::BTreeMap,
    io::{self, Read},
    path::Path,
};
use symplex_analysis::{Language, LogicalPath};

const CONFIG: &str = "symplex.json";
const CONFIG_LIMIT: u64 = 64 * 1024;
const MAX_ENTRIES: usize = 50_000;
const MAX_DEPTH: usize = 64;
const MAX_TOTAL: u64 = 64 * 1024 * 1024;
const IGNORED: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    ".venv",
    "venv",
    "site-packages",
    "__pycache__",
    ".tox",
    ".nox",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    "target",
    "dist",
    "build",
    "coverage",
    ".next",
    "out",
];

enum Kind {
    File,
    Directory,
    Other,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Input {
    Source(Vec<u8>),
    Excluded,
    TooLarge,
    Unreadable,
}

pub(crate) struct Prepared {
    pub root: std::path::PathBuf,
    pub settings: Settings,
    pub inputs: BTreeMap<LogicalPath, Input>,
}

pub(crate) fn prepare(root: &Path, args: &[&str]) -> Result<Prepared, String> {
    // A trailing slash or "/." would make the link an intermediate component
    // and bypass the final-component no-follow check.
    let root: std::path::PathBuf = root.components().collect();
    let dir = Directory::root(&root)
        .map_err(|e| format!("cannot open scan root as a non-link directory: {e}"))?;
    let config = load_config(&dir)?;
    let settings = Settings::parse(config.as_deref(), args)?;
    let mut walk = Walk {
        settings: &settings,
        inputs: BTreeMap::new(),
        remaining: MAX_TOTAL,
        entries: 0,
    };
    walk.visit(&dir, "", 0)?;
    let inputs = walk.inputs;
    Ok(Prepared {
        root,
        settings,
        inputs,
    })
}

fn load_config(dir: &Directory) -> Result<Option<Vec<u8>>, String> {
    match dir.kind(CONFIG) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot inspect {CONFIG}: {e}")),
        Ok(Kind::File) => (),
        _ => {
            return Err(format!(
                "{CONFIG} must be a regular file, not a link or directory"
            ));
        }
    }
    read(dir, CONFIG, CONFIG_LIMIT)
        .map_err(|e| format!("cannot read {CONFIG}: {e}"))?
        .map(Some)
        .ok_or_else(|| format!("{CONFIG} exceeds {CONFIG_LIMIT} bytes"))
}

fn read(dir: &Directory, name: &str, limit: u64) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    dir.file(name)?.take(limit + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= limit).then_some(bytes))
}

struct Walk<'a> {
    settings: &'a Settings,
    inputs: BTreeMap<LogicalPath, Input>,
    remaining: u64,
    entries: usize,
}

impl Walk<'_> {
    fn visit(&mut self, dir: &Directory, prefix: &str, depth: usize) -> Result<(), String> {
        let mut names = Vec::new();
        let entries = match dir.entries() {
            Ok(entries) => entries,
            Err(e) if depth == 0 => return Err(format!("cannot list scan root: {e}")),
            Err(_) => {
                self.inputs.insert(logical(prefix)?, Input::Unreadable);
                return Ok(());
            }
        };
        for entry in entries {
            self.entries += 1;
            if self.entries > MAX_ENTRIES {
                return Err(format!(
                    "discovery exceeds {MAX_ENTRIES} entries, narrow the scan root"
                ));
            }
            let name = entry.map_err(|e| format!("cannot list {prefix:?} as UTF-8 paths: {e}"))?;
            names.push(name);
        }
        names.sort_unstable();
        for name in names {
            let path = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let path = logical(&path)?;
            if let Some(input) = self.visit_entry(dir, &name, path.as_str(), depth)? {
                self.inputs.insert(path, input);
            }
        }
        Ok(())
    }

    fn visit_entry(
        &mut self,
        dir: &Directory,
        name: &str,
        path: &str,
        depth: usize,
    ) -> Result<Option<Input>, String> {
        if IGNORED.contains(&name) || self.settings.excluded(path) {
            return Ok(Some(Input::Excluded));
        }
        let input = match dir.kind(name) {
            Ok(Kind::Directory) if depth >= MAX_DEPTH => {
                return Err(format!(
                    "discovery exceeds depth {MAX_DEPTH} at {path:?}, narrow the scan root"
                ));
            }
            Ok(Kind::Directory) => match dir.child(name) {
                Ok(child) => {
                    self.visit(&child, path, depth + 1)?;
                    return Ok(None);
                }
                Err(_) => Input::Unreadable,
            },
            Ok(Kind::File) if selected_source(path, self.settings) => self.source(dir, name),
            Ok(_) => Input::Excluded,
            Err(_) => Input::Unreadable,
        };
        Ok(Some(input))
    }

    fn source(&mut self, dir: &Directory, name: &str) -> Input {
        match read(dir, name, self.settings.max_bytes.min(self.remaining)) {
            Err(_) => Input::Unreadable,
            Ok(None) => Input::TooLarge,
            Ok(Some(bytes)) => {
                self.remaining -= bytes.len() as u64;
                Input::Source(bytes)
            }
        }
    }
}

fn selected_source(path: &str, settings: &Settings) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name {
        "go.mod" => !vendored(path),
        "pyproject.toml" => true,
        _ if name.ends_with(".csproj") => !dotnet_output(path),
        _ => match Language::from_path(path) {
            None => false,
            Some(Language::CSharp) if dotnet_output(path) => false,
            Some(Language::Go) if vendored(path) => false,
            Some(_) => settings.included(path),
        },
    }
}

fn vendored(path: &str) -> bool {
    path.split('/').any(|part| part == "vendor")
}

fn dotnet_output(path: &str) -> bool {
    path.split('/').any(|part| matches!(part, "bin" | "obj"))
}

fn go_module(path: &str) -> bool {
    path.rsplit('/').next() == Some("go.mod")
}

fn python_project(path: &str) -> bool {
    path.rsplit('/').next() == Some("pyproject.toml")
}

fn selected_language(inputs: &BTreeMap<LogicalPath, Input>, languages: &[Language]) -> bool {
    inputs.iter().any(|(path, input)| {
        !matches!(input, Input::Excluded)
            && Language::from_path(path.as_str()).is_some_and(|lang| languages.contains(&lang))
    })
}

fn logical(path: &str) -> Result<LogicalPath, String> {
    LogicalPath::new(path).map_err(|e| format!("invalid scan path {path:?}: {e}"))
}

#[cfg(test)]
#[path = "inputs_test.rs"]
mod tests;

pub(crate) fn analyze(
    inputs: &BTreeMap<LogicalPath, Input>,
    settings: &Settings,
) -> Result<symplex_analysis::Report, symplex_analysis::DuplicateInput> {
    use symplex_analysis::{ScanInput, scan};
    let projects = selected_language(inputs, &[Language::CSharp]);
    let go = selected_language(inputs, &[Language::Go]);
    let python = selected_language(inputs, &[Language::Python]);
    let sources = inputs
        .iter()
        .filter(|(path, _)| go || !go_module(path.as_str()))
        .filter(|(path, _)| python || !python_project(path.as_str()))
        .filter(|(path, _)| projects || !path.as_str().ends_with(".csproj"))
        .map(|(path, input)| {
            let input = match input {
                Input::Source(bytes) => ScanInput::Source(bytes),
                Input::Excluded => ScanInput::Excluded,
                Input::TooLarge => ScanInput::TooLarge,
                Input::Unreadable => ScanInput::Unreadable,
            };
            (path.clone(), input)
        });
    scan(sources, &settings.policy)
}
