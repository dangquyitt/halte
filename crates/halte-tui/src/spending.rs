//! Full-screen table of recorded tokens and cost.

use crate::app::{App, Level};
use crate::view::{accent, dim, good, level_style, pack_hints};
use halte_core::provider::Provider;
use halte_core::usage::table::{self, Groups, Order, Part, Table, groups};
use halte_core::usage::{Grouping, Period, Usage, compact};
use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Alignment, Constraint, Flex, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::cell::Cell;

const GROUPINGS: [(Grouping, &str); 3] = [
    (Grouping::Daily, "Daily"),
    (Grouping::Weekly, "Weekly"),
    (Grouping::Monthly, "Monthly"),
];
const FILTERS: [(Option<Provider>, &str); 3] = [
    (None, "All"),
    (Some(Provider::Codex), "Codex"),
    (Some(Provider::Claude), "Claude"),
];
const HINTS: [(&str, &str); 6] = [
    ("tab", "day/week/month"),
    ("←→", "agent"),
    ("↑↓", "scroll"),
    ("pgup/pgdn", "page"),
    ("r", "refresh"),
    ("esc", "back"),
];

/// Choices and scroll position of the usage screen.
#[derive(Default)]
pub struct Spending {
    grouping: usize,
    filter: usize,
    offset: usize,
    // Drawing knows the size of the terminal, so it leaves these for the next key.
    page: Cell<usize>,
    last: Cell<usize>,
}

pub enum Action {
    Stay,
    Refresh,
    Close,
}

impl Spending {
    pub fn key(&mut self, code: KeyCode) -> Action {
        let offset = self.offset.min(self.last.get());
        let page = self.page.get().max(1);
        let next = |index: usize, count: usize| (index + 1) % count;
        let previous = |index: usize, count: usize| (index + count - 1) % count;
        self.offset = match code {
            KeyCode::Up | KeyCode::Char('k') => offset.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => offset + 1,
            KeyCode::PageUp => offset.saturating_sub(page),
            KeyCode::PageDown | KeyCode::Char(' ') => offset + page,
            KeyCode::Home => 0,
            KeyCode::End => self.last.get(),
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right => {
                match code {
                    KeyCode::Tab => self.grouping = next(self.grouping, GROUPINGS.len()),
                    KeyCode::BackTab => self.grouping = previous(self.grouping, GROUPINGS.len()),
                    KeyCode::Right => self.filter = next(self.filter, FILTERS.len()),
                    _ => self.filter = previous(self.filter, FILTERS.len()),
                }
                0
            }
            KeyCode::Char('r') => return Action::Refresh,
            KeyCode::Esc | KeyCode::Char('q' | 'u') => return Action::Close,
            _ => offset,
        }
        .min(self.last.get());
        Action::Stay
    }
}

fn choices(labels: impl Iterator<Item = &'static str>, selected: usize) -> Vec<Span<'static>> {
    labels
        .enumerate()
        .map(|(index, label)| {
            let style = if index == selected {
                accent().add_modifier(Modifier::REVERSED)
            } else {
                dim()
            };
            Span::styled(format!(" {label} "), style)
        })
        .collect()
}

fn styled(line: table::Line) -> Line<'static> {
    line.into_iter()
        .map(|(part, text)| {
            let style = match part {
                Part::Border => dim(),
                Part::Heading => accent(),
                Part::Sum => Style::new().add_modifier(Modifier::BOLD),
                Part::SumCost => good(),
                Part::Cell => Style::new(),
            };
            Span::styled(text, style)
        })
        .collect()
}

fn group<'a>(
    recorded: impl Iterator<Item = &'a (Provider, Option<Usage>)>,
    grouping: Grouping,
) -> Groups {
    let usages = recorded.filter_map(|(provider, usage)| Some((*provider, usage.as_ref()?)));
    groups(usages, grouping)
}

