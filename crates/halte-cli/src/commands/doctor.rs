//! Read-only environment checks. Never run arbitrary executables found on PATH.
use crate::look::Look;
use crate::pretty::{self, Level};
use halte_core::accounts::Accounts;
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use std::env;
use std::io::{self, Write};
use std::path::Path;

type Check = (Level, String, String);

fn executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    true
}

fn check_path(name: &str, checks: &mut Vec<Check>) -> bool {
    let path = env::var_os("PATH").unwrap_or_default();
    let found = env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| executable(candidate));
    if let Some(path) = found {
        checks.push((Level::Ok, name.to_owned(), path.display().to_string()));
        true
    } else {
        checks.push((
            Level::Error,
            name.to_owned(),
            "executable missing from PATH".to_owned(),
        ));
        false
    }
}

fn storage_ready(path: &Path) -> io::Result<()> {
    for parent in path.ancestors() {
        match parent.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
            Ok(meta) if !meta.is_dir() || meta.permissions().readonly() => {
                return Err(io::Error::other("expected a writable directory"));
            }
            Ok(_) => return std::fs::read_dir(parent).map(|_| ()),
        }
    }
    Err(io::Error::other("no accessible parent directory"))
}

pub(super) fn execute(
    filter: Option<Provider>,
    paths: &AppPaths,
    look: Look,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut checks = Vec::new();
    let mut ok = check_path("halte", &mut checks);
    for path in [
        paths.accounts(),
        paths.active(),
        paths.config.clone(),
        paths.cache.clone(),
    ] {
        match storage_ready(&path) {
            Ok(()) => checks.push((Level::Ok, "storage".to_owned(), path.display().to_string())),
            Err(err) => {
                ok = false;
                checks.push((
                    Level::Error,
                    "storage".to_owned(),
                    format!("{} ({err})", path.display()),
                ));
            }
        }
    }
    for provider in Provider::ALL {
        if filter.is_some_and(|selected| selected != provider) {
            continue;
        }
        ok &= check_path(provider.as_str(), &mut checks);
        let marker = format!("HALTE_ZSH_{}", provider.as_str().to_ascii_uppercase());
        let shim = env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .map(|dir| dir.join(provider.as_str()))
            .find(|path| executable(path))
            .is_some_and(|path| {
                path.is_symlink()
                    && path.canonicalize().ok()
                        == env::current_exe().and_then(|p| p.canonicalize()).ok()
            });
        if shim {
            match provider.executable() {
                Ok(original) => checks.push((
                    Level::Ok,
                    format!("{provider} shim"),
                    original.display().to_string(),
                )),
                Err(e) => {
                    ok = false;
                    checks.push((Level::Error, format!("{provider} shim"), e.to_string()));
                }
            }
        } else if env::var(marker).as_deref() == Ok("1") {
            checks.push((
                Level::Ok,
                format!("{provider} zsh"),
                "integration marker present".to_owned(),
            ));
        } else {
            checks.push((
                Level::Warn,
                format!("{provider} zsh"),
                "run eval \"$(halte shell zsh)\" in zsh".to_owned(),
            ));
        }
        let accounts = Accounts::new(paths, provider);
        match accounts.check_storage() {
            Ok(()) => checks.push((
                Level::Ok,
                format!("{provider} profiles"),
                "local data readable".to_owned(),
            )),
            Err(err) => {
                ok = false;
                checks.push((
                    Level::Error,
                    format!("{provider} profiles"),
                    err.to_string(),
                ));
            }
        }
    }
    if look.pretty {
        pretty::checks(out, look, &checks)?;
    } else {
        for (level, name, detail) in &checks {
            let level = match level {
                Level::Ok => "ok",
                Level::Warn => "warn",
                Level::Error => "error",
            };
            writeln!(out, "{level}\t{name}\t{detail}")?;
        }
    }
    if !ok {
        return Err(io::Error::other("one or more environment checks failed"));
    }
    Ok(())
}
