//! Auto-switch preferences share a single file and a cross-provider writer lock.
use crate::{paths::AppPaths, provider::Provider, storage};
use std::{fs, io, path::Path};

fn read(path: &Path) -> io::Result<toml::Table> {
    match fs::read_to_string(path) {
        Ok(s) => s
            .parse()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid Halte config.toml")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(toml::Table::new()),
        Err(e) => Err(e),
    }
}

pub fn enabled(path: &Path, p: Provider) -> io::Result<bool> {
    let config = read(path)?;
    let Some(auto) = config.get("auto") else {
        return Ok(false);
    };
    let table = auto
        .as_table()
        .ok_or_else(|| io::Error::other("expected [auto] in config.toml"))?;
    table.get(p.as_str()).map_or(Ok(false), |v| {
        v.as_bool()
            .ok_or_else(|| io::Error::other("expected a boolean auto setting"))
    })
}

fn save(path: &Path, config: &toml::Table) -> io::Result<()> {
    storage::save(path, &toml::to_string(config).map_err(io::Error::other)?)
}

pub fn initialize(paths: &AppPaths) -> io::Result<()> {
    let path = paths.config.join("config.toml");
    if path.try_exists()? {
        return Ok(());
    }
    let _lock = storage::lock_selection(&paths.state.join("config"))?;
    if path.try_exists()? {
        return Ok(());
    }
    let mut auto = toml::Table::new();
    for provider in Provider::ALL {
        auto.insert(provider.to_string(), false.into());
    }
    let mut config = toml::Table::new();
    config.insert("auto".into(), auto.into());
    save(&path, &config)
}

pub fn set(path: &Path, state: &Path, p: Provider, on: bool) -> io::Result<()> {
    let _lock = storage::lock_selection(&state.with_file_name("config"))?;
    let mut config = read(path)?;
    let auto = config
        .entry("auto")
        .or_insert_with(|| toml::Table::new().into());
    auto.as_table_mut()
        .ok_or_else(|| io::Error::other("expected [auto] in config.toml"))?
        .insert(p.to_string(), on.into());
    save(path, &config)
}
