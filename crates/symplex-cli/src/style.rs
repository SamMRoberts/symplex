//! Style trusted labels only. Detect each destination before buffering it.
use std::{env, io::IsTerminal};

#[derive(Clone, Copy)]
pub(crate) struct Style(bool);

pub(crate) enum Tone {
    Heading,
    Error,
    Success,
    Warning,
    Info,
}

impl Style {
    pub fn detect(stream: impl IsTerminal) -> Self {
        let supported = env::var("TERM").is_ok_and(|term| !term.is_empty() && term != "dumb")
            || (cfg!(windows) && env::var_os("WT_SESSION").is_some());
        Self(stream.is_terminal() && supported && env::var_os("NO_COLOR").is_none())
    }

    pub fn label(self, tone: Tone, text: &str) -> String {
        if self.0 {
            let code = match tone {
                Tone::Heading => "1",
                Tone::Error => "1;31",
                Tone::Success => "1;32",
                Tone::Warning => "1;33",
                Tone::Info => "1;36",
            };
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }

    pub fn warning(self) -> String {
        self.label(Tone::Warning, "WARNING")
    }
}

#[test]
fn warning_has_the_same_label_with_and_without_color() {
    assert_eq!(Style(false).warning(), "WARNING");
    assert_eq!(Style(true).warning(), "\x1b[1;33mWARNING\x1b[0m");
}
