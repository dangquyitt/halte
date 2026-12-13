use halte_core::provider::Provider;
use ratatui::crossterm::event::KeyCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Good,
    Warn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Use {
        global: bool,
        provider: Option<Provider>,
    },
    Login,
    Logout {
        provider: Option<Provider>,
    },
    Remove {
        provider: Option<Provider>,
    },
    Run {
        provider: Option<Provider>,
    },
}

impl Screen {
    pub fn title(self) -> &'static str {
        match self {
            Screen::Home => "Accounts",
            Screen::Use { global: false, .. } => "Switch for this terminal",
            Screen::Use { global: true, .. } => "Switch the global default",
            Screen::Login => "Sign in",
            Screen::Logout { .. } => "Sign out",
            Screen::Remove { .. } => "Remove a profile",
            Screen::Run { .. } => "Launch",
        }
    }

    fn action(self) -> &'static str {
        match self {
            Screen::Home | Screen::Use { global: false, .. } => "use here",
            Screen::Use { global: true, .. } => "set global",
            Screen::Login => "sign in",
            Screen::Logout { .. } => "sign out",
            Screen::Remove { .. } => "remove",
            Screen::Run { .. } => "run",
        }
    }

    pub fn hints(self) -> Vec<(&'static str, &'static str)> {
        match self {
            Screen::Home => vec![
                ("enter", "use here"),
                ("g", "global"),
                ("r", "run"),
                ("a", "add"),
                ("?", "more"),
                ("q", "quit"),
            ],
            _ => vec![
                ("↑↓", "move"),
                ("enter", self.action()),
                ("?", "keys"),
                ("esc", "cancel"),
            ],
        }
    }

    pub fn keymap(self) -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
        let movement = (
            "Move",
            vec![
                ("↑ ↓   k j", "previous / next row"),
                ("← →   tab", "switch provider"),
            ],
        );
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
            return vec![
                movement,
                ("Choose", vec![("enter  space", self.action())]),
                other,
            ];
        }
        vec![
            movement,
            (
                "Use",
                vec![
                    ("enter  space", "use in this terminal"),
                    ("g", "set as global default"),
                    ("r", "run the provider with it"),
                ],
            ),
            (
                "Account",
                vec![
                    ("a", "add an account (sign in)"),
                    ("o", "sign out"),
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
            | Screen::Remove { provider }
            | Screen::Run { provider } => provider,
        }
    }

    pub(crate) fn shows(self, item: &Item) -> bool {
        matches!(
            (self, item),
            (Screen::Home, _)
                | (
                    Screen::Use { .. } | Screen::Run { .. },
                    Item::Active(_) | Item::Native
                )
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
    Hidden,
    Loading,
    Ready(Vec<Usage>),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Native {
    Loading,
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
    pub global: Option<String>,
    pub pinned: bool,
    pub auto: bool,
    pub quota: Quota,
    pub cached: Option<(Vec<Usage>, u64)>,
    pub native: Native,
}

impl Section {
    pub fn selection_key(&self) -> &str {
        self.effective.as_deref().unwrap_or("--native")
    }

    pub fn system_profile(&self) -> Option<&Account> {
        let Native::Email(email) = &self.native else {
            return None;
        };
        self.active
            .iter()
            .find(|account| account.email.eq_ignore_ascii_case(email))
    }

    fn is_system(&self, account: &Account) -> bool {
        self.system_profile() == Some(account)
    }

    pub fn items(&self) -> Vec<Item> {
        let mut items: Vec<Item> = self.active.iter().cloned().map(Item::Active).collect();
        if self.system_profile().is_none() {
            items.push(Item::Native);
        }
        items.extend(self.retained.iter().cloned().map(Item::Retained));
        items.push(Item::SignIn);
        items
    }

    pub fn is_effective(&self, item: &Item) -> bool {
        match item {
            Item::Active(account) => match &self.effective {
                Some(id) => *id == account.id,
                None => self.is_system(account),
            },
            Item::Native => self.effective.is_none(),
            _ => false,
        }
    }

    pub fn is_global(&self, item: &Item) -> bool {
        match item {
            Item::Active(account) => match &self.global {
                Some(id) => *id == account.id,
                None => self.is_system(account),
            },
            Item::Native => self.global.is_none(),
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

    pub fn selector(&self) -> &str {
        match self {
            Target::Native => "--native",
            Target::Profile(account) => &account.id,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pin {
        provider: Provider,
        target: Target,
    },
    Login(Provider),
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
    Exit(Outcome),
    Global {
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

pub struct App {
    pub screen: Screen,
    pub sections: Vec<Section>,
    pub cursor: usize,
    pub confirm: Option<Entry>,
    pub message: Option<(Level, String)>,
    pub help: bool,
}

impl App {
    pub fn new(screen: Screen, sections: Vec<Section>) -> Self {
        let mut app = App {
            screen,
            sections,
            cursor: 0,
            confirm: None,
            message: None,
            help: false,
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

    pub fn entries(&self) -> Vec<Entry> {
        self.visible()
            .flat_map(|section| {
                section
                    .items()
                    .into_iter()
                    .filter(|item| self.screen.shows(item))
                    .map(|item| Entry {
                        provider: section.provider,
                        item,
                    })
            })
            .collect()
    }

    pub fn selected(&self) -> Option<Entry> {
        self.entries().into_iter().nth(self.cursor)
    }

    pub fn replace_sections(&mut self, sections: Vec<Section>) {
        let previous = self.selected();
        self.sections = sections;
        let entries = self.entries();
        self.cursor = previous
            .and_then(|p| entries.iter().position(|e| *e == p))
            .unwrap_or_else(|| self.cursor.min(entries.len().saturating_sub(1)));
    }

    pub fn set_native(&mut self, provider: Provider, native: Native) {
        let mut sections = self.sections.clone();
        if let Some(section) = sections.iter_mut().find(|s| s.provider == provider) {
            section.native = native;
        }
        self.replace_sections(sections);
    }

    pub fn set_quota(&mut self, provider: Provider, id: &str, quota: Quota) {
        if let Some(section) = self
            .sections
            .iter_mut()
            .find(|s| s.provider == provider && s.selection_key() == id)
        {
            section.quota = quota;
        }
    }

    fn jump(&mut self, forward: bool) {
        let entries = self.entries();
        let Some(current) = entries.get(self.cursor) else {
            return;
        };
        let mut providers: Vec<Provider> = entries.iter().map(|e| e.provider).collect();
        providers.dedup();
        let Some(position) = providers.iter().position(|p| *p == current.provider) else {
            return;
        };
        let count = providers.len();
        let next = providers[if forward {
            (position + 1) % count
        } else {
            (position + count - 1) % count
        }];
        if let Some(index) = entries.iter().position(|e| e.provider == next) {
            self.cursor = index;
        }
    }

    pub fn first_index(&self, provider: Provider) -> usize {
        self.entries()
            .iter()
            .position(|e| e.provider == provider)
            .unwrap_or(usize::MAX)
    }

    fn step(&mut self, forward: bool) {
        let count = self.entries().len();
        if count == 0 {
            return;
        }
        self.cursor = if forward {
            (self.cursor + 1) % count
        } else {
            (self.cursor + count - 1) % count
        };
    }

    pub fn key(&mut self, code: KeyCode) -> Effect {
        if let Some(entry) = self.confirm.take() {
            return match code {
                KeyCode::Char('y' | 'Y') => self.removal(entry),
                _ => {
                    self.message = Some((Level::Info, "removal cancelled".into()));
                    Effect::Stay
                }
            };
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
            KeyCode::Up | KeyCode::Char('k') => {
                self.step(false);
                Effect::Stay
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.step(true);
                Effect::Stay
            }
            KeyCode::Left | KeyCode::BackTab => {
                self.jump(false);
                Effect::Stay
            }
            KeyCode::Right | KeyCode::Tab => {
                self.jump(true);
                Effect::Stay
            }
            KeyCode::Char('?') => {
                self.help = true;
                Effect::Stay
            }
            KeyCode::Esc | KeyCode::Char('q') => Effect::Quit,
            KeyCode::Enter | KeyCode::Char(' ') => self.primary(),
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
                Item::Retained(_) => {
                    self.message = Some((
                        Level::Warn,
                        "this profile is signed out · press a to sign in again or D to remove"
                            .into(),
                    ));
                    Effect::Stay
                }
                Item::SignIn => Effect::Exit(Outcome::Login(entry.provider)),
                _ => self.pin(entry),
            },
            Screen::Use { global: false, .. } => self.pin(entry),
            Screen::Use { global: true, .. } => self.global(entry, true),
            Screen::Login => Effect::Exit(Outcome::Login(entry.provider)),
            Screen::Logout { .. } => self.logout(entry),
            Screen::Remove { .. } => self.ask_removal(entry),
            Screen::Run { .. } => self.run(entry),
        }
    }

    fn shortcut(&mut self, key: char) -> Effect {
        let Some(entry) = self.selected() else {
            return Effect::Stay;
        };
        match key {
            'g' => self.global(entry, false),
            'r' => self.run(entry),
            'a' => Effect::Exit(Outcome::Login(entry.provider)),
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
        self.message = Some((
            Level::Warn,
            format!("{action} needs a signed-in account or native"),
        ));
        Effect::Stay
    }

    fn pin(&mut self, entry: Entry) -> Effect {
        match Self::target(&entry) {
            Some(target) => Effect::Exit(Outcome::Pin {
                provider: entry.provider,
                target,
            }),
            None => self.unsupported("switching"),
        }
    }

    fn global(&mut self, entry: Entry, exit: bool) -> Effect {
        match Self::target(&entry) {
            Some(target) => Effect::Global {
                provider: entry.provider,
                target,
                exit,
            },
            None => self.unsupported("the global default"),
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
            Item::Active(account) => Effect::Exit(Outcome::Logout {
                provider: entry.provider,
                account,
            }),
            _ => {
                self.message = Some((Level::Warn, "only a signed-in account can sign out".into()));
                Effect::Stay
            }
        }
    }

    fn ask_removal(&mut self, entry: Entry) -> Effect {
        match &entry.item {
            Item::Active(_) | Item::Retained(_) => {
                self.confirm = Some(entry);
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
            global: effective.map(Into::into),
            pinned: false,
            auto: false,
            quota: Quota::Hidden,
            cached: None,
            native: Native::Unknown,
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
            ("home", Screen::Home, 9),
            (
                "use all",
                Screen::Use {
                    global: false,
                    provider: None,
                },
                5,
            ),
            (
                "use codex",
                Screen::Use {
                    global: true,
                    provider: Some(Provider::Codex),
                },
                3,
            ),
            ("login", Screen::Login, 2),
            ("logout", Screen::Logout { provider: None }, 3),
            ("remove", Screen::Remove { provider: None }, 5),
            (
                "run claude",
                Screen::Run {
                    provider: Some(Provider::Claude),
                },
                2,
            ),
        ];
        for (name, screen, count) in cases {
            assert_eq!(app(screen).entries().len(), count, "{name}");
        }
    }

    #[test]
    fn cursor_starts_on_the_account_in_use_and_wraps() {
        let mut app = app(Screen::Use {
            global: false,
            provider: None,
        });
        assert_eq!(app.selected().unwrap().item, Item::Active(account("b")));
        app.key(KeyCode::Up);
        app.key(KeyCode::Up);
        assert_eq!(app.cursor, 4);
        app.key(KeyCode::Down);
        assert_eq!(app.cursor, 0);
    }

    #[test]
    fn a_system_login_matching_a_profile_merges_into_it() {
        let mut codex = section(Provider::Codex, &["a", "b"], None);
        codex.global = None;
        let cases = [
            ("unknown email keeps the row", Native::Unknown, true),
            (
                "other email keeps the row",
                Native::Email("x@example.com".into()),
                true,
            ),
            (
                "matching email hides the row",
                Native::Email("A@example.com".into()),
                false,
            ),
        ];
        for (name, native, row) in cases {
            let mut section = codex.clone();
            section.native = native;
            assert_eq!(section.items().contains(&Item::Native), row, "{name}");
        }
        codex.native = Native::Email("a@example.com".into());
        let a = Item::Active(account("a"));
        assert!(codex.is_effective(&a) && codex.is_global(&a));
        assert_eq!(codex.system_profile(), Some(&account("a")));
    }

    #[test]
    fn cursor_stays_on_its_row_when_the_system_row_disappears() {
        let mut app = app(Screen::Home);
        app.cursor = 3;
        let before = app.selected();
        app.set_native(Provider::Codex, Native::Email("a@example.com".into()));
        assert_eq!(app.selected(), before);
    }

    #[test]
    fn keys_follow_the_keymap() {
        let cases = [
            ("j moves down", KeyCode::Char('j'), 1),
            ("k wraps to the last row", KeyCode::Char('k'), 8),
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
            ("space uses here", KeyCode::Char(' ')),
            ("a adds an account", KeyCode::Char('a')),
            ("lowercase d does nothing", KeyCode::Char('d')),
        ];
        let expected = [
            Effect::Exit(Outcome::Pin {
                provider: Provider::Codex,
                target: Target::Profile(account("b")),
            }),
            Effect::Exit(Outcome::Login(Provider::Codex)),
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
    fn left_and_right_jump_between_providers() {
        let mut app = app(Screen::Home);
        assert_eq!(app.selected().unwrap().provider, Provider::Codex);
        app.key(KeyCode::Right);
        assert_eq!(app.selected().unwrap().item, Item::Active(account("c")));
        app.key(KeyCode::Right);
        assert_eq!(app.selected().unwrap().item, Item::Active(account("a")));
        app.key(KeyCode::Left);
        assert_eq!(app.selected().unwrap().provider, Provider::Claude);
    }

    #[test]
    fn enter_maps_to_the_screen_action() {
        let b = Target::Profile(account("b"));
        let cases = [
            (
                "pin",
                Screen::Use {
                    global: false,
                    provider: None,
                },
                Effect::Exit(Outcome::Pin {
                    provider: Provider::Codex,
                    target: b.clone(),
                }),
            ),
            (
                "global",
                Screen::Use {
                    global: true,
                    provider: None,
                },
                Effect::Global {
                    provider: Provider::Codex,
                    target: b.clone(),
                    exit: true,
                },
            ),
            (
                "run",
                Screen::Run { provider: None },
                Effect::Exit(Outcome::Run {
                    provider: Provider::Codex,
                    target: b,
                }),
            ),
            (
                "logout",
                Screen::Logout { provider: None },
                Effect::Exit(Outcome::Logout {
                    provider: Provider::Codex,
                    account: account("b"),
                }),
            ),
            (
                "login",
                Screen::Login,
                Effect::Exit(Outcome::Login(Provider::Codex)),
            ),
        ];
        for (name, screen, expected) in cases {
            assert_eq!(app(screen).key(KeyCode::Enter), expected, "{name}");
        }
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
    fn home_shortcuts_reject_rows_without_an_account() {
        let mut app = app(Screen::Home);
        app.cursor = 2;
        assert_eq!(app.selected().unwrap().item, Item::Native);
        assert_eq!(app.key(KeyCode::Char('o')), Effect::Stay);
        assert!(app.message.is_some());
        assert_eq!(
            app.key(KeyCode::Char('g')),
            Effect::Global {
                provider: Provider::Codex,
                target: Target::Native,
                exit: false
            }
        );
        assert_eq!(app.key(KeyCode::Char('q')), Effect::Quit);
    }
}
