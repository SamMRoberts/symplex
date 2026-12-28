use std::collections::{BTreeMap, BTreeSet};

use symplex_parser::{SyntaxFacts, Token};

use super::{DependencySite, LogicalPath, UnresolvedReason};
use crate::{DeclarationKind, SpanError};
use UnresolvedReason::{Ambiguous, Missing, Unsupported};

mod rust;

pub(super) enum Resolution {
    Internal(LogicalPath),
    External,
    Unresolved(UnresolvedReason),
}

pub(super) struct Paths<'a>(BTreeMap<&'a str, &'a LogicalPath>);

impl<'a> Paths<'a> {
    pub(super) fn new(paths: impl Iterator<Item = &'a LogicalPath>) -> Self {
        Self(paths.map(|path| (path.as_str(), path)).collect())
    }

    pub(super) fn get(&self, key: &str) -> Option<&LogicalPath> {
        self.0.get(key).copied()
    }

    fn unique(&self, candidates: &[String]) -> Resolution {
        let mut matches = candidates.iter().filter_map(|key| self.0.get(key.as_str()));
        match (matches.next(), matches.next()) {
            (None, _) => Resolution::Unresolved(Missing),
            (Some(path), None) => Resolution::Internal((*path).clone()),
            _ => Resolution::Unresolved(Ambiguous),
        }
    }
}

pub(super) fn references(
    paths: &Paths<'_>,
    path: &LogicalPath,
    text: &str,
    facts: &SyntaxFacts,
    tokens: &[Token],
    blocked: &mut BTreeSet<String>,
) -> Result<Vec<(DependencySite, Resolution)>, SpanError> {
    // Several specifiers in one statement share the same source span.
    let mut sources = BTreeMap::new();
    for import in &facts.imports {
        sources.insert(import.source, import.caller);
    }
    for export in &facts.exports {
        if let Some(source) = export.source {
            sources.insert(source, export.caller);
        }
    }
    let mut observed = Vec::new();
    if path.as_str().ends_with(".rs") {
        let modules = rust::Modules::new(paths, path.as_str(), text, tokens);
        let declarations: Vec<_> = facts
            .declarations
            .iter()
            .filter(|d| d.kind == DeclarationKind::Module)
            .copied()
            .collect();
        for item in &declarations {
            let Some(target) = modules.declaration(item, blocked)? else {
                continue;
            };
            let site = DependencySite {
                span: item.name,
                owner: item.scope,
            };
            observed.push((site, target));
        }
        let mut module_at = crate::bindings::enclosing(&declarations);
        for (span, caller) in sources {
            let module = module_at(span.start());
            let site = DependencySite {
                span,
                owner: caller.or(module),
            };
            observed.push((site, modules.import(span, module.is_some())?));
        }
        observed.sort_by_key(|(site, _)| site.span);
    } else {
        for (span, owner) in sources {
            observed.push((
                DependencySite { span, owner },
                typescript(paths, path.as_str(), span.slice(text)?),
            ));
        }
    }
    Ok(observed)
}

fn typescript(paths: &Paths<'_>, importer: &str, quoted: &str) -> Resolution {
    let Some(spec) = quoted.get(1..quoted.len().saturating_sub(1)) else {
        return Resolution::Unresolved(Unsupported);
    };
    if spec.is_empty()
        || spec.contains(['\\', '\0', '#', '?'])
        || ["@/", "~/", "/"]
            .iter()
            .any(|prefix| spec.starts_with(prefix))
    {
        return Resolution::Unresolved(Unsupported);
    }
    if !spec.starts_with('.') {
        return Resolution::External;
    }
    if !matches!(spec.split('/').next(), Some("." | "..")) {
        return Resolution::Unresolved(Unsupported);
    }
    let mut parts: Vec<_> = importer.split('/').collect();
    parts.pop();
    for part in spec.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                if parts.pop().is_none() {
                    return Resolution::Unresolved(Unsupported);
                }
            }
            _ => parts.push(part),
        }
    }
    let base = parts.join("/");
    let index = join(&base, "index");
    if matches!(spec.rsplit('/').next(), Some("" | "." | "..")) {
        return paths.unique(&[format!("{index}.ts"), format!("{index}.tsx")]);
    }
    if base.ends_with(".ts") || base.ends_with(".tsx") {
        return paths.unique(&[base]);
    }
    paths.unique(&[
        format!("{base}.ts"),
        format!("{base}.tsx"),
        format!("{index}.ts"),
        format!("{index}.tsx"),
    ])
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}
