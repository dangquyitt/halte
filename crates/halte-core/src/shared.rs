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
    fn link_paths(&self, data: &Path, history: &Path) -> io::Result<()> {
        let native = self.shared_home()?;
        if !native.try_exists()? {
            crate::storage::private_dir(&native)?;
        }
        let (dirs, files, tools): (&[&str], &[&str], &[&str]) = match self.provider {
            Provider::Codex => (
                &["sessions", "archived_sessions"],
                &["history.jsonl", "session_index.jsonl"],
                &["skills", "plugins", "rules", "agents", "hooks", "prompts"],
            ),
            Provider::Claude => (
                &["projects", "file-history", "plans"],
                &["history.jsonl"],
                &[
                    "skills",
                    "plugins",
                    "commands",
                    "agents",
                    "output-styles",
                    "rules",
                    "hooks",
                ],
            ),
        };
        for &name in dirs.iter().chain(files) {
            let target = history.join(name);
            if target.is_symlink() {
                return Err(io::Error::other(format!(
                    "unexpected history link {}",
                    target.display()
                )));
            }
            if dirs.contains(&name) {
                crate::paths::private_tree(&target)?;
            } else {
                use std::os::unix::fs::OpenOptionsExt;
                if !target.try_exists()? {
                    fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .mode(0o600)
                        .open(&target)?;
                }
                if !target.is_file() {
                    return Err(io::Error::other(format!(
                        "expected file {}",
                        target.display()
                    )));
                }
            }
            let local = data.join(name);
            if local.is_symlink() {
                if local.read_link()? == target {
                    continue;
                }
                fs::remove_file(&local)?;
            } else if local.try_exists()? {
                return Err(io::Error::other(format!(
                    "refusing to replace {}",
                    local.display()
                )));
            }
            std::os::unix::fs::symlink(target, local)?;
        }
        for &name in tools {
            let local = data.join(name);
            let target = native.join(name);
            if local.is_symlink() {
                continue;
            }
            if !target.try_exists()? {
                // Optional resources need not exist in the native home.
                if matches!(name, "agents" | "hooks" | "rules" | "prompts") {
                    continue;
                }
                crate::storage::private_dir(&target)?;
            }
            if !target.is_dir() {
                continue;
            }
            if !local.try_exists()? {
                std::os::unix::fs::symlink(target, local)?;
            } else if local.is_dir() {
                for child in fs::read_dir(target)? {
                    let child = child?;
                    let dest = local.join(child.file_name());
                    if !dest.is_symlink() && !dest.try_exists()? {
                        std::os::unix::fs::symlink(child.path(), dest)?;
                    }
                }
            }
        }
        crate::inherit::settings(self.provider, data, &native)
    }

    #[cfg(unix)]
    fn prepare_links(
        &self,
        profile: &crate::Profile,
        data: &Path,
        follow_default: bool,
        scan: bool,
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
        let group = self.group_for(profile)?;
        let history = if let Some(name) = &group {
            let groups = self.store.groups();
            crate::paths::private_tree(&groups)?;
            groups.join(name)
        } else {
            data.with_file_name("history")
        };
        crate::paths::private_tree(&history)?;
        self.link_paths(data, &history)?;
        if scan && group.is_some() && self.provider == Provider::Codex {
            self.share_codex_sessions(&history);
        }
        Ok(())
    }

    pub(crate) fn launch_data(
        &self,
        args: &[std::ffi::OsString],
        scan: bool,
    ) -> io::Result<PathBuf> {
        let mut profile = self
            .current()?
            .ok_or(crate::error::AccountError::NoSelection)?;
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
        if conversation && self.auto_enabled()? {
            profile = self.choose_available(profile)?;
        }
        self.prepare_profile(&profile, true, scan)
    }

    pub(crate) fn prepare_profile(
        &self,
        profile: &crate::Profile,
        follow_default: bool,
        scan: bool,
    ) -> io::Result<PathBuf> {
        let data = self.store.data_dir(profile)?;
        #[cfg(unix)]
        self.prepare_links(profile, &data, follow_default, scan)?;
        Ok(data)
    }
}
