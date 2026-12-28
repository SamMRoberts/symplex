//! Resolve once, then address only immutable commit and blob IDs.
mod command;
use super::{
    IGNORED, Input, MAX_DEPTH, MAX_ENTRIES, MAX_TOTAL, Prepared, Settings, selected_source,
};
use std::{collections::BTreeMap, path::Path};
use symplex_analysis::{LogicalPath, Report};

const UNAVAILABLE: &str = "git_revision_unavailable";
const UNREADABLE: &str = "git_tree_unavailable";
const TREE_LIMIT: u64 = 16 * 1024 * 1024;

fn oid(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(crate) fn resolve(root: &Path, target: &str) -> Result<String, &'static str> {
    let revision = format!("{target}^{{commit}}");
    let output = command::run(
        root,
        &["rev-parse", "--verify", "--end-of-options", &revision],
        &[],
        128,
    )
    .map_err(|_| UNAVAILABLE)?;
    let id = str::from_utf8(&output).map_err(|_| UNAVAILABLE)?.trim_end();
    if !oid(id) {
        return Err(UNAVAILABLE);
    }
    Ok(id.into())
}

pub(crate) fn scan(prepared: &Prepared, commit: &str) -> Result<Report, &'static str> {
    let tree = command::run(
        &prepared.root,
        &["ls-tree", "-r", "-z", "-l", commit, "--", "."],
        &[],
        TREE_LIMIT,
    )
    .map_err(|_| UNREADABLE)?;
    let files = entries(&tree, &prepared.settings)?;
    let inputs = load(&prepared.root, files, &prepared.settings)?;
    super::analyze(&inputs, &prepared.settings).map_err(|_| UNREADABLE)
}

struct Blob<'a> {
    id: &'a str,
    size: u64,
    path: LogicalPath,
}

fn entries<'a>(tree: &'a [u8], settings: &Settings) -> Result<Vec<Blob<'a>>, &'static str> {
    let mut files = Vec::new();
    for (i, row) in tree
        .split(|b| *b == 0)
        .filter(|row| !row.is_empty())
        .enumerate()
    {
        if i >= MAX_ENTRIES {
            return Err("git_tree_too_large");
        }
        let (header, path) = str::from_utf8(row)
            .map_err(|_| UNREADABLE)?
            .split_once('\t')
            .ok_or(UNREADABLE)?;
        let mut fields = header.split_ascii_whitespace();
        if !matches!(fields.next(), Some("100644" | "100755")) || fields.next() != Some("blob") {
            continue;
        }
        if !selected(path, settings)? {
            continue;
        }
        let id = fields.next().filter(|v| oid(v)).ok_or(UNREADABLE)?;
        let size = fields
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or(UNREADABLE)?;
        files.push(Blob {
            id,
            size,
            path: LogicalPath::new(path).map_err(|_| UNREADABLE)?,
        });
    }
    Ok(files)
}

fn selected(path: &str, settings: &Settings) -> Result<bool, &'static str> {
    let mut end = 0;
    for (depth, part) in path.split('/').enumerate() {
        end += part.len();
        if IGNORED.contains(&part) || settings.excluded(&path[..end]) {
            return Ok(false);
        }
        if depth > MAX_DEPTH {
            return Err("git_tree_too_deep");
        }
        end += 1;
    }
    Ok(selected_source(path, settings))
}

fn load(
    root: &Path,
    files: Vec<Blob<'_>>,
    settings: &Settings,
) -> Result<BTreeMap<LogicalPath, Input>, &'static str> {
    let mut inputs = BTreeMap::new();
    let mut remaining = MAX_TOTAL;
    let mut batch = Vec::new();
    let mut requests = String::new();
    for file in files {
        if file.size > settings.max_bytes.min(remaining) {
            inputs.insert(file.path, Input::TooLarge);
            continue;
        }
        remaining -= file.size;
        requests.push_str(file.id);
        requests.push('\n');
        batch.push(file);
    }
    if batch.is_empty() {
        return Ok(inputs);
    }
    let limit = MAX_TOTAL - remaining + 100 * batch.len() as u64;
    let data = command::run(root, &["cat-file", "--batch"], requests.as_bytes(), limit)
        .map_err(|_| UNREADABLE)?;
    let mut rest = &data[..];
    for blob in batch {
        let header = format!("{} blob {}\n", blob.id, blob.size);
        let bytes = rest.strip_prefix(header.as_bytes()).ok_or(UNREADABLE)?;
        let (content, tail) = bytes
            .split_at_checked(blob.size as usize)
            .ok_or(UNREADABLE)?;
        rest = tail.strip_prefix(b"\n").ok_or(UNREADABLE)?;
        if inputs
            .insert(blob.path, Input::Source(content.to_vec()))
            .is_some()
        {
            return Err(UNREADABLE);
        }
    }
    if !rest.is_empty() {
        return Err(UNREADABLE);
    }
    Ok(inputs)
}
