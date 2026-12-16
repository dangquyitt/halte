//! Filesystem primitives used by account mutations.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

pub(crate) fn private_dir(path: &Path) -> io::Result<()> {
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    dir.mode(0o700);
    dir.create(path)
}

pub(crate) fn new_id() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| io::Error::other("could not generate a profile ID"))?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}

fn private_file() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    options.mode(0o600);
    options
}

// The OS releases this advisory lock when the returned handle is dropped.
// Leave the lock file in place so every writer locks the same inode.
pub(crate) fn lock_selection(active: &Path) -> io::Result<File> {
    lock(&active.with_extension("lock"), "account update in progress")
}

pub(crate) fn lock(path: &Path, busy: &'static str) -> io::Result<File> {
    let file = private_file().create(true).open(path)?;
    file.try_lock().map_err(|err| match err {
        fs::TryLockError::WouldBlock => io::Error::new(io::ErrorKind::WouldBlock, busy),
        fs::TryLockError::Error(err) => err,
    })?;
    Ok(file)
}

pub(crate) fn save(path: &Path, value: &str) -> io::Result<()> {
    let tmp = path.with_extension(new_id()?);
    let mut file = private_file().create_new(true).open(&tmp)?;
    let result = file
        .write_all(value.as_bytes())
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
