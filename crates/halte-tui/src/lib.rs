//! Full-screen terminal interface for choosing and managing accounts.
mod app;
mod spending;
mod view;

pub use app::{Account, Outcome, Screen};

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

fn fetch_recorded(period: Period, sender: &Sender<(Period, Recorded)>) {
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

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stderr>>,
    app: &mut App,
    paths: &AppPaths,
    sender: &Sender<Report>,
    receiver: &Receiver<Report>,
) -> io::Result<Option<Outcome>> {
    let mut previews = Previews::default();
    let mut last_refresh = None::<Instant>;
    let (recorded_sender, recorded_receiver) = channel();
    let mut last_recorded = HashMap::<Period, Instant>::new();
    loop {
        let periods = [
            (Period::Today, app.screen == Screen::Home),
            (Period::All, app.spending.is_some()),
        ];
        for (period, shown) in periods {
            let recent = last_recorded
                .get(&period)
                .is_some_and(|started| started.elapsed() < RECORDED_INTERVAL);
            if shown && !recent {
                last_recorded.insert(period, Instant::now());
                fetch_recorded(period, &recorded_sender);
            }
        }
        app.recorded.extend(recorded_receiver.try_iter());
        for Report(provider, account, quota) in receiver.try_iter() {
            previews.complete(app, provider, account, quota);
        }
        let effect = {
            previews.update(app, paths, |provider, account| {
                fetch_quota(provider, account, sender)
            });
            let area = terminal.draw(|frame| view::draw(frame, app))?.area;
            let busy = !previews.pending.is_empty()
                || previews
                    .requests
                    .iter()
                    .any(|request| request.result.is_none());
            let poll_ms = if busy { 32 } else { 200 };
            if !event::poll(Duration::from_millis(poll_ms))? {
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
            app.handle_key(key)?
        };
        let (result, exit) = match effect {
            Effect::Stay => continue,
            Effect::RenameGroup(provider, _, _) | Effect::DeleteGroup(provider, _) => {
                let accounts = Accounts::new(paths, provider);
                let result = match effect {
                    Effect::RenameGroup(_, old, new) => accounts
                        .rename_group(&old, &new)
                        .map(|()| format!("Renamed {old} to {new}")),
                    Effect::DeleteGroup(_, name) => accounts
                        .delete_group(&name, || Ok(()))
                        .map(|()| format!("Deleted group {name}")),
                    _ => unreachable!(),
                };
                app.message = Some(match result {
                    Ok(message) => (Level::Good, message),
                    Err(error) => (Level::Warn, error.to_string()),
                });
                if let Some(section) = app.sections.iter_mut().find(|s| s.provider == provider) {
                    section.groups = accounts.history_groups()?;
                }
                continue;
            }
            Effect::SaveHistory(provider, account, name) => {
                let group = (!name.is_empty()).then_some(name.as_str());
                app.message = Some(
                    match Accounts::new(paths, provider).set_history_group(&account.id, group) {
                        Ok(()) => {
                            if let Some(section) =
                                app.sections.iter_mut().find(|s| s.provider == provider)
                            {
                                section.groups = Accounts::new(paths, provider).history_groups()?;
                            }
                            (
                                Level::Good,
                                match group {
                                    Some(name) => format!("{} · group {name}", account.email),
                                    None => format!("{} · isolated", account.email),
                                },
                            )
                        }
                        Err(error) => (Level::Warn, error.to_string()),
                    },
                );
                continue;
            }
            Effect::ToggleAuto(provider) => {
                let accounts = Accounts::new(paths, provider);
                if let Some(section) = app.sections.iter_mut().find(|s| s.provider == provider) {
                    let enabled = !section.auto;
                    app.message = Some(match accounts.auto(enabled) {
                        Ok(()) => {
                            section.auto = enabled;
                            let state = if enabled { "on · groups only" } else { "off" };
                            (Level::Good, format!("{provider} auto-switch {state}"))
                        }
                        Err(e) => (Level::Warn, e.to_string()),
                    });
                }
                continue;
            }
            Effect::Refresh => {
                if last_refresh.is_some_and(|t| t.elapsed() < COOLDOWN) {
                    app.message = Some((
                        Level::Info,
                        "please wait a few seconds before refreshing".into(),
                    ));
                } else {
                    last_refresh = Some(Instant::now());
                    refresh(app, paths, &mut previews)?;
                    last_recorded.clear();

                    app.message = Some((Level::Info, "accounts and usage refreshed".into()));
                }
                continue;
            }
            Effect::Quit => return Ok(None),
            Effect::Exit(outcome) => return Ok(Some(outcome)),
            Effect::SetDefault {
                provider,
                target,
                exit,
            } => {
                let accounts = Accounts::new(paths, provider);
                let result = accounts.select(&target.id).map(|()| Outcome::Done {
                    summary: format!("{provider} default is now {}", target.email),
                    command: format!("halte use {provider} {}", target.email),
                });
                (result, exit)
            }
            Effect::Remove {
                provider,
                account,
                retained,
                exit,
            } => {
                let state = if retained {
                    ProfileState::SignedOut
                } else {
                    ProfileState::Active
                };
                let result = Accounts::new(paths, provider)
                    .remove(&account.id, state, |_| Ok(()))
                    .map(|_| Outcome::Done {
                        summary: format!("removed {provider} profile {}", account.email),
                        command: format!(
                            "halte auth remove {provider} {}{} --yes",
                            account.email,
                            if retained { " --signed-out" } else { "" }
                        ),
                    });
                (result, exit)
            }
        };
        match result {
            Ok(done) if exit => return Ok(Some(done)),
            Ok(Outcome::Done { summary, .. }) => {
                refresh(app, paths, &mut previews)?;
                app.message = Some((Level::Good, summary));
            }
            Ok(_) => {}
            Err(error) => app.message = Some((Level::Warn, error.to_string())),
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
            let profile = paths.accounts().join("codex").join(id.repeat(32));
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
            Provider::Codex,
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
