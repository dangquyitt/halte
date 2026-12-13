use crate::app::{App, Item, Level, Native, Quota, Section, SignInChoice, Usage};
use halte_core::accounts::SignIn;
use halte_core::provider::Provider;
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

fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

fn accent() -> Style {
    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
}

fn good() -> Style {
    Style::new().fg(Color::Green).add_modifier(Modifier::BOLD)
}

fn warn() -> Style {
    Style::new().fg(Color::Yellow)
}

fn level_style(level: Level) -> Style {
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

pub fn draw(frame: &mut Frame, app: &App) {
    let [area] = Layout::horizontal([Constraint::Max(MAX_WIDTH)])
        .flex(Flex::Center)
        .areas(frame.area());
    let sections: Vec<&Section> = app.visible().collect();
    let columns = sections.len() > 1 && area.width >= COLUMNS_FROM;
    let cards = card_heights(app, &sections, area.width, columns);
    let body_height = if columns {
        cards.iter().copied().max().unwrap_or(3)
    } else {
        cards.iter().sum::<u16>().max(3)
    };
    let footer_lines = footer_lines(app, area.width);
    let footer_height = footer_lines.len() as u16;
    let roomy = area.height >= LOGO_ROWS + body_height + footer_height + 6 && area.width >= 52;
    let [_, header, body, _, status, _, footer] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(if roomy { LOGO_ROWS + 1 } else { 2 }),
        Constraint::Length(body_height),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(footer_height),
    ])
    .areas(area);
    draw_header(frame, header, app, roomy);
    draw_cards(frame, body, app, &sections, columns, &cards);
    draw_status(frame, status, app);
    frame.render_widget(
        Paragraph::new(footer_lines).alignment(Alignment::Center),
        footer,
    );
    if app.help {
        draw_help(frame, app);
    }
    if let Some(choice) = app.sign_in {
        draw_sign_in(frame, choice);
    }
}

