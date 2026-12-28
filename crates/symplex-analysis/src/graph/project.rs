//! Supplied directory metadata. An unreadable project remains a boundary.
use crate::{Diagnostic, DiagnosticCode, InputCoverage, InputStatus, LogicalPath, ScanInput};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Roots<T>(BTreeMap<String, Option<T>>);

pub(super) fn directory(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..=i])
}

impl<T> Roots<T> {
    pub(super) fn get(&self, dir: &str) -> Option<&Option<T>> {
        self.0.get(dir)
    }

    pub(crate) fn project(
        &mut self,
        path: &LogicalPath,
        input: ScanInput<'_>,
        parse: fn(&[u8]) -> Option<T>,
    ) -> InputCoverage {
        let mut record = InputCoverage {
            path: path.clone(),
            status: InputStatus::Complete,
            diagnostics: vec![],
        };
        let key = directory(path.as_str()).to_owned();
        let code = match input {
            ScanInput::Source(bytes) => {
                if let Some(roots) = parse(bytes) {
                    self.0.insert(key, Some(roots));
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
        self.0.insert(key, None);
        record.status = InputStatus::Failed;
        record.diagnostics.push(Diagnostic { code, span: None });
        record
    }

    pub(super) fn owner<'a>(&self, path: &'a str) -> &'a str {
        let mut dir = directory(path);
        while !dir.is_empty() && !self.0.contains_key(dir) {
            dir = directory(&dir[..dir.len() - 1]);
        }
        dir
    }
}
