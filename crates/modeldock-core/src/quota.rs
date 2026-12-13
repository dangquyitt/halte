//! Codex app-server rate limits and per-profile Claude status line reports.
use crate::{Profile, accounts::Accounts, auth::codex, provider::Provider, storage};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::{self, Read},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Usage reported by a provider for one limit window.
#[derive(Serialize, Deserialize)]
pub struct Window {
    /// Provider window label.
    pub name: String,
    /// Percentage consumed.
    pub used: f64,
    /// Reset time in Unix seconds.
    pub reset: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    observed: u64,
    windows: Vec<Window>,
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn windows(value: &Value, claude: bool) -> io::Result<Vec<Window>> {
    let (names, used, reset) = if claude {
        (["five_hour", "seven_day"], "used_percentage", "resets_at")
    } else {
        (["primary", "secondary"], "usedPercent", "resetsAt")
    };
    let mut result = vec![];
    for name in names {
        let w = &value[name];
        if w.is_null() {
            continue;
        }
        let used = w[used]
            .as_f64()
            .filter(|p| (0.0..=100.0).contains(p))
            .ok_or_else(|| io::Error::other("invalid usage percentage"))?;
        result.push(Window {
            name: name.into(),
            used,
            reset: w[reset].as_u64(),
        });
    }
    if result.is_empty() {
        return Err(io::Error::other("provider did not report usage limits"));
    }
    Ok(result)
}

impl Accounts {
    /// Enable or disable quota checks at managed launch.
    pub fn auto(&self, on: bool) -> io::Result<()> {
        let _lock = self.store.lock()?;
        storage::save(
            &self.options.with_extension("auto"),
            if on { "on" } else { "off" },
        )
    }

    /// Record only numeric Claude usage fields, tied to the launching profile.
    pub fn record_usage(&self, input: impl Read) -> io::Result<()> {
        if self.provider != Provider::Claude {
            return Err(io::Error::other("only Claude uses status line input"));
        }
        let dir = std::env::var_os("MODELDOCK_PROFILE_DIR")
            .ok_or_else(|| io::Error::other("requires a managed Claude session"))?;
        let data = Path::new(&dir);
        if !self
            .list()?
            .iter()
            .any(|p| self.store.data_dir(p).is_ok_and(|d| d == data))
        {
            return Err(io::Error::other("unknown Claude profile"));
        }
        let input: Value = serde_json::from_reader(input.take(1024 * 1024))
            .map_err(|_| io::Error::other("invalid status line input"))?;
        if input["rate_limits"].is_null() {
            return Ok(());
        }
        let windows = windows(&input["rate_limits"], true)?;
        let snapshot = Snapshot {
            observed: now(),
            windows,
        };
        storage::save(
            &data.with_file_name("usage.json"),
            &serde_json::to_string(&snapshot)?,
        )
    }

    /// Read the selected managed account's usage. Never infer zero from missing data.
    pub fn quota(&self) -> io::Result<Vec<Window>> {
        self.usage(
            &self
                .current()?
                .ok_or_else(|| io::Error::other("select a managed account first"))?,
        )
    }

    fn usage(&self, p: &Profile) -> io::Result<Vec<Window>> {
        let data = self.store.data_dir(p)?;
        match self.provider {
            Provider::Codex => {
                let account = codex::query(&data, true)?
                    .ok_or_else(|| io::Error::other("Codex signed out"))?;
                if !account["email"]
                    .as_str()
                    .is_some_and(|e| e.eq_ignore_ascii_case(&p.email))
                {
                    return Err(io::Error::other("Codex identity mismatch"));
                }
                windows(&account["limits"], false)
            }
            Provider::Claude => {
                let raw=fs::read(data.with_file_name("usage.json")).map_err(|_| {
                    io::Error::other("no usage yet; configure modeldock quota claude --record in the Claude status line")
                })?;
                let report: Snapshot = serde_json::from_slice(&raw)?;
                if now()
                    .checked_sub(report.observed)
                    .is_none_or(|age| age > 900)
                    || report.windows.is_empty()
                    || report.windows.iter().any(|w| {
                        !(0.0..=100.0).contains(&w.used) || w.reset.is_some_and(|t| t <= now())
                    })
                {
                    return Err(io::Error::other(
                        "stale Claude usage; wait for a new status line update",
                    ));
                }
                Ok(report.windows)
            }
        }
    }

    pub(crate) fn choose_available(&self, current: Profile) -> io::Result<Profile> {
        let Ok(limits) = self.usage(&current) else {
            return Ok(current);
        };
        if !limits.iter().any(|w| w.used >= 100.0)
            || limits.iter().any(|w| w.reset.is_some_and(|t| t <= now()))
        {
            return Ok(current);
        }
        for other in self.list()? {
            if other.id == current.id {
                continue;
            }
            let Ok(available) = self.usage(&other) else {
                continue;
            };
            if available
                .iter()
                .any(|w| w.used >= 100.0 || w.reset.is_some_and(|t| t <= now()))
                || !limits
                    .iter()
                    .all(|w| available.iter().any(|a| a.name == w.name))
            {
                continue;
            }
            let data = self.store.data_dir(&other)?;
            if self.provider == Provider::Claude
                && !self
                    .provider
                    .signed_in_email(&data)
                    .ok()
                    .flatten()
                    .is_some_and(|e| e.eq_ignore_ascii_case(&other.email))
            {
                continue;
            }
            let _lock = self.store.lock()?;
            if !self.enabled("auto")?
                || self.current()?.is_none_or(|p| p.id != current.id)
                || !self.list()?.iter().any(|p| p.id == other.id)
            {
                return Err(io::Error::other("selection changed; retry the launch"));
            }
            self.store.select(&other.id)?;
            eprintln!(
                "modeldock: {} limit reached; switched to {}",
                self.provider, other.email
            );
            return Ok(other);
        }
        eprintln!("modeldock: limit reached; no verified alternative available");
        Ok(current)
    }
}
