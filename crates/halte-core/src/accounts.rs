//! Manage one provider's accounts and the selection shared across shells.

pub use crate::profile::Profile;
pub use crate::store::{ProfileState, list_profiles};

use crate::error::AccountError;
use crate::paths::AppPaths;
use crate::provider::Provider;
use crate::store::Store;
use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::time::Duration;

// A finished sign-in is worth waiting for. Removal can hold the lock while it asks.
const LOGIN_LOCK_WAIT: Duration = Duration::from_secs(30);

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
    /// Follow the saved selection from a `codex` or `claude` shim.
    Shim,
    /// Select a managed profile by ID or email.
    Account(&'a str),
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

    /// Query the selected profile through its CLI. An absent selection returns `None`.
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

    /// Read the local selection. An absent selection returns `None`.
    ///
    /// # Errors
    ///
    /// The selection is unreadable or points to an unavailable profile.
    pub fn current(&self) -> io::Result<Option<Profile>> {
        self.store.current()
    }

    /// Start the official login flow and save a new managed profile.
    ///
    /// A successful login selects the new profile as default. A new profile for an email
    /// that was signed out before joins the history group it last used.
    ///
    /// # Errors
    ///
    /// The store is busy, authentication failed, the email already exists or saving failed.
    pub fn login(&self, method: SignIn) -> io::Result<Profile> {
        self.login_and_select(method, &[])
    }

    /// Return the new profile with the provider lock, so that it can be selected.
    fn register_login(
        &self,
        method: SignIn,
        claude_options: &[OsString],
    ) -> io::Result<(Profile, Option<File>)> {
        let mut lock = None;
        let profile = self.store.create(|path| {
            let email = self.provider.login(path, method, claude_options)?;
            // Launches need this lock, so take it only after the browser step.
            lock = Some(self.store.lock_within(LOGIN_LOCK_WAIT)?);
            let existing = self.list()?;
            if existing
                .iter()
                .any(|p| p.email.eq_ignore_ascii_case(&email))
            {
                return Err(AccountError::Duplicate.into());
            }
            if let Some(group) = self.earlier_group(&email)? {
                crate::storage::save(&path.with_file_name("history-group"), &group)?;
            }
            Ok(email)
        })?;
        Ok((profile, lock))
    }

    /// Return the history group of the last signed-out profile with this email, so that
    /// signing in again keeps resuming the same conversations.
    fn earlier_group(&self, email: &str) -> io::Result<Option<String>> {
        let mut latest = None;
        for (profile, group) in self.profiles_with_groups(ProfileState::SignedOut)? {
            let Some(group) = group else { continue };
            if !profile.email.eq_ignore_ascii_case(email) {
                continue;
            }
            let marker = self.store.root().join(&profile.id).join(".signed-out");
            let signed_out = std::fs::metadata(marker)?.modified()?;
            if latest.as_ref().is_none_or(|(time, _)| signed_out > *time) {
                latest = Some((signed_out, group));
            }
        }
        Ok(latest.map(|(_, group)| group))
    }

    /// Run a subscription login in a new home and select it after identity checks.
    ///
    /// # Errors
    ///
    /// Authentication failed, the account already exists or storage is unavailable.
    pub fn login_and_select(
        &self,
        method: SignIn,
        claude_options: &[OsString],
    ) -> io::Result<Profile> {
        let _login = self.store.lock_login()?;
        #[cfg(unix)]
        let hold = crate::interrupt::hold()?;
        let registered = self.register_login(method, claude_options);
        #[cfg(unix)]
        let registered = registered.map_err(|error| {
            if hold.received() {
                io::Error::new(io::ErrorKind::Interrupted, "sign-in interrupted")
            } else {
                error
            }
        });
        let (mut profile, _lock) = registered?;
        if !profile.is_default {
            self.store.select(&profile.id)?;
            profile.is_default = true;
        }
        Ok(profile)
    }

    /// Save a managed default locally.
    ///
    /// # Errors
    ///
    /// The profile is unavailable, ambiguous or the selection cannot be saved.
    pub fn select(&self, selector: &str) -> io::Result<()> {
        let _lock = self.store.lock()?;
        let profile = self.resolve(selector)?;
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

    /// Run the provider with its saved selection or a one-off override.
    /// On Unix, success replaces this process with the provider via `exec`.
    /// Automatic switching can save a new default for default and shim launches.
    /// Explicit selections leave the saved default unchanged.
    ///
    /// # Errors
    ///
    /// The selection is invalid, profile data is missing or the CLI cannot start.
    pub fn launch(&self, target: Launch<'_>, args: &[OsString]) -> io::Result<()> {
        self.launch_picking(target, args, |_, _| Ok(None))
    }

    /// Run the provider like [`Accounts::launch`] and resume across a history group.
    ///
    /// In a group, `claude --resume` and `--continue` continue sessions other
    /// members started without asking. `codex resume --last` resumes the group's
    /// latest session in this directory, and a bare `codex resume` calls `pick`
    /// with the group's sessions and whether they span every directory. `pick`
    /// returns the chosen session ID, or None to cancel without launching.
    ///
    /// # Errors
    ///
    /// The selection is invalid, profile data is missing, the picker failed or the
    /// CLI cannot start.
    pub fn launch_picking(
        &self,
        target: Launch<'_>,
        args: &[OsString],
        pick: impl FnOnce(&[crate::resume::Session], bool) -> io::Result<Option<String>>,
    ) -> io::Result<()> {
        // Package updates must work even when the selected profile is unavailable.
        if matches!(args.first().and_then(|s| s.to_str()), Some("update"))
            || (self.provider == Provider::Claude && args.first().is_some_and(|s| s == "upgrade"))
        {
            return self.provider.launch(None, args, &[]);
        }
        let prepared = match target {
            Launch::Default | Launch::Shim => self.launch_data(args)?,
            Launch::Account(selector) => {
                let profile = self.resolve(selector)?;
                self.prepare_profile(&profile, false)?
            }
        };
        let Some(group) = &prepared.group else {
            return self.provider.launch(Some(&prepared.data), args, &[]);
        };
        match self.provider {
            Provider::Claude => self.provider.launch(
                Some(&prepared.data),
                &crate::resume::claude_args(args),
                &[crate::resume::CLAUDE_ACCOUNT_DIALOG],
            ),
            Provider::Codex => {
                match crate::resume::codex_args(&prepared.data, group, args, pick)? {
                    Some(args) => self.provider.launch(Some(&prepared.data), &args, &[]),
                    None => Ok(()),
                }
            }
        }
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
        self.provider.logout(&data)?;
        self.store.mark_signed_out(&profile)?;
        self.replace_default(profile.is_default)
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
        assert!(accounts.replace_default(true)?.is_none());
        let b = accounts.store.create(|_| Ok("b@example.com".into()))?;
        assert!(b.is_default);
        let a = accounts.store.create(|_| Ok("a@example.com".into()))?;
        assert!(accounts.replace_default(false)?.is_none());
        assert_eq!(accounts.current()?.unwrap().id, b.id);
        assert_eq!(accounts.replace_default(true)?.unwrap().id, a.id);
        assert_eq!(accounts.current()?.unwrap().id, a.id);
        std::fs::remove_dir_all(root)
    }
}
