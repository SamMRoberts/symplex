//! Resolve only explicit type positions, without evaluating project files.
mod project;
use super::{DependencySite, Resolution, UnresolvedReason};
use crate::{
    ByteSpan, DeclarationKind, Diagnostic, DiagnosticCode, InputCoverage, InputStatus, LogicalPath,
    ScanInput,
};
use project::Project;
use std::collections::{BTreeMap, BTreeSet};
use symplex_parser::SyntaxFacts;

#[derive(Default)]
pub(crate) struct Repository {
    projects: BTreeMap<String, Project>,
    invalid: bool,
    owners: BTreeMap<LogicalPath, Result<String, UnresolvedReason>>,
    files: BTreeMap<LogicalPath, File>,
    members: BTreeMap<String, Vec<LogicalPath>>,
    definitions: BTreeMap<String, BTreeSet<LogicalPath>>,
}

#[derive(Default)]
struct File {
    imports: Vec<Import>,
    calls: Vec<(DependencySite, String)>,
    uses: Vec<(DependencySite, String)>,
}

fn spelling(s: &str) -> String {
    let mut depth = 0usize;
    let mut arity = 0;
    let mut name = String::new();
    for c in s.chars().filter(|c| !c.is_whitespace()) {
        match c {
            '<' => {
                if depth == 0 {
                    arity = 1;
                }
                depth += 1;
            }
            ',' if depth == 1 => arity += 1,
            '>' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    name.push_str(&format!("`{arity}"));
                }
            }
            _ if depth == 0 => name.push(c),
            _ => {}
        }
    }
    name
}

fn qualified(scope: &str, name: &str) -> String {
    if scope.is_empty() {
        name.to_owned()
    } else {
        format!("{scope}.{name}")
    }
}

impl File {
    fn references(&mut self, text: &str, facts: &SyntaxFacts) {
        let read = |s: ByteSpan| &text[s.start()..s.end()];
        for import in &facts.imports {
            if read(import.span)
                .split_whitespace()
                .any(|word| word == "static")
            {
                continue;
            }
            let value = spelling(read(import.source));
            let alias = import.alias.map(|a| read(a).to_string());
            self.imports.push(Import {
                scope: import.caller,
                alias,
                prefix: value.trim_start_matches("global::").to_string(),
                global: read(import.span).starts_with("global "),
            });
        }
        for site in &facts.type_uses {
            let name = spelling(read(site.span));
            if name == "var" {
                continue;
            }
            let dependency = DependencySite {
                span: site.span,
                owner: site.owner,
            };
            self.uses.push((dependency, name));
        }
    }
}

impl Repository {
    pub(crate) fn project(&mut self, path: &LogicalPath, input: ScanInput<'_>) -> InputCoverage {
        use InputStatus::*;
        let mut record = InputCoverage {
            path: path.clone(),
            status: Complete,
            diagnostics: vec![],
        };
        let code = match input {
            ScanInput::Source(bytes) => {
                if let Some(p) = Project::read(path, bytes) {
                    self.projects.insert(path.as_str().to_owned(), p);
                    return record;
                } else {
                    DiagnosticCode::UnexpectedSyntax
                }
            }
            ScanInput::Unreadable => DiagnosticCode::Unreadable,
            ScanInput::TooLarge => DiagnosticCode::TooLarge,
            ScanInput::Excluded => {
                record.status = Excluded;
                return record;
            }
        };
        self.invalid = true;
        record.status = Failed;
        record.diagnostics.push(Diagnostic { span: None, code });
        record
    }

