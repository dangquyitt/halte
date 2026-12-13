//! Print resolved paths without creating the application directories.

use crate::cli::Config;
use modeldock_core::paths::AppPaths;
use std::collections::BTreeMap;
use std::io::{self, Write};

pub(super) fn execute(command: Config, paths: &AppPaths, out: &mut impl Write) -> io::Result<()> {
    let Config::Paths { json } = command;
    let entries = [
        ("config", &paths.config),
        ("data", &paths.data),
        ("state", &paths.state),
        ("cache", &paths.cache),
    ];
    if json {
        let map = BTreeMap::from(entries);
        return writeln!(out, "{}", serde_json::to_string(&map)?);
    }
    for (key, path) in entries {
        writeln!(out, "{key}\t{}", path.display())?;
    }
    Ok(())
}
