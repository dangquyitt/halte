//! Full-screen terminal interface for choosing and managing accounts, and for
//! picking a Codex session from a history group with [`pick_session`].
mod app;
mod sessions;
mod spending;
mod view;

pub use app::{Account, Outcome, Screen};
pub use sessions::pick_session;

use app::{App, Effect, Level, Quota, Recorded, Section, Usage};
use halte_core::accounts::{Accounts, ProfileState};
use halte_core::overview::{Overview, overview};
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use halte_core::usage::{Period, Prices};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::{Hide, Show};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyModifiers};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use std::collections::HashMap;
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

struct Report(Provider, Account, Quota);

pub struct Resume {
    pub provider: Provider,
    pub id: String,
    pub message: String,
}

pub fn run(screen: Screen, resume: Option<Resume>) -> io::Result<Option<Outcome>> {
    let paths = AppPaths::discover()?;
    paths.ensure_directories()?;
    let snapshots = overview(&paths)?;
    let mut app = App::new(screen, sections(&paths, &snapshots)?);
    if let Some(resume) = resume {
        app.focus_account(resume.provider, &resume.id);
        app.message = Some((Level::Good, resume.message));
    }
    let (sender, receiver) = channel();

    let mut session = Session::start()?;
    let result = event_loop(&mut session.terminal, &mut app, &paths, &sender, &receiver);
    drop(session);
    result
}

struct Session {
    terminal: Terminal<CrosstermBackend<io::Stderr>>,
}

impl Session {
    fn start() -> io::Result<Self> {
        let session = Session {
            terminal: Terminal::new(CrosstermBackend::new(io::stderr()))?,
        };
        enable_raw_mode()?;
        execute!(io::stderr(), EnterAlternateScreen, Hide)?;
        Ok(session)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stderr(), LeaveAlternateScreen, Show);
    }
}

fn account(profile: &halte_core::Profile) -> Account {
    Account {
        id: profile.id.clone(),
        email: profile.email.clone(),
    }
}

fn usage(windows: Vec<halte_core::quota::Window>) -> Vec<Usage> {
    windows
        .into_iter()
        .map(|w| Usage {
            label: w.label().to_owned(),
            used: w.used,
            reset: w.reset,
        })
        .collect()
}

fn sections(paths: &AppPaths, snapshots: &[Overview]) -> io::Result<Vec<Section>> {
    snapshots
        .iter()
        .map(|snapshot| {
            Ok(Section {
                groups: Accounts::new(paths, snapshot.provider).history_groups()?,
                provider: snapshot.provider,
                active: snapshot.active.iter().map(account).collect(),
                retained: snapshot.retained.iter().map(account).collect(),
                effective: snapshot.effective.clone(),
                auto: snapshot.auto,
                quota: Quota::Loading,
                cached: None,
                preview: None,
            })
        })
        .collect()
}

const DEBOUNCE: Duration = Duration::from_millis(400);
const COOLDOWN: Duration = Duration::from_secs(5);
const RECORDED_INTERVAL: Duration = Duration::from_secs(60);

struct Request {
    provider: Provider,
    account: Account,
    started: Instant,
    result: Option<Quota>,
}

#[derive(Default)]
struct Previews {
    pending: Vec<(Provider, Instant)>,
    requests: Vec<Request>,
}

impl Previews {
    fn complete(&mut self, app: &mut App, provider: Provider, account: Account, quota: Quota) {
        if let Some(request) = self
            .requests
            .iter_mut()
            .find(|r| r.provider == provider && r.account == account)
        {
            request.result = Some(quota.clone());
        }
        if let Some(section) = app
            .sections
            .iter_mut()
            .find(|s| s.provider == provider && s.preview.as_ref() == Some(&account))
        {
            section.quota = quota;
        }
    }

