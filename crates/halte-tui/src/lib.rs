//! Full-screen terminal interface for choosing and managing accounts.
mod app;
mod view;

pub use app::{Account, Outcome, Screen, Target};

use app::{App, Effect, Level, Native, Quota, Section, Usage};
use halte_core::accounts::{Accounts, ProfileState};
use halte_core::overview::{Overview, overview};
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::{Hide, Show};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

enum Report {
    Quota(Provider, String, Quota),
    Native(Provider, Native),
}

pub fn run(screen: Screen) -> io::Result<Option<Outcome>> {
    let paths = AppPaths::discover()?;
    let snapshots = overview(&paths)?;
    let mut app = App::new(screen, sections(&paths, &snapshots, &[]));
    app.message = stale_pins(&snapshots);
    let (sender, receiver) = channel();
    fetch_quota(&app, &sender);
    fetch_native(&app, &sender);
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
        enable_raw_mode()?;
        let session = Session {
            terminal: Terminal::new(CrosstermBackend::new(io::stderr()))?,
        };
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

fn sections(paths: &AppPaths, snapshots: &[Overview], previous: &[Section]) -> Vec<Section> {
    snapshots
        .iter()
        .map(|snapshot| {
            let kept = previous
                .iter()
                .find(|s| s.provider == snapshot.provider && s.effective == snapshot.effective);
            let cached = match kept {
                Some(section) => section.cached.clone(),
                None => Accounts::new(paths, snapshot.provider)
                    .cached_quota()
                    .ok()
                    .flatten()
                    .map(|c| (usage(c.windows), c.observed)),
            };
            let native = kept.map_or(Native::Loading, |s| s.native.clone());
            let kept = kept.map(|s| s.quota.clone());
            Section {
                provider: snapshot.provider,
                active: snapshot.active.iter().map(account).collect(),
                retained: snapshot.retained.iter().map(account).collect(),
                effective: snapshot.effective.clone(),
                global: snapshot.global.clone(),
                pinned: snapshot.pinned,
                auto: snapshot.auto,
                quota: kept.unwrap_or(
                    if snapshot.effective.is_some() || snapshot.provider == Provider::Codex {
                        Quota::Loading
                    } else {
                        Quota::Hidden
                    },
                ),
                cached,
                native,
            }
        })
        .collect()
}

fn stale_pins(snapshots: &[Overview]) -> Option<(Level, String)> {
    let stale: Vec<&str> = snapshots
        .iter()
        .filter(|s| s.stale_pin)
        .map(|s| s.provider.as_str())
        .collect();
    (!stale.is_empty()).then(|| {
        (
            Level::Warn,
            format!(
                "this terminal is pinned to a removed {} profile · choose another",
                stale.join(" and ")
            ),
        )
    })
}

fn fetch_quota(app: &App, sender: &Sender<Report>) {
    for section in &app.sections {
        if section.quota != Quota::Loading {
            continue;
        }
        let id = section.selection_key().to_owned();
        let (provider, sender) = (section.provider, sender.clone());
        std::thread::spawn(move || {
            let quota = match AppPaths::discover().and_then(|p| Accounts::new(&p, provider).quota())
            {
                Ok(windows) => Quota::Ready(usage(windows)),
                Err(error) => Quota::Failed(error.to_string()),
            };
            let _ = sender.send(Report::Quota(provider, id, quota));
        });
    }
}

fn fetch_native(app: &App, sender: &Sender<Report>) {
    for section in &app.sections {
        if section.native != Native::Loading {
            continue;
        }
        let (provider, sender) = (section.provider, sender.clone());
        std::thread::spawn(move || {
            let native = match provider.native_email() {
                Ok(Some(email)) => Native::Email(email),
                Ok(None) => Native::SignedOut,
                Err(_) => Native::Unknown,
            };
            let _ = sender.send(Report::Native(provider, native));
        });
    }
}

fn refresh(app: &mut App, paths: &AppPaths, sender: &Sender<Report>) -> io::Result<()> {
    let snapshots = overview(paths)?;
    let updated = sections(paths, &snapshots, &app.sections);
    app.replace_sections(updated);
    fetch_quota(app, sender);
    Ok(())
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stderr>>,
    app: &mut App,
    paths: &AppPaths,
    sender: &Sender<Report>,
    receiver: &Receiver<Report>,
) -> io::Result<Option<Outcome>> {
    loop {
        for report in receiver.try_iter() {
            match report {
                Report::Quota(provider, id, quota) => app.set_quota(provider, &id, quota),
                Report::Native(provider, native) => app.set_native(provider, native),
            }
        }
        terminal.draw(|frame| view::draw(frame, app))?;
        if !event::poll(Duration::from_millis(200))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Ok(None);
        }
        let (result, exit) = match app.key(key.code) {
            Effect::Stay => continue,
            Effect::Quit => return Ok(None),
            Effect::Exit(outcome) => return Ok(Some(outcome)),
            Effect::Global {
                provider,
                target,
                exit,
            } => {
                let result = paths
                    .ensure_directories()
                    .and_then(|()| Accounts::new(paths, provider).select(target.selector()))
                    .map(|()| Outcome::Done {
                        summary: format!("{provider} global default is now {}", target.label()),
                        command: format!(
                            "halte use {provider} --global {}",
                            match &target {
                                Target::Native => "--native",
                                Target::Profile(account) => &account.email,
                            }
                        ),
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
                refresh(app, paths, sender)?;
                app.message = Some((Level::Good, summary));
            }
            Ok(_) => {}
            Err(error) => app.message = Some((Level::Warn, error.to_string())),
        }
    }
}
