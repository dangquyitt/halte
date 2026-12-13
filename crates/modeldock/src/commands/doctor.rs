//! Read-only environment checks. Never run arbitrary executables found on PATH.
use modeldock_core::accounts::Accounts;
use modeldock_core::paths::AppPaths;
use modeldock_core::provider::Provider;
use std::env;
use std::io::{self, Write};
use std::path::Path;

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

fn check_path(name: &str, out: &mut impl Write) -> io::Result<bool> {
    let path = env::var_os("PATH").unwrap_or_default();
    let found = env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| executable(candidate));
    if let Some(path) = found {
        writeln!(out, "ok\t{name}\t{}", path.display())?;
        Ok(true)
    } else {
        writeln!(out, "error\t{name}\texecutable missing from PATH")?;
        Ok(false)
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
    out: &mut impl Write,
) -> io::Result<()> {
    let mut ok = check_path("modeldock", out)?;
    for path in [
        paths.accounts(),
        paths.active(),
        paths.config.clone(),
        paths.cache.clone(),
    ] {
        match storage_ready(&path) {
            Ok(()) => writeln!(out, "ok\tstorage\t{}", path.display())?,
            Err(err) => {
                ok = false;
                writeln!(out, "error\tstorage\t{} ({err})", path.display())?;
            }
        }
    }
    for provider in Provider::ALL {
        if filter.is_some_and(|selected| selected != provider) {
            continue;
        }
        ok &= check_path(provider.as_str(), out)?;
        let marker = format!("MODELDOCK_ZSH_{}", provider.as_str().to_ascii_uppercase());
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
                Ok(original) => writeln!(out, "ok\t{provider} shim\t{}", original.display())?,
                Err(e) => {
                    ok = false;
                    writeln!(out, "error\t{provider} shim\t{e}")?;
                }
            }
        } else if env::var(marker).as_deref() == Ok("1") {
            writeln!(out, "ok\t{provider} zsh\tintegration marker present")?;
        } else {
            writeln!(
                out,
                "warn\t{provider} zsh\trun eval \"$(modeldock shell zsh)\" in zsh"
            )?;
        }
        let accounts = Accounts::new(paths, provider);
        match accounts.check_storage() {
            Ok(()) => writeln!(out, "ok\t{provider} profiles\tlocal data readable")?,
            Err(err) => {
                ok = false;
                writeln!(out, "error\t{provider} profiles\t{err}")?;
            }
        }
    }
    if !ok {
        return Err(io::Error::other("one or more environment checks failed"));
    }
    Ok(())
}
