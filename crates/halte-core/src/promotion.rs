//! Transfer a confirmed login to the provider's original home.
use crate::{Profile, accounts::Accounts, provider::Provider};
use std::io;

impl Accounts {
    /// Set both launch defaults. Returns false if the original CLI could not
    /// report its login and only the Halte selection was changed.
    ///
    /// # Errors
    ///
    /// Returns an error for a failed switch or an invalid profile.
    pub fn select(&self, selector: &str) -> io::Result<bool> {
        self.select_with_terminal(selector, None)
    }

    /// Select an account without letting provider subprocesses draw over the picker.
    ///
    /// # Errors
    ///
    /// Fails on the same conditions as [Self::select] or a browser sign-in timeout.
    pub fn select_in_picker(
        &self,
        selector: &str,
        mut cancelled: impl FnMut() -> bool,
    ) -> io::Result<bool> {
        self.select_with_terminal(selector, Some(&mut cancelled))
    }

    fn select_with_terminal(
        &self,
        selector: &str,
        cancelled: Option<&mut dyn FnMut() -> bool>,
    ) -> io::Result<bool> {
        let _lock = self.store.lock()?;
        let resolved = self.resolve(selector);
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if self.provider == Provider::Codex
            && let Ok(profile) = &resolved
            && let Some(old) = self.cached_system_login()
            && !old.eq_ignore_ascii_case(&profile.email)
            && let Some(pair) = codex::verified_pair(self, profile, &old)
        {
            codex::switch(self, profile, &old, Some(pair))?;
            self.remember_system_login(Some(&profile.email))?;
            return Ok(true);
        }
        let (native, candidate) = match &resolved {
            Ok(profile) => self.check_pair(|| self.check_candidate(profile)),
            Err(_) => (self.provider.native_email(), Ok(())),
        };
        if let Ok(Some(email)) = &native
            && email.eq_ignore_ascii_case(selector)
        {
            self.store.select_native()?;
            self.remember_system_login(Some(email))?;
            return Ok(true);
        }
        let profile = resolved?;
        self.store.data_dir(&profile)?;
        let Ok(native) = native else {
            self.store.select(&profile.id)?;
            return Ok(false);
        };
        if native
            .as_ref()
            .is_some_and(|email| email.eq_ignore_ascii_case(&profile.email))
        {
            self.store.select_native()?;
        } else {
            candidate?;
            match (self.provider, native) {
                (Provider::Codex, Some(old)) => codex::switch(self, &profile, &old, None)?,
                (Provider::Claude, _) => self.sign_in_claude(&profile, cancelled)?,
                (_, None) => codex::transfer(self, &profile)?,
            }
        }
        self.remember_system_login(Some(&profile.email))?;
        Ok(true)
    }