    pub(super) fn observe(&mut self, path: &LogicalPath, text: &str, facts: &SyntaxFacts) {
        use DeclarationKind::*;
        let read = |s: ByteSpan| &text[s.start()..s.end()];
        let mut file = File::default();
        let mut scopes = BTreeMap::<ByteSpan, String>::new();
        let mut file_namespace = String::new();
        for d in &facts.declarations {
            if !matches!(
                d.kind,
                Module | Class | Interface | Struct | Enum | TypeAlias
            ) {
                continue;
            }
            let scope = d
                .scope
                .and_then(|s| scopes.get(&s))
                .unwrap_or(&file_namespace);
            let mut name = qualified(scope, &spelling(read(d.name)));
            if let Some(n) = facts.arities.get(&d.name) {
                name.push_str(&format!("`{n}"));
            }
            if d.kind == Module {
                if read(d.span).trim_end().ends_with(';') {
                    file_namespace = name.clone();
                }
            } else {
                self.definitions
                    .entry(name.clone())
                    .or_default()
                    .insert(path.clone());
            }
            scopes.insert(d.span, name);
        }
        file.references(text, facts);
        if !facts.partial_types.is_empty() {
            self.partial_members(path, text, facts, &scopes, &mut file);
        }
        for (span, name) in scopes {
            file.imports.push(Import {
                scope: Some(span),
                prefix: name,
                ..Default::default()
            });
        }
        if !file_namespace.is_empty() {
            file.imports.push(Import {
                prefix: file_namespace,
                ..Default::default()
            });
        }
        self.files.insert(path.clone(), file);
    }

    // A direct call in a partial class can name a member supplied by a designer file.
    fn partial_members(
        &mut self,
        path: &LogicalPath,
        text: &str,
        facts: &SyntaxFacts,
        scopes: &BTreeMap<ByteSpan, String>,
        file: &mut File,
    ) {
        let read = |s: ByteSpan| &text[s.start()..s.end()];
        let mut owners = BTreeMap::new();
        for d in &facts.declarations {
            if d.kind != DeclarationKind::Method {
                continue;
            }
            if let Some(parent) = d.scope.filter(|s| facts.partial_types.contains(s))
                && let Some(ty) = scopes.get(&parent)
            {
                owners.insert(d.span, ty);
                self.members
                    .entry(qualified(ty, read(d.name)))
                    .or_default()
                    .push(path.clone());
            }
        }
        let local: BTreeSet<_> = facts.bindings.iter().map(|(s, _)| read(*s)).collect();
        for call in &facts.calls {
            let id = call.callee.name;
            if call.kind == crate::CallKind::Direct
                && !local.contains(read(id))
                && let Some(ty) = call.callee.caller.and_then(|scope| owners.get(&scope))
            {
                file.calls.push((
                    DependencySite {
                        span: id,
                        owner: call.callee.caller,
                    },
                    qualified(ty, read(id)),
                ));
            }
        }
    }

    fn partial_target(&self, path: &LogicalPath, name: &str) -> Option<Resolution> {
        if self.invalid {
            return None;
        }
        let owner = self.owner(path).ok()?;
        let mut targets = self
            .members
            .get(name)?
            .iter()
            .filter(|p| self.owner(p) == Ok(owner));
        let first = targets.next()?;
        if targets.next().is_some() {
            return Some(Resolution::Unresolved(UnresolvedReason::Ambiguous));
        }
        (first != path).then(|| Resolution::Internal(first.clone()))
    }

    // Index membership once per revision. A linked file can have multiple owners.
    fn index_projects(&mut self) {
        let paths = self.files.keys().map(|p| (p.as_str(), p)).collect();
        for (key, project) in &self.projects {
            let unknown = project.uncertain
                || project
                    .references
                    .iter()
                    .any(|p| !self.projects.contains_key(p));
            for path in project.sources(&paths) {
                self.owners
                    .entry(path.clone())
                    .and_modify(|v| *v = Err(UnresolvedReason::Ambiguous))
                    .or_insert_with(|| {
                        if unknown {
                            Err(UnresolvedReason::Unsupported)
                        } else {
                            Ok(key.clone())
                        }
                    });
            }
        }
    }

    fn owner(&self, path: &LogicalPath) -> Result<Option<&str>, UnresolvedReason> {
        self.owners
            .get(path)
            .map(|r| r.as_deref().map_err(|e| *e))
            .transpose()
    }

    fn visible(&self, owner: Option<&str>, target: &LogicalPath) -> Result<bool, UnresolvedReason> {
        let other = self.owner(target)?;
        if other == owner {
            return Ok(true);
        }
        Ok(match (owner, other) {
            (Some(a), Some(b)) => self.projects[a].references.contains(b),
            _ => false,
        })
    }

