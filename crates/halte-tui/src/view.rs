use crate::app::{App, Confirmation, Item, Level, Quota, Section, SignInChoice, Usage};
use halte_core::accounts::SignIn;
use halte_core::provider::Provider;
use halte_core::usage::{Period, compact, dollars};
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph};
use std::time::{SystemTime, UNIX_EPOCH};

const WORDMARK: [&str; 6] = [
    "██╗  ██╗ █████╗ ██╗    ██████╗ ███████╗",
    "██║  ██║██╔══██╗██║    ╚═██╔═╝ ██╔════╝",
    "███████║███████║██║      ██║   █████╗  ",
    "██╔══██║██╔══██║██║      ██║   ██╔══╝  ",
    "██║  ██║██║  ██║███████╗ ██║   ███████╗",
    "╚═╝  ╚═╝╚═╝  ╚═╝╚══════╝ ╚═╝   ╚══════╝",
];

const GRADIENT: [Color; 6] = [
    Color::Indexed(51),
    Color::Indexed(45),
    Color::Indexed(39),
    Color::Indexed(33),
    Color::Indexed(63),
    Color::Indexed(99),
];
const SELECTED_BACKGROUND: Color = Color::Indexed(237);

const HUB: [&str; 6] = [
    "   ┃   ┃   ",
    "●──┨   ┠──●",
    "   ┣━━━┫   ",
    "●──┨   ┠──●",
    "   ┃   ┃   ",
    "           ",
];

const MAX_WIDTH: u16 = 108;
const COLUMNS_FROM: u16 = 90;
const LOGO_ROWS: u16 = 8;

pub fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

pub fn accent() -> Style {
    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
}

pub fn good() -> Style {
    Style::new().fg(Color::Green).add_modifier(Modifier::BOLD)
}

fn warn() -> Style {
    Style::new().fg(Color::Yellow)
}

pub fn level_style(level: Level) -> Style {
    match level {
        Level::Info => dim(),
        Level::Good => good(),
        Level::Warn => warn(),
    }
}

fn usage_color(used: f64) -> Color {
    if used >= 90.0 {
        Color::Red
    } else if used >= 70.0 {
        Color::Yellow
    } else {
        Color::Green
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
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

fn styled_chars(row: &'static str, style: impl Fn(char) -> Style) -> Vec<Span<'static>> {
    row.chars()
        .map(|c| Span::styled(c.to_string(), style(c)))
        .collect()
}

pub fn logo() -> Vec<Line<'static>> {
    HUB.into_iter()
        .zip(WORDMARK)
        .zip(GRADIENT)
        .map(|((hub, word), color)| {
            let row = Style::new().fg(color).add_modifier(Modifier::BOLD);
            let mut spans = styled_chars(hub, |c| match c {
                '●' => dim(),
                '─' => dim(),
                _ => row,
            });
            spans.push(Span::raw("  "));
            spans.push(Span::styled(word, row));
            Line::from(spans)
        })
        .collect()
}

pub fn too_small(area: Rect, app: &App) -> bool {
    if area.width < 32 || area.height < 10 {
        return true;
    }
    let email = match &app.confirm {
        Some(Confirmation::SignOut(_, account)) => &account.email,
        Some(Confirmation::Remove(entry)) => match &entry.item {
            Item::Active(account) | Item::Retained(account) => &account.email,
            _ => return true,
        },
        None => return false,
    };
    let width = usize::from(area.width.min(66) - 4);
    email.chars().count().div_ceil(width) + 5 > usize::from(area.height)
}

pub fn draw(frame: &mut Frame, app: &App) {
    if too_small(frame.area(), app) {
        frame.render_widget(Paragraph::new("Resize · Esc cancel · q quit"), frame.area());
        return;
    }
    if let Some(picker) = &app.history {
        draw_history(frame, picker);
        return;
    }
    if let Some(spending) = &app.spending {
        crate::spending::draw(frame, app, spending);
        return;
    }
    let [area] = Layout::horizontal([Constraint::Max(MAX_WIDTH)])
        .flex(Flex::Center)
        .areas(frame.area());
    let mut sections: Vec<&Section> = app.visible().collect();
    let columns = sections.len() > 1 && area.width >= COLUMNS_FROM;
    let mut cards = card_heights(app, &sections, area.width, columns);
    let footer_lines = footer_lines(app, area.width);
    let footer_height = footer_lines.len() as u16;
    // Keep the focused list visible when stacked cards would clip the cursor.
    if !columns
        && sections.len() > 1
        && cards.iter().sum::<u16>() + footer_height + 4 > area.height
        && let Some(entry) = app.selected()
    {
        sections.retain(|s| s.provider == entry.provider);
        cards = card_heights(app, &sections, area.width, false);
    }
    let body_height = if columns {
        cards.iter().copied().max().unwrap_or(3)
    } else {
        cards.iter().sum::<u16>().max(3)
    };
    let gap = u16::from(area.height >= footer_height + 7);
    let body_height = body_height.min(area.height.saturating_sub(footer_height + 3 + gap));
    let roomy = area.height >= LOGO_ROWS + body_height + footer_height + 6 && area.width >= 52;
    let [_, header, body, _, status, _, footer] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(if roomy { LOGO_ROWS + 1 } else { 2 }),
        Constraint::Length(body_height),
        Constraint::Length(gap),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(footer_height),
    ])
    .areas(area);
    draw_header(frame, header, app, roomy);
    draw_cards(frame, body, app, &sections, columns, &cards);
    draw_status(frame, status, app);
    if app.confirm.is_none() && app.sign_in.is_none() {
        frame.render_widget(
            Paragraph::new(footer_lines).alignment(Alignment::Center),
            footer,
        );
    }
    if let Some(confirm) = &app.confirm {
        draw_confirmation(frame, app, confirm);
    }
    if app.help {
        draw_help(frame, app);
    }
    if let Some(choice) = app.sign_in {
        draw_sign_in(frame, choice);
    }
}

