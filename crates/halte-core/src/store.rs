//! Read profile metadata and publish changes to the on-disk account selection.

use crate::error::AccountError;
use crate::paths::AppPaths;
use crate::profile::{self, Profile};
use crate::provider::Provider;
use crate::storage;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
struct Metadata {
    email: String,
}

// Preserve the existing on-disk selection format.
pub(super) const NATIVE: &str = "--native";

pub(super) struct Store {
    directory: PathBuf,
    active: PathBuf,
}

impl Store {
    pub fn new(paths: &AppPaths, provider: Provider) -> Self {
        Self {
            directory: paths.accounts().join(provider.as_str()),
            active: paths.active().join(provider.as_str()),
        }
    }

    pub fn lock(&self) -> io::Result<fs::File> {
        storage::lock_selection(&self.active)
    }

    pub fn list(&self, state: ProfileState) -> io::Result<Vec<Profile>> {
        profiles(&self.directory, &self.active, state)
    }

    pub fn remove(&self, profile: &Profile) -> io::Result<()> {
        // The ID came from a directory listing. Never join a raw CLI selector.
        let root = self.directory.join(&profile.id);
        // Check the app data directory, accounts, provider and profile roots.
        for dir in root.ancestors().take(4) {
            if !dir.symlink_metadata()?.is_dir() {
                return Err(AccountError::MissingData.into());
            }
        }
        fs::remove_dir_all(root)
    }

    /// A broken selection must never silently route a launch to another account.
    pub fn current(&self) -> io::Result<Option<Profile>> {
        let Some(id) = selected_id(&self.active)? else {
            return Ok(None);
        };
        if id == NATIVE {
            return Ok(None);
        }
        let profile = read_profile(&self.directory, id, true, ProfileState::Active)?;
        if profile.is_none() {
            return Err(AccountError::Unavailable.into());
        }
        Ok(profile)
    }

    pub fn select(&self, id: &str) -> io::Result<()> {
        storage::save(&self.active, id)
    }

    pub fn select_native(&self) -> io::Result<()> {
        self.select(NATIVE)
    }

    pub fn clear_selection(&self) -> io::Result<()> {
        fs::remove_file(&self.active)
    }

    pub fn data_dir(&self, profile: &Profile) -> io::Result<PathBuf> {
        let data = self.directory.join(&profile.id).join("data");
        if !data.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
            return Err(AccountError::MissingData.into());
        }
        Ok(data)
    }

    pub fn mark_signed_out(&self, profile: &Profile) -> io::Result<()> {
        storage::save(&self.directory.join(&profile.id).join(".signed-out"), "")
    }

    pub fn mark_promoted(&self, profile: &Profile) -> io::Result<()> {
        storage::save(
            &self.directory.join(&profile.id).join(".signed-out"),
            "promoted",
        )
    }

    pub fn reactivate(&self, profile: &Profile) -> io::Result<()> {
        fs::remove_file(self.directory.join(&profile.id).join(".signed-out"))
    }

    // Reuse the original private data directory when switching back and forth.
    pub fn reserve_codex(&self, email: &str) -> io::Result<Profile> {
        for profile in self.list(ProfileState::SignedOut)? {
            if profile.email.eq_ignore_ascii_case(email)
                && fs::read_to_string(self.directory.join(&profile.id).join(".signed-out"))
                    .as_deref()
                    .ok()
                    == Some("promoted")
            {
                return Ok(profile);
            }
        }
        self.create_inner(
            |data| {
                storage::save(
                    &data.join("config.toml"),
                    "cli_auth_credentials_store = \"file\"\n",
                )?;
                storage::save(&data.with_file_name(".signed-out"), "promoted")?;
                Ok(email.to_owned())
            },
            false,
        )
    }

    // The CLI needs a permanent path before it knows the user's email.
    // Only a successful login publishes account.json for readers.
    pub fn create(&self, login: impl FnOnce(&Path) -> io::Result<String>) -> io::Result<Profile> {
        self.create_inner(login, true)
    }

    fn create_inner(
        &self,
        login: impl FnOnce(&Path) -> io::Result<String>,
        select_first: bool,
    ) -> io::Result<Profile> {
        match storage::private_dir(&self.directory) {
            Err(e)
                if e.kind() == io::ErrorKind::AlreadyExists
                    && self.directory.symlink_metadata()?.is_dir() => {}
            result => result?,
        }
        let id = storage::new_id()?;
        let root = self.directory.join(&id);
        storage::private_dir(&root)?;
        let data = root.join("data");
        let email = match storage::private_dir(&data).and_then(|()| login(&data)) {
            Ok(email) => email,
            Err(error) => {
                // Never remove an existing account or replace the login error.
                let _ = fs::remove_dir_all(&root);
                return Err(error);
            }
        };
        let info = Metadata { email };
        storage::save(&root.join("account.json"), &serde_json::to_string(&info)?)?;
        let is_default = select_first && !self.active.try_exists()?;
        if is_default {
            self.select(&id)?;
        }
        Ok(Profile {
            id,
            email: info.email,
            is_default,
        })
    }
}

fn selected_id(active_file: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(active_file) {
        Ok(id) => Ok(Some(id.trim().to_owned())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Resolve only a direct child of the provider directory. Legacy profiles use
/// an email as their ID. New profiles use a random 128-bit hexadecimal ID.
fn read_profile(
    directory: &Path,
    id: String,
    is_default: bool,
    state: ProfileState,
) -> io::Result<Option<Profile>> {
    if Path::new(&id).file_name() != Some(id.as_ref()) {
        return Ok(None);
    }
    let legacy = profile::valid_email(&id);
    if !(legacy || (id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit()))) {
        return Ok(None);
    }
    let root = directory.join(&id);
    if !root.symlink_metadata()?.is_dir()
        || root.join(".signed-out").try_exists()? != (state == ProfileState::SignedOut)
    {
        return Ok(None);
    }
    let email = if legacy {
        id.clone()
    } else {
        let bytes = match fs::read(root.join("account.json")) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let info: Metadata = serde_json::from_slice(&bytes).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "invalid account.json metadata")
        })?;
        if !profile::valid_email(&info.email) {
            return Err(io::Error::other("invalid email in profile metadata"));
        }
        info.email
    };
    Ok(Some(Profile {
        id,
        email,
        is_default,
    }))
}

/// List active profiles in email order, breaking ties by ID.
///
/// Pass the directory for one provider and its selection file. A missing
/// directory yields an empty list. This operation never starts the provider.
///
/// # Errors
///
/// Returns an error for unreadable entries or malformed account metadata.
pub fn list_profiles(directory: &Path, active_file: &Path) -> io::Result<Vec<Profile>> {
    profiles(directory, active_file, ProfileState::Active)
}

/// Local lifecycle state used to filter profiles independently of provider login status.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ProfileState {
    /// The profile has no local sign-out marker.
    Active,
    /// Halte retained the profile after a successful logout.
    SignedOut,
}

fn profiles(directory: &Path, active_file: &Path, state: ProfileState) -> io::Result<Vec<Profile>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let active = selected_id(active_file)?;
    let mut profiles = Vec::new();
    for entry in entries {
        let entry = entry?;
        let id = entry
            .file_name()
            .into_string()
            .map_err(|_| io::Error::other("invalid profile directory name"))?;
        let is_default = active.as_ref() == Some(&id);
        if let Some(profile) = read_profile(directory, id, is_default, state)? {
            profiles.push(profile);
        }
    }
    profiles.sort_by(|a, b| a.email.cmp(&b.email).then_with(|| a.id.cmp(&b.id)));
    Ok(profiles)
}
