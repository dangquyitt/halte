//! Choose a Codex session from a history group before resuming it.
use crate::Session;
use crate::view::{accent, ago, dim};
use halte_core::resume::Session as GroupSession;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};
use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

const HINTS: &str = "↑/↓ move · Enter resume · Esc cancel";

/// Show the group's sessions and return the chosen ID, or None when cancelled.
///
/// `everywhere` adds each session's folder because the list spans every folder.
///
/// # Errors
///
/// The terminal could not be used.
pub fn pick_session(sessions: &[GroupSession], everywhere: bool) -> io::Result<Option<String>> {
    let mut session = Session::start()?;
    let mut state = ListState::default().with_selected(Some(0));
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    loop {
        session.terminal.draw(|frame| {
            let [title, list, hints] = Layout::vertical([
                Constraint::Length(2),
                Constraint::Min(1),
                Constraint::Length(1),
            ])
            .areas(frame.area());
            let scope = if everywhere {
                "in every folder"
            } else {
                "in this folder"
            };
            frame.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled("Resume a Codex session from the group ", accent()),
                    Span::styled(scope, dim()),
                ])),
                title,
            );
            let items: Vec<ListItem> = sessions
                .iter()
                .map(|item| row(item, now, everywhere))
                .collect();
            let list_widget = List::new(items)
                .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
                .highlight_symbol("▸ ");
            frame.render_stateful_widget(list_widget, list, &mut state);
            frame.render_widget(Paragraph::new(Span::styled(HINTS, dim())), hints);
        })?;
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => state.select_previous(),
            KeyCode::Down | KeyCode::Char('j') => state.select_next(),
            KeyCode::Home => state.select_first(),
            KeyCode::End => state.select_last(),
            KeyCode::Enter => {
                let chosen = state.selected().and_then(|index| sessions.get(index));
                return Ok(chosen.map(|item| item.id.clone()));
            }
            KeyCode::Esc | KeyCode::Char('q') => return Ok(None),
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                return Ok(None);
            }
            _ => {}
        }
    }
}

fn row(item: &GroupSession, now: u64, everywhere: bool) -> ListItem<'static> {
    let updated = u64::try_from(item.updated_at).unwrap_or_default();
    let title = if item.title.is_empty() {
        item.id.clone()
    } else {
        item.title.clone()
    };
    let mut spans = vec![
        Span::styled(format!("{:>9}  ", ago(updated, now)), dim()),
        Span::raw(title),
    ];
    if everywhere {
        spans.push(Span::styled(format!("  {}", item.cwd.display()), dim()));
    }
    ListItem::new(Line::from(spans))
}
