//! History membership for managed profiles.
use crate::{
    Profile,
    accounts::{Accounts, ProfileState},
    storage,
};
use std::{collections::BTreeMap, fs, io};

fn validate(name: &str) -> io::Result<()> {
    if !(1..=32).contains(&name.len())
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
    {
        return Err(io::Error::other(
            "use 1–32 lowercase letters, digits, - or _ for the group",
        ));
    }
    Ok(())
}

impl Accounts {
    /// Read profiles and their history groups in list order.
    ///
    /// # Errors
    /// The profile store or membership files could not be read.
    pub fn profiles_with_groups(
        &self,
        state: crate::accounts::ProfileState,
    ) -> io::Result<Vec<(Profile, Option<String>)>> {
        self.store
            .list(state)?
            .into_iter()
            .map(|p| {
                let group = self.group_for(&p)?;
                Ok((p, group))
            })
            .collect()
    }

    /// List history groups with all profile IDs, including saved groups without members.
    ///
    /// # Errors
    /// The profile store, group directories or membership files could not be read.
    pub fn history_groups(&self) -> io::Result<BTreeMap<String, Vec<String>>> {
        let mut groups = BTreeMap::<String, Vec<String>>::new();
        for (profile, group) in self
            .profiles_with_groups(ProfileState::Active)?
            .into_iter()
            .chain(self.profiles_with_groups(ProfileState::SignedOut)?)
        {
            if let Some(name) = group {
                groups.entry(name).or_default().push(profile.id);
            }
        }
        #[cfg(unix)]
        if self.store.groups().try_exists()? {
            for entry in fs::read_dir(self.store.groups())? {
                let entry = entry?;
                if entry.file_type()?.is_dir()
                    && let Ok(name) = entry.file_name().into_string()
                    && validate(&name).is_ok()
                {
                    groups.entry(name).or_default();
                }
            }
        }
        Ok(groups)
    }

    /// Return the profile's history group, or None for isolated sessions.
    ///
    /// # Errors
    /// The profile or its membership could not be read.
    pub fn history_group(&self, selector: &str) -> io::Result<Option<String>> {
        self.group_for(&self.resolve(selector)?)
    }

    pub(crate) fn group_for(&self, profile: &Profile) -> io::Result<Option<String>> {
        let path = self
            .store
            .data_dir(profile)?
            .with_file_name("history-group");
        match fs::read_to_string(path) {
            Ok(name) => {
                validate(&name)?;
                Ok(Some(name))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn group_path(&self, name: &str) -> io::Result<std::path::PathBuf> {
        validate(name)?;
        let path = self.store.groups().join(name);
        for dir in path.ancestors().take(5) {
            if !dir.symlink_metadata()?.is_dir() {
                return Err(io::Error::other("expected a real group directory"));
            }
        }
        Ok(path)
    }

    fn member_files(&self, name: &str) -> io::Result<Vec<std::path::PathBuf>> {
        let mut files = Vec::new();
        for state in [ProfileState::Active, ProfileState::SignedOut] {
            for (profile, group) in self.profiles_with_groups(state)? {
                if group.as_deref() == Some(name) {
                    files.push(
                        self.store
                            .data_dir(&profile)?
                            .with_file_name("history-group"),
                    );
                }
            }
        }
        Ok(files)
    }

    /// Rename shared history and update all memberships under the provider lock.
    ///
    /// # Errors
    /// Rejects invalid names, collisions, unsafe paths and failed writes.
    pub fn rename_group(&self, old: &str, new: &str) -> io::Result<()> {
        validate(old)?;
        validate(new)?;
        let _lock = self.store.lock()?;
        let members = self.member_files(old)?;
        let root = self.store.groups();
        let dest = root.join(new);
        if !self.member_files(new)?.is_empty()
            || !matches!(dest.symlink_metadata(), Err(e) if e.kind()==io::ErrorKind::NotFound)
        {
            return Err(io::Error::other("group name already in use"));
        }
        // Older versions only created the directory on first launch.
        if !members.is_empty() {
            crate::paths::private_tree(&root)?;
            crate::paths::private_tree(&root.join(old))?;
        }
        let source = self.group_path(old)?;
        fs::rename(&source, &dest)?;
        for (i, file) in members.iter().enumerate() {
            if let Err(err) = storage::save(file, new) {
                fs::rename(&dest, &source)?;
                for previous in &members[..i] {
                    storage::save(previous, old)?;
                }
                return Err(err);
            }
        }
        Ok(())
    }

    /// Permanently remove an empty group after confirmation.
    ///
    /// # Errors
    /// Refuses occupied groups, unsafe paths, cancellation and filesystem errors.
    pub fn delete_group(
        &self,
        name: &str,
        confirm: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        validate(name)?;
        let _lock = self.store.lock()?;
        if !self.member_files(name)?.is_empty() {
            return Err(io::Error::other(
                "group still has members. Move all accounts out first, including signed-out profiles",
            ));
        }
        let path = self.group_path(name)?;
        confirm()?;
        fs::remove_dir_all(path)
    }

    /// Choose a group for future launches, or None to use private history.
    ///
    /// # Errors
    /// The group is invalid, the profile is unavailable or the change cannot be saved.
    pub fn set_history_group(&self, selector: &str, group: Option<&str>) -> io::Result<()> {
        if !cfg!(unix) && group.is_some() {
            return Err(io::Error::other("history groups require Unix"));
        }
        let _lock = self.store.lock()?;
        let profile = match self.resolve(selector) {
            Ok(profile) => profile,
            Err(err) if group.is_none() => self
                .signed_out()?
                .into_iter()
                .find(|p| p.id == selector)
                .ok_or(err)?,
            Err(err) => return Err(err),
        };
        let path = self
            .store
            .data_dir(&profile)?
            .with_file_name("history-group");
        if let Some(name) = group {
            validate(name)?;
            let root = self.store.groups();
            crate::paths::private_tree(&root)?;
            crate::paths::private_tree(&root.join(name))?;
            storage::save(&path, name)
        } else {
            match fs::remove_file(path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            }
        }
    }
}