    fn update(
        &mut self,
        app: &mut App,
        paths: &AppPaths,
        mut start: impl FnMut(Provider, Account),
    ) {
        let now = Instant::now();
        self.requests
            .retain(|r| r.result.is_none() || now.duration_since(r.started) < COOLDOWN);
        for i in 0..app.sections.len() {
            if !app
                .visible()
                .any(|s| s.provider == app.sections[i].provider)
            {
                continue;
            }
            let preview = app.preview_for(&app.sections[i]);
            let section = &mut app.sections[i];
            let provider = section.provider;
            if section.preview != preview {
                self.pending.retain(|(p, _)| *p != provider);
                let delay = if section.preview.is_some() {
                    DEBOUNCE
                } else {
                    Duration::ZERO
                };
                section.preview = preview;
                section.quota = Quota::Loading;
                section.cached = None;
                let Some(account) = &section.preview else {
                    continue;
                };
                section.cached = Accounts::new(paths, provider)
                    .cached_quota_for(&account.id)
                    .ok()
                    .flatten()
                    .map(|c| (usage(c.windows), c.observed));
                if let Some(request) = self
                    .requests
                    .iter()
                    .find(|r| r.provider == provider && &r.account == account)
                {
                    section.quota = request.result.clone().unwrap_or(Quota::Loading);
                } else {
                    self.pending.push((provider, now + delay));
                }
            }
            let Some(index) = self
                .pending
                .iter()
                .position(|(p, deadline)| *p == provider && now >= *deadline)
            else {
                continue;
            };
            self.pending.swap_remove(index);
            let Some(account) = section.preview.clone() else {
                continue;
            };
            self.requests.push(Request {
                provider,
                account: account.clone(),
                started: now,
                result: None,
            });
            start(provider, account);
        }
    }
}

fn fetch_quota(provider: Provider, account: Account, sender: &Sender<Report>) {
    let sender = sender.clone();
    std::thread::spawn(move || {
        let quota = match AppPaths::discover()
            .and_then(|p| Accounts::new(&p, provider).quota_for(&account.id))
        {
            Ok(windows) => Quota::Ready(usage(windows)),
            Err(error) => Quota::Failed(error.to_string()),
        };
        let _ = sender.send(Report(provider, account, quota));
    });
}

type PeriodUsage = (Period, Recorded);

fn fetch_recorded(period: Period, sender: &Sender<PeriodUsage>) {
    let sender = sender.clone();
    std::thread::spawn(move || {
        let Ok(paths) = AppPaths::discover() else {
            return;
        };
        let prices = Prices::load(&paths);
        let recorded = Provider::ALL
            .into_iter()
            .map(|provider| {
                let usage = Accounts::new(&paths, provider).recorded_usage(period, &prices);
                (provider, usage.ok())
            })
            .collect();
        let _ = sender.send((period, recorded));
    });
}

fn refresh(app: &mut App, paths: &AppPaths, previews: &mut Previews) -> io::Result<()> {
    let snapshots = overview(paths)?;
    let updated = sections(paths, &snapshots)?;
    app.replace_sections(updated);
    previews.pending.clear();
    previews.requests.retain(|request| request.result.is_none());
    Ok(())
}

/// Quota and usage requests that run while the screen stays responsive.
struct Background<'a> {
    previews: Previews,
    sender: &'a Sender<Report>,
    receiver: &'a Receiver<Report>,
    recorded: (Sender<PeriodUsage>, Receiver<PeriodUsage>),
    last_recorded: HashMap<Period, Instant>,
    last_refresh: Option<Instant>,
}

impl<'a> Background<'a> {
    fn new(sender: &'a Sender<Report>, receiver: &'a Receiver<Report>) -> Self {
        Self {
            previews: Previews::default(),
            sender,
            receiver,
            recorded: channel(),
            last_recorded: HashMap::new(),
            last_refresh: None,
        }
    }