pub fn draw(frame: &mut Frame, app: &App, spending: &Spending) {
    let filter = FILTERS[spending.filter].0;
    let recorded = app.recorded.get(&Period::All);
    let shown: Vec<_> = recorded
        .into_iter()
        .flatten()
        .filter(|(provider, _)| filter.is_none_or(|only| only == *provider))
        .collect();
    let available = frame.area().width;
    // Measure every view so that the table keeps its size when the choice changes.
    let views = GROUPINGS.map(|(grouping, _)| group(recorded.into_iter().flatten(), grouping));
    let layout = table::Layout::fitting(&views.each_ref(), available.into());
    let groups = group(shown.iter().copied(), GROUPINGS[spending.grouping].0);
    let table = Table::new(&groups, Order::NewestFirst, &layout);
    let hints = pack_hints(&HINTS, available);

    let [title, _, area, status, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(u16::from(frame.area().height >= 16)),
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(hints.len() as u16),
    ])
    .areas(frame.area());
    let width = table.width().max(60).min(available.into()) as u16;
    let center = |area| {
        let [area] = Layout::horizontal([Constraint::Length(width)])
            .flex(Flex::Center)
            .areas(area);
        area
    };
    let mut tabs = vec![Span::styled(
        "Usage  ",
        Style::new().add_modifier(Modifier::BOLD),
    )];
    tabs.extend(choices(
        GROUPINGS.iter().map(|(_, label)| *label),
        spending.grouping,
    ));
    let filters = Line::from(choices(
        FILTERS.iter().map(|(_, label)| *label),
        spending.filter,
    ));
    let [left, right] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(filters.width() as u16),
    ])
    .areas(center(title));
    frame.render_widget(Line::from(tabs), left);
    frame.render_widget(filters, right);

    let room = usize::from(area.height).saturating_sub(table.head.len() + table.foot.len());
    spending.page.set(room);
    spending.last.set(table.body_len().saturating_sub(room));
    let offset = spending.offset.min(spending.last.get());
    let empty = match recorded {
        None => Some("Reading transcripts…"),
        Some(_) if groups.is_empty() => Some("No usage recorded"),
        Some(_) => None,
    };
    if let Some(text) = empty {
        frame.render_widget(
            Paragraph::new(vec![Line::raw(""), Line::styled(text, dim())])
                .alignment(Alignment::Center),
            area,
        );
    } else {
        let mut body = table.body(offset, room);
        let end = offset + body.len();
        body.resize(room, table.blank.clone());
        let mut lines = table.head.clone();
        lines.extend(body);
        lines.extend(table.foot.clone());
        let lines: Vec<_> = lines.into_iter().map(styled).collect();
        frame.render_widget(Paragraph::new(lines), center(area));
        if spending.last.get() > 0 {
            let position = format!("{}–{end} / {}", offset + 1, table.body_len());
            frame.render_widget(
                Line::styled(position, dim()).right_aligned(),
                center(status),
            );
        }
    }
    let note = match &app.message {
        Some((level, text)) => Some(Line::styled(text.clone(), level_style(*level))),
        None => note(&shown).map(|text| Line::styled(text, level_style(Level::Info))),
    };
    if let Some(note) = note {
        let [note_area, _] =
            Layout::horizontal([Constraint::Fill(1), Constraint::Length(18)]).areas(center(status));
        frame.render_widget(note, note_area);
    }
    frame.render_widget(Paragraph::new(hints).alignment(Alignment::Center), footer);
}

