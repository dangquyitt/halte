//! Share a narrow set of workspace paths. Authentication stays with the provider.
use crate::{accounts::Accounts, provider::Provider, storage};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

impl Accounts {
    /// Link workspace paths to the default home. Disable to restore isolated paths.
    pub fn share(&self, enabled: bool) -> io::Result<()> {
        let _lock = self.store.lock()?;
        let marker = self.options.with_extension("shared");
        let root = self.shared_home()?;
        let profiles = self.list()?;
        if !enabled && !self.enabled("shared")? {
            return Ok(());
        }
        let mut changed = Vec::new();
        for p in &profiles {
            if let Err(error) = self
                .store
                .data_dir(p)
                .and_then(|data| self.links(&data, &root, enabled, &mut changed))
            {
                return undo(changed, error);
            }
        }
        if let Err(error) = storage::save(&marker, if enabled { "on" } else { "off" }) {
            return undo(changed, error);
        }
        Ok(())
    }

    fn shared_home(&self) -> io::Result<PathBuf> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or_else(|| io::Error::other("expected absolute HOME"))?;
        Ok(home.join(format!(".{}", self.provider)))
    }

    #[cfg(unix)]
    fn links(
        &self,
        data: &Path,
        root: &Path,
        enabled: bool,
        changes: &mut Vec<Change>,
    ) -> io::Result<()> {
        let (dirs, files): (&[&str], &[&str]) = match self.provider {
            Provider::Claude => (
                &[
                    "projects",
                    "skills",
                    "plugins",
                    "commands",
                    "agents",
                    "file-history",
                    "plans",
                    "output-styles",
                ],
                &["settings.json", "history.jsonl", "CLAUDE.md"],
            ),
            Provider::Codex => (
                &[
                    "sessions",
                    "archived_sessions",
                    "skills",
                    "plugins",
                    "rules",
                ],
                &[
                    "config.toml",
                    "history.jsonl",
                    "session_index.jsonl",
                    "AGENTS.md",
                ],
            ),
        };
        if enabled && !root.try_exists()? {
            storage::private_dir(root)?;
        }
        if enabled && !root.is_dir() {
            return Err(io::Error::other("invalid provider home"));
        }
        for &name in dirs.iter().chain(files) {
            let target = root.join(name);
            let local = data.join(name);
            let backup = data.with_file_name(format!("isolated-{name}"));
            let linked = local.read_link().is_ok_and(|p| p == target);
            if enabled {
                if dirs.contains(&name) && !target.try_exists()? {
                    storage::private_dir(&target)?;
                }
                if files.contains(&name) && !target.try_exists()? {
                    if matches!(
                        name,
                        "config.toml" | "settings.json" | "CLAUDE.md" | "AGENTS.md"
                    ) {
                        continue;
                    }
                    use std::os::unix::fs::OpenOptionsExt;
                    fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .mode(0o600)
                        .open(&target)?;
                }
                if (dirs.contains(&name) && !target.is_dir())
                    || (files.contains(&name) && !target.is_file())
                {
                    return Err(io::Error::other(format!(
                        "unexpected type for {}",
                        target.display()
                    )));
                }
            }
            if linked == enabled {
                if !enabled && backup.symlink_metadata().is_ok() {
                    return Err(io::Error::other(format!(
                        "shared link changed, inspect {}",
                        local.display()
                    )));
                }
                continue;
            }
            let change = Change {
                local,
                backup,
                target,
                enabled,
            };
            change.apply(enabled)?;
            changes.push(change);
        }
        Ok(())
    }

    #[cfg(not(unix))]
    fn links(&self, _: &Path, _: &Path, _: bool, _: &mut Vec<Change>) -> io::Result<()> {
        Err(io::Error::other("sharing requires Unix"))
    }

    pub(crate) fn launch_data(&self, args: &[std::ffi::OsString]) -> io::Result<Option<PathBuf>> {
        let Some(mut profile) = self.current()? else {
            return Ok(None);
        };
        // Never change identity underneath a management command (especially logout).
        let conversation = match args.first().and_then(|s| s.to_str()) {
            None => args.is_empty(),
            Some(first) => match self.provider {
                Provider::Codex => matches!(first, "resume" | "exec" | "fork"),
                Provider::Claude => matches!(
                    first,
                    "--resume" | "-r" | "--continue" | "-c" | "--print" | "-p"
                ),
            },
        };
        if conversation
            && std::env::var_os(self.provider.terminal_key()).is_none()
            && self.enabled("auto")?
        {
            profile = self.choose_available(profile)?;
        }
        let data = self.store.data_dir(&profile)?;
        if self.enabled("shared")? {
            // Concurrent terminals may both need to initialize shared links.
            // Bound the wait because login also holds this lock during browser auth.
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
            let _lock = loop {
                match self.store.lock() {
                    Err(e)
                        if e.kind() == io::ErrorKind::WouldBlock
                            && std::time::Instant::now() < deadline =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    result => break result?,
                }
            };
            if self.current()?.is_none_or(|p| p.id != profile.id) {
                return Err(io::Error::other("selection changed; retry the launch"));
            }
            if self.enabled("shared")? {
                let mut changes = Vec::new();
                if let Err(e) = self.links(&data, &self.shared_home()?, true, &mut changes) {
                    return undo(changes, e).map(|_| None);
                }
            }
        }
        Ok(Some(data))
    }

    pub(crate) fn enabled(&self, option: &str) -> io::Result<bool> {
        match fs::read_to_string(self.options.with_extension(option)) {
            Ok(value) => Ok(value == "on"),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(cfg!(unix) && option == "shared"),
            Err(e) => Err(e),
        }
    }
}

struct Change {
    local: PathBuf,
    backup: PathBuf,
    target: PathBuf,
    enabled: bool,
}
impl Change {
    #[cfg(unix)]
    fn apply(&self, enable: bool) -> io::Result<()> {
        use std::os::unix::fs::symlink;
        let Self {
            local,
            backup,
            target,
            ..
        } = self;
        if enable {
            if local.is_symlink() || backup.symlink_metadata().is_ok() {
                return Err(io::Error::other(format!(
                    "refusing to replace {}",
                    local.display()
                )));
            }
            let exists = local.try_exists()?;
            if exists {
                fs::rename(local, backup)?;
            }
            if let Err(e) = symlink(target, local) {
                if exists {
                    fs::rename(backup, local)?;
                }
                return Err(e);
            }
        } else {
            if local.read_link()? != *target {
                return Err(io::Error::other("unexpected shared link"));
            }
            let restore = backup.try_exists()?;
            fs::remove_file(local)?;
            if restore && let Err(e) = fs::rename(backup, local) {
                symlink(target, local)?;
                return Err(e);
            }
        }
        Ok(())
    }
}
fn undo(changes: Vec<Change>, error: io::Error) -> io::Result<()> {
    #[cfg(unix)]
    for change in changes.into_iter().rev() {
        change.apply(!change.enabled)?;
    }
    Err(error)
}