fn sign_in_lines(choice: SignInChoice) -> Vec<Line<'static>> {
    let link_detail = match choice.provider {
        Provider::Codex => "they open it and enter the code shown here",
        Provider::Claude => "they sign in and send back the code they get",
    };
    let options = [
        (
            SignIn::Browser,
            "Use a browser on this computer",
            "opens the sign-in page here",
        ),
        (SignIn::Link, "Send a link to someone else", link_detail),
    ];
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
    let lines = sign_in_lines(choice);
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
                " ↑↓ choose · enter continue · esc cancel ",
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
    lines.push(Line::from(vec![
        Span::styled("One station for your AI coding accounts", dim()),
        Span::styled("  ·  ", dim()),
        Span::styled(
            app.screen.title(),
            Style::new().add_modifier(Modifier::BOLD),
        ),
    ]));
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
        let auto = if section.auto {
            Span::styled(" auto-switch on ", good())
        } else {
            Span::styled(" auto-switch off ", dim())
        };
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(border)
            .padding(Padding::horizontal(1))
            .title(provider_title(section.provider))
            .title(Line::from(auto).right_aligned());
        let inner = block.inner(*area);
        frame.render_widget(
            Paragraph::new(card_lines(app, section, inner.width, rows)).block(block),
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

fn list_rows(app: &App, section: &Section) -> usize {
    section
        .items()
        .iter()
        .filter(|item| app.screen.shows(item))
        .count()
        .max(1)
}

fn card_lines(app: &App, section: &Section, width: u16, rows: usize) -> Vec<Line<'static>> {
    let mut index = app.first_index(section.provider);
    let mut lines = vec![];
    for item in section.items() {
        if !app.screen.shows(&item) {
            continue;
        }
        lines.push(item_line(section, &item, index == app.cursor, width));
        index = index.saturating_add(1);
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled("nothing to choose here", dim())));
    }
    lines.resize(rows.max(lines.len()), Line::raw(""));
    lines.push(Line::raw(""));
    let mut heading = vec![Span::styled("QUOTA", dim().add_modifier(Modifier::BOLD))];
    if let Some(state) = quota_state(section, now()) {
        heading.push(Span::styled(format!("  {state}"), dim()));
    }
    lines.push(Line::from(heading));
    lines.extend(quota_lines(section, width));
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
        Item::Native => (
            if effective {
                ("●", good())
            } else {
                ("○", dim())
            },
            match &section.native {
                Native::Email(email) => email.clone(),
                Native::Loading => "system login…".to_owned(),
                Native::SignedOut => "system login (signed out)".to_owned(),
                Native::Unknown => "system login".to_owned(),
            },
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
    let merged = matches!(item, Item::Active(account) if section.system_profile() == Some(account));
    if matches!(item, Item::Native) || merged {
        tags.push("system");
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

fn draw_status(frame: &mut Frame, area: Rect, app: &App) {
    let line = if let Some(entry) = &app.confirm {
        let name = match &entry.item {
            Item::Active(account) | Item::Retained(account) => account.email.as_str(),
            _ => "",
        };
        Line::from(vec![
            Span::styled("Remove ", warn().add_modifier(Modifier::BOLD)),
            Span::styled(
                format!("{} {name}", entry.provider),
                Style::new().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                " and its private data? ",
                warn().add_modifier(Modifier::BOLD),
            ),
            Span::styled("y", accent()),
            Span::styled("/", dim()),
            Span::styled("N", accent()),
        ])
    } else if let Some((level, text)) = &app.message {
        Line::from(Span::styled(text.clone(), level_style(*level)))
    } else {
        Line::raw("")
    };
    frame.render_widget(Paragraph::new(line).alignment(Alignment::Center), area);
}

fn draw_help(frame: &mut Frame, app: &App) {
    let groups = app.screen.keymap();
    let key_width = groups
        .iter()
        .flat_map(|(_, keys)| keys.iter().map(|(k, _)| k.chars().count()))
        .max()
        .unwrap_or(0);
    let mut lines = vec![];
    for (index, (title, keys)) in groups.iter().enumerate() {
        if index > 0 {
            lines.push(Line::raw(""));
        }
        lines.push(Line::from(Span::styled(
            *title,
            dim().add_modifier(Modifier::BOLD),
        )));
        for (key, description) in keys {
            lines.push(Line::from(vec![
                Span::styled(format!("{key:<key_width$}"), accent()),
                Span::raw("   "),
                Span::raw(*description),
            ]));
        }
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
    let hints = app.screen.hints();
    let line = |hints: &[(&'static str, &'static str)]| {
        let mut spans = vec![];
        for (index, (key, action)) in hints.iter().enumerate() {
            if index > 0 {
                spans.push(Span::styled("   ", dim()));
            }
            spans.push(Span::styled(*key, accent()));
            spans.push(Span::styled(format!(" {action}"), dim()));
        }
        Line::from(spans)
    };
    let full = line(&hints);
    if full.width() <= usize::from(width) {
        return vec![full];
    }
    let (first, second) = hints.split_at(hints.len().div_ceil(2));
    vec![line(first), line(second)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Account, Screen};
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
            auto: false,
            quota,
            cached: None,
            native: Native::Email("me@example.com".into()),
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
    fn wide_terminals_show_cards_side_by_side() {
        let text = screen_text(&sample(Screen::Home), 100, 34);
        assert!(text.contains("██╗  ██╗ █████╗"), "{text}");
        let codex = text.lines().find(|l| l.contains(">_ Codex")).unwrap();
        assert!(codex.contains("✻ Claude Code"), "{text}");
        assert!(text.contains("▸ ● a@example.com"), "{text}");
        assert!(text.contains("default"), "{text}");
        assert!(text.contains("system"), "{text}");
        assert!(text.contains("5-hour"), "{text}");
        assert!(text.contains("50%"), "{text}");
        assert!(text.contains("login token expired"), "{text}");
        assert!(text.contains("○ me@example.com"), "{text}");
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
            "set as default and stay",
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
}