    fn unique_target(
        &self,
        owner: Option<&str>,
        names: &BTreeSet<String>,
    ) -> Result<Option<&LogicalPath>, UnresolvedReason> {
        let mut choice = None;
        for target in names
            .iter()
            .filter_map(|n| self.definitions.get(n))
            .flatten()
        {
            if !self.visible(owner, target)? {
                continue;
            }
            if choice.is_some_and(|previous| previous != target) {
                return Err(UnresolvedReason::Ambiguous);
            }
            choice = Some(target);
        }
        Ok(choice)
    }

    fn resolve_use(
        &self,
        path: &LogicalPath,
        site: DependencySite,
        name: &str,
        imports: &[&Import],
    ) -> Result<Option<Resolution>, UnresolvedReason> {
        if self.invalid || imports.len() > 4096 {
            return Err(UnresolvedReason::Unsupported);
        }
        let owner = self.owner(path)?;
        let key = name.trim_start_matches("global::");
        let names = candidates(site.span, key, imports, name != key)?;
        match self.unique_target(owner, &names)? {
            Some(p) if p == path => Ok(None),
            Some(p) => Ok(Some(Resolution::Internal(p.clone()))),
            None if key.starts_with("System.") => Ok(Some(Resolution::External)),
            None => Err(UnresolvedReason::Missing),
        }
    }

    fn global_imports(&self) -> BTreeMap<&str, Vec<&Import>> {
        let mut globals = BTreeMap::<&str, Vec<&Import>>::new();
        for (path, file) in &self.files {
            if let Ok(Some(project)) = self.owner(path) {
                globals
                    .entry(project)
                    .or_default()
                    .extend(file.imports.iter().filter(|i| i.global));
            }
        }
        globals
    }

    pub(super) fn resolve(mut self) -> BTreeMap<LogicalPath, Vec<(DependencySite, Resolution)>> {
        self.index_projects();
        let globals = self.global_imports();
        let mut result = BTreeMap::new();
        for (path, file) in &self.files {
            let mut imports: Vec<_> = file.imports.iter().collect();
            if let Ok(Some(project)) = self.owner(path)
                && let Some(shared) = globals.get(project)
            {
                imports.retain(|i| !i.global);
                imports.extend(shared.iter().take(4097).copied());
            }
            let mut links = Vec::new();
            for (site, name) in &file.uses {
                match self.resolve_use(path, *site, name, &imports) {
                    Ok(Some(link)) => links.push((*site, link)),
                    Err(reason) => links.push((*site, Resolution::Unresolved(reason))),
                    Ok(None) => {}
                }
            }
            for (site, name) in &file.calls {
                if let Some(link) = self.partial_target(path, name) {
                    links.push((*site, link));
                }
            }
            links.sort_unstable_by_key(|(site, _)| site.span);
            result.insert(path.clone(), links);
        }
        result
    }
}

#[derive(Default)]
struct Import {
    scope: Option<ByteSpan>,
    alias: Option<String>,
    prefix: String,
    global: bool,
}

fn candidates(
    span: ByteSpan,
    key: &str,
    imports: &[&Import],
    global: bool,
) -> Result<BTreeSet<String>, UnresolvedReason> {
    let mut names = BTreeSet::from([key.to_owned()]);
    if global {
        return Ok(names);
    }
    let mut aliased = None;
    for import in imports {
        if import
            .scope
            .is_some_and(|s| s.start() > span.start() || s.end() < span.end())
        {
            continue;
        }
        if let Some(alias) = &import.alias {
            if let Some(rest) = key
                .strip_prefix(alias)
                .filter(|s| s.is_empty() || s.starts_with('.'))
            {
                if aliased.is_some() {
                    return Err(UnresolvedReason::Ambiguous);
                }
                aliased = Some(format!("{}{rest}", import.prefix));
            }
        } else {
            names.insert(qualified(&import.prefix, key));
        }
    }
    Ok(aliased.map_or(names, |name| BTreeSet::from([name])))
}