fn draw_history(frame: &mut Frame, picker: &crate::app::HistoryPicker) {
    let width = frame.area().width.min(56);
    let room = usize::from(width - 4);
    let total = picker.row_count();
    let visible = total.min(usize::from(frame.area().height - 7));
    let mut lines = vec![
        Line::styled(
            shorten(&picker.account.email, room),
            Style::new().add_modifier(Modifier::BOLD),
        ),
        Line::styled("Close sessions before saving", warn()),
        Line::styled(
            if picker.signed_out {
                "Choose Isolated to leave"
            } else {
                ""
            },
            dim(),
        ),
    ];
    let group = picker
        .cursor
        .checked_sub(1)
        .and_then(|i| picker.groups.get(i));
    if picker.deleting
        && let Some((name, _)) = group
    {
        lines.push(Line::styled("Delete group and history?", warn()));
        for chunk in name.as_bytes().chunks(room) {
            lines.push(Line::styled(
                String::from_utf8_lossy(chunk).into_owned(),
                accent(),
            ));
        }
        lines.push(Line::styled("This cannot be undone", warn()));
        lines.push(Line::raw("y delete   N/Esc cancel"));
    } else if let Some(name) = &picker.draft {
        lines.push(Line::raw(if group.is_some() {
            "Rename group"
        } else {
            "New group name"
        }));
        lines.push(Line::styled(
            format!("{}▏", &name[name.len().saturating_sub(room - 1)..]),
            accent(),
        ));
        lines.push(Line::styled("a-z  0-9  -  _  ·  max 32", dim()));
        lines.push(Line::styled(picker.notice.unwrap_or(""), warn()));
        let hint = if group.is_some() {
            "Space/Enter save   Esc back"
        } else if picker.groups.iter().any(|(existing, _)| existing == name) {
            "Space/Enter find   Esc back"
        } else {
            "Space/Enter create  Esc back"
        };
        lines.push(Line::raw(hint));
    } else {
        let first = picker
            .cursor
            .saturating_sub(visible / 2)
            .min(total - visible);
        for index in first..first + visible {
            let selected = index == picker.cursor;
            let current = index == picker.current;
            let (label, detail) = if index == 0 {
                ("Isolated", "Private history".to_owned())
            } else if !picker.signed_out && index == total - 1 {
                ("Create new group", String::new())
            } else {
                let (name, n) = &picker.groups[index - 1];
                (
                    name.as_str(),
                    format!("{n} account{}", if *n == 1 { "" } else { "s" }),
                )
            };
            let label = shorten(label, room.saturating_sub(5 + detail.len()));
            let gap = room.saturating_sub(4 + label.chars().count() + detail.len());
            let row = Line::from(vec![
                Span::styled(if selected { "▸ " } else { "  " }, accent()),
                Span::styled(
                    if current {
                        "● "
                    } else if !picker.signed_out && index == total - 1 {
                        "+ "
                    } else {
                        "○ "
                    },
                    if current { good() } else { dim() },
                ),
                Span::styled(label, if selected { accent() } else { Style::new() }),
                Span::raw(" ".repeat(gap)),
                Span::styled(detail, dim()),
            ]);
            lines.push(if selected {
                row.style(Style::new().bg(SELECTED_BACKGROUND))
            } else {
                row
            });
        }
        lines.push(if let Some(message) = picker.notice {
            Line::styled(message, warn())
        } else if let Some((_, n)) = group {
            Line::styled(
                if *n == 0 {
                    "r rename   D delete"
                } else {
                    "r rename   D locked"
                },
                dim(),
            )
        } else if total > visible {
            Line::styled(format!("{} / {total}", picker.cursor + 1), dim())
        } else {
            Line::default()
        });
        lines.push(Line::raw(if picker.signed_out {
            "↑↓  Space/Enter leave  Esc"
        } else {
            "↑↓  Space/Enter pick  Esc"
        }));
    }
    let [column] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(frame.area());
    let [area] = Layout::vertical([Constraint::Length(lines.len() as u16 + 2)])
        .flex(Flex::Center)
        .areas(column);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(accent())
        .padding(Padding::horizontal(1))
        .title(format!(" {} · History group ", picker.provider));
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn sign_in_lines(choice: SignInChoice, compact: bool) -> Vec<Line<'static>> {
    let link_detail = match choice.provider {
        Provider::Codex => "they open it and enter the code shown here",
        Provider::Claude => "they sign in and send back the code they get",
    };
    let options = if compact {
        [
            (SignIn::Browser, "Local browser", "Sign in here"),
            (SignIn::Link, "Send a link", "Use another device"),
        ]
    } else {
        [
            (
                SignIn::Browser,
                "Use a browser on this computer",
                "opens the sign-in page here",
            ),
            (SignIn::Link, "Send a link to someone else", link_detail),
        ]
    };
    let mut lines = vec![];
    for (index, (method, title, detail)) in options.into_iter().enumerate() {
        if index > 0 {
            lines.push(Line::raw(""));
        }
        let selected = method == choice.method;
        lines.push(Line::from(vec![
            Span::styled(if selected { "▸ " } else { "  " }, accent()),
            Span::styled(
                title,
                if selected {
                    Style::new().add_modifier(Modifier::BOLD)
                } else {
                    Style::new()
                },
            ),
        ]));
        lines.push(Line::from(Span::styled(format!("  {detail}"), dim())));
    }
    lines
}

