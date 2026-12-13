//! Read-only account snapshots shared by every user interface.
use crate::{Profile, accounts::Accounts, paths::AppPaths, provider::Provider};
use std::io;

/// Accounts and selections of one provider as seen by the current process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overview {
    /// Provider described by this snapshot.
    pub provider: Provider,
    /// Signed-in profiles in list order.
    pub active: Vec<Profile>,
    /// Profiles retained after logout.
    pub retained: Vec<Profile>,
    /// Profile ID the next launch uses, or `None` for native mode.
    pub effective: Option<String>,
    /// Whether managed launches check quota first.
    pub auto: bool,
}

impl Accounts {
    /// Collect the profiles and selections of this provider.
    ///
    /// # Errors
    ///
    /// The store, selection or options could not be read.
    pub fn overview(&self) -> io::Result<Overview> {
        let active = self.list()?;
        let effective = self.current()?.map(|p| p.id);
        Ok(Overview {
            provider: self.provider,
            retained: self.signed_out()?,
            active,
            effective,
            auto: self.auto_enabled()?,
        })
    }
}

/// Collect an [`Overview`] for every provider in [`Provider::ALL`] order.
///
/// # Errors
///
/// Any provider's store could not be read.
pub fn overview(paths: &AppPaths) -> io::Result<Vec<Overview>> {
    Provider::ALL
        .into_iter()
        .map(|provider| Accounts::new(paths, provider).overview())
        .collect()
}
