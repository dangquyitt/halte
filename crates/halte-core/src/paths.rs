//! Resolve the Halte home independently of provider homes.
#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

/// Configuration, profiles, selection and cache paths for a single user.
pub struct AppPaths {
    /// Directory containing config.toml.
    pub config: PathBuf,
    /// Directory containing accounts and shims.
    pub data: PathBuf,
    /// Selections and per-provider lock files.
    pub state: PathBuf,
    /// Disposable usage snapshots.
    pub cache: PathBuf,
}

pub(crate) fn private_tree(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);
    builder.create(path)?;
    if !path.symlink_metadata()?.is_dir() {
        return Err(io::Error::other(format!(
            "expected a private directory at {}",
            path.display()
        )));
    }
    Ok(())
}

impl AppPaths {
    /// Resolve the home without creating anything.
    ///
    /// # Errors
    /// The override must be an absolute, dedicated directory.
    pub fn home() -> io::Result<PathBuf> {
        let home = env::home_dir().ok_or_else(|| io::Error::other("missing home directory"))?;
        let Some(value) = env::var_os("HALTE_HOME").filter(|v| !v.is_empty()) else {
            return Ok(home.join(".halte"));
        };
        let path = PathBuf::from(value);
        if !path.is_absolute()
            || env::join_paths([&path]).is_err()
            || path
                .components()
                .any(|c| c == std::path::Component::ParentDir)
            || home.starts_with(&path)
            || path == home.join(".codex")
            || path == home.join(".claude")
        {
            return Err(io::Error::other(
                "HALTE_HOME must be an absolute, dedicated directory",
            ));
        }
        if path != home.join(".halte")
            && path.is_dir()
            && fs::read_dir(&path)?.next().is_some()
            && !path.join("state/.halte-home").is_file()
        {
            return Err(io::Error::other(
                "HALTE_HOME must be empty or already initialized by Halte",
            ));
        }
        Ok(path)
    }

    /// Resolve paths without creating directories.
    ///
    /// # Errors
    /// Returns an error if the Halte home is invalid or a symlink.
    pub fn discover() -> io::Result<Self> {
        let root = Self::home()?;
        let paths = Self {
            config: root.clone(),
            state: root.join("state"),
            cache: root.join("cache"),
            data: root,
        };
        if paths.data.is_symlink() {
            return Err(io::Error::other("Halte home cannot be a symlink"));
        }
        Ok(paths)
    }

    /// Parent directory of all provider stores.
    pub fn accounts(&self) -> PathBuf {
        self.data.join("accounts")
    }
    /// Directory containing selections and locks.
    pub fn active(&self) -> PathBuf {
        self.state.clone()
    }
    /// Directory containing the launchers.
    pub fn shims(&self) -> PathBuf {
        self.data.join("shims")
    }

    /// Create missing private directories and default settings.
    ///
    /// # Errors
    /// Returns an error for inaccessible paths or conflicting files.
    pub fn ensure_directories(&self) -> io::Result<()> {
        for dir in [&self.config, &self.state, &self.accounts(), &self.cache] {
            private_tree(dir)?;
        }
        let marker = self.state.join(".halte-home");
        if !marker.try_exists()? {
            crate::storage::save(&marker, "1")?;
        }
        for provider in crate::provider::Provider::ALL {
            private_tree(&self.cache.join(provider.as_str()))?;
        }
        crate::settings::initialize(self)
    }
}