fn draw_sign_in(frame: &mut Frame, choice: SignInChoice) {
    let compact = frame.area().width < 50;
    let lines = sign_in_lines(choice, compact);
    let width = lines.iter().map(Line::width).max().unwrap_or(0) as u16 + 4;
    let height = lines.len() as u16 + 2;
    let [column] = Layout::horizontal([Constraint::Length(width.max(40))])
        .flex(Flex::Center)
        .areas(frame.area());
    let [area] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(column);
    let name = match choice.provider {
        Provider::Codex => "Codex",
        Provider::Claude => "Claude Code",
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(accent())
        .padding(Padding::horizontal(1))
        .title(Span::styled(format!(" Sign in to {name} "), accent()))
        .title_bottom(
            Line::from(Span::styled(
                if compact {
                    " ↑↓ · enter · esc cancel "
                } else {
                    " ↑↓ choose · enter continue · esc cancel "
                },
                dim(),
            ))
            .right_aligned(),
        );
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App, roomy: bool) {
    let mut lines = if roomy {
        let mut lines = vec![Line::raw("")];
        lines.extend(logo());
        lines
    } else {
        vec![Line::from(Span::styled("halte", accent()))]
    };
    if area.width < 62 {
        lines.push(Line::raw(app.screen.title()));
    } else {
        lines.push(Line::from(vec![
            Span::styled("One station for your AI coding accounts", dim()),
            Span::styled("  ·  ", dim()),
            Span::styled(
                app.screen.title(),
                Style::new().add_modifier(Modifier::BOLD),
            ),
        ]));
    }
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area);
}

fn aligned_rows(app: &App, sections: &[&Section], columns: bool) -> usize {
    if columns {
        sections
            .iter()
            .map(|s| list_rows(app, s))
            .max()
            .unwrap_or(0)
    } else {
        0
    }
}

fn card_heights(app: &App, sections: &[&Section], width: u16, columns: bool) -> Vec<u16> {
    let rows = aligned_rows(app, sections, columns);
    let inner = if columns {
        width / sections.len().max(1) as u16
    } else {
        width
    }
    .saturating_sub(4);
    let heights: Vec<u16> = sections
        .iter()
        .map(|s| card_lines(app, s, inner, rows).len() as u16 + 2)
        .collect();
    if columns {
        let tallest = heights.iter().copied().max().unwrap_or(0);
        vec![tallest; heights.len()]
    } else {
        heights
    }
}

fn draw_cards(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    sections: &[&Section],
    columns: bool,
    heights: &[u16],
) {
    if sections.is_empty() {
        return;
    }
    let areas = if columns {
        Layout::horizontal(vec![Constraint::Fill(1); sections.len()])
            .spacing(1)
            .split(area)
    } else {
        Layout::vertical(heights.iter().map(|h| Constraint::Length(*h))).split(area)
    };
    let rows = aligned_rows(app, sections, columns);
    let focused = app.selected().map(|e| e.provider);
    for (section, area) in sections.iter().zip(areas.iter()) {
        let is_focused = focused == Some(section.provider);
        let border = if is_focused { accent() } else { dim() };
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(border)
            .padding(Padding::horizontal(1))
            .title(provider_title(section.provider));
        let block = match today_title(app, section.provider, area.width) {
            Some(title) => block.title_bottom(title.right_aligned()),
            None => block,
        };
        let inner = block.inner(*area);
        let lines = card_lines(app, section, inner.width, rows);
        let offset = if is_focused {
            let row = app.cursor.saturating_sub(app.first_index(section.provider));
            (row + 1).saturating_sub(usize::from(inner.height))
        } else {
            0
        };
        frame.render_widget(
            Paragraph::new(lines)
                .scroll((offset as u16, 0))
                .block(block),
            *area,
        );
    }
}

fn provider_title(provider: Provider) -> Line<'static> {
    let (mark, name, color) = match provider {
        Provider::Codex => (">_", "Codex", Color::Indexed(255)),
        Provider::Claude => ("✻", "Claude Code", Color::Indexed(173)),
    };
    Line::from(vec![
        Span::raw(" "),
        Span::styled(mark, Style::new().fg(color).add_modifier(Modifier::BOLD)),
        Span::raw(" "),
        Span::styled(name, Style::new().add_modifier(Modifier::BOLD)),
        Span::raw(" "),
    ])
}

fn today_title(app: &App, provider: Provider, width: u16) -> Option<Line<'static>> {
    if app.screen != crate::Screen::Home {
        return None;
    }
    let today = app
        .recorded
        .get(&Period::Today)
        .and_then(|recorded| recorded.iter().find(|(p, _)| *p == provider));
    let usage = match today {
        Some((_, Some(usage))) => usage,
        Some((_, None)) => return Some(Line::styled(" Today · unavailable ", dim())),
        None => return Some(Line::styled(" Today · … ", dim())),
    };
    let unit = if width < 48 { "" } else { " tokens" };
    Some(Line::from(vec![
        Span::styled(" Today · ", dim()),
        Span::raw(format!("{}{unit}", compact(usage.tokens))),
        Span::styled(" · ", dim()),
        Span::styled(format!("~{} ", dollars(usage.cost)), good()),
    ]))
}

