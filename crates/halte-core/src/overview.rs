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
    /// Return the system login email saved by the last [`Self::system_login`] check.
    pub fn cached_system_login(&self) -> Option<String> {
        std::fs::read_to_string(self.options.with_extension("system"))
            .ok()
            .filter(|email| crate::profile::valid_email(email))
    }

    /// Ask the provider which account its default home uses and remember the answer.
    ///
    /// # Errors
    ///
    /// The provider CLI failed, or the answer could not be saved.
    pub fn system_login(&self) -> io::Result<Option<String>> {
        let email = self.provider.native_email()?;
        self.remember_system_login(email.as_deref())?;
        Ok(email)
    }

    pub(crate) fn remember_system_login(&self, email: Option<&str>) -> io::Result<()> {
        let path = self.options.with_extension("system");
        if self.cached_system_login().as_deref() != email || email.is_none() {
            match std::fs::remove_file(self.options.with_extension("quota")) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        match email {
            Some(email) => crate::storage::save(&path, email)?,
            None => match std::fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            },
        }
        Ok(())
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_system_login_accepts_only_a_saved_email() -> io::Result<()> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("test-system-login-{}", std::process::id()));
        let paths = AppPaths {
            config: root.join("config"),
            data: root.join("data"),
            state: root.join("state"),
            cache: root.join("cache"),
        };
        paths.ensure_directories()?;
        let accounts = Accounts::new(&paths, Provider::Codex);
        let file = paths.active().join("codex.system");
        let cases = [
            ("missing", None, None),
            ("email", Some("me@example.com"), Some("me@example.com")),
            ("not an email", Some("nobody"), None),
        ];
        let mut results = Vec::new();
        for (name, saved, expected) in cases {
            if let Some(saved) = saved {
                std::fs::write(&file, saved)?;
            }
            results.push((
                name,
                accounts.cached_system_login(),
                expected.map(String::from),
            ));
        }
        std::fs::remove_dir_all(&root)?;
        for (name, actual, expected) in results {
            assert_eq!(actual, expected, "{name}");
        }
        Ok(())
    }
}
