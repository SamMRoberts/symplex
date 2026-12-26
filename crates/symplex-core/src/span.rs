use std::fmt;

/// A half-open UTF-8 byte range, ordered by start and then end.
/// Empty spans are valid at any scalar boundary, including EOF.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ByteSpan {
    start: usize,
    end: usize,
}

impl ByteSpan {
    /// Checks both offsets against `source`. Returns a [`SpanError`] for an invalid range.
    pub fn new(source: &str, start: usize, end: usize) -> Result<Self, SpanError> {
        let span = Self { start, end };
        span.slice(source)?;
        Ok(span)
    }

    /// Inclusive byte offset from the start of the input.
    pub fn start(self) -> usize {
        self.start
    }

    /// Exclusive byte offset from the start of the input.
    pub fn end(self) -> usize {
        self.end
    }

    /// Borrows the exact range, returning a [`SpanError`] if it is invalid in this buffer.
    pub fn slice(self, source: &str) -> Result<&str, SpanError> {
        let Self { start, end } = self;
        source.get(start..end).ok_or_else(|| {
            if start > end {
                return SpanError::Reversed { start, end };
            }
            let offset = if source.is_char_boundary(start) {
                end
            } else {
                start
            };
            if offset > source.len() {
                SpanError::OutOfBounds {
                    offset,
                    len: source.len(),
                }
            } else {
                SpanError::SplitCodePoint { offset }
            }
        })
    }
}

/// An invalid byte range. Errors retain offsets without retaining source contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanError {
    /// The start follows the end.
    Reversed { start: usize, end: usize },
    /// The offset exceeds the length in bytes.
    OutOfBounds { offset: usize, len: usize },
    /// The offset falls inside a UTF-8 scalar.
    SplitCodePoint { offset: usize },
}

impl fmt::Display for SpanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reversed { start, end } => write!(f, "byte start {start} exceeds end {end}"),
            Self::OutOfBounds { offset, len } => {
                write!(f, "byte offset {offset} exceeds length {len}")
            }
            Self::SplitCodePoint { offset } => {
                write!(f, "byte offset {offset} splits a UTF-8 code point")
            }
        }
    }
}

impl std::error::Error for SpanError {}
