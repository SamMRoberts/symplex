use crate::LogicalPath;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Project {
    directory: String,
    defaults: bool,
    include: BTreeSet<String>,
    remove: BTreeSet<String>,
    pub references: BTreeSet<String>,
    pub uncertain: bool,
}

fn relative(dir: &str, value: &str) -> Option<String> {
    if value.is_empty()
        || value.starts_with(['/', '\\'])
        || value.contains([':', '*', '?', '$', '@', '%', ';'])
    {
        return None;
    }
    let mut parts: Vec<_> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for part in value.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

impl Project {
    pub fn sources<'a>(
        &'a self,
        files: &'a BTreeMap<&str, &'a LogicalPath>,
    ) -> impl Iterator<Item = &'a LogicalPath> {
        let default_files = files
            .range(self.directory.as_str()..)
            .take_while(|(path, _)| self.defaults && path.starts_with(&self.directory))
            .map(|(_, p)| *p);
        let linked = self
            .include
            .iter()
            .filter(|s| !self.defaults || !s.starts_with(&self.directory))
            .filter_map(|s| files.get(s.as_str()).copied());
        default_files
            .chain(linked)
            .filter(|p| !self.remove.contains(p.as_str()))
    }

    pub fn read(path: &LogicalPath, bytes: &[u8]) -> Option<Self> {
        let xml = std::str::from_utf8(bytes).ok()?;
        let options = roxmltree::ParsingOptions {
            nodes_limit: 50_000,
            ..Default::default()
        };
        let doc = roxmltree::Document::parse_with_options(xml, options).ok()?;
        let root = doc.root_element();
        if root.tag_name().name() != "Project" {
            return None;
        }
        let mut p = Self {
            directory: path
                .as_str()
                .rsplit_once('/')
                .map_or(String::new(), |(d, _)| format!("{d}/")),
            defaults: root.attribute("Sdk").is_some(),
            ..Default::default()
        };
        for node in doc.descendants().filter(|n| n.is_element()) {
            if node.ancestors().take(66).count() > 64 {
                return None;
            }
            if node.attribute("Condition").is_some() {
                p.uncertain = true;
            }
            p.item(node);
        }
        Some(p)
    }

    fn item(&mut self, node: roxmltree::Node<'_, '_>) {
        let tag = node.tag_name().name();
        match tag {
            "EnableDefaultItems" | "EnableDefaultCompileItems" => {
                match node
                    .text()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "false" => self.defaults = false,
                    "true" => {}
                    _ => self.uncertain = true,
                }
            }
            "ProjectReference" | "Compile" => self.path_item(node, tag),
            "Import" | "Choose" | "DefaultItemExcludes" | "DefaultExcludesInProjectFolder" => {
                self.uncertain = true
            }
            _ => {}
        }
    }

    fn path_item(&mut self, node: roxmltree::Node<'_, '_>, tag: &str) {
        if node.attribute("Exclude").is_some() {
            self.uncertain = true;
        }
        let remove = node.attribute("Remove");
        let raw = remove.or_else(|| node.attribute("Include")).unwrap_or("");
        let Some(path) = relative(&self.directory, raw) else {
            self.uncertain = true;
            return;
        };
        if tag == "Compile" {
            if remove.is_some() {
                self.remove.insert(path);
            } else {
                self.include.insert(path);
            }
            return;
        }
        let output = node
            .attribute("ReferenceOutputAssembly")
            .or_else(|| {
                node.children()
                    .find(|n| n.has_tag_name("ReferenceOutputAssembly"))
                    .and_then(|n| n.text())
            })
            .unwrap_or("true")
            .trim();
        if remove.is_some()
            || (!output.eq_ignore_ascii_case("true") && !output.eq_ignore_ascii_case("false"))
        {
            self.uncertain = true;
        } else if output.eq_ignore_ascii_case("true") {
            self.references.insert(path);
        }
    }
}