fn list_rows(app: &App, section: &Section) -> usize {
    app.items(section).len().max(1)
}

fn card_lines(app: &App, section: &Section, width: u16, rows: usize) -> Vec<Line<'static>> {
    let mut index = app.first_index(section.provider);
    let mut lines = vec![];
    for item in app.items(section) {
        lines.push(item_line(section, &item, index == app.cursor, width));
        index = index.saturating_add(1);
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled("nothing to choose here", dim())));
    }
    let list_height = rows.max(lines.len());
    let Some(account) = &section.preview else {
        if app.screen == crate::Screen::Home && !section.active.is_empty() {
            lines.resize(list_height + 2, Line::raw(""));
            lines.push(Line::styled("QUOTA", dim().add_modifier(Modifier::BOLD)));
            lines.push(Line::styled("Sign in to view usage", dim()));
            lines.push(Line::raw(""));
        }
        return lines;
    };
    lines.resize(list_height, Line::raw(""));
    if let Some((name, n)) = section.group(account) {
        let count = format!("{n} account{}", if n == 1 { "" } else { "s" });
        let name = shorten(name, usize::from(width).saturating_sub(9 + count.len()));
        lines.push(Line::from(vec![
            Span::styled("GROUP", dim().add_modifier(Modifier::BOLD)),
            Span::styled(format!(" · {name} · {count}"), accent()),
        ]));
        let auto = match (section.auto, n) {
            (false, _) => Line::styled("Auto-switch off", dim()),
            (true, 1) => Line::styled("Auto-switch · no alternative", warn()),
            (true, _) if width < 35 => {
                Line::styled(format!("Auto-switch on · {} more", n - 1), good())
            }
            (true, _) => Line::styled(
                format!(
                    "Auto-switch on · {} other account{}",
                    n - 1,
                    if n == 2 { "" } else { "s" }
                ),
                good(),
            ),
        };
        lines.push(auto);
    } else {
        lines.push(Line::styled("History · isolated", dim()));
        lines.push(Line::styled("Auto-switch off", dim()));
    }
    let mut heading = vec![Span::styled("QUOTA", dim().add_modifier(Modifier::BOLD))];
    let owner = &account.email;
    let state = quota_state(section, now());
    let available = usize::from(width).saturating_sub(8);
    let owner = shorten(
        owner,
        available
            .saturating_sub(state.as_ref().map_or(0, |s| s.chars().count() + 2))
            .max(8),
    );
    heading.push(Span::styled(format!(" · {owner}"), dim()));
    if let Some(state) = state {
        heading.push(Span::styled(format!("  {state}"), dim()));
    }
    lines.push(Line::from(heading));
    lines.extend(quota_lines(section, width));
    // Reserve both usage windows even while loading or showing a single limit.
    lines.resize_with(lines.len().max(list_height + 5), Line::default);
    lines
}

fn shorten(text: &str, room: usize) -> String {
    if text.chars().count() <= room {
        return text.to_owned();
    }
    let kept: String = text.chars().take(room.saturating_sub(1)).collect();
    format!("{kept}…")
}

fn item_line(section: &Section, item: &Item, selected: bool, width: u16) -> Line<'static> {
    let effective = section.is_effective(item);
    let (marker, label, label_style) = match item {
        Item::Active(account) => (
            if effective {
                ("●", good())
            } else {
                ("○", dim())
            },
            account.email.clone(),
            if effective { good() } else { Style::new() },
        ),
        Item::Retained(account) => (("◌", dim()), account.email.clone(), dim()),
        Item::SignIn => (
            ("+", accent()),
            "sign in a new account".to_owned(),
            accent(),
        ),
    };
    let mut tags = vec![];
    if effective {
        tags.push("default");
    }
    if matches!(item, Item::Retained(_)) {
        tags.push("signed out");
    }
    let history;
    if let Item::Active(account) | Item::Retained(account) = item {
        let group = section.group(account);
        let name = group.map_or("isolated", |(name, _)| {
            if name == "isolated" {
                "group isolated"
            } else {
                name
            }
        });
        let room = usize::from(width).saturating_sub(16);
        if tags.len() == 1 && effective && name.len() + 10 > room {
            tags.clear();
        }
        let previous = tags
            .iter()
            .map(|tag| tag.chars().count() + 3)
            .sum::<usize>();
        history = format!(
            "[{}]",
            shorten(name, room.saturating_sub(previous + 2).max(4))
        );
        tags.push(&history);
    }
    let tags = tags.join(" · ");
    let room = usize::from(width).saturating_sub(4 + 2 + tags.chars().count());
    let label = shorten(&label, room);
    let used = 4 + label.chars().count() + tags.chars().count();
    let gap = usize::from(width).saturating_sub(used).max(2);
    let line = Line::from(vec![
        Span::styled(if selected { "▸ " } else { "  " }, accent()),
        Span::styled(marker.0, marker.1),
        Span::raw(" "),
        Span::styled(label, label_style),
        Span::raw(" ".repeat(gap)),
        Span::styled(tags, warn()),
    ]);
    if selected {
        line.style(Style::new().bg(SELECTED_BACKGROUND))
    } else {
        line
    }
}

pub fn ago(observed: u64, now: u64) -> String {
    let seconds = now.saturating_sub(observed);
    match seconds {
        0..60 => "just now".to_owned(),
        60..3_600 => format!("{}m ago", seconds / 60),
        3_600..86_400 => format!("{}h ago", seconds / 3_600),
        _ => format!("{}d ago", seconds / 86_400),
    }
}

