//! Choose a Codex session from a history group before resuming it.
use crate::Session;
use crate::view::{accent, ago, dim};
use halte_core::resume::{Choice, Session as GroupSession};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};
use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

/// Show the group's sessions with the keys of the Codex picker.
///
/// Typing filters the list, Enter resumes, Esc clears the search or starts a new
/// session, and Ctrl-C quits. `everywhere` adds each session's folder because
/// the list spans every folder.
///
/// # Errors
///
/// The terminal could not be used.
pub fn pick_session(sessions: &[GroupSession], everywhere: bool) -> io::Result<Choice> {
    let mut session = Session::start()?;
    let mut state = ListState::default().with_selected(Some(0));
    let mut query = String::new();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    loop {
        let shown: Vec<&GroupSession> = sessions
            .iter()
            .filter(|item| matches(item, &query))
            .collect();
        if state.selected().is_none_or(|index| index >= shown.len()) {
            state.select((!shown.is_empty()).then_some(0));
        }
        session.terminal.draw(|frame| {
            let [title, search, list, hints] = Layout::vertical([
                Constraint::Length(1),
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
                    Span::styled("Resume a session from the group ", accent()),
                    Span::styled(scope, dim()),
                ])),
                title,
            );
            let prompt = if query.is_empty() {
                Span::styled("Type to search", dim())
            } else {
                Span::raw(query.clone())
            };
            frame.render_widget(
                Paragraph::new(Line::from(vec![Span::raw("› "), prompt])),
                search,
            );
            let items: Vec<ListItem> = shown
                .iter()
                .map(|item| row(item, now, everywhere))
                .collect();
            let list_widget = List::new(items)
                .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
                .highlight_symbol("▸ ");
            frame.render_stateful_widget(list_widget, list, &mut state);
            let escape = if query.is_empty() {
                "start new"
            } else {
                "clear search"
            };
            frame.render_widget(
                Paragraph::new(Span::styled(
                    format!("enter resume · esc {escape} · ctrl+c quit · ↑/↓ move"),
                    dim(),
                )),
                hints,
            );
        })?;
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('c') if control => return Ok(Choice::Quit),
            KeyCode::Esc if query.is_empty() => return Ok(Choice::New),
            KeyCode::Esc => query.clear(),
            KeyCode::Enter => {
                if let Some(item) = state.selected().and_then(|index| shown.get(index)) {
                    return Ok(Choice::Resume(item.id.clone()));
                }
            }
            KeyCode::Up => state.select_previous(),
            KeyCode::Down => state.select_next(),
            KeyCode::PageUp => state.scroll_up_by(10),
            KeyCode::PageDown => state.scroll_down_by(10),
            KeyCode::Home => state.select_first(),
            KeyCode::End => state.select_last(),
            KeyCode::Backspace => {
                query.pop();
            }
            KeyCode::Char(c) if !control && !key.modifiers.contains(KeyModifiers::ALT) => {
                query.push(c);
            }
            _ => {}
        }
    }
}

fn matches(item: &GroupSession, query: &str) -> bool {
    let query = query.to_lowercase();
    query.is_empty()
        || item.title.to_lowercase().contains(&query)
        || item.id.to_lowercase().contains(&query)
        || item.cwd.to_string_lossy().to_lowercase().contains(&query)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn search_matches_title_id_and_folder_ignoring_case() {
        let item = GroupSession {
            id: "019abc".to_owned(),
            title: "Fix Login".to_owned(),
            cwd: PathBuf::from("/work/halte"),
            updated_at: 0,
        };
        for (query, expected) in [
            ("", true),
            ("login", true),
            ("9AB", true),
            ("halte", true),
            ("deploy", false),
        ] {
            assert_eq!(matches(&item, query), expected, "{query}");
        }
    }
}
