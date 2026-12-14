//! Manage one provider's accounts and the selection shared across shells.

pub use crate::profile::Profile;
pub use crate::store::{ProfileState, list_profiles};

use crate::error::AccountError;
use crate::paths::AppPaths;
use crate::provider::Provider;
use crate::store::Store;
use std::ffi::OsString;
use std::io;

/// Result of comparing the provider CLI identity with a stored profile.
#[derive(Debug, PartialEq, Eq)]
pub enum LoginStatus {
    /// The reported email matches the selected profile.
    SignedIn,
    /// The provider reported no signed-in account.
    SignedOut,
    /// The provider reported a different email.
    Mismatch,
}

/// Account selection for one invocation.
pub enum Launch<'a> {
    /// Follow the saved selection and automatic switching policy.
    Default,
    /// Follow the saved selection without rewriting existing Codex transcripts.
    Shim,
    /// Select a managed profile by ID or email.
    Account(&'a str),
    /// Inherit the original environment.
    Native,
}

/// How a provider sign-in completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignIn {
    /// Open a browser on this computer and return through a local callback.
    Browser,
    /// Print a link that another person or device opens. Codex finishes on its own
    /// once they enter the code it prints; Claude Code waits for the code its last
    /// page shows.
    Link,
}

impl SignIn {
    /// Choose [`SignIn::Link`] inside an SSH session, where a browser callback cannot
    /// reach this computer, and [`SignIn::Browser`] otherwise.
    pub fn for_environment() -> Self {
        let remote = ["SSH_CONNECTION", "SSH_TTY"]
            .iter()
            .any(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty()));
        if remote { Self::Link } else { Self::Browser }
    }
}

/// Account operations scoped to a single provider.
pub struct Accounts {
    pub(crate) provider: Provider,
    pub(crate) store: Store,
    pub(crate) cache: std::path::PathBuf,
    pub(crate) settings: std::path::PathBuf,
    pub(crate) options: std::path::PathBuf,
}

impl Accounts {
    /// Bind account operations to one provider without accessing the filesystem.
    pub fn new(paths: &AppPaths, provider: Provider) -> Self {
        Self {
            provider,
            store: Store::new(paths, provider),
            cache: paths.cache.join(provider.as_str()),
            settings: paths.config.join("config.toml"),
            options: paths.active().join(provider.as_str()),
        }
    }

    /// Return active local profiles in the order defined by [`list_profiles`].
    ///
    /// # Errors
    ///
    /// The profile directory, selection or account metadata could not be read.
    pub fn list(&self) -> io::Result<Vec<Profile>> {
        self.store.list(ProfileState::Active)
    }

    /// Check the selection and active profile directories without starting a provider.
    ///
    /// # Errors
    ///
    /// The selection is invalid or an active profile has inaccessible data.
    pub fn check_storage(&self) -> io::Result<()> {
        self.current()?;
        for profile in self.list()? {
            self.store.data_dir(&profile)?;
        }
        Ok(())
    }

    /// List profiles retained after logout, excluding active profiles.
    ///
    /// # Errors
    ///
    /// The store or retained metadata could not be read.
    pub fn signed_out(&self) -> io::Result<Vec<Profile>> {
        self.store.list(ProfileState::SignedOut)
    }

    /// Query the selected profile through its CLI. Native mode returns `None`.
    ///
    /// A matching email does not establish whether a remote API will accept a token.
    ///
    /// # Errors
    ///
    /// The selection is invalid or the CLI failed to report an identity or sign-out.
    pub fn status(&self) -> io::Result<Option<(Profile, LoginStatus)>> {
        let Some(profile) = self.current()? else {
            return Ok(None);
        };
        let data = self.store.data_dir(&profile)?;
        let status = match self.provider.signed_in_email(&data)? {
            None => LoginStatus::SignedOut,
            Some(email) if email.eq_ignore_ascii_case(&profile.email) => LoginStatus::SignedIn,
            Some(_) => LoginStatus::Mismatch,
        };
        Ok(Some((profile, status)))
    }

    /// Read the local selection. Native mode and an absent selection return `None`.
    ///
    /// # Errors
    ///
    /// The selection is unreadable or points to an unavailable profile.
    pub fn current(&self) -> io::Result<Option<Profile>> {
        self.store.current()
    }