    /// Show finished results and start the requests that the screen needs next.
    fn update(&mut self, app: &mut App, paths: &AppPaths) {
        let periods = [
            (Period::Today, app.screen == Screen::Home),
            (Period::All, app.spending.is_some()),
        ];
        for (period, shown) in periods {
            let recent = self
                .last_recorded
                .get(&period)
                .is_some_and(|started| started.elapsed() < RECORDED_INTERVAL);
            if shown && !recent {
                self.last_recorded.insert(period, Instant::now());
                fetch_recorded(period, &self.recorded.0);
            }
        }
        app.recorded.extend(self.recorded.1.try_iter());
        for Report(provider, account, quota) in self.receiver.try_iter() {
            self.previews.complete(app, provider, account, quota);
        }
        self.previews.update(app, paths, |provider, account| {
            fetch_quota(provider, account, self.sender);
        });
    }

    fn poll_interval(&self) -> Duration {
        let busy = !self.previews.pending.is_empty()
            || self.previews.requests.iter().any(|r| r.result.is_none());
        Duration::from_millis(if busy { 32 } else { 200 })
    }

    fn refresh(&mut self, app: &mut App, paths: &AppPaths) -> io::Result<()> {
        if self.last_refresh.is_some_and(|t| t.elapsed() < COOLDOWN) {
            let text = "please wait a few seconds before refreshing";
            app.message = Some((Level::Info, text.into()));
            return Ok(());
        }
        self.last_refresh = Some(Instant::now());
        refresh(app, paths, &mut self.previews)?;
        self.last_recorded.clear();
        app.message = Some((Level::Info, "accounts and usage refreshed".into()));
        Ok(())
    }
}

fn show(app: &mut App, result: io::Result<String>) {
    app.message = Some(match result {
        Ok(text) => (Level::Good, text),
        Err(error) => (Level::Warn, error.to_string()),
    });
}

fn change_groups(
    app: &mut App,
    paths: &AppPaths,
    provider: Provider,
    change: impl FnOnce(&Accounts) -> io::Result<String>,
) -> io::Result<()> {
    let accounts = Accounts::new(paths, provider);
    show(app, change(&accounts));
    if let Some(section) = app.sections.iter_mut().find(|s| s.provider == provider) {
        section.groups = accounts.history_groups()?;
    }
    Ok(())
}

fn toggle_auto(app: &mut App, paths: &AppPaths, provider: Provider) {
    let Some(section) = app.sections.iter_mut().find(|s| s.provider == provider) else {
        return;
    };
    let enabled = !section.auto;
    let result = Accounts::new(paths, provider).auto(enabled).map(|()| {
        section.auto = enabled;
        let state = if enabled { "on · groups only" } else { "off" };
        format!("{provider} auto-switch {state}")
    });
    show(app, result);
}

/// A finished account change and the command that does the same.
struct Change {
    summary: String,
    command: String,
}

fn set_default(paths: &AppPaths, provider: Provider, target: &Account) -> io::Result<Change> {
    Accounts::new(paths, provider).select(&target.id)?;
    Ok(Change {
        summary: format!("{provider} default is now {}", target.email),
        command: format!("halte use {provider} {}", target.email),
    })
}

