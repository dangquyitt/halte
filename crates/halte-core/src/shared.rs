//! Share a narrow set of workspace paths. Authentication stays with the provider.
use crate::{accounts::Accounts, provider::Provider};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

impl Accounts {
    #[cfg(unix)]
    pub(crate) fn shared_home(&self) -> io::Result<PathBuf> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or_else(|| io::Error::other("expected absolute HOME"))?;
        Ok(home.join(format!(".{}", self.provider)))
    }

    #[cfg(unix)]
    fn link_native(&self, data: &Path, root: &Path, changes: &mut Vec<Link>) -> io::Result<()> {
        use crate::storage;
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
        if !root.try_exists()? {
            storage::private_dir(root)?;
        }
        if !root.is_dir() {
            return Err(io::Error::other("invalid provider home"));
        }
        for &name in dirs.iter().chain(files) {
            let target = root.join(name);
            let local = data.join(name);
            if local.read_link().is_ok_and(|p| p == target) {
                continue;
            }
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
            let link = Link {
                backup: data.with_file_name(format!("isolated-{name}")),
                local,
                target,
            };
            link.create()?;
            changes.push(link);
        }
        Ok(())
    }

    #[cfg(unix)]
    fn share_native(
        &self,
        profile: &crate::Profile,
        data: &Path,
        follow_default: bool,
    ) -> io::Result<()> {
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
        // Revalidate under the lock in case a launch raced removal or logout.
        let valid = if follow_default {
            self.current()?.is_some_and(|p| p.id == profile.id)
        } else {
            self.list()?.iter().any(|p| p.id == profile.id)
        };
        if !valid {
            return Err(io::Error::other("selection changed; retry the launch"));
        }
        let mut links = Vec::new();
        let linked = self
            .shared_home()
            .and_then(|root| self.link_native(data, &root, &mut links));
        if let Err(error) = linked {
            for link in links.into_iter().rev() {
                link.remove()?;
            }
            return Err(error);
        }
        Ok(())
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
        if conversation && self.enabled("auto")? {
            profile = self.choose_available(profile)?;
        }
        self.prepare_profile(&profile, true).map(Some)
    }

    pub(crate) fn prepare_profile(
        &self,
        profile: &crate::Profile,
        follow_default: bool,
    ) -> io::Result<PathBuf> {
        let data = self.store.data_dir(profile)?;
        #[cfg(unix)]
        self.share_native(profile, &data, follow_default)?;
        Ok(data)
    }

    pub(crate) fn enabled(&self, option: &str) -> io::Result<bool> {
        match fs::read_to_string(self.options.with_extension(option)) {
            Ok(value) => Ok(value == "on"),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
}

#[cfg(unix)]
struct Link {
    local: PathBuf,
    backup: PathBuf,
    target: PathBuf,
}

#[cfg(unix)]
impl Link {
    fn create(&self) -> io::Result<()> {
        use std::os::unix::fs::symlink;
        let Self {
            local,
            backup,
            target,
        } = self;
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
        Ok(())
    }

    fn remove(&self) -> io::Result<()> {
        fs::remove_file(&self.local)?;
        if self.backup.try_exists()? {
            fs::rename(&self.backup, &self.local)?;
        }
        Ok(())
    }
}