fn quota_state(section: &Section, now: u64) -> Option<String> {
    let (_, observed) = section.cached.as_ref()?;
    match section.quota {
        Quota::Loading => Some(format!("updated {} · refreshing…", ago(*observed, now))),
        Quota::Failed(_) => Some(format!("from {}", ago(*observed, now))),
        _ => None,
    }
}

fn quota_lines(section: &Section, width: u16) -> Vec<Line<'static>> {
    let note = |text: &str| vec![Line::from(Span::styled(text.to_owned(), dim()))];
    let usage = match (&section.quota, &section.cached) {
        (Quota::Loading | Quota::Failed(_), Some((usage, _))) => usage,
        (Quota::Ready(usage), _) => usage,
        (Quota::Loading, None) => return note("checking…"),
        (Quota::Failed(message), None) => return note(failure_note(message)),
    };
    let now = now();
    let resets: Vec<String> = usage.iter().map(|u| until(u.reset, now)).collect();
    let column = resets.iter().map(|r| r.chars().count()).max().unwrap_or(0);
    usage
        .iter()
        .zip(resets)
        .map(|(u, reset)| usage_line(u, reset, column, width))
        .collect()
}

pub fn failure_note(message: &str) -> &'static str {
    if message.contains("no usage") {
        "no usage yet · enable status line recording"
    } else if message.contains("stale") {
        "no update for 15+ min · check status line"
    } else if message.contains("limiting usage checks") {
        "rate limited by Anthropic · retrying later"
    } else if message.contains("expired") {
        "login token expired · open Claude once"
    } else if message.contains("rejected") || message.contains("sign in") {
        "sign in to Claude again"
    } else if message.contains("Keychain") {
        "Keychain access denied"
    } else if message.contains("reach Anthropic") {
        "offline · could not reach Anthropic"
    } else if message.contains("signed out") {
        "signed out"
    } else {
        "unavailable right now"
    }
}

fn usage_line(usage: &Usage, reset: String, column: usize, width: u16) -> Line<'static> {
    let fixed = 7 + 5 + 2 + column;
    let cells = usize::from(width).saturating_sub(fixed).clamp(6, 30);
    let filled = ((usage.used.clamp(0.0, 100.0) / 100.0) * cells as f64).round() as usize;
    let color = usage_color(usage.used);
    Line::from(vec![
        Span::raw(format!("{:<7}", usage.label)),
        Span::styled("█".repeat(filled), Style::new().fg(color)),
        Span::styled("░".repeat(cells - filled), dim()),
        Span::styled(
            format!("{:>5}", format!("{:.0}%", usage.used)),
            Style::new().fg(color),
        ),
        Span::styled(format!("  {reset}"), dim()),
    ])
}

fn draw_confirmation(frame: &mut Frame, app: &App, confirm: &Confirmation) {
    let (provider, account, action, detail) = match confirm {
        Confirmation::SignOut(provider, account) => {
            (*provider, account, "Sign out", "Keep local profile")
        }
        Confirmation::Remove(entry) => {
            let (Item::Active(account) | Item::Retained(account)) = &entry.item else {
                return;
            };
            (
                entry.provider,
                account,
                "Remove",
                "Delete private profile data",
            )
        }
    };
    let default = app
        .section(provider)
        .is_some_and(|s| s.effective.as_deref() == Some(account.id.as_str()));
    let width = frame.area().width.min(66);
    let email_lines = |email: &str| {
        email
            .chars()
            .collect::<Vec<_>>()
            .chunks(usize::from(width) - 4)
            .map(|chunk| {
                Line::styled(
                    chunk.iter().collect::<String>(),
                    Style::new().add_modifier(Modifier::BOLD),
                )
            })
            .collect::<Vec<_>>()
    };
    let mut lines = email_lines(&account.email);
    lines.push(Line::raw(detail));
    if default {
        lines.push(Line::styled("Default will change", warn()));
    }
    lines.push(Line::styled("y/N · Esc cancel", accent()));
    let [column] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(frame.area());
    let [area] = Layout::vertical([Constraint::Length(lines.len() as u16 + 2)])
        .flex(Flex::Center)
        .areas(column);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(warn())
        .padding(Padding::horizontal(1))
        .title(format!(" {action} · {provider}? "));
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_status(frame: &mut Frame, area: Rect, app: &App) {
    if let Some((level, text)) = &app.message {
        let line = Line::styled(text.as_str(), level_style(*level));
        frame.render_widget(Paragraph::new(line).alignment(Alignment::Center), area);
    }
}

fn draw_help(frame: &mut Frame, app: &App) {
    let groups = app.screen.keymap();
    let key_width = groups
        .iter()
        .flat_map(|(_, keys)| keys.iter().map(|(k, _)| k.chars().count()))
        .max()
        .unwrap_or(0);
    let compact = frame.area().height < 24;
    let mut lines = vec![];
    for (index, (title, keys)) in groups.iter().enumerate() {
        if !compact {
            if index > 0 {
                lines.push(Line::raw(""));
            }
            lines.push(Line::from(Span::styled(
                *title,
                dim().add_modifier(Modifier::BOLD),
            )));
        }
        for (key, description) in keys {
            lines.push(Line::from(vec![
                Span::styled(format!("{key:<key_width$}"), accent()),
                Span::raw("   "),
                Span::raw(*description),
            ]));
        }
    }
    if app.screen == crate::Screen::Home && (frame.area().width < 49 || frame.area().height < 18) {
        lines = [
            "↑↓ j/k move   ←→ Tab switch",
            "Enter launch   Space default",
            "a add   o sign out",
            "D remove   s signed out",
            "r refresh   t auto-switch",
            "g history group   u usage",
            "? help   Esc cancel   q quit",
        ]
        .into_iter()
        .map(Line::raw)
        .collect();
    }
    let content = lines.iter().map(Line::width).max().unwrap_or(0) as u16;
    let width = (content + 4).max(30);
    let height = lines.len() as u16 + 2;
    let [column] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(frame.area());
    let [area] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(column);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(accent())
        .padding(Padding::horizontal(1))
        .title(Span::styled(" Keys ", accent()))
        .title_bottom(Line::from(Span::styled(" any key closes ", dim())).right_aligned());
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn footer_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    let entry = app.selected();
    let item = entry.as_ref().map(|e| &e.item);
    let mut lines = wrap_hints(app, width, item);
    // Shorter sign-in hints must not shift the cards or change the stacked layout.
    if app.screen == crate::Screen::Home
        && !matches!(item, Some(Item::Active(_)))
        && let Some(account) = app.visible().find_map(|s| s.active.first())
    {
        let height = wrap_hints(app, width, Some(&Item::Active(account.clone()))).len();
        while lines.len() < height {
            lines.insert(0, Line::default());
        }
    }
    lines
}

fn wrap_hints(app: &App, width: u16, item: Option<&Item>) -> Vec<Line<'static>> {
    let mut hints = app.screen.hints(item);
    if app.show_retained {
        hints.insert(0, ("s", "hide signed out"));
    }
    if width < 50 {
        hints.retain(|(key, _)| !matches!(*key, "↑↓" | "q"));
    }
    pack_hints(&hints, width)
}