    // The two provider processes read separate homes. Always join before moving
    // files or rolling back, even when one of the probes fails.
    fn check_pair(
        &self,
        managed: impl FnOnce() -> io::Result<()> + Send,
    ) -> (io::Result<Option<String>>, io::Result<()>) {
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new().spawn_scoped(scope, managed);
            let native = self.provider.native_email();
            let checked = worker.and_then(|w| {
                w.join()
                    .map_err(|_| io::Error::other("account check panicked"))?
            });
            (native, checked)
        })
    }

    fn sign_in_claude(
        &self,
        profile: &Profile,
        cancelled: Option<&mut dyn FnMut() -> bool>,
    ) -> io::Result<()> {
        self.provider
            .login_local_claude(&profile.email, cancelled)?;
        if !self
            .provider
            .native_email()?
            .is_some_and(|e| e.eq_ignore_ascii_case(&profile.email))
        {
            return Err(io::Error::other(
                "Claude did not confirm the requested email. Check claude auth status",
            ));
        }
        self.store.select_native()
    }

    /// Activate the saved Codex default when the picker has detected a signed-out CLI.
    /// The profile must still be selected and the original CLI must still be empty.
    ///
    /// # Errors
    ///
    /// Returns an error if verification or the exclusive transfer fails.
    pub fn sync_codex_default(&self, expected_id: &str) -> io::Result<Option<String>> {
        if self.provider != Provider::Codex {
            return Ok(None);
        }
        let _lock = self.store.lock()?;
        let Some(profile) = self.current()?.filter(|p| p.id == expected_id) else {
            return Ok(None);
        };
        self.activate_codex(&profile)?;
        Ok(Some(profile.email))
    }

    pub(crate) fn activate_codex(&self, profile: &Profile) -> io::Result<()> {
        self.check_candidate(profile)?;
        self.install_login(profile)
    }

    pub(crate) fn check_candidate(&self, profile: &Profile) -> io::Result<()> {
        let data = self.store.data_dir(profile)?;
        if !self
            .provider
            .signed_in_email(&data)?
            .is_some_and(|e| e.eq_ignore_ascii_case(&profile.email))
        {
            return Err(io::Error::other("the replacement login changed or expired"));
        }
        if self.provider == Provider::Codex {
            codex::check_source(self, &data)?;
        }
        Ok(())
    }

    pub(crate) fn install_login(&self, profile: &Profile) -> io::Result<()> {
        if self.provider.native_email()?.is_some() {
            return Err(io::Error::other("the local CLI is already signed in"));
        }
        match self.provider {
            Provider::Codex => codex::transfer(self, profile)?,
            Provider::Claude => self.sign_in_claude(profile, None)?,
        }
        self.remember_system_login(Some(&profile.email))
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod codex {
    use super::*;
    use std::{
        ffi::CString,
        fs,
        os::unix::{ffi::OsStrExt, fs::MetadataExt},
        path::Path,
    };

    pub(super) fn check_source(accounts: &Accounts, data: &Path) -> io::Result<fs::Metadata> {
        let meta = data.join("auth.json").symlink_metadata()?;
        if !meta.is_file() || meta.nlink() != 1 || meta.mode() & 0o077 != 0 {
            return Err(io::Error::other(
                "expected a private Codex auth.json file with no other links",
            ));
        }
        let home = accounts.shared_home()?;
        if home.try_exists()? {
            let dir = home.symlink_metadata()?;
            if !dir.is_dir()
                || dir.uid() != meta.uid()
                || dir.mode() & 0o022 != 0
                || dir.dev() != meta.dev()
            {
                return Err(io::Error::other(
                    "Codex home must be a safe directory on the same filesystem",
                ));
            }
        }
        Ok(meta)
    }

    // A competing login must never be overwritten, including during rollback.
    fn move_exclusive(from: &Path, to: &Path) -> io::Result<()> {
        let from = CString::new(from.as_os_str().as_bytes())?;
        let to = CString::new(to.as_os_str().as_bytes())?;
        // SAFETY: both C strings remain live throughout this synchronous call.
        let result = unsafe {
            #[cfg(target_os = "macos")]
            {
                libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL)
            }
            #[cfg(target_os = "linux")]
            {
                libc::renameat2(
                    libc::AT_FDCWD,
                    from.as_ptr(),
                    libc::AT_FDCWD,
                    to.as_ptr(),
                    libc::RENAME_NOREPLACE,
                )
            }
        };
        if result == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    // A rename can change ctime but must preserve file identity, size and mtime.
    #[derive(PartialEq, Eq)]
    struct FileId(u64, u64, u64, i64, i64);

    impl FileId {
        fn of(m: &fs::Metadata) -> Self {
            Self(m.dev(), m.ino(), m.len(), m.mtime(), m.mtime_nsec())
        }
    }

    pub(super) struct Pair {
        native: FileId,
        managed: FileId,
    }

    fn stamp(home: &Path, email: &str) -> Option<(FileId, String)> {
        let auth = home.join("auth.json").symlink_metadata().ok()?;
        if !auth.is_file() || auth.nlink() != 1 || auth.mode() & 0o077 != 0 {
            return None;
        }
        let config = match home.join("config.toml").metadata() {
            Ok(m) => Some(version(&m)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(_) => return None,
        };
        Some((
            FileId::of(&auth),
            format!("{email} {} {config:?}", version(&auth)),
        ))
    }

    fn version(m: &fs::Metadata) -> String {
        format!(
            "{}:{}:{}:{}:{}:{}:{}",
            m.dev(),
            m.ino(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec()
        )
    }

    pub(super) fn verified_pair(accounts: &Accounts, profile: &Profile, old: &str) -> Option<Pair> {
        let data = accounts.store.data_dir(profile).ok()?;
        let (native, a) = stamp(&accounts.shared_home().ok()?, old)?;
        let (managed, b) = stamp(&data, &profile.email)?;
        if fs::read_to_string(accounts.options.with_extension("verified")).ok()? != a
            || fs::read_to_string(data.with_file_name(".verified")).ok()? != b
        {
            return None;
        }
        Some(Pair { native, managed })
    }

    pub(super) fn switch(
        accounts: &Accounts,
        profile: &Profile,
        old: &str,
        pair: Option<Pair>,
    ) -> io::Result<()> {
        let home = accounts.shared_home()?;
        let file = home.join("auth.json");
        let meta = file.symlink_metadata()?;
        if !meta.is_file() || meta.nlink() != 1 || meta.mode() & 0o077 != 0 {
            return Err(io::Error::other(
                "cannot safely move the current Codex login",
            ));
        }
        if accounts
            .list()?
            .iter()
            .any(|p| p.email.eq_ignore_ascii_case(old))
        {
            return Err(io::Error::other(
                "the current Codex login already has a separate profile",
            ));
        }
        let parked = accounts.store.reserve_codex(old)?;
        let data = accounts.store.data_dir(&parked)?;
        let saved = data.join("auth.json");
        move_exclusive(&file, &saved)?;
        if let Err(error) = transfer_checked(accounts, profile, Some(&parked), pair) {
            if move_exclusive(&saved, &file).is_err() {
                return Err(io::Error::other(
                    "Codex changed during the switch. The previous login remains in its Halte profile",
                ));
            }
            accounts.store.mark_promoted(&parked)?;
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn transfer(accounts: &Accounts, profile: &Profile) -> io::Result<()> {
        transfer_checked(accounts, profile, None, None)
    }

    fn transfer_checked(
        accounts: &Accounts,
        profile: &Profile,
        parked: Option<&Profile>,
        pair: Option<Pair>,
    ) -> io::Result<()> {
        let data = accounts.store.data_dir(profile)?;
        let home = accounts.shared_home()?;
        if !home.try_exists()? {
            crate::storage::private_dir(&home)?;
        }
        let meta = check_source(accounts, &data)?;
        let previous = accounts.current()?;
        let source = data.join("auth.json");
        let target = home.join("auth.json");
        move_exclusive(&source, &target)?;
        let same_file = || {
            target
                .symlink_metadata()
                .is_ok_and(|m| m.dev() == meta.dev() && m.ino() == meta.ino())
        };
        let verify = || -> io::Result<()> {
            let current = stamp(&home, &profile.email);
            let confirmed = if let Some(old) = parked {
                let data = accounts.store.data_dir(old)?;
                let saved = stamp(&data, &old.email);
                let confirmed = if let Some(pair) = pair {
                    if !current.as_ref().is_some_and(|(id, _)| *id == pair.managed)
                        || !saved.as_ref().is_some_and(|(id, _)| *id == pair.native)
                    {
                        return Err(io::Error::other("Codex login changed during the switch"));
                    }
                    true
                } else {
                    let (native, checked) = accounts.check_pair(|| {
                        if !accounts
                            .provider
                            .signed_in_email(&data)?
                            .is_some_and(|email| email.eq_ignore_ascii_case(&old.email))
                        {
                            return Err(io::Error::other(
                                "could not verify the previous Codex login",
                            ));
                        }
                        Ok(())
                    });
                    checked?;
                    native?.is_some_and(|e| e.eq_ignore_ascii_case(&profile.email))
                };
                if let Some((_, value)) = saved {
                    let _ = crate::storage::save(&data.with_file_name(".verified"), &value);
                }
                accounts.store.reactivate(old)?;
                confirmed
            } else {
                accounts
                    .provider
                    .native_email()?
                    .is_some_and(|e| e.eq_ignore_ascii_case(&profile.email))
            };
            if !confirmed || !same_file() {
                return Err(io::Error::other(
                    "Codex did not confirm the transferred file login",
                ));
            }
            accounts.store.select_native()?;
            accounts.store.mark_promoted(profile)?;
            if let Some((_, value)) = current {
                let _ = crate::storage::save(&accounts.options.with_extension("verified"), &value);
            }
            Ok(())
        };
        if let Err(error) = verify() {
            if !same_file() || move_exclusive(&target, &source).is_err() {
                return Err(io::Error::other(
                    "Codex login changed during transfer. Check codex login status before retrying",
                ));
            }
            if let Some(previous) = previous {
                accounts.store.select(&previous.id)?;
            }
            return Err(error);
        }
        Ok(())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod codex {
    use super::*;
    pub(super) fn check_source(_: &Accounts, _: &std::path::Path) -> io::Result<()> {
        Err(io::Error::other("Codex promotion requires macOS or Linux"))
    }
    pub(super) fn switch(
        accounts: &Accounts,
        profile: &Profile,
        _: &str,
        _: Option<()>,
    ) -> io::Result<()> {
        transfer(accounts, profile)
    }
    pub(super) fn transfer(accounts: &Accounts, _: &Profile) -> io::Result<()> {
        check_source(accounts, std::path::Path::new(""))
    }
}
