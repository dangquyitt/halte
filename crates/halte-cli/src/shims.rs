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

    fn is_replaceable(link: &Path, target: &Path, exe: &Path) -> bool {
        link.canonicalize().is_ok_and(|real| real == exe)
            || (target.ends_with("halte") && matches!(link.try_exists(), Ok(false)))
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

    pub(super) fn links(install: bool) -> io::Result<()> {
        let base = halte_core::paths::AppPaths::home()?;
        let exe = env::current_exe()?.canonicalize()?;
        let target = stable_path(&exe);
        let dir = base.join("shims");
        for path in [&base, &dir] {
            if install {
                match fs::DirBuilder::new().mode(0o700).create(path) {
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
                    result => result?,
                }
            }
            match path.symlink_metadata() {
                Ok(meta) if meta.is_dir() => (),
                Ok(_) => {
                    return Err(io::Error::other(format!(
                        "expected a directory at {}",
                        path.display()
                    )));
                }
                Err(e) if !install && e.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(e),
            }
        }
        // Check both names before changing either link.
        let mut changes = Vec::new();
        for provider in Provider::ALL {
            let path = dir.join(provider.as_str());
            match fs::read_link(&path) {
                Ok(current) if is_replaceable(&path, &current, &exe) => {
                    if !install || current != target {
                        changes.push(path);
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    if install {
                        changes.push(path);
                    }
                }
                _ => {
                    return Err(io::Error::other(format!(
                        "{} is not a link to this Halte installation",
                        path.display()
                    )));
                }
            }
        }
        for path in changes {
            if install {
                replace_link(&target, &path)?;
            } else {
                fs::remove_file(path)?;
            }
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
        unix::links(true)?;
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

pub fn uninstall(yes: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        use halte_core::paths::AppPaths;
        use std::{env, fs};
        let exe = env::current_exe()?.canonicalize()?;
        let home = crate::shell::home()?;
        let bin = exe
            .parent()
            .filter(|dir| dir.ends_with("bin") && exe.ends_with("halte"))
            .ok_or_else(|| {
                io::Error::other("run uninstall from the installed bin/halte executable")
            })?;
        let paths = AppPaths::discover()?;
        let base = paths.data.clone();
        let roots = [paths.accounts(), paths.state.clone(), paths.cache.clone()];
        for path in &roots {
            if path.is_symlink()
                || !path.is_absolute()
                || exe.starts_with(path)
                || home.starts_with(path)
            {
                return Err(io::Error::other(format!(
                    "refusing to delete {}",
                    path.display()
                )));
            }
        }
        if !yes {
            crate::prompt::confirm_uninstall()?;
        }
        unix::links(false)?;
        crate::shell::uninstall()?;
        match fs::remove_dir(paths.shims()) {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
                ) => {}
            result => result?,
        }
        if let Some(root) = bin
            .parent()
            .filter(|p| p.join(".crates.toml").is_file() || p.join(".crates2.json").is_file())
        {
            let status = std::process::Command::new("cargo")
                .args(["uninstall", "--root"])
                .arg(root)
                .args(["--bin", "halte", "halte-cli"])
                .status()?;
            if !status.success() {
                return Err(io::Error::other(
                    "cargo uninstall failed, account data retained",
                ));
            }
        } else {
            fs::remove_file(exe)?;
        }
        for path in roots {
            match fs::remove_dir_all(&path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => {
                    return Err(io::Error::new(
                        e.kind(),
                        format!("could not remove {}: {e}", path.display()),
                    ));
                }
                Ok(()) => (),
            }
        }
        let config = base.join("config.toml");
        if config.is_file() {
            fs::remove_file(config)?;
        }
        match fs::remove_dir(&base) {
            Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => {
                eprintln!("Kept unrelated files under {}", base.display())
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        eprintln!("Halte removed. Open a new terminal to refresh PATH.");
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = yes;
        Err(io::Error::other("uninstall requires Unix"))
    }
}