pub fn pack_hints(hints: &[(&'static str, &'static str)], width: u16) -> Vec<Line<'static>> {
    let line = |hints: &[(&'static str, &'static str)]| {
        let mut spans = vec![];
        for (index, (key, action)) in hints.iter().enumerate() {
            if index > 0 {
                spans.push(Span::styled(if width < 82 { "  " } else { "   " }, dim()));
            }
            spans.push(Span::styled(*key, accent()));
            spans.push(Span::styled(format!(" {action}"), dim()));
        }
        Line::from(spans)
    };
    let mut lines = vec![];
    let mut start = 0;
    for end in 1..hints.len() {
        if line(&hints[start..=end]).width() > usize::from(width) {
            lines.push(line(&hints[start..end]));
            start = end;
        }
    }
    lines.push(line(&hints[start..]));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Account, Screen};
    use halte_core::usage::Usage as RecordedUsage;
    use ratatui::{Terminal, backend::TestBackend};

    fn section(provider: Provider, emails: &[&str], quota: Quota) -> Section {
        Section {
            provider,
            active: emails
                .iter()
                .map(|e| Account {
                    id: e.to_string(),
                    email: e.to_string(),
                })
                .collect(),
            retained: vec![],
            effective: emails.first().map(|e| e.to_string()),
            groups: Default::default(),
            auto: false,
            quota,
            cached: None,
            preview: Some(Account {
                id: "sample".into(),
                email: emails.first().copied().unwrap_or("me@example.com").into(),
            }),
        }
    }

    fn screen_text(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol().to_owned())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn sample(screen: Screen) -> App {
        App::new(
            screen,
            vec![
                section(
                    Provider::Codex,
                    &["a@example.com", "b@example.com"],
                    Quota::Ready(vec![Usage {
                        label: "5-hour".into(),
                        used: 50.0,
                        reset: None,
                    }]),
                ),
                section(
                    Provider::Claude,
                    &[],
                    Quota::Failed("the Claude login token expired".into()),
                ),
            ],
        )
    }

    #[test]
    fn logo_rows_have_equal_width() {
        let widths: Vec<usize> = logo().iter().map(Line::width).collect();
        assert!(widths.iter().all(|w| *w == widths[0]), "{widths:?}");
    }

    #[test]
    fn until_uses_the_largest_units() {
        let cases = [
            ("unknown", None, "reset unknown"),
            ("minutes", Some(1_000 + 125), "resets in 2m"),
            ("hours", Some(1_000 + 3 * 3_600 + 60), "resets in 3h 1m"),
            ("days", Some(1_000 + 2 * 86_400 + 7_200), "resets in 2d 2h"),
        ];
        for (name, reset, expected) in cases {
            assert_eq!(until(reset, 1_000), expected, "{name}");
        }
    }

    #[test]
    fn history_picker_shows_group_members_and_account_specific_switching() {
        use ratatui::crossterm::event::{KeyCode, KeyEvent};
        let mut app = sample(Screen::Home);
        let section = &mut app.sections[0];
        section.auto = true;
        section.preview = Some(section.active[0].clone());
        section.groups.insert(
            "work".into(),
            section.active.iter().map(|a| a.id.clone()).collect(),
        );
        section.groups.insert("personal".into(), vec![]);
        let text = screen_text(&app, 100, 28);
        for label in [
            "[work]",
            "work · 2 accounts",
            "Auto-switch on · 1 other account",
            "g group",
            "run once",
        ] {
            assert!(text.contains(label), "{text}");
        }
        app.handle_key(KeyEvent::from(KeyCode::Char('g'))).unwrap();
        let text = screen_text(&app, 80, 20);
        for label in [
            "Space/Enter pick",
            "r rename   D locked",
            "Isolated",
            "▸ ● work",
            "personal",
            "0 accounts",
            "Create new group",
        ] {
            assert!(text.contains(label), "{text}");
        }
        app.handle_key(KeyEvent::from(KeyCode::Down)).unwrap();
        let compact = screen_text(&app, 32, 10);
        assert!(compact.contains("▸ + Create new group"), "{compact}");
        app.handle_key(KeyEvent::from(KeyCode::Esc)).unwrap();
        app.sections[0].groups.clear();
        let text = screen_text(&app, 100, 28);
        assert!(
            text.contains("[isolated]") && !text.contains("Auto-switch on"),
            "{text}"
        );
    }

    #[test]
    fn wide_terminals_show_cards_side_by_side() {
        let text = screen_text(&sample(Screen::Home), 100, 34);
        assert!(text.contains("██╗  ██╗ █████╗"), "{text}");
        let codex = text.lines().find(|l| l.contains(">_ Codex")).unwrap();
        assert!(codex.contains("✻ Claude Code"), "{text}");
        assert!(text.contains("▸ ● a@example.com"), "{text}");
        assert!(text.contains("default"), "{text}");
        assert!(!text.contains("system"), "{text}");
        assert!(text.contains("5-hour"), "{text}");
        assert!(text.contains("50%"), "{text}");
        assert!(text.contains("login token expired"), "{text}");
        assert!(!text.contains("○ me@example.com"), "{text}");
        assert!(text.contains("space set default"), "{text}");
        assert!(text.contains("? more"), "{text}");
        assert!(text.contains("q quit"), "{text}");
    }

    #[test]
    fn tall_terminals_center_the_content_vertically() {
        let text = screen_text(&sample(Screen::Home), 100, 40);
        let rows: Vec<&str> = text.lines().collect();
        let logo = rows.iter().position(|l| l.contains("██╗  ██╗")).unwrap();
        let footer = rows.iter().position(|l| l.contains("q quit")).unwrap();
        let last_card = rows.iter().rposition(|l| l.contains("╰")).unwrap();
        assert!(logo > 2, "{text}");
        assert_eq!(footer, 39, "{text}");
        assert!((footer - last_card).abs_diff(logo) <= 2, "{text}");
    }

    #[test]
    fn question_mark_shows_every_key() {
        let mut app = sample(Screen::Home);
        app.help = true;
        let text = screen_text(&app, 100, 40);
        for expected in [
            "Keys",
            "next provider",
            "shift+tab",
            "set default for Halte and CLI",
            "add an account",
            "remove profile",
            "any key closes",
        ] {
            assert!(text.contains(expected), "{expected}\n{text}");
        }
    }

    #[test]
    fn ago_uses_the_largest_unit() {
        let cases = [
            ("seconds", 1_030, "just now"),
            ("minutes", 1_000 + 5 * 60, "5m ago"),
            ("hours", 1_000 + 2 * 3_600, "2h ago"),
            ("days", 1_000 + 3 * 86_400, "3d ago"),
        ];
        for (name, now, expected) in cases {
            assert_eq!(ago(1_000, now), expected, "{name}");
        }
    }

    #[test]
    fn cached_usage_shows_while_refreshing_or_after_a_failure() {
        let cached = Some((
            vec![Usage {
                label: "5-hour".into(),
                used: 40.0,
                reset: None,
            }],
            now() - 300,
        ));
        let cases = [
            ("refreshing", Quota::Loading, "updated 5m ago · refreshing…"),
            ("failed", Quota::Failed("timeout".into()), "from 5m ago"),
        ];
        for (name, quota, state) in cases {
            let mut codex = section(Provider::Codex, &["a@example.com"], quota);
            codex.cached = cached.clone();
            let app = App::new(Screen::Home, vec![codex]);
            let text = screen_text(&app, 100, 34);
            assert!(text.contains(state), "{name}\n{text}");
            assert!(text.contains("40%"), "{name}\n{text}");
        }
    }

    #[test]
    fn sign_in_preserves_card_bounds_without_showing_previous_usage() {
        for (width, height) in [(100, 32), (80, 24), (60, 32), (44, 22)] {
            let mut app = sample(Screen::Home);
            app.sections[1].preview = None;
            let bounds = |app: &App| {
                screen_text(app, width, height)
                    .lines()
                    .enumerate()
                    .filter(|(_, line)| line.contains(['╭', '╰']))
                    .map(|(row, line)| (row, line.to_owned()))
                    .collect::<Vec<_>>()
            };
            let before = bounds(&app);
            assert!(!before.is_empty());
            app.cursor = 2;
            app.sections[0].preview = app.preview_for(&app.sections[0]);
            assert_eq!(before, bounds(&app), "{width}x{height}");
            let text = screen_text(&app, width, height);
            assert!(
                text.contains("Sign in to view usage") && !text.contains("50%"),
                "{text}"
            );
            app.cursor = 0;
            app.sections[0].preview = app.preview_for(&app.sections[0]);
            app.sections[0].quota = Quota::Loading;
            assert_eq!(before, bounds(&app));
        }
    }

    #[test]
    fn quota_headings_line_up_when_cards_sit_side_by_side() {
        let text = screen_text(&sample(Screen::Home), 100, 34);
        let rows: Vec<&str> = text.lines().filter(|l| l.contains("QUOTA")).collect();
        assert_eq!(rows.len(), 1, "{text}");
        assert_eq!(rows[0].matches("QUOTA").count(), 2, "{text}");
    }

    #[test]
    fn long_emails_shorten_so_tags_stay_whole() {
        let cases = [
            ("fits", "a@example.com", 20, "a@example.com"),
            ("exact", "abcde", 5, "abcde"),
            (
                "too long",
                "nami-cc-support@namitech.io",
                20,
                "nami-cc-support@nam…",
            ),
        ];
        for (name, text, room, expected) in cases {
            assert_eq!(shorten(text, room), expected, "{name}");
        }
    }

    #[test]
    fn quota_failures_explain_the_cause() {
        let cases = [
            (
                "never recorded",
                "no usage yet; configure halte quota claude --record",
                "status line recording",
            ),
            (
                "rate limited",
                "Anthropic is limiting usage checks; next try in 15m",
                "rate limited",
            ),
            (
                "expired",
                "the Claude login token expired; open Claude once to refresh it",
                "open Claude",
            ),
            (
                "keychain",
                "no Claude login in the Keychain, or access was denied",
                "Keychain",
            ),
            (
                "timeout",
                "timed out waiting for the Codex account",
                "unavailable right now",
            ),
        ];
        for (name, message, expected) in cases {
            assert!(failure_note(message).contains(expected), "{name}");
        }
    }

    #[test]
    fn sign_in_choice_explains_each_method() {
        let cases = [
            (Provider::Codex, SignIn::Link, "enter the code shown here"),
            (
                Provider::Claude,
                SignIn::Link,
                "send back the code they get",
            ),
        ];
        for (provider, method, detail) in cases {
            let mut app = sample(Screen::Home);
            app.sign_in = Some(SignInChoice { provider, method });
            let text = screen_text(&app, 100, 34);
            assert!(text.contains("Use a browser on this computer"), "{text}");
            assert!(text.contains("▸ Send a link to someone else"), "{text}");
            assert!(text.contains(detail), "{text}");
            assert!(text.contains("esc cancel"), "{text}");
        }
    }

    #[test]
    fn narrow_terminals_stack_cards_and_hide_the_logo() {
        let text = screen_text(&sample(Screen::Home), 70, 24);
        assert!(!text.contains("█████╗"), "{text}");
        let codex = text.lines().position(|l| l.contains(">_ Codex")).unwrap();
        let claude = text
            .lines()
            .position(|l| l.contains("✻ Claude Code"))
            .unwrap();
        assert!(claude > codex, "{text}");
    }

    #[test]
    fn compact_terminals_keep_every_selection_visible() {
        let mut app = sample(Screen::Home);
        for (w, h) in [(32, 10), (44, 20), (80, 12), (100, 12)] {
            for cursor in 0..app.entries().len() {
                app.cursor = cursor;
                let text = screen_text(&app, w, h);
                assert_eq!(text.matches('▸').count(), 1, "{w}x{h} row {cursor}\n{text}");
            }
        }
    }

    #[test]
    fn footer_and_confirmation_follow_the_selected_action() {
        use ratatui::crossterm::event::{KeyCode, KeyEvent};
        let mut app = sample(Screen::Home);
        app.cursor = 3;
        let text = screen_text(&app, 80, 24);
        assert!(
            text.contains("enter sign in") && !text.contains("space set default"),
            "{text}"
        );
        app.cursor = 1;
        let text = screen_text(&app, 80, 24);
        assert!(text.contains("QUOTA · a@example.com"), "{text}");
        for key in ['o', 'D'] {
            app.handle_key(KeyEvent::from(KeyCode::Char(key))).unwrap();
            let text = screen_text(&app, 44, 20);
            assert!(
                text.contains("y/N · Esc cancel") && !text.contains("enter launch"),
                "{text}"
            );
            app.handle_key(KeyEvent::from(KeyCode::Esc)).unwrap();
        }
    }

    #[test]
    fn switching_default_keeps_emails_on_their_rows_and_moves_the_marker() {
        let mut first = section(
            Provider::Codex,
            &["a@example.com", "b@example.com"],
            Quota::Loading,
        );
        first.effective = Some(first.active[1].id.clone());
        let mut app = App::new(Screen::Home, vec![first]);
        app.cursor = 0;
        let before = screen_text(&app, 80, 24);
        let next = section(
            Provider::Codex,
            &["a@example.com", "b@example.com"],
            Quota::Loading,
        );
        app.replace_sections(vec![next]);
        let after = screen_text(&app, 80, 24);
        for email in ["a@example.com", "b@example.com"] {
            assert_eq!(
                before.lines().position(|l| l.contains(email)),
                after.lines().position(|l| l.contains(email))
            );
        }
        assert!(before.contains("● b@example.com"), "{before}");
        assert!(after.contains("▸ ● a@example.com"), "{after}");
        assert!(after.contains("○ b@example.com"), "{after}");
    }

    #[test]
    fn cards_show_what_each_provider_used_today() {
        let mut app = sample(Screen::Home);
        assert!(screen_text(&app, 120, 40).contains("Today · …"));
        let codex = RecordedUsage {
            tokens: 13_837_511,
            cost: 1_008.14,
            ..RecordedUsage::default()
        };
        app.recorded.insert(
            Period::Today,
            vec![(Provider::Codex, Some(codex)), (Provider::Claude, None)],
        );
        let wide = screen_text(&app, 120, 40);
        assert!(wide.contains("Today · 13.8M tokens · ~$1,008.14"), "{wide}");
        assert!(wide.contains("Today · unavailable"), "{wide}");
        let narrow = screen_text(&app, 34, 40);
        assert!(narrow.contains("Today · 13.8M · ~$1,008.14"), "{narrow}");
        let login = screen_text(&sample(Screen::Login), 120, 40);
        assert!(!login.contains("Today"), "{login}");
    }
}
