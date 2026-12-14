use halte_core::accounts::SignIn;
use halte_core::provider::Provider;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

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
            Item::Active(_) | Item::Native => {
                hints.extend([("space", "set default"), ("enter", "launch once")])
            }
            Item::Retained(_) => hints.extend([("enter", "sign in again"), ("D", "remove")]),
            Item::SignIn => hints.push(("enter", "sign in")),
        }
        hints.extend([("?", "more"), ("q", "quit")]);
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
                    ("enter", "launch once"),
                    ("space", "set default for Halte and CLI"),
                ],
            ),
            (
                "Account",
                vec![
                    ("a", "add an account (sign in)"),
                    ("o", "sign out (asks y/N)"),
                    ("s", "show / hide signed-out profiles"),
                    ("r", "refresh accounts and quota"),
                    ("e", "show / hide duplicate logins"),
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
                | (Screen::Use { .. }, Item::Active(_) | Item::Native)
                | (Screen::Login, Item::SignIn)
                | (Screen::Logout { .. }, Item::Active(_) | Item::Native)
                | (Screen::Remove { .. }, Item::Active(_) | Item::Retained(_))
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub email: String,
}

impl Account {
    pub fn profile_id(&self) -> Option<&str> {
        (self.id != "--native").then_some(self.id.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Active(Account),
    Native,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Native {
    Loading,
    Cached(String),
    Email(String),
    SignedOut,
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub provider: Provider,
    pub active: Vec<Account>,
    pub retained: Vec<Account>,
    pub effective: Option<String>,
    pub auto: bool,
    pub quota: Quota,
    pub cached: Option<(Vec<Usage>, u64)>,
    pub native: Native,
    pub preview: Option<Account>,
}

impl Section {
    pub fn native_account(&self) -> Option<Account> {
        match &self.native {
            Native::Cached(email) | Native::Email(email) => Some(Account {
                id: "--native".into(),
                email: email.clone(),
            }),
            _ => None,
        }
    }

    pub fn duplicate(&self) -> Option<&Account> {
        let (Native::Cached(email) | Native::Email(email)) = &self.native else {
            return None;
        };
        self.active
            .iter()
            .find(|a| a.email.eq_ignore_ascii_case(email))
    }

    pub fn is_effective(&self, item: &Item) -> bool {
        match item {
            Item::Active(account) => self.effective.as_ref() == Some(&account.id),
            Item::Native => self.effective.is_none(),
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
pub enum Target {
    Native,
    Profile(Account),
}

impl Target {
    pub fn label(&self) -> &str {
        match self {
            Target::Native => "the system login",
            Target::Profile(account) => &account.email,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Login {
        provider: Provider,
        method: SignIn,
    },
    LogoutNative {
        provider: Provider,
        email: String,
        next_default: Option<Account>,
    },
    Logout {
        provider: Provider,
        account: Account,
    },
    Run {
        provider: Provider,
        target: Target,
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
    Exit(Outcome),
    SetDefault {
        provider: Provider,
        target: Target,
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
    SignOutNative(Provider, Account, Option<Account>),
    Remove(Entry),
}

pub struct App {
    pub screen: Screen,
    pub sections: Vec<Section>,
    pub cursor: usize,
    pub show_retained: bool,
    pub expanded: bool,
    navigated: bool,
    pending: Option<(Provider, String, Effect)>,
    // Remember rows by identity since background updates can move them.
    remembered: Vec<Entry>,
    pub confirm: Option<Confirmation>,
    pub message: Option<(Level, String)>,
    pub help: bool,
    pub sign_in: Option<SignInChoice>,
    pub default_sign_in: SignIn,
}

impl App {
    pub fn new(screen: Screen, sections: Vec<Section>) -> Self {
        let mut app = App {
            screen,
            sections,
            cursor: 0,
            show_retained: false,
            expanded: false,
            navigated: false,
            pending: None,
            remembered: Vec::new(),
            confirm: None,
            message: None,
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
        let duplicate = section.duplicate();
        let merge = !self.expanded && !matches!(self.screen, Screen::Remove { .. });
        let mut items = vec![];
        for account in &section.active {
            if merge && Some(account) == duplicate && section.effective.is_none() {
                continue;
            }
            items.push(Item::Active(account.clone()));
        }
        if let Native::Cached(email) | Native::Email(email) = &section.native
            && (!merge || duplicate.is_none() || section.effective.is_none())
        {
            let position =
                items.partition_point(|item| matches!(item, Item::Active(a) if &a.email <= email));
            items.insert(position, Item::Native);
        }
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
            Item::Native => section.native_account(),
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

    pub fn set_native(&mut self, provider: Provider, native: Native) {
        let previous = self.selected();
        if let Some(section) = self.sections.iter_mut().find(|s| s.provider == provider) {
            let initial = section.native == Native::Loading;
            section.native = native;
            if initial
                && !self.navigated
                && previous.as_ref().is_some_and(|e| e.provider == provider)
                && section.effective.is_none()
                && let Some(index) = self.preferred_row(&self.entries(), provider)
            {
                self.cursor = index;
            } else {
                self.restore(previous);
            }
        }
    }

    pub fn focus_account(&mut self, provider: Provider, id: &str) {
        self.navigated = self
            .section(provider)
            .is_some_and(|s| s.active.iter().any(|a| a.id == id));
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
        if self.pending.take().is_some() && key.code == KeyCode::Esc {
            self.message = None;
            return Ok(Effect::Stay);
        }
        let effect = self.key(key.code);
        // Cached emails are display hints. Never route a launch through a stale login.
        if let Effect::Exit(Outcome::Run {
            provider,
            target: Target::Native,
        }) = &effect
            && let Some(Native::Cached(email)) = self.section(*provider).map(|s| &s.native)
        {
            self.pending = Some((*provider, email.clone(), effect));
            self.message = Some((Level::Info, "checking login… · Esc cancel".into()));
            return Ok(Effect::Stay);
        }
        Ok(effect)
    }

    pub fn resume_verified(&mut self, provider: Provider) -> Option<Effect> {
        let (waiting, email, _) = self.pending.as_ref()?;
        if *waiting != provider {
            return None;
        }
        let verified = matches!(
            self.section(provider).map(|s| &s.native),
            Some(Native::Email(current)) if current.eq_ignore_ascii_case(email)
        );
        let (_, _, effect) = self.pending.take()?;
        if verified {
            self.message = None;
            Some(effect)
        } else {
            self.message = Some((
                Level::Warn,
                "login changed or unavailable · select again".into(),
            ));
            None
        }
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
        self.navigated = true;
        if let Some(effect) = self.choose_sign_in(code) {
            return effect;
        }
        if let Some(confirm) = self.confirm.take() {
            if matches!(code, KeyCode::Char('y' | 'Y')) {
                return match confirm {
                    Confirmation::SignOut(provider, account) => {
                        Effect::Exit(Outcome::Logout { provider, account })
                    }
                    Confirmation::SignOutNative(provider, account, next_default) => {
                        Effect::Exit(Outcome::LogoutNative {
                            provider,
                            email: account.email,
                            next_default,
                        })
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
            KeyCode::Char('e') if self.visible().any(|s| s.duplicate().is_some()) => {
                let previous = self.selected();
                self.expanded = !self.expanded;
                self.restore(previous);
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
            ' ' => self.set_default(entry),
            'a' => self.ask_sign_in(entry.provider),
            'o' => self.logout(entry),
            'D' => self.ask_removal(entry),
            _ => Effect::Stay,
        }
    }

    fn target(entry: &Entry) -> Option<Target> {
        match &entry.item {
            Item::Active(account) => Some(Target::Profile(account.clone())),
            Item::Native => Some(Target::Native),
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
            Item::Native => {
                if let Some(account) = self
                    .section(entry.provider)
                    .and_then(Section::native_account)
                {
                    let next_default = self
                        .section(entry.provider)
                        .and_then(|s| {
                            s.active
                                .iter()
                                .filter(|a| !a.email.eq_ignore_ascii_case(&account.email))
                                .min_by_key(|a| s.effective.as_ref() != Some(&a.id))
                        })
                        .cloned();
                    self.confirm = Some(Confirmation::SignOutNative(
                        entry.provider,
                        account,
                        next_default,
                    ));
                }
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
            auto: false,
            quota: Quota::Loading,
            cached: None,
            native: Native::Email("local@example.com".into()),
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
    fn screens_show_only_their_items() {
        let cases = [
            ("home", Screen::Home, 7),
            ("use all", Screen::Use { provider: None }, 5),
            (
                "use codex",
                Screen::Use {
                    provider: Some(Provider::Codex),
                },
                3,
            ),
            ("login", Screen::Login, 2),
            ("logout", Screen::Logout { provider: None }, 5),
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
        assert_eq!(app.cursor, 2);
        app.key(KeyCode::Down);
        assert_eq!(app.cursor, 0);
    }

    #[test]
    fn matching_logins_keep_distinct_launch_targets() {
        let mut app = app(Screen::Home);
        app.set_native(Provider::Codex, Native::Email("a@example.com".into()));
        assert!(
            !app.entries()
                .iter()
                .any(|e| e.provider == Provider::Codex && e.item == Item::Native)
        );
        app.key(KeyCode::Char('e'));
        app.cursor = 1;
        assert!(matches!(
            app.key(KeyCode::Enter),
            Effect::Exit(Outcome::Run {
                target: Target::Native,
                ..
            })
        ));
        app.cursor = 0;
        assert!(matches!(
            app.key(KeyCode::Enter),
            Effect::Exit(Outcome::Run {
                target: Target::Profile(_),
                ..
            })
        ));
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
            ("k wraps to the last row", KeyCode::Char('k'), 3),
            ("tab switches provider", KeyCode::Tab, 5),
            ("backtab switches provider", KeyCode::BackTab, 5),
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
                target: Target::Profile(account("b")),
            }),
            Effect::SetDefault {
                provider: Provider::Codex,
                target: Target::Profile(account("b")),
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
        assert_eq!(app.selected().unwrap().item, Item::Native);
        app.key(KeyCode::Up);
        let claude = app.selected();
        assert_eq!(claude.as_ref().unwrap().item, Item::Active(account("c")));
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
        app.set_native(Provider::Codex, Native::Email("a@example.com".into()));
        app.key(KeyCode::Tab);
        assert_eq!(app.selected(), before);
    }

    #[test]
    fn enter_maps_to_the_screen_action() {
        let b = Target::Profile(account("b"));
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
    fn native_logout_ignores_unrelated_keys() {
        let mut app = app(Screen::Home);
        app.cursor = 2;
        app.key(KeyCode::Char('o'));
        assert_eq!(app.key(KeyCode::Char('l')), Effect::Stay);
        assert!(app.confirm.is_none());
    }

    #[test]
    fn native_logout_requires_explicit_confirmation() {
        let mut app = app(Screen::Home);
        app.cursor = 2;
        assert_eq!(app.selected().unwrap().item, Item::Native);
        assert_eq!(app.key(KeyCode::Char('o')), Effect::Stay);
        assert!(matches!(app.confirm, Some(Confirmation::SignOutNative(..))));
        assert_eq!(
            app.key(KeyCode::Char('y')),
            Effect::Exit(Outcome::LogoutNative {
                provider: Provider::Codex,
                email: "local@example.com".into(),
                next_default: Some(account("b")),
            })
        );
        assert_eq!(
            app.key(KeyCode::Char(' ')),
            Effect::SetDefault {
                provider: Provider::Codex,
                target: Target::Native,
                exit: false
            }
        );
        assert_eq!(app.key(KeyCode::Char('q')), Effect::Quit);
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
        app.set_native(Provider::Codex, Native::SignedOut);
        assert_eq!(app.entries().len(), 1);
        assert_eq!(app.selected().unwrap().item, Item::SignIn);
        app.key(KeyCode::Char('s'));
        assert_eq!(app.entries().len(), 2);
        app.key(KeyCode::Up);
        assert!(matches!(app.selected().unwrap().item, Item::Retained(_)));
        app.key(KeyCode::Char('s'));
        assert_eq!(app.selected().unwrap().item, Item::SignIn);
    }

    #[test]
    fn space_selects_native_without_waiting_for_the_background_probe() {
        let mut app = app(Screen::Home);
        app.set_native(Provider::Codex, Native::Cached("local@example.com".into()));
        app.cursor = 2;
        assert_eq!(
            app.handle_key(KeyEvent::from(KeyCode::Char(' '))).unwrap(),
            Effect::SetDefault {
                provider: Provider::Codex,
                target: Target::Native,
                exit: false
            }
        );
        assert_eq!(app.resume_verified(Provider::Codex), None);
    }

    #[test]
    fn cached_launch_resumes_only_after_confirmation_unless_cancelled() {
        for cancel in [false, true] {
            let mut app = app(Screen::Home);
            app.set_native(Provider::Codex, Native::Cached("local@example.com".into()));
            app.cursor = 2;
            assert_eq!(
                app.handle_key(KeyEvent::from(KeyCode::Enter)).unwrap(),
                Effect::Stay
            );
            assert_eq!(app.resume_verified(Provider::Claude), None);
            if cancel {
                assert_eq!(
                    app.handle_key(KeyEvent::from(KeyCode::Esc)).unwrap(),
                    Effect::Stay
                );
            }
            app.set_native(Provider::Codex, Native::Email("local@example.com".into()));
            assert_eq!(
                app.resume_verified(Provider::Codex),
                (!cancel).then_some(Effect::Exit(Outcome::Run {
                    provider: Provider::Codex,
                    target: Target::Native
                }))
            );
        }
    }
}
