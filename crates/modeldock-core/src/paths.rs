//! Discover and prepare the platform directories used by ModelDock.

use directories::ProjectDirs;
use std::fs::DirBuilder;
use std::io;
#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;

/// Platform-specific storage locations for one operating system user.
pub struct AppPaths {
    /// Application configuration directory.
    pub config: PathBuf,
    /// Persistent data, including managed profile directories.
    pub data: PathBuf,
    /// Selections and per-provider lock files.
    pub state: PathBuf,
    /// Directory for disposable application data.
    pub cache: PathBuf,
}

impl AppPaths {
    /// Resolve paths without creating files or directories.
    ///
    /// # Errors
    ///
    /// Returns an error if the platform cannot locate the user home directory.
    pub fn discover() -> io::Result<Self> {
        let dirs = ProjectDirs::from("com", "modeldock", "ModelDock").ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "could not locate the user home directory",
            )
        })?;

        // macOS and Windows have no dedicated state directory.
        let state = match dirs.state_dir() {
            Some(path) => path.to_path_buf(),
            None => dirs.data_local_dir().join("state"),
        };
        Ok(Self {
            config: dirs.config_dir().to_path_buf(),
            data: dirs.data_dir().to_path_buf(),
            state,
            cache: dirs.cache_dir().to_path_buf(),
        })
    }

    /// Return the parent directory of all provider stores.
    pub fn accounts(&self) -> PathBuf {
        self.data.join("accounts")
    }

    /// Return the directory containing selections and locks.
    pub fn active(&self) -> PathBuf {
        self.state.join("active")
    }

    /// Create missing application directories with private permissions on Unix.
    ///
    /// # Errors
    ///
    /// Returns the first directory creation error. Existing permissions are preserved.
    pub fn ensure_directories(&self) -> io::Result<()> {
        let mut builder = DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        builder.mode(0o700);
        for dir in [&self.config, &self.accounts(), &self.active(), &self.cache] {
            builder.create(dir).map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!("could not create directory {}: {error}", dir.display()),
                )
            })?;
        }
        Ok(())
    }
}
