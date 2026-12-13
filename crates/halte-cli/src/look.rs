use std::io::{self, IsTerminal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Accent,
    Good,
    Warn,
    Bad,
    Dim,
    Strong,
}

impl Tone {
    fn ansi(self) -> &'static str {
        match self {
            Tone::Accent => "1;36",
            Tone::Good => "1;32",
            Tone::Warn => "33",
            Tone::Bad => "31",
            Tone::Dim => "2",
            Tone::Strong => "1",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub pretty: bool,
    pub color: bool,
}

impl Look {
    #[cfg(test)]
    pub const PLAIN: Look = Look {
        pretty: false,
        color: false,
    };

    pub fn detect() -> Self {
        Self::for_terminal(io::stdout().is_terminal())
    }

    pub fn stderr() -> Self {
        Self::for_terminal(io::stderr().is_terminal())
    }

    fn for_terminal(pretty: bool) -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        let dumb = std::env::var_os("TERM").is_some_and(|t| t == "dumb");
        Look {
            pretty,
            color: pretty && !no_color && !dumb,
        }
    }

    pub fn paint(self, text: &str, tone: Tone) -> String {
        if self.color {
            format!("\x1b[{}m{text}\x1b[0m", tone.ansi())
        } else {
            text.to_owned()
        }
    }

    pub fn padded(self, text: &str, width: usize, tone: Tone) -> String {
        let fill = width.saturating_sub(text.chars().count());
        format!("{}{}", self.paint(text, tone), " ".repeat(fill))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_wraps_only_when_color_is_enabled() {
        let cases = [
            ("plain", Look::PLAIN, "ok"),
            (
                "color",
                Look {
                    pretty: true,
                    color: true,
                },
                "\x1b[1;32mok\x1b[0m",
            ),
        ];
        for (name, look, expected) in cases {
            assert_eq!(look.paint("ok", Tone::Good), expected, "{name}");
        }
    }

    #[test]
    fn padded_counts_visible_characters() {
        let look = Look {
            pretty: true,
            color: true,
        };
        assert_eq!(look.padded("ab", 4, Tone::Dim), "\x1b[2mab\x1b[0m  ");
    }
}
