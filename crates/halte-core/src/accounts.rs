//! Manage one provider's accounts and the selection shared across shells.

pub use crate::profile::Profile;
pub use crate::store::{ProfileState, list_profiles};

use crate::error::AccountError;
use crate::paths::AppPaths;
use crate::provider::Provider;
use crate::store::Store;
use std::io;

/// Account operations scoped to a single provider.
pub struct Accounts {
    provider: Provider,
    store: Store,
}

impl Accounts {
    /// Bind account operations to one provider without accessing the filesystem.
    pub fn new(paths: &AppPaths, provider: Provider) -> Self {
        Self {
            provider,
            store: Store::new(paths, provider),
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
            Ok(email)
        })
    }
}
