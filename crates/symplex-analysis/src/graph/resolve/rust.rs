use super::{Missing, Paths, Resolution, Unsupported, join};
use crate::{ByteSpan, Declaration, SpanError};
use symplex_parser::{Token, TokenKind};

pub(super) struct Modules<'a> {
    paths: &'a Paths<'a>,
    root: &'a str,
    directory: String,
    text: &'a str,
    tokens: &'a [Token],
}

impl<'a> Modules<'a> {
    pub(super) fn new(
        paths: &'a Paths<'a>,
        path: &'a str,
        text: &'a str,
        tokens: &'a [Token],
    ) -> Self {
        let (parent, file) = path.rsplit_once('/').unwrap_or(("", path));
        let directory = match file {
            "lib.rs" | "main.rs" | "mod.rs" => parent.to_owned(),
            _ => join(parent, file.trim_end_matches(".rs")),
        };
        let root = crate_root(paths, parent).unwrap_or(parent);
        Self {
            paths,
            root,
            directory,
            text,
            tokens,
        }
    }

    pub(super) fn declaration(
        &self,
        item: &Declaration,
        blocked: &mut std::collections::BTreeSet<String>,
    ) -> Result<Option<Resolution>, SpanError> {
        let inline = item.signature != Some(item.span);
        if item.scope.is_some() {
            return Ok((!inline).then_some(Resolution::Unresolved(Unsupported)));
        }
        let name = item.name.slice(self.text)?;
        let base = join(&self.directory, name.trim_start_matches("r#"));
        if inline || self.overridden(item.span.start())? {
            blocked.extend(candidates(&base));
            return Ok((!inline).then_some(Resolution::Unresolved(Unsupported)));
        }
        Ok(Some(self.lookup(&base)))
    }

    fn overridden(&self, start: usize) -> Result<bool, SpanError> {
        let end = self.tokens.partition_point(|t| t.span.end() <= start);
        let mut depth = 0;
        for token in self.tokens[..end]
            .iter()
            .rev()
            .filter(|t| t.kind != TokenKind::Comment)
        {
            match token.span.slice(self.text)? {
                "]" => depth += 1,
                "#" => {}
                _ if depth == 0 => break,
                "[" => depth -= 1,
                "path" | "cfg_attr" => return Ok(true),
                _ => {}
            }
        }
        Ok(false)
    }

    fn lookup(&self, base: &str) -> Resolution {
        self.paths.unique(&candidates(base))
    }

    fn ancestor(&self, levels: usize) -> Option<&str> {
        let mut dir = self.directory.as_str();
        for _ in 0..levels {
            if dir == self.root {
                return None;
            }
            dir = dir.rsplit_once('/').map_or("", |(parent, _)| parent);
        }
        Some(dir)
    }

    pub(super) fn import(&self, span: ByteSpan, inline: bool) -> Result<Resolution, SpanError> {
        // C3 gives every leaf the full use argument. Read its shared module
        // prefix once from tokens so comments and aliases cannot change it.
        let first = self
            .tokens
            .partition_point(|t| t.span.end() <= span.start());
        let mut parts = Vec::new();
        let mut exact = false;
        for token in self.tokens[first..]
            .iter()
            .take_while(|t| t.span.end() <= span.end())
            .filter(|t| t.kind != TokenKind::Comment)
        {
            match token.span.slice(self.text)? {
                "::" if parts.is_empty() => return Ok(Resolution::External),
                "::" => {}
                "as" => break,
                "{" | "*" => {
                    exact = true;
                    break;
                }
                name => parts.push(name.trim_start_matches("r#")),
            }
        }
        Ok(self.resolve(&parts, inline, exact))
    }

    fn resolve(&self, parts: &[&str], inline: bool, exact: bool) -> Resolution {
        let (base, suffix) = match parts {
            ["crate", rest @ ..] => (self.root, rest),
            ["self", rest @ ..] if !inline => (self.directory.as_str(), rest),
            ["super", ..] if !inline => {
                let levels = parts.iter().take_while(|&&p| p == "super").count();
                let Some(parent) = self.ancestor(levels) else {
                    return Resolution::Unresolved(Unsupported);
                };
                (parent, &parts[levels..])
            }
            ["std" | "core" | "alloc", ..] => return Resolution::External,
            _ => return Resolution::Unresolved(Unsupported),
        };
        if suffix.is_empty() {
            return Resolution::Unresolved(Unsupported);
        }
        let path = join(base, &suffix.join("/"));
        let target = self.lookup(&path);
        // A simple import can end in an item rather than another module.
        if !exact && suffix.len() > 1 && matches!(target, Resolution::Unresolved(Missing)) {
            return self.lookup(&join(base, &suffix[..suffix.len() - 1].join("/")));
        }
        target
    }
}

fn crate_root<'a>(paths: &Paths<'_>, mut dir: &'a str) -> Option<&'a str> {
    loop {
        if ["lib.rs", "main.rs"]
            .iter()
            .any(|name| paths.0.contains_key(join(dir, name).as_str()))
        {
            return Some(dir);
        }
        if dir.is_empty() {
            return None;
        }
        dir = dir.rsplit_once('/').map_or("", |(parent, _)| parent);
    }
}

fn candidates(base: &str) -> [String; 2] {
    [format!("{base}.rs"), format!("{base}/mod.rs")]
}
