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
    paths_only: bool,
    json: bool,
    look: Look,
    out: &mut impl Write,
) -> io::Result<()> {
    let dirs = [
        ("config", &paths.config),
        ("data", &paths.data),
        ("state", &paths.state),
        ("cache", &paths.cache),
    ];
    if paths_only {
        if json {
            return writeln!(
                out,
                "{}",
                serde_json::json!(std::collections::BTreeMap::from(dirs))
            );
        }
        for (key, path) in dirs {
            writeln!(out, "{key}\t{}", path.display())?;
        }
        return Ok(());
    }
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
        #[cfg(unix)]
        match integration(provider) {
            Ok(path) => checks.push((
                Level::Ok,
                format!("{provider} integration"),
                path.display().to_string(),
            )),
            Err(e) => {
                ok = false;
                checks.push((
                    Level::Error,
                    format!("{provider} integration"),
                    e.to_string(),
                ));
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
    if json {
        let rows:Vec<_>=checks.iter().map(|(level,name,detail)| serde_json::json!({"name":name,"ok":matches!(level,Level::Ok),"detail":detail})).collect();
        writeln!(
            out,
            "{}",
            serde_json::json!({"ok":ok,"paths":std::collections::BTreeMap::from(dirs),"checks":rows})
        )?;
    } else if look.pretty {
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

#[cfg(unix)]
fn integration(provider: Provider) -> io::Result<std::path::PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let exe = env::current_exe()?.canonicalize()?;
    let link = AppPaths::home()?.join("shims").join(provider.as_str());
    if !link.is_symlink() || link.canonicalize().ok().as_ref() != Some(&exe) {
        return Err(io::Error::other(
            "missing or incorrect link, run halte setup",
        ));
    }
    let path = env::var_os("PATH").unwrap_or_default();
    let first = env::split_paths(&path)
        .map(|dir| dir.join(provider.as_str()))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        });
    if first.and_then(|p| p.canonicalize().ok()) != Some(exe) {
        return Err(io::Error::other(
            "open a new terminal or put the Halte shims first on PATH",
        ));
    }
    Ok(link)
}
