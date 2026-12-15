use crate::spending::{Action, Spending};
use halte_core::accounts::SignIn;
use halte_core::provider::Provider;
use halte_core::usage::Period;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Good,
    Warn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Use { provider: Option<Provider> },
    Login,
    Logout { provider: Option<Provider> },
    Remove { provider: Option<Provider> },
}

impl Screen {
    pub fn title(self) -> &'static str {
        match self {
            Screen::Home => "Accounts",
            Screen::Use { .. } => "Set default",
            Screen::Login => "Sign in",
            Screen::Logout { .. } => "Sign out",
            Screen::Remove { .. } => "Remove a profile",
        }
    }

    fn action(self) -> &'static str {
        match self {
            Screen::Home => "launch",
            Screen::Use { .. } => "set default",
            Screen::Login => "sign in",
            Screen::Logout { .. } => "sign out",
            Screen::Remove { .. } => "remove",
        }
    }

    pub fn hints(self, selected: Option<&Item>) -> Vec<(&'static str, &'static str)> {
        let Some(item) = selected else {
            return vec![("esc", "cancel")];
        };
        let mut hints = vec![("↑↓", "move")];
        if self.provider().is_none() {
            hints.push(("tab", "provider"));
        }
        if self != Screen::Home {
            hints.extend([("enter", self.action()), ("?", "keys"), ("esc", "cancel")]);
            return hints;
        }
        match item {
            Item::Active(_) => hints.extend([("space", "set default"), ("enter", "run once")]),
            Item::Retained(_) => {
                hints.extend([("enter", "sign in again"), ("D", "remove"), ("g", "group")])
            }
            Item::SignIn => hints.push(("enter", "sign in")),
        }
        if matches!(item, Item::Active(_)) {
            hints.extend([("g", "group"), ("t", "auto")]);
        }
        hints.extend([("u", "usage"), ("?", "more"), ("q", "quit")]);
        hints
    }

    pub fn keymap(self) -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
        let mut keys = vec![("↑ ↓   k j", "move within provider (wraps)")];
        if self.provider().is_none() {
            keys.extend([
                ("tab →", "next provider"),
                ("shift+tab ←", "previous provider"),
            ]);
        }
        let movement = ("Move", keys);
        let other = (
            "Other",
            vec![
                ("?", "show or hide this list"),
                (
                    "esc",
                    if self == Screen::Home {
                        "close / quit"
                    } else {
                        "cancel"
                    },
                ),
                ("q", "quit"),
            ],
        );
        if self != Screen::Home {
            return vec![movement, ("Choose", vec![("enter", self.action())]), other];
        }
        vec![
            movement,
            (
                "Use",
                vec![
                    ("enter", "launch once without auto-switch"),
                    ("space", "set default for Halte and CLI"),
                ],
            ),
            (
                "Account",
                vec![
                    ("a", "add an account (sign in)"),
                    ("o", "sign out (asks y/N)"),
                    ("s", "show / hide signed-out profiles"),
                    ("g", "manage history groups"),
                    ("t", "toggle provider auto-switch"),
                    ("u", "usage by day, week or month"),
                    ("r", "refresh accounts and quota"),
                    ("D  delete", "remove profile (asks y/N)"),
                ],
            ),
            other,
        ]
    }

    fn provider(self) -> Option<Provider> {
        match self {
            Screen::Home | Screen::Login => None,
            Screen::Use { provider, .. }
            | Screen::Logout { provider }
            | Screen::Remove { provider } => provider,
        }
    }

    pub(crate) fn shows(self, item: &Item) -> bool {
        matches!(
            (self, item),
            (Screen::Home, _)
                | (Screen::Use { .. }, Item::Active(_))
                | (Screen::Login, Item::SignIn)
                | (Screen::Logout { .. }, Item::Active(_))
                | (Screen::Remove { .. }, Item::Active(_) | Item::Retained(_))
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub email: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Active(Account),
    Retained(Account),
    SignIn,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub label: String,
    pub used: f64,
    pub reset: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Quota {
    Loading,
    Ready(Vec<Usage>),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub provider: Provider,
    pub active: Vec<Account>,
    pub retained: Vec<Account>,
    pub effective: Option<String>,
    pub groups: std::collections::BTreeMap<String, Vec<String>>,
    pub auto: bool,
    pub quota: Quota,
    pub cached: Option<(Vec<Usage>, u64)>,
    pub preview: Option<Account>,
}

impl Section {
    pub fn group(&self, account: &Account) -> Option<(&str, usize)> {
        self.groups
            .iter()
            .find(|(_, ids)| ids.contains(&account.id))
            .map(|(name, ids)| {
                (
                    name.as_str(),
                    self.active.iter().filter(|a| ids.contains(&a.id)).count(),
                )
            })
    }

    pub fn is_effective(&self, item: &Item) -> bool {
        match item {
            Item::Active(account) => self.effective.as_ref() == Some(&account.id),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub provider: Provider,
    pub item: Item,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Login {
        provider: Provider,
        method: SignIn,
    },
    Logout {
        provider: Provider,
        account: Account,
    },
    Run {
        provider: Provider,
        target: Account,
    },
    Done {
        summary: String,
        command: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Stay,
    Quit,
    Refresh,
    ToggleAuto(Provider),
    SaveHistory(Provider, Account, String),
    RenameGroup(Provider, String, String),
    DeleteGroup(Provider, String),
    Exit(Outcome),
    SetDefault {
        provider: Provider,
        target: Account,
        exit: bool,
    },
    Remove {
        provider: Provider,
        account: Account,
        retained: bool,
        exit: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignInChoice {
    pub provider: Provider,
    pub method: SignIn,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirmation {
    SignOut(Provider, Account),
    Remove(Entry),
}

pub struct HistoryPicker {
    pub provider: Provider,
    pub account: Account,
    pub groups: Vec<(String, usize)>,
    pub current: usize,
    pub cursor: usize,
    pub draft: Option<String>,
    pub deleting: bool,
    pub signed_out: bool,
    pub notice: Option<&'static str>,
}

impl HistoryPicker {
    fn new(section: &Section, account: Account) -> Self {
        let current = section
            .groups
            .values()
            .position(|ids| ids.contains(&account.id))
            .map_or(0, |i| i + 1);
        Self {
            provider: section.provider,
            signed_out: section.retained.contains(&account),
            account,
            groups: section
                .groups
                .iter()
                .map(|(name, ids)| (name.clone(), ids.len()))
                .collect(),
            current,
            cursor: current,
            draft: None,
            deleting: false,
            notice: None,
        }
    }

    pub fn row_count(&self) -> usize {
        self.groups.len() + 1 + usize::from(!self.signed_out)
    }

    fn key(&mut self, code: KeyCode) -> Option<Effect> {
        self.notice = None;
        let count = self.row_count();
        let selected = self.cursor.checked_sub(1).and_then(|i| self.groups.get(i));
        if self.deleting {
            self.deleting = false;
            if matches!(code, KeyCode::Char('y' | 'Y'))
                && let Some((name, 0)) = selected
            {
                return Some(Effect::DeleteGroup(self.provider, name.clone()));
            }
            return None;
        }
        let code = match code {
            KeyCode::Char(' ') => KeyCode::Enter,
            other => other,
        };
        if let Some(name) = &mut self.draft {
            match code {
                KeyCode::Esc => self.draft = None,
                KeyCode::Enter if !name.is_empty() => {
                    if let Some((old, _)) = selected {
                        if name == old {
                            self.draft = None;
                        } else if self.groups.iter().any(|(group, _)| group == name) {
                            self.notice = Some("Group name already in use");
                        } else {
                            return Some(Effect::RenameGroup(
                                self.provider,
                                old.clone(),
                                name.clone(),
                            ));
                        }
                    } else if let Some(i) = self.groups.iter().position(|(group, _)| group == name)
                    {
                        self.cursor = i + 1;
                        self.draft = None;
                    } else {
                        return Some(Effect::SaveHistory(
                            self.provider,
                            self.account.clone(),
                            name.clone(),
                        ));
                    }
                }
                KeyCode::Backspace => {
                    name.pop();
                }
                KeyCode::Char(c)
                    if name.len() < 32 && (c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) =>
                {
                    name.push(c.to_ascii_lowercase())
                }
                _ => {}
            }
        } else {
            match code {
                KeyCode::Esc | KeyCode::Char('q') => return Some(Effect::Stay),
                KeyCode::Up | KeyCode::Char('k') => self.cursor = (self.cursor + count - 1) % count,
                KeyCode::Down | KeyCode::Char('j') => self.cursor = (self.cursor + 1) % count,
                KeyCode::Char('r') => {
                    if let Some((name, _)) = selected {
                        self.draft = Some(name.clone());
                    }
                }
                KeyCode::Char('D') | KeyCode::Delete => match selected {
                    Some((_, 0)) => self.deleting = true,
                    Some(_) => self.notice = Some("Move all accounts out first"),
                    None => {}
                },
                KeyCode::Enter if self.signed_out && self.cursor != 0 => {
                    self.notice = Some("Choose Isolated to leave")
                }
                KeyCode::Enter if !self.signed_out && self.cursor == count - 1 => {
                    self.draft = Some(String::new())
                }
                KeyCode::Enter if self.cursor == self.current => return Some(Effect::Stay),
                KeyCode::Enter => {
                    let name = if self.cursor == 0 {
                        String::new()
                    } else {
                        self.groups[self.cursor - 1].0.clone()
                    };
                    return Some(Effect::SaveHistory(
                        self.provider,
                        self.account.clone(),
                        name,
                    ));
                }
                _ => {}
            }
        }
        None
    }
}

pub type Recorded = Vec<(Provider, Option<halte_core::usage::Usage>)>;

pub struct App {
    pub screen: Screen,
    pub sections: Vec<Section>,
    /// Usage by period, or `None` for a provider whose transcripts cannot be read.
    pub recorded: HashMap<Period, Recorded>,
    pub spending: Option<Spending>,
    pub cursor: usize,
    pub show_retained: bool,
    // Remember rows by identity since background updates can move them.
    remembered: Vec<Entry>,
    pub confirm: Option<Confirmation>,
    pub message: Option<(Level, String)>,
    pub history: Option<HistoryPicker>,
    pub help: bool,
    pub sign_in: Option<SignInChoice>,
    pub default_sign_in: SignIn,
}

impl App {
    pub fn new(screen: Screen, sections: Vec<Section>) -> Self {
        let mut app = App {
            screen,
            sections,
            recorded: HashMap::new(),
            spending: None,
            cursor: 0,
            show_retained: false,
            remembered: Vec::new(),
            confirm: None,
            message: None,
            history: None,
            help: false,
            sign_in: None,
            default_sign_in: SignIn::for_environment(),
        };
        app.cursor = app
            .entries()
            .iter()
            .position(|entry| {
                app.section(entry.provider)
                    .is_some_and(|s| s.is_effective(&entry.item))
            })
            .unwrap_or(0);
        app
    }

    pub fn visible(&self) -> impl Iterator<Item = &Section> {
        let only = self.screen.provider();
        self.sections
            .iter()
            .filter(move |s| only.is_none_or(|p| p == s.provider))
    }

    pub fn section(&self, provider: Provider) -> Option<&Section> {
        self.sections.iter().find(|s| s.provider == provider)
    }

    pub fn items(&self, section: &Section) -> Vec<Item> {
        let mut items: Vec<_> = section.active.iter().cloned().map(Item::Active).collect();
        if self.show_retained || matches!(self.screen, Screen::Remove { .. }) {
            items.extend(section.retained.iter().cloned().map(Item::Retained));
        }
        items.push(Item::SignIn);
        items.retain(|item| self.screen.shows(item));
        items
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.visible()
            .flat_map(|section| {
                self.items(section).into_iter().map(|item| Entry {
                    provider: section.provider,
                    item,
                })
            })
            .collect()
    }

    pub fn preview_for(&self, section: &Section) -> Option<Account> {
        if !matches!(self.screen, Screen::Home | Screen::Use { .. }) {
            return None;
        }
        let entries = self.entries();
        let index = if entries.get(self.cursor)?.provider == section.provider {
            self.cursor
        } else {
            self.preferred_row(&entries, section.provider)?
        };
        match &entries[index].item {
            Item::Active(a) => Some(a.clone()),
            _ => None,
        }
    }

    pub fn selected(&self) -> Option<Entry> {
        self.entries().into_iter().nth(self.cursor)
    }

    pub fn replace_sections(&mut self, sections: Vec<Section>) {
        let previous = self.selected();
        self.sections = sections;
        self.restore(previous);
    }

    fn restore(&mut self, previous: Option<Entry>) {
        let entries = self.entries();
        self.remembered.retain(|entry| entries.contains(entry));
        self.cursor = previous
            .and_then(|p| {
                entries
                    .iter()
                    .position(|e| *e == p)
                    .or_else(|| self.preferred_row(&entries, p.provider))
            })
            .unwrap_or_else(|| self.cursor.min(entries.len().saturating_sub(1)));
    }

    fn preferred_row(&self, entries: &[Entry], provider: Provider) -> Option<usize> {
        let section = self.section(provider)?;
        let remembered = self.remembered.iter().find(|e| e.provider == provider);
        entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.provider == provider)
            .min_by_key(|(_, entry)| {
                if remembered == Some(*entry) {
                    0
                } else if section.is_effective(&entry.item) {
                    1
                } else {
                    2
                }
            })
            .map(|(index, _)| index)
    }

    pub fn focus_account(&mut self, provider: Provider, id: &str) {
        let entries = self.entries();
        if let Some(index) = entries
            .iter()
            .position(|entry| {
                entry.provider == provider
                    && matches!(&entry.item, Item::Active(a) | Item::Retained(a) if a.id == id)
            })
            .or_else(|| self.preferred_row(&entries, provider))
        {
            self.cursor = index;
        }
    }

    fn navigate(&mut self, code: KeyCode) {
        let entries = self.entries();
        let Some(current) = entries.get(self.cursor) else {
            return;
        };
        let switch = matches!(
            code,
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right
        );
        let backward = matches!(
            code,
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab | KeyCode::Left
        );
        // Walk once around the list, skipping rows outside the requested scope.
        let mut candidates = (self.cursor + 1..entries.len())
            .chain(0..self.cursor)
            .filter(|&i| (entries[i].provider != current.provider) == switch);
        let next = if backward {
            candidates.next_back()
        } else {
            candidates.next()
        };
        let Some(index) = next else { return };
        if switch {
            self.remembered
                .retain(|entry| entry.provider != current.provider);
            self.remembered.push(current.clone());
            self.cursor = self
                .preferred_row(&entries, entries[index].provider)
                .unwrap_or(index);
        } else {
            self.cursor = index;
        }
    }

    pub fn first_index(&self, provider: Provider) -> usize {
        self.entries()
            .iter()
            .position(|e| e.provider == provider)
            .unwrap_or(usize::MAX)
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> std::io::Result<Effect> {
        if key.kind != KeyEventKind::Press {
            return Ok(Effect::Stay);
        }
        if key.modifiers == KeyModifiers::CONTROL && key.code == KeyCode::Char('c') {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        // Do not turn Ctrl+Y or Alt+Y into confirmation of a destructive action.
        if !KeyModifiers::SHIFT.contains(key.modifiers) {
            return Ok(Effect::Stay);
        }
        Ok(self.key(key.code))
    }

    fn ask_sign_in(&mut self, provider: Provider) -> Effect {
        self.sign_in = Some(SignInChoice {
            provider,
            method: self.default_sign_in,
        });
        Effect::Stay
    }

    fn choose_sign_in(&mut self, code: KeyCode) -> Option<Effect> {
        let choice = self.sign_in.as_mut()?;
        Some(match code {
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::Tab
            | KeyCode::BackTab
            | KeyCode::Char('k' | 'j') => {
                choice.method = match choice.method {
                    SignIn::Browser => SignIn::Link,
                    SignIn::Link => SignIn::Browser,
                };
                Effect::Stay
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let SignInChoice { provider, method } = *choice;
                self.sign_in = None;
                Effect::Exit(Outcome::Login { provider, method })
            }
            KeyCode::Esc | KeyCode::Char('q') => {
                self.sign_in = None;
                Effect::Stay
            }
            _ => Effect::Stay,
        })
    }

    fn key(&mut self, code: KeyCode) -> Effect {
        if let Some(picker) = &mut self.history {
            if let Some(effect) = picker.key(code) {
                self.history = None;
                return effect;
            }
            return Effect::Stay;
        }
        if let Some(effect) = self.choose_sign_in(code) {
            return effect;
        }
        if let Some(confirm) = self.confirm.take() {
            if matches!(code, KeyCode::Char('y' | 'Y')) {
                return match confirm {
                    Confirmation::SignOut(provider, account) => {
                        Effect::Exit(Outcome::Logout { provider, account })
                    }
                    Confirmation::Remove(entry) => self.removal(entry),
                };
            }
            self.message = Some((Level::Info, "cancelled".into()));
            return Effect::Stay;
        }
        if self.help {
            self.help = false;
            return if code == KeyCode::Char('q') {
                Effect::Quit
            } else {
                Effect::Stay
            };
        }
        self.message = None;
        if let Some(spending) = &mut self.spending {
            return match spending.key(code) {
                Action::Stay => Effect::Stay,
                Action::Refresh => Effect::Refresh,
                Action::Close => {
                    self.spending = None;
                    Effect::Stay
                }
            };
        }
        match code {
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::Char('k' | 'j')
            | KeyCode::Tab
            | KeyCode::Left
            | KeyCode::Right
            | KeyCode::BackTab => {
                self.navigate(code);
                Effect::Stay
            }
            KeyCode::Char('?') => {
                self.help = true;
                Effect::Stay
            }
            KeyCode::Esc | KeyCode::Char('q') => Effect::Quit,
            KeyCode::Enter => self.primary(),
            KeyCode::Char('r') => Effect::Refresh,
            KeyCode::Char('s') if self.screen == Screen::Home => {
                let previous = self.selected();
                self.show_retained = !self.show_retained;
                self.restore(previous);
                let label = if self.show_retained {
                    "showing signed-out profiles"
                } else {
                    "signed-out profiles hidden"
                };
                self.message = Some((Level::Info, label.into()));
                Effect::Stay
            }
            KeyCode::Char('u') if self.screen == Screen::Home => {
                self.spending = Some(Spending::default());
                Effect::Stay
            }
            KeyCode::Char(c) if self.screen == Screen::Home => self.shortcut(c),
            KeyCode::Delete if self.screen == Screen::Home => self.shortcut('D'),
            _ => Effect::Stay,
        }
    }

    fn primary(&mut self) -> Effect {
        let Some(entry) = self.selected() else {
            return Effect::Stay;
        };
        match self.screen {
            Screen::Home => match entry.item {
                Item::Retained(_) | Item::SignIn => self.ask_sign_in(entry.provider),
                _ => self.run(entry),
            },
            Screen::Use { .. } => self.set_default(entry),
            Screen::Login => self.ask_sign_in(entry.provider),
            Screen::Logout { .. } => self.logout(entry),
            Screen::Remove { .. } => self.ask_removal(entry),
        }
    }

    fn shortcut(&mut self, key: char) -> Effect {
        let Some(entry) = self.selected() else {
            return Effect::Stay;
        };
        match key {
            't' => Effect::ToggleAuto(entry.provider),
            'g' => match entry.item {
                Item::Active(account) | Item::Retained(account) => {
                    self.history = self
                        .section(entry.provider)
                        .map(|s| HistoryPicker::new(s, account));
                    Effect::Stay
                }
                _ => self.unsupported("edit history"),
            },
            ' ' => self.set_default(entry),
            'a' => self.ask_sign_in(entry.provider),
            'o' => self.logout(entry),
            'D' => self.ask_removal(entry),
            _ => Effect::Stay,
        }
    }

    fn target(entry: &Entry) -> Option<Account> {
        match &entry.item {
            Item::Active(account) => Some(account.clone()),
            _ => None,
        }
    }

    fn unsupported(&mut self, action: &str) -> Effect {
        self.message = Some((Level::Warn, format!("{action} needs a signed-in account")));
        Effect::Stay
    }

    fn set_default(&mut self, entry: Entry) -> Effect {
        match Self::target(&entry) {
            Some(target) => Effect::SetDefault {
                provider: entry.provider,
                target,
                exit: self.screen != Screen::Home,
            },
            None => self.unsupported("the Halte default"),
        }
    }

    fn run(&mut self, entry: Entry) -> Effect {
        match Self::target(&entry) {
            Some(target) => Effect::Exit(Outcome::Run {
                provider: entry.provider,
                target,
            }),
            None => self.unsupported("launching"),
        }
    }

    fn logout(&mut self, entry: Entry) -> Effect {
        match entry.item {
            Item::Active(account) => {
                self.confirm = Some(Confirmation::SignOut(entry.provider, account));
                Effect::Stay
            }
            _ => {
                self.message = Some((Level::Warn, "only a signed-in account can sign out".into()));
                Effect::Stay
            }
        }
    }

    fn ask_removal(&mut self, entry: Entry) -> Effect {
        match &entry.item {
            Item::Active(_) | Item::Retained(_) => {
                self.confirm = Some(Confirmation::Remove(entry));
            }
            _ => {
                self.message = Some((Level::Warn, "only a saved profile can be removed".into()));
            }
        }
        Effect::Stay
    }

    fn removal(&mut self, entry: Entry) -> Effect {
        let exit = self.screen != Screen::Home;
        match entry.item {
            Item::Active(account) => Effect::Remove {
                provider: entry.provider,
                account,
                retained: false,
                exit,
            },
            Item::Retained(account) => Effect::Remove {
                provider: entry.provider,
                account,
                retained: true,
                exit,
            },
            _ => Effect::Stay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(id: &str) -> Account {
        Account {
            id: id.into(),
            email: format!("{id}@example.com"),
        }
    }

    fn section(provider: Provider, ids: &[&str], effective: Option<&str>) -> Section {
        Section {
            provider,
            active: ids.iter().map(|id| account(id)).collect(),
            retained: vec![account("old")],
            effective: effective.map(Into::into),
            groups: Default::default(),
            auto: false,
            quota: Quota::Loading,
            cached: None,
            preview: None,
        }
    }

    fn app(screen: Screen) -> App {
        App::new(
            screen,
            vec![
                section(Provider::Codex, &["a", "b"], Some("b")),
                section(Provider::Claude, &["c"], None),
            ],
        )
    }

    #[test]
    fn auto_targets_the_highlighted_provider() {
        let mut app = app(Screen::Home);
        assert_eq!(
            app.key(KeyCode::Char('t')),
            Effect::ToggleAuto(Provider::Codex)
        );
        app.key(KeyCode::Tab);
        assert_eq!(
            app.key(KeyCode::Char('t')),
            Effect::ToggleAuto(Provider::Claude)
        );
    }

    #[test]
    fn signed_out_profiles_can_leave_but_cannot_join() {
        let mut app = app(Screen::Home);
        let profile = account("old");
        app.sections[0].retained.push(profile.clone());
        app.sections[0]
            .groups
            .insert("work".into(), vec![profile.id.clone()]);
        let mut picker = HistoryPicker::new(&app.sections[0], profile.clone());
        assert_eq!(picker.row_count(), 2);
        assert_eq!(picker.key(KeyCode::Enter), None);
        picker.key(KeyCode::Down);
        assert_eq!(
            picker.key(KeyCode::Enter),
            Some(Effect::SaveHistory(Provider::Codex, profile, String::new()))
        );
    }

    #[test]
    fn group_management_uses_existing_keys_and_protects_members() {
        let mut app = app(Screen::Home);
        app.sections[0]
            .groups
            .insert("work".into(), vec!["b".into()]);
        app.sections[0].groups.insert("empty".into(), vec![]);
        app.key(KeyCode::Char('g'));
        app.key(KeyCode::Char('D'));
        assert!(app.history.as_ref().unwrap().notice.is_some());
        assert_eq!(app.key(KeyCode::Char('y')), Effect::Stay);
        app.key(KeyCode::Char('r'));
        app.key(KeyCode::Char('2'));
        assert_eq!(
            app.key(KeyCode::Enter),
            Effect::RenameGroup(Provider::Codex, "work".into(), "work2".into())
        );
        app.key(KeyCode::Char('g'));
        app.key(KeyCode::Char('k'));
        app.key(KeyCode::Delete);
        assert_eq!(app.key(KeyCode::Char(' ')), Effect::Stay);
        assert!(!app.history.as_ref().unwrap().deleting);
        app.key(KeyCode::Delete);
        app.key(KeyCode::Esc);
        assert!(!app.history.as_ref().unwrap().deleting);
        app.key(KeyCode::Char('D'));
        assert_eq!(
            app.key(KeyCode::Char('y')),
            Effect::DeleteGroup(Provider::Codex, "empty".into())
        );
    }

    #[test]
    fn history_picker_joins_creates_and_leaves_groups() {
        for pick in [KeyCode::Enter, KeyCode::Char(' ')] {
            let mut app = app(Screen::Home);
            app.sections[0]
                .groups
                .insert("work".into(), vec!["a".into()]);
            let save = |name: &str| Effect::SaveHistory(Provider::Codex, account("b"), name.into());
            app.key(KeyCode::Char('g'));
            app.key(KeyCode::Down);
            assert_eq!(app.key(pick), save("work"));
            app.sections[0]
                .groups
                .get_mut("work")
                .unwrap()
                .push("b".into());
            app.key(KeyCode::Char('g'));
            assert_eq!(app.history.as_ref().unwrap().cursor, 1);
            app.key(KeyCode::Up);
            assert_eq!(app.key(pick), save(""));
            app.key(KeyCode::Char('g'));
            app.key(KeyCode::Down);
            app.key(pick);
            for c in "qa-1".chars() {
                assert_eq!(app.key(KeyCode::Char(c)), Effect::Stay);
            }
            assert_eq!(app.key(pick), save("qa-1"));
            app.key(KeyCode::Char('g'));
            app.key(KeyCode::Esc);
            assert!(app.history.is_none());
            app.key(KeyCode::Char('g'));
            app.key(KeyCode::Char('r'));
            app.key(KeyCode::Char('2'));
            assert_eq!(
                app.key(pick),
                Effect::RenameGroup(Provider::Codex, "work".into(), "work2".into())
            );
        }
    }

    #[test]
    fn screens_show_only_their_items() {
        let cases = [
            ("home", Screen::Home, 5),
            ("use all", Screen::Use { provider: None }, 3),
            (
                "use codex",
                Screen::Use {
                    provider: Some(Provider::Codex),
                },
                2,
            ),
            ("login", Screen::Login, 2),
            ("logout", Screen::Logout { provider: None }, 3),
            ("remove", Screen::Remove { provider: None }, 5),
        ];
        for (name, screen, count) in cases {
            assert_eq!(app(screen).entries().len(), count, "{name}");
        }
    }

    #[test]
    fn cursor_starts_on_the_account_in_use_and_wraps() {
        let mut app = app(Screen::Use { provider: None });
        assert_eq!(app.selected().unwrap().item, Item::Active(account("b")));
        app.key(KeyCode::Up);
        app.key(KeyCode::Up);
        assert_eq!(app.cursor, 1);
        app.key(KeyCode::Down);
        assert_eq!(app.cursor, 0);
    }

    #[test]
    fn sign_out_requires_confirmation_and_return_keeps_focus() {
        let mut app = app(Screen::Home);
        assert_eq!(app.key(KeyCode::Char('o')), Effect::Stay);
        assert_eq!(app.key(KeyCode::Esc), Effect::Stay);
        assert!(app.confirm.is_none());
        app.key(KeyCode::Char('o'));
        assert_eq!(
            app.key(KeyCode::Char('y')),
            Effect::Exit(Outcome::Logout {
                provider: Provider::Codex,
                account: account("b")
            })
        );
        app.key(KeyCode::Char('s'));
        app.focus_account(Provider::Claude, "old");
        assert_eq!(app.key(KeyCode::Enter), Effect::Stay);
        assert_eq!(app.sign_in.unwrap().provider, Provider::Claude);
    }

    #[test]
    fn keys_follow_the_keymap() {
        let cases = [
            ("j moves down", KeyCode::Char('j'), 1),
            ("k wraps to the last row", KeyCode::Char('k'), 2),
            ("tab switches provider", KeyCode::Tab, 3),
            ("backtab switches provider", KeyCode::BackTab, 3),
            ("h is not bound", KeyCode::Char('h'), 0),
            ("l is not bound", KeyCode::Char('l'), 0),
        ];
        for (name, code, cursor) in cases {
            let mut app = app(Screen::Home);
            app.cursor = 0;
            app.key(code);
            assert_eq!(app.cursor, cursor, "{name}");
        }
    }

    #[test]
    fn home_actions_use_mnemonic_keys() {
        let cases = [
            ("enter launches once", KeyCode::Enter),
            ("space sets default", KeyCode::Char(' ')),
            ("s toggles retained profiles", KeyCode::Char('s')),
            ("a adds an account", KeyCode::Char('a')),
            ("lowercase d does nothing", KeyCode::Char('d')),
        ];
        let expected = [
            Effect::Exit(Outcome::Run {
                provider: Provider::Codex,
                target: account("b"),
            }),
            Effect::SetDefault {
                provider: Provider::Codex,
                target: account("b"),
                exit: false,
            },
            Effect::Stay,
            Effect::Stay,
            Effect::Stay,
        ];
        for ((name, code), expected) in cases.into_iter().zip(expected) {
            assert_eq!(app(Screen::Home).key(code), expected, "{name}");
        }
        let mut app = app(Screen::Home);
        assert_eq!(app.key(KeyCode::Char('D')), Effect::Stay);
        assert!(app.confirm.is_some());
    }

    #[test]
    fn help_opens_and_any_key_closes_it() {
        let mut app = app(Screen::Home);
        app.key(KeyCode::Char('?'));
        assert!(app.help);
        assert_eq!(app.key(KeyCode::Esc), Effect::Stay);
        assert!(!app.help);
        app.key(KeyCode::Char('?'));
        assert_eq!(app.key(KeyCode::Char('q')), Effect::Quit);
    }

    #[test]
    fn tab_and_arrows_remember_each_provider() {
        let mut app = app(Screen::Home);
        app.key(KeyCode::Up);
        let codex = app.selected();
        app.key(KeyCode::Right);
        assert_eq!(app.selected().unwrap().item, Item::Active(account("c")));
        app.key(KeyCode::Up);
        let claude = app.selected();
        assert_eq!(claude.as_ref().unwrap().item, Item::SignIn);
        app.key(KeyCode::Left);
        assert_eq!(app.selected(), codex);
        app.key(KeyCode::Tab);
        assert_eq!(app.selected(), claude);
        app.handle_key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT))
            .unwrap();
        assert_eq!(app.selected(), codex);
        app.key(KeyCode::Tab);
        assert_eq!(app.selected(), claude);
    }

    #[test]
    fn tab_preserves_the_row_when_only_one_provider_is_visible() {
        let mut app = app(Screen::Use {
            provider: Some(Provider::Codex),
        });
        let before = app.selected();
        app.key(KeyCode::Tab);
        assert_eq!(app.selected(), before);
        app.key(KeyCode::BackTab);
        assert_eq!(app.selected(), before);
    }

    #[test]
    fn remembered_rows_survive_changes_in_the_other_provider() {
        let mut app = app(Screen::Home);
        app.key(KeyCode::Tab);
        app.key(KeyCode::Down);
        let before = app.selected();
        app.key(KeyCode::Tab);
        app.sections[0].active.pop();
        app.key(KeyCode::Tab);
        assert_eq!(app.selected(), before);
    }

    #[test]
    fn enter_maps_to_the_screen_action() {
        let b = account("b");
        let cases = [
            (
                "default",
                Screen::Use { provider: None },
                Effect::SetDefault {
                    provider: Provider::Codex,
                    target: b.clone(),
                    exit: true,
                },
            ),
            (
                "login opens the sign-in choice",
                Screen::Login,
                Effect::Stay,
            ),
        ];
        for (name, screen, expected) in cases {
            assert_eq!(app(screen).key(KeyCode::Enter), expected, "{name}");
        }
    }

    #[test]
    fn sign_in_asks_how_before_leaving() {
        let cases = [
            (
                "browser by default",
                SignIn::Browser,
                vec![],
                SignIn::Browser,
            ),
            ("link by default", SignIn::Link, vec![], SignIn::Link),
            (
                "toggle to link",
                SignIn::Browser,
                vec![KeyCode::Down],
                SignIn::Link,
            ),
            (
                "toggle twice",
                SignIn::Browser,
                vec![KeyCode::Char('j'), KeyCode::Char('k')],
                SignIn::Browser,
            ),
        ];
        for (name, default, moves, method) in cases {
            let mut app = app(Screen::Home);
            app.default_sign_in = default;
            assert_eq!(app.key(KeyCode::Char('a')), Effect::Stay, "{name}");
            for code in moves {
                assert_eq!(app.key(code), Effect::Stay, "{name}");
            }
            assert_eq!(
                app.key(KeyCode::Enter),
                Effect::Exit(Outcome::Login {
                    provider: Provider::Codex,
                    method
                }),
                "{name}"
            );
            assert!(app.sign_in.is_none(), "{name}");
        }
        let mut app = app(Screen::Home);
        app.key(KeyCode::Char('a'));
        assert_eq!(app.key(KeyCode::Esc), Effect::Stay);
        assert!(app.sign_in.is_none());
        assert_eq!(app.key(KeyCode::Char('q')), Effect::Quit);
    }

    #[test]
    fn modified_keys_cannot_confirm_removal() {
        let mut app = app(Screen::Home);
        app.key(KeyCode::Char('D'));
        for modifier in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
            let key = KeyEvent::new(KeyCode::Char('y'), modifier);
            assert_eq!(app.handle_key(key).unwrap(), Effect::Stay);
            assert!(app.confirm.is_some());
        }
        assert!(matches!(app.key(KeyCode::Char('y')), Effect::Remove { .. }));
    }

    #[test]
    fn removal_requires_confirmation() {
        let mut app = app(Screen::Remove {
            provider: Some(Provider::Codex),
        });
        assert_eq!(app.key(KeyCode::Enter), Effect::Stay);
        assert!(app.confirm.is_some());
        assert_eq!(app.key(KeyCode::Char('n')), Effect::Stay);
        assert!(app.confirm.is_none());
        app.key(KeyCode::Enter);
        assert_eq!(
            app.key(KeyCode::Char('y')),
            Effect::Remove {
                provider: Provider::Codex,
                account: account("b"),
                retained: false,
                exit: true,
            }
        );
    }

    #[test]
    fn quota_follows_cursor_without_switching_default() {
        let mut app = app(Screen::Home);
        let preview = |app: &App| app.preview_for(&app.sections[0]);
        assert_eq!(preview(&app), Some(account("b")));
        app.key(KeyCode::Up);
        assert_eq!(preview(&app), Some(account("a")));
        assert_eq!(app.sections[0].effective.as_deref(), Some("b"));
        app.key(KeyCode::Up);
        assert!(preview(&app).is_none());
        assert_eq!(app.key(KeyCode::Char('r')), Effect::Refresh);
    }

    #[test]
    fn empty_home_only_offers_sign_in_until_signed_out_profiles_are_requested() {
        let mut app = App::new(Screen::Home, vec![section(Provider::Codex, &[], None)]);

        assert_eq!(app.entries().len(), 1);
        assert_eq!(app.selected().unwrap().item, Item::SignIn);
        app.key(KeyCode::Char('s'));
        assert_eq!(app.entries().len(), 2);
        app.key(KeyCode::Up);
        assert!(matches!(app.selected().unwrap().item, Item::Retained(_)));
        app.key(KeyCode::Char('s'));
        assert_eq!(app.selected().unwrap().item, Item::SignIn);
    }
}
