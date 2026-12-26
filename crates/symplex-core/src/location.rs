use std::{fmt, ops::Range};

use crate::{ByteSpan, SpanError};

/// A repository-relative UTF-8 path, compared by exact spelling on every platform.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LogicalPath(String);

impl LogicalPath {
    /// Accepts slash-separated names without consulting the filesystem.
    /// Returns [`InvalidPath`] for empty, dot or parent components, drive prefixes,
    /// backslashes or NUL bytes. Filesystem containment is the caller's responsibility.
    pub fn new(path: &str) -> Result<Self, InvalidPath> {
        let drive = matches!(path.as_bytes(), [b'a'..=b'z' | b'A'..=b'Z', b':', ..]);
        if drive
            || path.contains(['\\', '\0'])
            || path.split('/').any(|part| matches!(part, "" | "." | ".."))
        {
            return Err(InvalidPath);
        }
        Ok(Self(path.to_owned()))
    }

    /// The original repository-relative path, including directories.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The supplied name does not meet the [`LogicalPath`] contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidPath;

impl fmt::Display for InvalidPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected a repository-relative path with slash-separated names")
    }
}

impl std::error::Error for InvalidPath {}

/// A byte span associated with a single logical input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceLocation {
    /// Input identity within the repository.
    pub path: LogicalPath,
    /// Canonical half-open range within that input.
    pub span: ByteSpan,
}

impl SourceLocation {
    /// Computes both display endpoints, returning [`SpanError`] for invalid offsets.
    /// Supply the same source revision that produced the span.
    pub fn positions(&self, source: &str) -> Result<Range<Position>, SpanError> {
        self.span.slice(source)?;
        Ok(Position::at(source, self.span.start())..Position::at(source, self.span.end()))
    }
}

/// One-based display coordinates. LF and CRLF each end one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    /// Line number, including an empty last line after a newline.
    pub line: usize,
    /// Unicode scalar column. A tab advances one column.
    pub column: usize,
}

impl Position {
    fn at(source: &str, checked_offset: usize) -> Self {
        let (prefix, suffix) = source.split_at(checked_offset);
        // The boundary inside CRLF still displays at the end of the preceding line.
        let prefix = if suffix.starts_with('\n') {
            prefix.strip_suffix('\r').unwrap_or(prefix)
        } else {
            prefix
        };
        let line = 1 + prefix.matches('\n').count();
        let current = prefix.rsplit_once('\n').map_or(prefix, |(_, tail)| tail);
        Self {
            line,
            column: 1 + current.chars().count(),
        }
    }
}
