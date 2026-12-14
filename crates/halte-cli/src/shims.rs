//! Manage only links to this Halte installation. Configure shell integration and discover existing accounts.
use std::io::{self, Write};

#[cfg(unix)]
mod unix {
    use halte_core::provider::Provider;
    use std::{
        env, fs, io,
        os::unix::fs::{DirBuilderExt, symlink},
    };

    pub(super) fn links(install: bool) -> io::Result<()> {
        let base = halte_core::paths::AppPaths::home()?;
        let exe = env::current_exe()?.canonicalize()?;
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
                Ok(target) if target == exe => {
                    if !install {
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
                symlink(&exe, path)?;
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
        std::thread::scope(|scope| {
            for provider in Provider::ALL {
                let accounts = Accounts::new(&paths, provider);
                scope.spawn(move || {
                    if provider.executable().is_ok() && accounts.system_login().is_err() {
                        eprintln!(
                            "Could not check {provider} login. Open halte and press r to retry."
                        );
                    }
                });
            }
        });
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