    /// Start the official login flow and save a new managed profile.
    ///
    /// The first login becomes the default unless native mode was selected explicitly.
    ///
    /// # Errors
    ///
    /// The store is busy, authentication failed, the email already exists or saving failed.
    pub fn login(&self, method: SignIn) -> io::Result<Profile> {
        let _lock = self.store.lock()?;
        self.register_login(method, &[])
    }

    fn register_login(&self, method: SignIn, claude_options: &[OsString]) -> io::Result<Profile> {
        // Two concurrent logins could otherwise pass the duplicate check
        // before either one publishes its metadata.
        self.store.create(|path| {
            let email = self.provider.login(path, method, claude_options)?;
            let existing = self.list()?;
            if existing
                .iter()
                .any(|p| p.email.eq_ignore_ascii_case(&email))
            {
                return Err(AccountError::Duplicate.into());
            }
            if self
                .provider
                .native_email()
                .ok()
                .flatten()
                .is_some_and(|native| native.eq_ignore_ascii_case(&email))
            {
                return Err(AccountError::SystemLogin.into());
            }
            Ok(email)
        })
    }

    /// Run a subscription login in a new home and select it after identity checks.
    ///
    /// # Errors
    ///
    /// Authentication failed, the account already exists or storage is unavailable.
    pub fn login_and_select(&self, method: SignIn, claude_options: &[OsString]) -> io::Result<()> {
        let _lock = self.store.lock()?;
        let profile = self.register_login(method, claude_options)?;
        if !profile.is_default {
            self.store.select(&profile.id)?;
        }
        Ok(())
    }

    /// Save a managed default locally or verify a system email before selecting it.
    ///
    /// # Errors
    ///
    /// The profile is unavailable, ambiguous or the selection cannot be saved.
    pub fn select(&self, selector: &str) -> io::Result<()> {
        let _lock = self.store.lock()?;
        let profile = match self.resolve(selector) {
            Err(e)
                if e.get_ref().and_then(|e| e.downcast_ref::<AccountError>())
                    == Some(&AccountError::Unknown)
                    && crate::profile::valid_email(selector) =>
            {
                if self
                    .system_login()
                    .ok()
                    .flatten()
                    .is_some_and(|email| email.eq_ignore_ascii_case(selector))
                {
                    return self.store.select_native();
                }
                return Err(e);
            }
            result => result?,
        };
        self.store.data_dir(&profile)?;
        self.store.select(&profile.id)
    }

    pub(crate) fn resolve(&self, selector: &str) -> io::Result<Profile> {
        self.resolve_in(selector, ProfileState::Active)
    }

    fn resolve_in(&self, selector: &str, state: ProfileState) -> io::Result<Profile> {
        let mut matches = self
            .store
            .list(state)?
            .into_iter()
            .filter(|p| p.email == selector || p.id == selector);
        let profile = matches.next().ok_or(AccountError::Unknown)?;
        if matches.next().is_some() {
            return Err(AccountError::Ambiguous.into());
        }
        Ok(profile)
    }

    /// Use the original provider environment for future launches.
    ///
    /// # Errors
    ///
    /// The selection is locked or cannot be written.
    pub fn select_native(&self) -> io::Result<()> {
        let _lock = self.store.lock()?;
        self.store.select_native()
    }

    /// Run the provider with its saved selection or a one-off override.
    /// On Unix, success replaces this process with the provider via `exec`.
    /// Automatic switching can save a new default for default and shim launches.
    /// Explicit selections leave the saved default unchanged.
    ///
    /// # Errors
    ///
    /// The selection is invalid, profile data is missing or the CLI cannot start.
    pub fn launch(&self, target: Launch<'_>, args: &[OsString]) -> io::Result<()> {
        // Package updates must work even when the selected profile is unavailable.
        if matches!(args.first().and_then(|s| s.to_str()), Some("update"))
            || (self.provider == Provider::Claude && args.first().is_some_and(|s| s == "upgrade"))
        {
            return self.provider.launch(None, args);
        }
        let data = match target {
            Launch::Default | Launch::Shim => self.launch_data(args)?,
            Launch::Native => None,
            Launch::Account(selector) => {
                let profile = self.resolve(selector)?;
                Some(self.prepare_profile(&profile, false)?)
            }
        };
        #[cfg(unix)]
        if self.provider == Provider::Codex && !matches!(target, Launch::Shim) {
            self.share_codex_sessions();
        }
        self.provider.launch(data.as_deref(), args)
    }