fn note(shown: &[&(Provider, Option<Usage>)]) -> Option<String> {
    if let Some((provider, _)) = shown.iter().find(|(_, usage)| usage.is_none()) {
        return Some(format!("{provider} usage unavailable"));
    }
    let usages = || shown.iter().filter_map(|(_, usage)| usage.as_ref());
    let unreadable: u64 = usages().map(|usage| usage.unreadable).sum();
    if unreadable > 0 {
        return Some(format!("Incomplete: {unreadable} files cannot be read"));
    }
    let tokens: u64 = usages().map(|usage| usage.unpriced_tokens).sum();
    let models: Vec<_> = usages()
        .flat_map(|usage| &usage.unpriced_models)
        .map(String::as_str)
        .collect();
    if !models.is_empty() {
        let (tokens, models) = (compact(tokens), models.join(", "));
        return Some(format!("Cost excludes {tokens} tokens: {models}"));
    }
    (!shown.is_empty()).then(|| "Cost is estimated at API prices".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Effect, Screen};
    use halte_core::usage::Detail;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn usage(model: &str, days: u64) -> Usage {
        let details = (1..=days).map(|day| {
            let detail = Detail {
                input: day * 1_000,
                cost: Some(1.0),
                ..Detail::default()
            };
            ((format!("2026-12-{day:02}"), model.to_owned()), detail)
        });
        Usage {
            details: details.collect(),
            ..Usage::default()
        }
    }

    fn press(app: &mut App, code: KeyCode) -> Effect {
        app.handle_key(code.into()).unwrap()
    }

    fn app() -> App {
        let mut app = App::new(Screen::Home, Vec::new());
        app.recorded.insert(
            Period::All,
            vec![
                (Provider::Codex, Some(usage("gpt-6.2-sol", 20))),
                (Provider::Claude, Some(usage("claude-opus-5-5", 2))),
            ],
        );
        press(&mut app, KeyCode::Char('u'));
        app
    }

    fn screen(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| crate::view::draw(frame, app))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    + "\n"
            })
            .collect()
    }

    #[test]
    fn usage_opens_on_the_latest_day_and_scrolls_to_the_first() {
        let mut app = app();
        let top = screen(&app, 120, 24);
        assert!(top.contains("│ 2026-12-20 │"), "{top}");
        assert!(top.contains("1–14 / 43"), "{top}");
        assert!(!top.contains("2026-12-01"), "{top}");
        let cases = [
            ("down", KeyCode::Down, "2–15 / 43"),
            ("up", KeyCode::Up, "1–14 / 43"),
            ("up at the top", KeyCode::Up, "1–14 / 43"),
            ("page down", KeyCode::PageDown, "15–28 / 43"),
            ("end", KeyCode::End, "30–43 / 43"),
            ("down at the end", KeyCode::Down, "30–43 / 43"),
            ("page up", KeyCode::PageUp, "16–29 / 43"),
            ("home", KeyCode::Home, "1–14 / 43"),
        ];
        for (name, code, position) in cases {
            assert_eq!(press(&mut app, code), Effect::Stay);
            let text = screen(&app, 120, 24);
            assert!(text.contains(position), "{name}\n{text}");
            assert!(text.contains("│ Date "), "{name}\n{text}");
            assert!(text.contains("│ Total "), "{name}\n{text}");
        }
        press(&mut app, KeyCode::End);
        assert!(screen(&app, 120, 24).contains("│ 2026-12-01 │"));
    }

    #[test]
    fn keys_choose_the_grouping_and_provider() {
        let mut app = app();
        press(&mut app, KeyCode::End);
        let cases = [
            (KeyCode::Tab, "│ 2026-12-14 │", "│ 2026-12-20 │"),
            (KeyCode::Tab, "│ 2026-12    │", "│ 2026-12-14 │"),
            (KeyCode::Right, "gpt-6.2-sol", "opus-5-5"),
            (KeyCode::Right, "opus-5-5", "gpt-6.2-sol"),
            (KeyCode::BackTab, "│ 2026-11-30 │", "│ 2026-12    │"),
        ];
        for (code, shown, hidden) in cases {
            press(&mut app, code);
            let text = screen(&app, 120, 40);
            assert!(text.contains(shown), "{code:?}\n{text}");
            assert!(!text.contains(hidden), "{code:?}\n{text}");
        }
    }

    #[test]
    fn closing_returns_to_the_accounts() {
        for code in [KeyCode::Esc, KeyCode::Char('q'), KeyCode::Char('u')] {
            let mut app = app();
            assert_eq!(press(&mut app, KeyCode::Char('r')), Effect::Refresh);
            assert!(app.spending.is_some());
            assert_eq!(press(&mut app, code), Effect::Stay);
            assert!(app.spending.is_none(), "{code:?}");
        }
    }

    #[test]
    fn missing_usage_is_explained() {
        let mut app = app();
        app.recorded.clear();
        assert!(screen(&app, 80, 20).contains("Reading transcripts"));
        app.recorded
            .insert(Period::All, vec![(Provider::Codex, None)]);
        assert!(screen(&app, 80, 20).contains("codex usage unavailable"));
        let empty = vec![(Provider::Codex, Some(Usage::default()))];
        app.recorded.insert(Period::All, empty);
        assert!(screen(&app, 80, 20).contains("No usage recorded"));
    }

    #[test]
    fn small_terminals_keep_the_total_and_the_way_back() {
        let app = app();
        for (width, height) in [(60, 12), (80, 16), (100, 30)] {
            let text = screen(&app, width, height);
            assert!(text.contains("│ Total "), "{width}x{height}\n{text}");
            assert!(text.contains("$22.00"), "{width}x{height}\n{text}");
            assert!(text.contains("esc back"), "{width}x{height}\n{text}");
        }
    }

    #[test]
    fn the_table_keeps_its_size_when_the_view_changes() {
        for (width, height) in [(60, 20), (84, 30), (120, 60)] {
            let mut app = app();
            let borders = |app: &App| -> Vec<_> {
                screen(app, width, height)
                    .lines()
                    .map(str::to_owned)
                    .enumerate()
                    .filter(|(_, line)| line.contains(['┌', '└']))
                    .collect()
            };
            let first = borders(&app);
            assert_eq!(first.len(), 2);
            for code in [
                KeyCode::Tab,
                KeyCode::Tab,
                KeyCode::Right,
                KeyCode::Right,
                KeyCode::Tab,
            ] {
                press(&mut app, code);
                assert_eq!(borders(&app), first, "{width}x{height} {code:?}");
            }
        }
    }
}