fn remove(
    paths: &AppPaths,
    provider: Provider,
    account: &Account,
    retained: bool,
) -> io::Result<Change> {
    let (state, flag) = if retained {
        (ProfileState::SignedOut, " --signed-out")
    } else {
        (ProfileState::Active, "")
    };
    Accounts::new(paths, provider).remove(&account.id, state, |_| Ok(()))?;
    Ok(Change {
        summary: format!("removed {provider} profile {}", account.email),
        command: format!("halte auth remove {provider} {}{flag} --yes", account.email),
    })
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stderr>>,
    app: &mut App,
    paths: &AppPaths,
    sender: &Sender<Report>,
    receiver: &Receiver<Report>,
) -> io::Result<Option<Outcome>> {
    let mut background = Background::new(sender, receiver);
    loop {
        background.update(app, paths);
        let area = terminal.draw(|frame| view::draw(frame, app))?.area;
        if !event::poll(background.poll_interval())? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if view::too_small(area, app) {
            match (key.code, key.modifiers) {
                (KeyCode::Char('q'), _) => return Ok(None),
                (KeyCode::Esc, _) | (KeyCode::Char('c'), KeyModifiers::CONTROL) => {}
                _ => continue,
            }
        }
        let (result, exit) = match app.handle_key(key)? {
            Effect::Stay => continue,
            Effect::Quit => return Ok(None),
            Effect::Exit(outcome) => return Ok(Some(outcome)),
            Effect::Refresh => {
                background.refresh(app, paths)?;
                continue;
            }
            Effect::ToggleAuto(provider) => {
                toggle_auto(app, paths, provider);
                continue;
            }
            Effect::RenameGroup(provider, old, new) => {
                change_groups(app, paths, provider, |accounts| {
                    accounts.rename_group(&old, &new)?;
                    Ok(format!("Renamed {old} to {new}"))
                })?;
                continue;
            }
            Effect::DeleteGroup(provider, name) => {
                change_groups(app, paths, provider, |accounts| {
                    accounts.delete_group(&name, || Ok(()))?;
                    Ok(format!("Deleted group {name}"))
                })?;
                continue;
            }
            Effect::SaveHistory(provider, account, name) => {
                change_groups(app, paths, provider, |accounts| {
                    let group = (!name.is_empty()).then_some(name.as_str());
                    accounts.set_history_group(&account.id, group)?;
                    Ok(match group {
                        Some(name) => format!("{} · group {name}", account.email),
                        None => format!("{} · isolated", account.email),
                    })
                })?;
                continue;
            }
            Effect::SetDefault {
                provider,
                target,
                exit,
            } => (set_default(paths, provider, &target), exit),
            Effect::Remove {
                provider,
                account,
                retained,
                exit,
            } => (remove(paths, provider, &account, retained), exit),
        };
        match result {
            Ok(Change { summary, command }) if exit => {
                return Ok(Some(Outcome::Done { summary, command }));
            }
            Ok(Change { summary, .. }) => {
                refresh(app, paths, &mut background.previews)?;
                show(app, Ok(summary));
            }
            Err(error) => show(app, Err(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_waits_only_when_changing_accounts() {
        let root = std::env::temp_dir().join(format!("halte-preview-{}", std::process::id()));
        let paths = AppPaths {
            config: root.join("config"),
            data: root.join("data"),
            state: root.join("state"),
            cache: root.join("cache"),
        };
        paths.ensure_directories().unwrap();
        for id in ["a", "b"] {
            let profile = paths.accounts().join("claude").join(id.repeat(32));
            std::fs::create_dir_all(profile.join("data")).unwrap();
            std::fs::write(
                profile.join("account.json"),
                format!(r#"{{"email":"{id}@example.com"}}"#),
            )
            .unwrap();
        }
        let mut app = App::new(
            Screen::Home,
            sections(&paths, &overview(&paths).unwrap()).unwrap(),
        );
        let mut previews = Previews::default();
        let mut started = vec![];
        previews.update(&mut app, &paths, |_, account| started.push(account));
        assert!(app.sections[0].preview.is_some());
        assert_eq!(started.len(), 1);
        refresh(&mut app, &paths, &mut previews).unwrap();
        previews.update(&mut app, &paths, |_, _| panic!("duplicate request"));
        previews.complete(
            &mut app,
            Provider::Claude,
            started[0].clone(),
            Quota::Failed("offline".into()),
        );
        refresh(&mut app, &paths, &mut previews).unwrap();
        previews.update(&mut app, &paths, |_, account| started.push(account));
        assert_eq!(started.len(), 2, "manual refresh should retry immediately");
        app.cursor = 1;
        previews.update(&mut app, &paths, |_, _| {
            panic!("account change should wait")
        });
        assert_eq!(previews.pending.len(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }
}
