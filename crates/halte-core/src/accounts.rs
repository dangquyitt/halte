//! Manage one provider's accounts and the selection shared across shells.

pub use crate::profile::Profile;
pub use crate::store::{ProfileState, list_profiles};

use crate::error::AccountError;
use crate::paths::AppPaths;
use crate::provider::Provider;
use crate::store::{self, Store};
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

/// Account operations scoped to a single provider.
pub struct Accounts {
    pub(crate) provider: Provider,
    pub(crate) store: Store,
    pub(crate) options: std::path::PathBuf,
}

impl Accounts {
    /// Bind account operations to one provider without accessing the filesystem.
    pub fn new(paths: &AppPaths, provider: Provider) -> Self {
        Self {
            provider,
            store: Store::new(paths, provider),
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
        match std::env::var(self.provider.terminal_key()) {
            Err(std::env::VarError::NotPresent) => self.store.current(),
            Ok(id) if id == store::NATIVE => Ok(None),
            Ok(id) => self
                .list()?
                .into_iter()
                .find(|p| p.id == id)
                .map(Some)
                .ok_or_else(|| AccountError::Unavailable.into()),
            Err(_) => Err(AccountError::Unavailable.into()),
        }
    }

    /// Resolve a terminal selection without writing the global default.
    ///
    /// # Errors
    ///
    /// The selector is ambiguous, unknown or missing its data directory.
    pub fn terminal_id(&self, selector: &str) -> io::Result<String> {
        let profile = self.resolve(selector)?;
        self.store.data_dir(&profile)?;
        Ok(profile.id)
    }

    /// Start the official login flow and save a new managed profile.
    ///
    /// The first login becomes the default unless native mode was selected explicitly.
    ///
    /// # Errors
    ///
    /// The store is busy, authentication failed, the email already exists or saving failed.
    pub fn login(&self) -> io::Result<Profile> {
        // Two concurrent logins could otherwise pass the duplicate check
        // before either one publishes its metadata.
        let _lock = self.store.lock()?;
        self.store.create(|path| {
            let email = self.provider.login(path)?;
            if self
                .list()?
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

    fn resolve(&self, selector: &str) -> io::Result<Profile> {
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

    /// Select a profile by ID or unique email for future launches.
    ///
    /// # Errors
    ///
    /// The selector is unknown or ambiguous, data is missing or the selection cannot be
    /// updated.
    pub fn select(&self, selector: &str) -> io::Result<()> {
        if selector == store::NATIVE {
            return self.select_native();
        }
        let _lock = self.store.lock()?;
        let profile = self.resolve(selector)?;
        self.store.data_dir(&profile)?;
        self.store.select(&profile.id)
    }

    /// Launch the selected managed profile without arguments. On Unix this replaces the process.
    ///
    /// # Errors
    ///
    /// No managed profile is selected, its data is unavailable or the CLI cannot start.
    pub fn launch(&self) -> io::Result<()> {
        self.launch_args(&[])
    }

    /// Launch a managed account, forwarding arguments without parsing them.
    pub fn launch_args(&self, args: &[OsString]) -> io::Result<()> {
        let data = self.launch_data(args)?.ok_or(AccountError::NoSelection)?;
        self.provider.launch(Some(&data), args)
    }

    /// Forward arguments unchanged, including non-UTF-8 values.
    ///
    /// Native mode inherits the original environment. On Unix a successful
    /// launch replaces the calling process.
    ///
    /// # Errors
    ///
    /// The selection is invalid, profile data is missing or the CLI cannot start.
    pub fn dispatch(&self, args: &[OsString]) -> io::Result<()> {
        let data = self.launch_data(args)?;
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
        self.store.remove(&profile)?;
        self.replace_default(&profile)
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
        self.replace_default(&profile)
    }

    fn replace_default(&self, profile: &Profile) -> io::Result<Option<Profile>> {
        if !profile.is_default {
            return Ok(None);
        }

        let Some(mut next) = self.list()?.into_iter().next() else {
            self.store.clear_selection()?;
            return Ok(None);
        };
        self.store.select(&next.id)?;
        next.is_default = true;
        Ok(Some(next))
    }
}
