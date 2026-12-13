use crate::look::{Look, Tone};
use halte_core::provider::Provider;
use halte_core::quota::Window;
use std::io::{self, Write};

pub struct TreeRow {
    pub label: String,
    pub selected: bool,
    pub tags: Vec<&'static str>,
    pub detail: Option<String>,
}

pub fn heading(out: &mut impl Write, look: Look, provider: Provider, note: &str) -> io::Result<()> {
    let title = look.paint(provider.as_str(), Tone::Accent);
    if note.is_empty() {
        writeln!(out, "{title}")
    } else {
        writeln!(out, "{title}  {}", look.paint(note, Tone::Dim))
    }
}

fn branch(index: usize, count: usize) -> &'static str {
    if index + 1 == count {
        "└──"
    } else {
        "├──"
    }
}

pub fn tree(out: &mut impl Write, look: Look, rows: &[TreeRow]) -> io::Result<()> {
    let width = rows
        .iter()
        .map(|r| r.label.chars().count())
        .max()
        .unwrap_or(0);
    for (index, row) in rows.iter().enumerate() {
        let (marker, tone) = if row.selected {
            (look.paint("●", Tone::Good), Tone::Good)
        } else {
            (look.paint("○", Tone::Dim), Tone::Strong)
        };
        let mut line = format!(
            "{} {marker} {}",
            look.paint(branch(index, rows.len()), Tone::Dim),
            look.padded(
                &row.label,
                width,
                if row.selected { tone } else { Tone::Dim }
            )
        );
        if let Some(detail) = &row.detail {
            line.push_str(&format!("  {}", look.paint(detail, Tone::Dim)));
        }
        if !row.tags.is_empty() {
            line.push_str(&format!(
                "  {}",
                look.paint(&row.tags.join(" · "), Tone::Warn)
            ));
        }
        writeln!(out, "{}", line.trim_end())?;
    }
    Ok(())
}

pub enum Health {
    SignedIn,
    SignedOut,
    Mismatch,
    Native,
    Unavailable,
}

pub fn status(
    out: &mut impl Write,
    look: Look,
    rows: &[(Provider, String, Health)],
) -> io::Result<()> {
    let width = rows
        .iter()
        .map(|(_, e, _)| e.chars().count())
        .max()
        .unwrap_or(0);
    for (provider, email, health) in rows {
        let (symbol, text, tone) = match health {
            Health::SignedIn => ("✓", "signed in", Tone::Good),
            Health::SignedOut => ("✗", "signed out", Tone::Bad),
            Health::Mismatch => ("!", "different account", Tone::Warn),
            Health::Native => ("·", "native", Tone::Dim),
            Health::Unavailable => ("✗", "unavailable", Tone::Bad),
        };
        writeln!(
            out,
            "{}  {}  {}",
            look.padded(provider.as_str(), 6, Tone::Accent),
            look.padded(email, width, Tone::Strong),
            look.paint(&format!("{symbol} {text}"), tone)
        )?;
    }
    Ok(())
}

pub fn usage_tone(used: f64) -> Tone {
    if used >= 90.0 {
        Tone::Bad
    } else if used >= 70.0 {
        Tone::Warn
    } else {
        Tone::Good
    }
}

pub fn bar(used: f64, cells: usize) -> (String, String) {
    let filled = ((used.clamp(0.0, 100.0) / 100.0) * cells as f64).round() as usize;
    ("█".repeat(filled), "░".repeat(cells - filled))
}

pub fn until(reset: Option<u64>, now: u64) -> String {
    let Some(reset) = reset else {
        return "reset unknown".to_owned();
    };
    let seconds = reset.saturating_sub(now);
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3_600 % 24, seconds / 60 % 60);
    match (days, hours) {
        (0, 0) => format!("resets in {minutes}m"),
        (0, _) => format!("resets in {hours}h {minutes}m"),
        _ => format!("resets in {days}d {hours}h"),
    }
}