    /// Permanently delete a local profile, including its settings and history.
    ///
    /// The confirmation callback receives the resolved profile under the provider
    /// lock. Return an error to cancel. Avoid calling mutating methods from the
    /// callback. Removal does not invoke provider logout.
    ///
    /// Returns the replacement profile if a new default was selected.
    ///
    /// # Errors
    ///
    /// Resolution, confirmation, deletion or the subsequent selection update failed.
    pub fn remove(
        &self,
        selector: &str,
        state: ProfileState,
        confirm: impl FnOnce(&Profile) -> io::Result<()>,
    ) -> io::Result<Option<Profile>> {
        let _lock = self.store.lock()?;
        let profile = self.resolve_in(selector, state)?;
        // Keep the lock through confirmation so another writer cannot change
        // which profile the user is about to delete.
        confirm(&profile)?;
        self.clear_snapshot(&profile.id)?;
        self.store.remove(&profile)?;
        self.replace_default(profile.is_default)
    }

    /// Sign out a profile by email or ID, or the selected profile for `None`. Keep local history.
    ///
    /// # Errors
    ///
    /// The profile cannot be resolved, logout fails or local state cannot be updated.
    pub fn logout(&self, selector: Option<&str>) -> io::Result<()> {
        self.logout_with_replacement(selector).map(|_| ())
    }

    /// Sign out as in [`Self::logout`] and return the new default if one was selected.
    ///
    /// When the selected profile is the last active one, the selection is cleared.
    ///
    /// # Errors
    ///
    /// The same operations can fail as in [`Self::logout`].
    pub fn logout_with_replacement(&self, selector: Option<&str>) -> io::Result<Option<Profile>> {
        let _lock = self.store.lock()?;
        let profile = match selector {
            Some(value) => self.resolve(value)?,
            None => self.current()?.ok_or(AccountError::NoSelection)?,
        };
        let data = self.store.data_dir(&profile)?;
        self.provider.logout(Some(&data))?;
        self.store.mark_signed_out(&profile)?;
        self.replace_default(profile.is_default)
    }

    /// Sign out the original CLI only if it still reports the confirmed email.
    /// Recheck the proposed Halte default under the lock.
    ///
    /// # Errors
    ///
    /// The identity changed, logout failed or the selection could not be updated.
    pub fn logout_native(&self, expected: &str, confirmed: Option<(&str, &str)>) -> io::Result<()> {
        let _lock = self.store.lock()?;
        let candidate = self
            .list()?
            .into_iter()
            .filter(|p| !p.email.eq_ignore_ascii_case(expected))
            .min_by_key(|p| !p.is_default);
        if candidate
            .as_ref()
            .map(|p| (p.id.as_str(), p.email.as_str()))
            != confirmed
        {
            return Err(io::Error::other(
                "replacement changed, refresh the account list",
            ));
        }
        if !self
            .provider
            .native_email()?
            .is_some_and(|email| email.eq_ignore_ascii_case(expected))
        {
            return Err(io::Error::other(
                "login changed, refresh accounts before signing out",
            ));
        }
        self.provider.logout(None)?;
        self.remember_system_login(None)?;
        if let Some(profile) = candidate {
            self.store.select(&profile.id)?;
        }
        Ok(())
    }

    fn replace_default(&self, was_default: bool) -> io::Result<Option<Profile>> {
        if !was_default {
            return Ok(None);
        }
        if let Some(mut next) = self.list()?.into_iter().next() {
            self.store.select(&next.id)?;
            next.is_default = true;
            return Ok(Some(next));
        }
        match self.store.clear_selection() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            result => result.map(|_| None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_only_replaces_the_departing_default() -> io::Result<()> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("fallback-{}", std::process::id()));
        let paths = AppPaths {
            config: root.join("config"),
            data: root.join("data"),
            state: root.join("state"),
            cache: root.join("cache"),
        };
        paths.ensure_directories()?;
        let accounts = Accounts::new(&paths, Provider::Codex);
        accounts.select_native()?;
        assert!(accounts.replace_default(true)?.is_none());
        let b = accounts.store.create(|_| Ok("b@example.com".into()))?;
        assert!(b.is_default);
        let a = accounts.store.create(|_| Ok("a@example.com".into()))?;
        assert!(accounts.replace_default(false)?.is_none());
        assert_eq!(accounts.current()?.unwrap().id, b.id);
        accounts.select_native()?;
        assert_eq!(accounts.replace_default(true)?.unwrap().id, a.id);
        assert_eq!(accounts.current()?.unwrap().id, a.id);
        std::fs::remove_dir_all(root)
    }
}
