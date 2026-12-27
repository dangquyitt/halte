//! Manage only links to this Halte installation. Configure shell integration and discover existing accounts.
use std::io::{self, Write};

#[cfg(unix)]
mod unix {
    use halte_core::provider::Provider;
    use std::{
        env, fs, io,
        os::unix::fs::{DirBuilderExt, symlink},
        path::{Path, PathBuf},
    };

    // A package manager replaces the versioned directory behind a fixed link on PATH.
    // Shims must point to the fixed link, or an upgrade leaves them dangling and the
    // shell silently falls through to the original CLI.
    fn stable_path(exe: &Path) -> PathBuf {
        let path = env::var_os("PATH").unwrap_or_default();
        env::split_paths(&path)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join("halte"))
            .find(|candidate| candidate.canonicalize().is_ok_and(|real| real == exe))
            .unwrap_or_else(|| exe.to_owned())
    }

    // A package manager can keep the previous version installed while the new one
    // runs setup, so a link to any `halte` executable belongs to Halte.
    fn is_replaceable(link: &Path, target: &Path, exe: &Path) -> bool {
        link.canonicalize().is_ok_and(|real| real == exe) || target.ends_with("halte")
    }

    fn replace_link(target: &Path, path: &Path) -> io::Result<()> {
        let temporary = path.with_extension("halte-new");
        match fs::remove_file(&temporary) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            result => result?,
        }
        symlink(target, &temporary)?;
        fs::rename(temporary, path)
    }

    pub(super) fn links() -> io::Result<()> {
        let base = halte_core::paths::AppPaths::home()?;
        let exe = env::current_exe()?.canonicalize()?;
        let target = stable_path(&exe);
        let dir = base.join("shims");
        for path in [&base, &dir] {
            match fs::DirBuilder::new().mode(0o700).create(path) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
                result => result?,
            }
            if !path.symlink_metadata()?.is_dir() {
                return Err(io::Error::other(format!(
                    "expected a directory at {}",
                    path.display()
                )));
            }
        }
        // Check both names before changing either link.
        let mut changes = Vec::new();
        for provider in Provider::ALL {
            let path = dir.join(provider.as_str());
            match fs::read_link(&path) {
                Ok(current) if is_replaceable(&path, &current, &exe) => {
                    if current != target {
                        changes.push(path);
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => changes.push(path),
                _ => {
                    return Err(io::Error::other(format!(
                        "{} is not a link to this Halte installation",
                        path.display()
                    )));
                }
            }
        }
        for path in changes {
            replace_link(&target, &path)?;
        }
        Ok(())
    }
}

pub fn setup(out: &mut impl Write) -> io::Result<()> {
    #[cfg(unix)]
    {
        use halte_core::{accounts::Accounts, paths::AppPaths, provider::Provider};
        let paths = AppPaths::discover()?;
        paths.ensure_directories()?;
        unix::links()?;
        let profile = crate::shell::setup()?;
        for provider in Provider::ALL {
            if provider.executable().is_err() {
                continue;
            }
            let accounts = Accounts::new(&paths, provider);
            if accounts.current()?.is_some() {
                continue;
            }
            if !accounts.list()?.is_empty() {
                writeln!(out, "Choose your default with halte use {provider}.")?;
            } else if crate::prompt::setup_login(provider)? {
                let method = halte_core::accounts::SignIn::for_environment();
                crate::diagnostics::sign_in_link(provider, method);
                let account = accounts.login(method)?;
                writeln!(out, "Signed in to {provider} as {}.", account.email)?;
            } else {
                writeln!(out, "Sign in later with halte auth login {provider}.")?;
            }
        }
        writeln!(
            out,
            "Configured {}. Open a new terminal and run halte doctor.",
            profile.display()
        )
    }
    #[cfg(not(unix))]
    {
        let _ = out;
        Err(io::Error::other("shims require Unix"))
    }
}
