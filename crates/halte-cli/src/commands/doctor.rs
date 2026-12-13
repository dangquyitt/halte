//! Read-only environment checks. Never run arbitrary executables found on PATH.
use crate::look::Look;
use crate::pretty::{self, Level};
use halte_core::accounts::Accounts;
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use std::env;
use std::io::{self, Write};
use std::path::Path;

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
    let mut ok = true;
    checks.push((
        Level::Ok,
        "halte".into(),
        env::current_exe()?.display().to_string(),
    ));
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
        match provider.executable() {
            Ok(path) => checks.push((Level::Ok, provider.to_string(), path.display().to_string())),
            Err(err) => {
                ok = false;
                checks.push((Level::Error, provider.to_string(), err.to_string()));
            }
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
