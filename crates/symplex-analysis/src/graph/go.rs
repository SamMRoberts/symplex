//! Go imports reference whole packages. Only the enclosing module is local.
use super::{
    DependencySite, Resolution, UnresolvedReason,
    project::{Roots, directory},
};
use crate::{DeclarationKind, InputCoverage, LogicalPath, ScanInput};
use UnresolvedReason::{Ambiguous, Missing, Unsupported};
use std::collections::BTreeMap;
use symplex_parser::SyntaxFacts;

#[derive(Default)]
pub(crate) struct Repository {
    modules: Roots<String>,
    packages: BTreeMap<String, BTreeMap<String, Vec<LogicalPath>>>,
    imports: BTreeMap<LogicalPath, Vec<(DependencySite, String)>>,
}

fn valid_path(path: &str) -> bool {
    path.len() <= 4096
        && path.split('/').all(|s| {
            !s.is_empty()
                && !matches!(s, "." | "..")
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._~+".contains(&b))
        })
}

fn module(bytes: &[u8]) -> Option<String> {
    let mut name = None;
    for line in str::from_utf8(bytes).ok()?.lines() {
        let mut words = line.split_whitespace();
        if words.next() != Some("module") {
            continue;
        }
        let raw = words.next()?;
        let path = raw
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(raw);
        if name.is_some() || !valid_path(path) || words.next().is_some_and(|s| !s.starts_with("//"))
        {
            return None;
        }
        name = Some(path.to_owned());
    }
    name
}

impl Repository {
    pub(crate) fn project(&mut self, path: &LogicalPath, input: ScanInput<'_>) -> InputCoverage {
        self.modules.project(path, input, module)
    }

    pub(super) fn observe(&mut self, path: &LogicalPath, text: &str, facts: &SyntaxFacts) {
        if !path.as_str().ends_with("_test.go")
            && let Some(pkg) = facts
                .declarations
                .iter()
                .find(|d| d.kind == DeclarationKind::Module)
        {
            let name = &text[pkg.name.start()..pkg.name.end()];
            self.packages
                .entry(directory(path.as_str()).to_owned())
                .or_default()
                .entry(name.to_owned())
                .or_default()
                .push(path.clone());
        }
        for import in &facts.imports {
            let site = DependencySite {
                span: import.source,
                owner: None,
            };
            let name = &text[site.span.start()..site.span.end()];
            self.imports
                .entry(path.clone())
                .or_default()
                .push((site, name.to_owned()));
        }
    }

    fn targets(&self, root: &str, name: &str) -> Result<&[LogicalPath], Resolution> {
        if !valid_path(name) {
            return Err(Resolution::Unresolved(Unsupported));
        }
        let Some(module) = self.modules.get(root) else {
            return Err(Resolution::External);
        };
        let module = module.as_ref().ok_or(Resolution::Unresolved(Unsupported))?;
        let dir = match name.strip_prefix(module) {
            Some("") => root.to_owned(),
            Some(s) if s.starts_with('/') => format!("{root}{}/", &s[1..]),
            _ => return Err(Resolution::External),
        };
        if self.modules.owner(&dir) != root {
            return Err(Resolution::Unresolved(Missing));
        }
        let names = self
            .packages
            .get(&dir)
            .ok_or(Resolution::Unresolved(Missing))?;
        let mut candidates = names.values();
        match (candidates.next(), candidates.next()) {
            (Some(files), None) => Ok(files),
            _ => Err(Resolution::Unresolved(Ambiguous)),
        }
    }

    pub(super) fn resolve(mut self) -> BTreeMap<LogicalPath, Vec<(DependencySite, Resolution)>> {
        // Bound expansion of repeated imports targeting many files.
        const MAX_PACKAGE_LINKS: usize = 250_000;
        let mut budget = MAX_PACKAGE_LINKS;
        let mut pending = BTreeMap::new();
        for (path, imports) in std::mem::take(&mut self.imports) {
            let root = self.modules.owner(path.as_str());
            let mut links = Vec::new();
            for (site, name) in imports {
                match self.targets(root, &name) {
                    Ok(files) if files.len() <= budget => {
                        budget -= files.len();
                        links.extend(
                            files
                                .iter()
                                .map(|file| (site, Resolution::Internal(file.clone()))),
                        );
                    }
                    Ok(_) => links.push((site, Resolution::Unresolved(Unsupported))),
                    Err(result) => links.push((site, result)),
                }
            }
            pending.insert(path, links);
        }
        pending
    }
}
