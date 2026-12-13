use modeldock_core::provider::Provider;
use std::{
    io::{self, Write},
    path::Path,
};

#[cfg(unix)]
pub(super) fn install(dir: &Path, out: &mut impl Write) -> io::Result<()> {
    use std::fs;
    use std::os::unix::fs::symlink;
    let exe = std::env::current_exe()?.canonicalize()?;
    fs::create_dir_all(dir)?;
    let dir = dir.canonicalize()?;
    let paths = Provider::ALL.map(|p| dir.join(p.as_str()));
    for path in &paths {
        match fs::symlink_metadata(path) {
            Ok(m) if m.is_symlink() && path.canonicalize()? == exe => (),
            Ok(_) => {
                return Err(io::Error::other(format!(
                    "refusing to overwrite {}",
                    path.display()
                )));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    for path in paths {
        if !path.try_exists()? {
            symlink(&exe, path)?;
        }
    }
    writeln!(
        out,
        "Put {} before the provider binaries on PATH. Remove the two links to uninstall.",
        dir.display()
    )
}
#[cfg(not(unix))]
pub(super) fn install(_: &Path, _: &mut impl Write) -> io::Result<()> {
    Err(io::Error::other("shims require Unix"))
}
