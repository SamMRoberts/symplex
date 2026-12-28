//! Static Python imports. Only paths supplied by the caller participate.
use super::{DependencySite, Paths, Resolution, UnresolvedReason};
use crate::{
    Diagnostic, DiagnosticCode, Import, ImportKind, InputCoverage, InputStatus, LogicalPath,
    ScanInput,
};
use UnresolvedReason::{Ambiguous, Missing, Unsupported};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct Projects {
    // Keys are directory prefixes including the final slash. None marks invalid metadata.
    roots: BTreeMap<String, Option<Vec<String>>>,
}

fn directory(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..=i])
}

fn source_root(raw: &str) -> Option<String> {
    let root = raw.strip_prefix("./").unwrap_or(raw).trim_end_matches('/');
    if raw.len() > 4096
        || raw.starts_with('/')
        || root.contains(['\\', ':', '*', '?'])
        || root.split('/').any(|p| p == "..")
    {
        return None;
    }
    Some(if matches!(root, "" | ".") {
        String::new()
    } else {
        format!("{root}/")
    })
}

fn read_roots(bytes: &[u8]) -> Option<Vec<String>> {
    let doc = std::str::from_utf8(bytes)
        .ok()?
        .parse::<toml::Table>()
        .ok()?;
    let tool = doc.get("tool").and_then(|v| v.get("setuptools"));
    let mut roots = BTreeSet::new();
    if let Some(map) = tool.and_then(|v| v.get("package-dir")) {
        roots.insert(source_root(map.get("")?.as_str()?)?);
    }
    if let Some(list) = tool
        .and_then(|v| v.get("packages"))
        .and_then(|v| v.get("find"))
        .and_then(|v| v.get("where"))
    {
        for v in list.as_array()? {
            roots.insert(source_root(v.as_str()?)?);
        }
    }
    if roots.is_empty() {
        roots.extend([String::new(), "src/".into()]);
    }
    (roots.len() <= 64).then(|| roots.into_iter().collect())
}

impl Projects {
    pub(crate) fn project(&mut self, path: &LogicalPath, input: ScanInput<'_>) -> InputCoverage {
        let mut record = InputCoverage {
            path: path.clone(),
            status: InputStatus::Complete,
            diagnostics: vec![],
        };
        let key = directory(path.as_str()).to_owned();
        let code = match input {
            ScanInput::Source(bytes) => {
                if let Some(roots) = read_roots(bytes) {
                    self.roots.insert(key, Some(roots));
                    return record;
                }
                DiagnosticCode::UnexpectedSyntax
            }
            ScanInput::Excluded => {
                record.status = InputStatus::Excluded;
                return record;
            }
            ScanInput::Unreadable => DiagnosticCode::Unreadable,
            ScanInput::TooLarge => DiagnosticCode::TooLarge,
        };
        self.roots.insert(key, None);
        record.status = InputStatus::Failed;
        record.diagnostics.push(Diagnostic { code, span: None });
        record
    }

    fn owner<'a>(&self, path: &'a str) -> &'a str {
        let mut dir = directory(path);
        while !dir.is_empty() && !self.roots.contains_key(dir) {
            dir = directory(&dir[..dir.len() - 1]);
        }
        dir
    }

    pub(super) fn references(
        &self,
        paths: &Paths<'_>,
        path: &LogicalPath,
        text: &str,
        imports: &[Import],
    ) -> Vec<(DependencySite, Resolution)> {
        let project = self.owner(path.as_str());
        let defaults = [String::new(), "src/".to_string()];
        let roots = match self.roots.get(project) {
            None => Some(defaults.as_slice()),
            Some(roots) => roots.as_deref(),
        };
        let resolver = Resolver {
            projects: self,
            paths,
            project,
            source: path.as_str(),
        };
        let mut links = Vec::new();
        for i in imports {
            let module = text[i.source.start()..i.source.end()]
                .split_whitespace()
                .collect::<String>();
            let member = i
                .name
                .filter(|_| i.kind == ImportKind::Named)
                .map(|s| &text[s.start()..s.end()]);
            let result = roots
                .ok_or(Unsupported)
                .and_then(|r| resolver.lookup(r, &module, member));
            if matches!(&result, Ok(Resolution::Internal(p)) if p==path) {
                continue;
            }
            links.push((
                DependencySite {
                    span: i.span,
                    owner: i.caller,
                },
                result.unwrap_or_else(Resolution::Unresolved),
            ));
        }
        links
    }
}

struct Resolver<'a> {
    projects: &'a Projects,
    paths: &'a Paths<'a>,
    project: &'a str,
    source: &'a str,
}

impl Resolver<'_> {
    fn lookup(
        &self,
        roots: &[String],
        module: &str,
        member: Option<&str>,
    ) -> Result<Resolution, UnresolvedReason> {
        let name = module.trim_start_matches('.');
        let level = module.len() - name.len();
        let relative;
        let bases = if level == 0 {
            roots
        } else {
            relative = [self.relative_base(roots, level)?];
            &relative
        };
        let stem = name.replace('.', "/");
        if let Some(item) = member {
            let sub = if stem.is_empty() {
                item.to_owned()
            } else {
                format!("{stem}/{item}")
            };
            if let Some(target) = self.candidate(bases, &sub)? {
                return Ok(Resolution::Internal(target));
            }
        }
        if let Some(target) = self.candidate(bases, &stem)? {
            return Ok(Resolution::Internal(target));
        }
        if level == 0 && standard_library(name) {
            return Ok(Resolution::External);
        }
        Err(Missing)
    }

    fn relative_base(&self, roots: &[String], level: usize) -> Result<String, UnresolvedReason> {
        let mut dir = directory(&self.source[self.project.len()..]);
        let root = roots
            .iter()
            .filter(|r| dir.starts_with(r.as_str()))
            .max_by_key(|r| r.len())
            .ok_or(Unsupported)?;
        for _ in 1..level {
            if dir == root {
                return Err(Unsupported);
            }
            dir = directory(&dir[..dir.len() - 1]);
        }
        if dir == root {
            return Err(Unsupported);
        }
        Ok(dir.to_owned())
    }

    fn candidate(
        &self,
        roots: &[String],
        stem: &str,
    ) -> Result<Option<LogicalPath>, UnresolvedReason> {
        let mut result = None;
        for base in roots {
            let prefix = format!("{}{base}{stem}", self.project);
            let prefix = prefix.trim_end_matches('/');
            for module in [prefix.to_string(), format!("{prefix}/__init__")] {
                let Some(p) = self
                    .paths
                    .get(&format!("{module}.py"))
                    .or_else(|| self.paths.get(&format!("{module}.pyi")))
                else {
                    continue;
                };
                if self.projects.owner(p.as_str()) != self.project {
                    continue;
                }
                if result.replace(p.clone()).is_some() {
                    return Err(Ambiguous);
                }
            }
        }
        Ok(result)
    }
}

fn standard_library(module: &str) -> bool {
    matches!(
        module.split('.').next(),
        Some(
            "__future__"
                | "abc"
                | "asyncio"
                | "collections"
                | "contextlib"
                | "dataclasses"
                | "datetime"
                | "enum"
                | "functools"
                | "io"
                | "itertools"
                | "json"
                | "logging"
                | "math"
                | "os"
                | "pathlib"
                | "re"
                | "sys"
                | "time"
                | "typing"
                | "unittest"
                | "subprocess"
                | "threading"
                | "uuid"
                | "random"
                | "csv"
                | "socket"
                | "string"
                | "tempfile"
                | "shutil"
                | "warnings"
                | "types"
        )
    )
}
