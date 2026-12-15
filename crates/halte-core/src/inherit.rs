//! Refresh user settings at launch without sharing provider account files.
use crate::{provider::Provider, storage};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, btree_map::Entry},
    fs, io,
    path::Path,
};

type Fields<T> = BTreeMap<String, T>;
type Hashes = Fields<String>;

fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn parse<T: serde::de::DeserializeOwned + Default>(
    text: Option<&str>,
    path: &Path,
) -> io::Result<T> {
    match text {
        None => Ok(T::default()),
        Some(s) => serde_json::from_str(s).map_err(|_| invalid(path)),
    }
}

fn invalid(path: &Path) -> io::Error {
    io::Error::other(format!("invalid configuration in {}", path.display()))
}

fn hash<T: Serialize>(value: &T) -> io::Result<String> {
    let digest = Sha256::digest(serde_json::to_vec(value)?);
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

// Only replace or remove values still matching our previous import.
// A profile's own changes always win. Never store the values in the ledger.
fn merge<T: Serialize>(
    local: &mut Fields<T>,
    source: Fields<T>,
    previous: &Hashes,
) -> io::Result<Hashes> {
    for (key, old) in previous {
        if let Some(value) = local.get(key)
            && hash(value)? == *old
        {
            local.remove(key);
        }
    }
    let mut imported = Hashes::new();
    for (key, value) in source {
        if let Entry::Vacant(entry) = local.entry(key) {
            imported.insert(entry.key().clone(), hash(&value)?);
            entry.insert(value);
        }
    }
    Ok(imported)
}

fn update(data: &Path, source: &Path, name: &str) -> io::Result<()> {
    let path = data.join(name);
    let ledger = data.with_file_name(format!("inherited-{name}.hashes"));
    let native = read(source)?;
    let saved = read(&ledger)?;
    let linked = path.is_symlink();
    if linked && (name == ".claude.json" || path.read_link()? != source) {
        return Err(io::Error::other(format!(
            "unexpected configuration link {}",
            path.display()
        )));
    }
    if native.is_none() && saved.is_none() && !linked {
        return Ok(());
    }
    let previous = parse::<Hashes>(saved.as_deref(), &ledger)?;
    let current = read(&path)?;
    // Replace old Halte symlinks atomically. Never write through them.
    let local = if linked { None } else { current.as_deref() };
    let (output, imported) = match name {
        "config.toml" => {
            let decode = |text: Option<&str>, file: &Path| -> io::Result<Fields<toml::Value>> {
                toml::from_str(text.unwrap_or_default()).map_err(|_| invalid(file))
            };
            let user = decode(native.as_deref(), source)?;
            let mut profile = decode(local, &path)?;
            if local == Some(crate::auth::codex::LOGIN_CONFIG) {
                profile.clear();
            }
            let before = profile.clone();
            let imported = merge(&mut profile, user.clone(), &previous)?;
            let output = if local.is_some()
                && before == profile
                && local != Some(crate::auth::codex::LOGIN_CONFIG)
            {
                local.unwrap_or_default().to_owned()
            } else if profile == user {
                native.unwrap_or_else(|| crate::auth::codex::LOGIN_CONFIG.to_owned())
            } else {
                toml::to_string(&profile).map_err(|_| invalid(&path))?
            };
            (output, imported)
        }
        "settings.json" | ".claude.json" => {
            let mut user: Fields<Value> = parse(native.as_deref(), source)?;
            let mut profile: Fields<Value> = parse(local, &path)?;
            let before = profile.clone();
            let imported = if name == ".claude.json" {
                let servers =
                    |object: &mut Fields<Value>, file: &Path| -> io::Result<Fields<Value>> {
                        serde_json::from_value(
                            object
                                .remove("mcpServers")
                                .unwrap_or_else(|| serde_json::json!({})),
                        )
                        .map_err(|_| invalid(file))
                    };
                let mut local_servers = servers(&mut profile, &path)?;
                let imported = merge(&mut local_servers, servers(&mut user, source)?, &previous)?;
                if !local_servers.is_empty() || before.contains_key("mcpServers") {
                    profile.insert("mcpServers".into(), serde_json::to_value(local_servers)?);
                }
                imported
            } else {
                user.remove("apiKeyHelper");
                if let Some(Value::Object(env)) = user.get_mut("env") {
                    env.remove("CLAUDE_CONFIG_DIR");
                    env.remove("CODEX_HOME");
                    env.remove("HALTE_PROFILE_DIR");
                    for key in crate::auth::PROFILE_ENV {
                        env.remove(*key);
                    }
                }
                merge(&mut profile, user, &previous)?
            };
            let output = if profile == before && !linked {
                local.unwrap_or_default().to_owned()
            } else {
                serde_json::to_string_pretty(&profile)?
            };
            (output, imported)
        }
        _ => {
            // Instructions and hook files are inherited as complete documents.
            if let Some(text) = local
                && previous.get("file") != Some(&hash(&text)?)
            {
                return Ok(());
            }
            let Some(text) = native else {
                if linked || local.is_some() {
                    if read(&path)? != current {
                        return Err(io::Error::other(format!(
                            "{} changed during launch, retry",
                            path.display()
                        )));
                    }
                    fs::remove_file(path)?;
                }
                if saved.is_some() {
                    fs::remove_file(ledger)?;
                }
                return Ok(());
            };
            let digest = hash(&text)?;
            (text, Hashes::from([("file".into(), digest)]))
        }
    };
    if linked || current.as_deref().unwrap_or_default() != output {
        if read(&path)? != current {
            return Err(io::Error::other(format!(
                "{} changed during launch, retry",
                path.display()
            )));
        }
        storage::save(&path, &output)?;
    }
    if imported != previous {
        storage::save(&ledger, &serde_json::to_string(&imported)?)?;
    }
    Ok(())
}

pub(crate) fn settings(provider: Provider, data: &Path, native: &Path) -> io::Result<()> {
    let files: &[&str] = match provider {
        Provider::Codex => &[
            "config.toml",
            "AGENTS.md",
            "AGENTS.override.md",
            "hooks.json",
        ],
        Provider::Claude => &["settings.json", "CLAUDE.md"],
    };
    for name in files {
        update(data, &native.join(name), name)?;
    }
    if provider == Provider::Claude {
        update(data, &native.with_file_name(".claude.json"), ".claude.json")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn fixture(test: impl FnOnce(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
        let root = std::env::temp_dir().join(storage::new_id()?);
        let data = root.join("profile/data");
        let native = root.join("native");
        fs::create_dir_all(&data)?;
        fs::create_dir(&native)?;
        let result = test(&data, &native);
        fs::remove_dir_all(root)?;
        result
    }

    #[test]
    fn codex_imports_hooks_and_settings_without_writing_through_old_links() -> io::Result<()> {
        fixture(|data, native| {
            let config = native.join("config.toml");
            let private = data.join("config.toml");
            let hooks = native.join("hooks.json");
            fs::write(&config, "model='first'\n")?;
            symlink(&config, &private)?;
            fs::write(&hooks, "{}")?;
            settings(Provider::Codex, data, native)?;
            assert!(!private.is_symlink());
            assert_eq!(fs::read_to_string(data.join("hooks.json"))?, "{}");
            fs::write(&private, "model='private'\n")?;
            fs::write(
                &config,
                "model='second'\n[mcp_servers.test]\ncommand='example'",
            )?;
            fs::remove_file(hooks)?;
            settings(Provider::Codex, data, native)?;
            assert!(!data.join("hooks.json").exists());
            let parsed: toml::Table = toml::from_str(&fs::read_to_string(private)?).unwrap();
            assert_eq!(parsed["model"].as_str(), Some("private"));
            assert_eq!(
                parsed["mcp_servers"]["test"]["command"].as_str(),
                Some("example")
            );
            assert!(fs::read_to_string(config)?.contains("second"));
            Ok(())
        })
    }

    #[test]
    fn claude_inherits_only_user_mcp_and_preserves_private_changes() -> io::Result<()> {
        fixture(|data, native| {
            let source = native.with_file_name(".claude.json");
            let dest = data.join(".claude.json");
            fs::write(&source,json!({"oauthAccount":{"emailAddress":"original@example.org"},"projects":{"native":{}},"mcpServers":{"a":{"command":"first"},"b":{"command":"other"}}}).to_string())?;
            fs::write(&dest,json!({"oauthAccount":{"emailAddress":"personal@example.org"},"mcpServers":{"b":{"command":"local"}}}).to_string())?;
            fs::write(native.join("settings.json"),json!({"env":{"ANTHROPIC_AUTH_TOKEN":"skip","COLOR":"blue"},"apiKeyHelper":"skip","model":"user","theme":"light"}).to_string())?;
            fs::write(data.join("settings.json"), r#"{"model":"custom"}"#)?;
            settings(Provider::Claude, data, native)?;
            let load =
                || -> io::Result<Value> { Ok(serde_json::from_str(&fs::read_to_string(&dest)?)?) };
            let first = load()?;
            assert_eq!(
                first["oauthAccount"]["emailAddress"],
                "personal@example.org"
            );
            assert!(first.get("projects").is_none());
            assert_eq!(first["mcpServers"]["a"]["command"], "first");
            assert_eq!(first["mcpServers"]["b"]["command"], "local");
            assert_eq!(fs::metadata(&dest)?.permissions().mode() & 0o777, 0o600);
            let prefs: Value =
                serde_json::from_str(&fs::read_to_string(data.join("settings.json"))?)?;
            assert_eq!(
                prefs,
                json!({"model":"custom","theme":"light","env":{"COLOR":"blue"}})
            );
            fs::write(&source, r#"{"mcpServers":{"a":{"command":"second"}}}"#)?;
            settings(Provider::Claude, data, native)?;
            assert_eq!(load()?["mcpServers"]["a"]["command"], "second");
            fs::remove_file(&source)?;
            settings(Provider::Claude, data, native)?;
            assert_eq!(load()?["mcpServers"], json!({"b":{"command":"local"}}));
            Ok(())
        })
    }

    #[test]
    fn invalid_or_linked_claude_metadata_is_never_overwritten() -> io::Result<()> {
        fixture(|data, native| {
            let source = native.with_file_name(".claude.json");
            let dest = data.join(".claude.json");
            fs::write(&source, r#"{"mcpServers":{"foo":{}}}"#)?;
            fs::write(&dest, "not json")?;
            assert!(settings(Provider::Claude, data, native).is_err());
            assert_eq!(fs::read_to_string(&dest)?, "not json");
            fs::remove_file(&dest)?;
            symlink(&source, &dest)?;
            assert!(settings(Provider::Claude, data, native).is_err());
            assert!(dest.is_symlink());
            Ok(())
        })
    }
}
