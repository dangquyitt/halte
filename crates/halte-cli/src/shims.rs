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
        let home = crate::shell::home()?;
        let exe = env::current_exe()?.canonicalize()?;
        let base = home.join(".halte");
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
        unix::links(true)?;
        let profile = crate::shell::setup()?;
        let paths = AppPaths::discover()?;
        paths.ensure_directories()?;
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
