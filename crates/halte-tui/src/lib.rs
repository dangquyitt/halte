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
use ratatui::crossterm::event::{self, Event, KeyCode, KeyModifiers};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

enum Report {
    Quota(Provider, Account, Quota),
    Native(Provider, Native),
}

pub struct Resume {
    pub provider: Provider,
    pub id: String,
    pub message: String,
}

pub fn run(screen: Screen, resume: Option<Resume>) -> io::Result<Option<Outcome>> {
    let paths = AppPaths::discover()?;
    paths.ensure_directories()?;
    let snapshots = overview(&paths)?;
    let mut app = App::new(screen, sections(&paths, &snapshots, &[]));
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

fn sections(paths: &AppPaths, snapshots: &[Overview], previous: &[Section]) -> Vec<Section> {
    snapshots
        .iter()
        .map(|snapshot| {
            let old = previous.iter().find(|s| s.provider == snapshot.provider);
            Section {
                provider: snapshot.provider,
                active: snapshot.active.iter().map(account).collect(),
                retained: snapshot.retained.iter().map(account).collect(),
                effective: snapshot.effective.clone(),
                auto: snapshot.auto,
                quota: Quota::Loading,
                cached: None,
                preview: None,
                native: old.map(|s| s.native.clone()).unwrap_or_else(|| {
                    Accounts::new(paths, snapshot.provider)
                        .cached_system_login()
                        .map_or(Native::Loading, Native::Cached)
                }),
            }
        })
        .collect()
}

const DEBOUNCE: Duration = Duration::from_millis(400);
const COOLDOWN: Duration = Duration::from_secs(5);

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

    fn update(&mut self, app: &mut App, paths: &AppPaths, sender: &Sender<Report>) {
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
                section.preview = preview;
                section.quota = Quota::Loading;
                section.cached = None;
                let Some(account) = &section.preview else {
                    continue;
                };
                section.cached = Accounts::new(paths, provider)
                    .cached_quota_for(account.profile_id())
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
                    self.pending.push((provider, now));
                }
            }
            let Some(index) = self
                .pending
                .iter()
                .position(|(p, time)| *p == provider && now.duration_since(*time) >= DEBOUNCE)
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
            let sender = sender.clone();
            std::thread::spawn(move || {
                let quota = match AppPaths::discover()
                    .and_then(|p| Accounts::new(&p, provider).quota_for(account.profile_id()))
                {
                    Ok(windows) => Quota::Ready(usage(windows)),
                    Err(error) => Quota::Failed(error.to_string()),
                };
                let _ = sender.send(Report::Quota(provider, account, quota));
            });
        }
    }
}

fn fetch_native(app: &App, sender: &Sender<Report>, checking: &mut Vec<Provider>) {
    for section in app.visible() {
        if checking.contains(&section.provider) {
            continue;
        }
        checking.push(section.provider);
        let (provider, sender) = (section.provider, sender.clone());
        std::thread::spawn(move || {
            let lookup =
                AppPaths::discover().and_then(|p| Accounts::new(&p, provider).system_login());
            let native = match lookup {
                Ok(Some(email)) => Native::Email(email),
                Ok(None) => Native::SignedOut,
                Err(_) => Native::Unknown,
            };
            let _ = sender.send(Report::Native(provider, native));
        });
    }
}