pub fn quota(
    out: &mut impl Write,
    look: Look,
    windows: &Result<Vec<Window>, String>,
    now: u64,
) -> io::Result<()> {
    let windows = match windows {
        Ok(windows) => windows,
        Err(message) => {
            return writeln!(
                out,
                "{} {}",
                look.paint("└──", Tone::Dim),
                look.paint(message, Tone::Dim)
            );
        }
    };
    let width = windows
        .iter()
        .map(|w| w.label().chars().count())
        .max()
        .unwrap_or(0);
    for (index, window) in windows.iter().enumerate() {
        let tone = usage_tone(window.used);
        let (filled, empty) = bar(window.used, 10);
        writeln!(
            out,
            "{} {}  {}{}  {}  {}",
            look.paint(branch(index, windows.len()), Tone::Dim),
            look.padded(window.label(), width, Tone::Strong),
            look.paint(&filled, tone),
            look.paint(&empty, Tone::Dim),
            look.paint(&format!("{:>3.0}%", window.used), tone),
            look.paint(&until(window.reset, now), Tone::Dim)
        )?;
    }
    Ok(())
}

pub enum Level {
    Ok,
    Warn,
    Error,
}

pub fn checks(
    out: &mut impl Write,
    look: Look,
    rows: &[(Level, String, String)],
) -> io::Result<()> {
    let width = rows
        .iter()
        .map(|(_, n, _)| n.chars().count())
        .max()
        .unwrap_or(0);
    for (level, name, detail) in rows {
        let (symbol, tone) = match level {
            Level::Ok => ("✓", Tone::Good),
            Level::Warn => ("!", Tone::Warn),
            Level::Error => ("✗", Tone::Bad),
        };
        writeln!(
            out,
            "{} {}  {}",
            look.paint(symbol, tone),
            look.padded(name, width, Tone::Strong),
            look.paint(detail, Tone::Dim)
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(write: impl FnOnce(&mut Vec<u8>) -> io::Result<()>) -> String {
        let mut out = Vec::new();
        write(&mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    const LOOK: Look = Look {
        pretty: true,
        color: false,
    };

    #[test]
    fn tree_marks_the_selected_row_and_aligns_tags() {
        let rows = [
            TreeRow {
                label: "a@example.com".into(),
                selected: true,
                tags: vec!["terminal", "global"],
                detail: None,
            },
            TreeRow {
                label: "long@example.com".into(),
                selected: false,
                tags: vec![],
                detail: None,
            },
        ];
        let text = render(|out| tree(out, LOOK, &rows));
        assert_eq!(
            text,
            "├── ● a@example.com     terminal · global\n└── ○ long@example.com\n"
        );
    }

    #[test]
    fn until_uses_the_largest_units() {
        let cases = [
            ("unknown", None, "reset unknown"),
            ("minutes", Some(1_000 + 125), "resets in 2m"),
            ("hours", Some(1_000 + 3 * 3_600 + 60), "resets in 3h 1m"),
            ("days", Some(1_000 + 2 * 86_400 + 7_200), "resets in 2d 2h"),
            ("past", Some(10), "resets in 0m"),
        ];
        for (name, reset, expected) in cases {
            assert_eq!(until(reset, 1_000), expected, "{name}");
        }
    }

    #[test]
    fn quota_draws_bars_per_window() {
        let windows = Ok(vec![
            Window {
                name: "five_hour".into(),
                used: 100.0,
                reset: Some(4_600),
            },
            Window {
                name: "seven_day".into(),
                used: 21.0,
                reset: None,
            },
        ]);
        let text = render(|out| quota(out, LOOK, &windows, 1_000));
        assert_eq!(
            text,
            concat!(
                "├── 5-hour  ██████████  100%  resets in 1h 0m\n",
                "└── weekly  ██░░░░░░░░   21%  reset unknown\n",
            )
        );
    }

    #[test]
    fn checks_show_symbols() {
        let rows = [
            (Level::Ok, "halte".to_owned(), "/bin/halte".to_owned()),
            (Level::Error, "codex".to_owned(), "missing".to_owned()),
        ];
        let text = render(|out| checks(out, LOOK, &rows));
        assert_eq!(text, "✓ halte  /bin/halte\n✗ codex  missing\n");
    }
}