fn refresh(app: &mut App, paths: &AppPaths) -> io::Result<()> {
    let snapshots = overview(paths)?;
    let updated = sections(paths, &snapshots, &app.sections);
    app.replace_sections(updated);
    Ok(())
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stderr>>,
    app: &mut App,
    paths: &AppPaths,
    sender: &Sender<Report>,
    receiver: &Receiver<Report>,
) -> io::Result<Option<Outcome>> {
    let mut checking = vec![];
    let mut obsolete = Vec::new();
    fetch_native(app, sender, &mut checking);
    let mut previews = Previews::default();
    let mut last_refresh = None::<Instant>;
    loop {
        let mut resumed = None;
        for report in receiver.try_iter() {
            match report {
                Report::Quota(provider, id, quota) => previews.complete(app, provider, id, quota),
                Report::Native(provider, native) => {
                    checking.retain(|p| *p != provider);
                    if let Some(i) = obsolete.iter().position(|p| *p == provider) {
                        obsolete.swap_remove(i);
                        continue;
                    }
                    app.set_native(provider, native);
                    if app.screen == Screen::Home
                        && provider == Provider::Codex
                        && let Some(section) = app.section(provider)
                        && section.native == Native::SignedOut
                        && let Some(id) = section.effective.as_deref()
                    {
                        // Complete the transfer on the event thread so quitting cannot
                        // terminate a background worker halfway through a move.
                        match Accounts::new(paths, provider).sync_codex_default(id) {
                            Ok(Some(email)) => {
                                app.set_native(provider, Native::Email(email));
                                refresh(app, paths)?;
                                app.message =
                                    Some((Level::Good, "Codex login synchronized".into()));
                            }
                            Ok(None) => refresh(app, paths)?,
                            Err(error) => {
                                app.message =
                                    Some((Level::Warn, format!("Codex sync failed: {error}")))
                            }
                        }
                    }
                    if let Some(effect) = app.resume_verified(provider) {
                        resumed = Some(effect);
                    }
                }
            }
        }
        let effect = if let Some(effect) = resumed {
            effect
        } else {
            previews.update(app, paths, sender);
            let area = terminal.draw(|frame| view::draw(frame, app))?.area;
            let poll_ms = if checking.is_empty() { 200 } else { 32 };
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
            Effect::Refresh => {
                if last_refresh.is_some_and(|t| t.elapsed() < COOLDOWN) {
                    app.message = Some((
                        Level::Info,
                        "please wait a few seconds before refreshing".into(),
                    ));
                } else {
                    last_refresh = Some(Instant::now());
                    refresh(app, paths)?;
                    fetch_native(app, sender, &mut checking);
                    app.message = Some((Level::Info, "accounts refreshed".into()));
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
                if let Target::Profile(account) = target {
                    let progress = match provider {
                        Provider::Codex => "Switching Codex account…",
                        Provider::Claude => "Claude · Esc cancel · finish sign-in in your browser",
                    };
                    app.message = Some((Level::Info, progress.into()));
                    terminal.draw(|frame| view::draw(frame, app))?;
                    let synced = match Accounts::new(paths, provider).select_in_picker(&account.id, || {
                        event::poll(Duration::ZERO).unwrap_or(false) &&
                            matches!(event::read(), Ok(Event::Key(key)) if key.code==KeyCode::Esc ||
                            (key.modifiers==KeyModifiers::CONTROL && key.code==KeyCode::Char('c')))
                    })
                    {
                        Ok(synced) => synced,
                        Err(e) => {
                            app.message = Some((Level::Warn, format!("Switch failed · {e}")));
                            continue;
                        }
                    };
                    let (level, summary) = if synced {
                        (
                            Level::Good,
                            format!("{provider} now uses {}", account.email),
                        )
                    } else {
                        (
                            Level::Warn,
                            format!("local CLI unavailable · Halte now uses {}", account.email),
                        )
                    };
                    if exit {
                        return Ok(Some(Outcome::Done {
                            summary,
                            command: format!("halte use {provider} {}", account.email),
                        }));
                    }
                    if synced {
                        if checking.contains(&provider) && !obsolete.contains(&provider) {
                            obsolete.push(provider);
                        }
                        app.set_native(provider, Native::Email(account.email));
                    }
                    refresh(app, paths)?;
                    if synced {
                        app.focus_native(provider);
                    } else {
                        app.focus_account(provider, &account.id);
                    }
                    app.message = Some((level, summary));
                    continue;
                }
                let result =
                    Accounts::new(paths, provider)
                        .select_native()
                        .map(|()| Outcome::Done {
                            summary: format!("{provider} default is now {}", target.label()),
                            command: format!("halte use {provider} --native"),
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
                refresh(app, paths)?;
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
    fn cached_login_is_selectable_before_provider_responds() -> io::Result<()> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("picker-cache-{}", std::process::id()));
        let paths = AppPaths {
            config: root.join("config"),
            data: root.join("data"),
            state: root.join("state"),
            cache: root.join("cache"),
        };
        paths.ensure_directories()?;
        std::fs::write(paths.active().join("codex.system"), "test@example.com")?;
        let mut app = App::new(Screen::Home, sections(&paths, &overview(&paths)?, &[]));
        std::fs::remove_dir_all(root)?;
        assert_eq!(app.selected().unwrap().item, app::Item::Native);
        assert_eq!(
            app.sections[0].native_account().unwrap().email,
            "test@example.com"
        );
        let enter = event::KeyEvent::from(KeyCode::Enter);
        assert_eq!(app.handle_key(enter)?, Effect::Stay);
        app.set_native(Provider::Codex, Native::Email("changed@example.com".into()));
        assert_eq!(app.resume_verified(Provider::Codex), None);
        assert!(matches!(app.message, Some((Level::Warn, _))));
        Ok(())
    }
}
