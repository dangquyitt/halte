//! Codex app-server rate limits and per-profile Claude status line reports.
use crate::{
    Profile,
    accounts::Accounts,
    auth::{claude_usage, codex},
    provider::Provider,
    storage,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::{self, Read},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Usage reported by a provider for one limit window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// Provider window label.
    pub name: String,
    /// Percentage consumed.
    pub used: f64,
    /// Reset time in Unix seconds.
    pub reset: Option<u64>,
}

impl Window {
    /// Human-readable window length, such as `5-hour` or `weekly`.
    pub fn label(&self) -> &str {
        match self.name.as_str() {
            "five_hour" | "primary" => "5-hour",
            "seven_day" | "secondary" => "weekly",
            other => other,
        }
    }
}

/// Usage saved by an earlier check, with the Unix time it was observed.
pub struct CachedQuota {
    /// Unix seconds when the provider reported these windows.
    pub observed: u64,
    /// Windows as reported at that time.
    pub windows: Vec<Window>,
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

const LIVE_TTL_SECONDS: u64 = 10 * 60;
const STALE_SECONDS: u64 = 15 * 60;

fn rate_limited(seconds: u64) -> io::Error {
    io::Error::other(format!(
        "Anthropic is limiting usage checks; next try in {}m",
        seconds.div_ceil(60)
    ))
}

fn fresh_snapshot(path: &Path, max_age: u64) -> Option<Vec<Window>> {
    let report: Snapshot = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let now = now();
    let usable = now
        .checked_sub(report.observed)
        .is_some_and(|age| age <= max_age)
        && !report.windows.is_empty()
        && report
            .windows
            .iter()
            .all(|w| (0.0..=100.0).contains(&w.used) && w.reset.is_none_or(|t| t > now));
    usable.then_some(report.windows)
}

fn api_windows(value: &Value) -> io::Result<Vec<Window>> {
    let windows: Vec<Window> = ["five_hour", "seven_day"]
        .into_iter()
        .filter_map(|name| {
            let window = &value[name];
            let used = window["utilization"].as_f64()?;
            (0.0..=100.0).contains(&used).then(|| Window {
                name: name.into(),
                used,
                reset: claude_usage::timestamp(&window["resets_at"]),
            })
        })
        .collect();
    if windows.is_empty() {
        return Err(io::Error::other("Anthropic reported no usage windows"));
    }
    Ok(windows)
}

impl Accounts {
    /// Enable or disable quota checks at managed launch.
    pub fn auto(&self, on: bool) -> io::Result<()> {
        let _lock = self.store.lock()?;
        crate::settings::set(&self.settings, &self.options, self.provider, on)
    }

    /// Report whether quota checks run before managed launches.
    pub fn auto_enabled(&self) -> io::Result<bool> {
        crate::settings::enabled(&self.settings, self.provider)
    }

    /// Save and return usage for the launching Claude profile, independently of the default.
    pub fn record_usage(&self, input: impl Read) -> io::Result<Vec<Window>> {
        if self.provider != Provider::Claude {
            return Err(io::Error::other("only Claude uses status line input"));
        }
        crate::paths::private_tree(&self.cache)?;
        let dir = std::env::var_os("HALTE_PROFILE_DIR")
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
            return Ok(Vec::new());
        }
        let windows = windows(&input["rate_limits"], true)?;
        let snapshot = Snapshot {
            observed: now(),
            windows,
        };
        storage::save(
            &self.snapshot_path(data),
            &serde_json::to_string(&snapshot)?,
        )?;
        Ok(snapshot.windows)
    }

    /// Read the selected managed account's usage. Never infer zero from missing data.
    ///
    /// Codex asks its app server. Claude reuses a reading younger than ten minutes
    /// and otherwise asks Anthropic's OAuth usage endpoint, honoring rate limits.
    pub fn quota(&self) -> io::Result<Vec<Window>> {
        self.read_quota(self.current()?)
    }

    /// Read usage without switching defaults. None selects the original CLI.
    ///
    /// # Errors
    ///
    /// The profile is unavailable or the provider could not report usage.
    pub fn quota_for(&self, id: Option<&str>) -> io::Result<Vec<Window>> {
        self.read_quota(id.map(|id| self.resolve(id)).transpose()?)
    }

    fn read_quota(&self, profile: Option<Profile>) -> io::Result<Vec<Window>> {
        match (profile, self.provider) {
            (Some(profile), Provider::Codex) => self.usage(&profile),
            (None, Provider::Codex) => {
                let account = codex::query(None, true)?
                    .ok_or_else(|| io::Error::other("the system Codex login is signed out"))?;
                let windows = windows(&account["limits"], false)?;
                self.save_snapshot(&self.cache.join("native.json"), &windows)?;
                Ok(windows)
            }
            (profile, Provider::Claude) => {
                let data = profile.map(|p| self.store.data_dir(&p)).transpose()?;
                let path = match &data {
                    Some(data) => self.snapshot_path(data),
                    None => self.cache.join("native.json"),
                };
                self.claude_live(&path, data.as_deref())
            }
        }
    }

    fn claude_live(&self, path: &Path, config_dir: Option<&Path>) -> io::Result<Vec<Window>> {
        if let Some(windows) = fresh_snapshot(path, LIVE_TTL_SECONDS) {
            return Ok(windows);
        }
        crate::paths::private_tree(&self.cache)?;
        let backoff = path.with_extension("backoff");
        if let Some(until) = fs::read_to_string(&backoff)
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|until| *until > now())
        {
            return Err(rate_limited(until - now()));
        }
        match claude_usage::fetch(config_dir)? {
            claude_usage::Live::Usage(value) => {
                let windows = api_windows(&value)?;
                self.save_snapshot(path, &windows)?;
                Ok(windows)
            }
            claude_usage::Live::RateLimited(seconds) => {
                storage::save(&backoff, &(now() + seconds).to_string())?;
                Err(rate_limited(seconds))
            }
        }
    }

    fn save_snapshot(&self, path: &Path, windows: &[Window]) -> io::Result<()> {
        crate::paths::private_tree(&self.cache)?;
        let snapshot = Snapshot {
            observed: now(),
            windows: windows.to_vec(),
        };
        storage::save(path, &serde_json::to_string(&snapshot)?)
    }

    pub(crate) fn clear_snapshot(&self, id: &str) -> io::Result<()> {
        for ext in ["json", "backoff"] {
            match std::fs::remove_file(self.cache.join(format!("{id}.{ext}"))) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    fn snapshot_path(&self, data: &Path) -> std::path::PathBuf {
        let id = data
            .parent()
            .and_then(Path::file_name)
            .expect("validated profile home");
        let mut name = id.to_os_string();
        name.push(".json");
        self.cache.join(name)
    }

    /// Return the last usage saved for the selected profile without contacting the provider.
    ///
    /// Snapshots with a window that has already reset are ignored.
    ///
    /// # Errors
    ///
    /// The selection or the profile directory could not be read.
    pub fn cached_quota(&self) -> io::Result<Option<CachedQuota>> {
        self.read_cache(self.current()?)
    }

    /// Read cached usage for a profile or the original CLI without switching defaults.
    ///
    /// # Errors
    ///
    /// The profile or its data directory is unavailable.
    pub fn cached_quota_for(&self, id: Option<&str>) -> io::Result<Option<CachedQuota>> {
        self.read_cache(id.map(|id| self.resolve(id)).transpose()?)
    }

    fn read_cache(&self, profile: Option<Profile>) -> io::Result<Option<CachedQuota>> {
        let path = match profile {
            Some(profile) => self.snapshot_path(&self.store.data_dir(&profile)?),
            None => self.cache.join("native.json"),
        };
        let Ok(raw) = fs::read(path) else {
            return Ok(None);
        };
        let Ok(snapshot) = serde_json::from_slice::<Snapshot>(&raw) else {
            return Ok(None);
        };
        let now = now();
        if snapshot.windows.is_empty()
            || snapshot
                .windows
                .iter()
                .any(|w| w.reset.is_some_and(|t| t <= now))
        {
            return Ok(None);
        }
        Ok(Some(CachedQuota {
            observed: snapshot.observed,
            windows: snapshot.windows,
        }))
    }

    fn usage(&self, p: &Profile) -> io::Result<Vec<Window>> {
        let data = self.store.data_dir(p)?;
        match self.provider {
            Provider::Codex => {
                let account = codex::query(Some(&data), true)?
                    .ok_or_else(|| io::Error::other("Codex signed out"))?;
                if !account["email"]
                    .as_str()
                    .is_some_and(|e| e.eq_ignore_ascii_case(&p.email))
                {
                    return Err(io::Error::other("Codex identity mismatch"));
                }
                let windows = windows(&account["limits"], false)?;
                self.save_snapshot(&self.snapshot_path(&data), &windows)?;
                Ok(windows)
            }
            Provider::Claude => fresh_snapshot(&self.snapshot_path(&data), STALE_SECONDS)
                .ok_or_else(|| {
                    io::Error::other("stale Claude usage; open the quota view to refresh it")
                }),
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
            if !crate::settings::enabled(&self.settings, self.provider)?
                || self.current()?.is_none_or(|p| p.id != current.id)
                || !self.list()?.iter().any(|p| p.id == other.id)
            {
                return Err(io::Error::other("selection changed; retry the launch"));
            }
            self.store.select(&other.id)?;
            eprintln!(
                "halte: {} limit reached; switched to {}",
                self.provider, other.email
            );
            return Ok(other);
        }
        eprintln!("halte: limit reached; no verified alternative available");
        Ok(current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn api_windows_read_percent_utilization() {
        let cases = [
            (
                "both windows",
                json!({
                    "five_hour": {"utilization": 23.0, "resets_at": "2026-12-13T15:00:00Z"},
                    "seven_day": {"utilization": 51.5, "resets_at": null},
                    "seven_day_opus": null
                }),
                Some(vec![
                    ("five_hour", 23.0, Some(1_797_174_000)),
                    ("seven_day", 51.5, None),
                ]),
            ),
            (
                "out of range",
                json!({"five_hour": {"utilization": 140.0}}),
                None,
            ),
            ("empty", json!({}), None),
        ];
        for (name, value, expected) in cases {
            let actual = api_windows(&value).ok().map(|windows| {
                windows
                    .into_iter()
                    .map(|w| (w.name, w.used, w.reset))
                    .collect::<Vec<_>>()
            });
            let expected = expected.map(|rows| {
                rows.into_iter()
                    .map(|(n, u, r)| (n.to_owned(), u, r))
                    .collect::<Vec<_>>()
            });
            assert_eq!(actual, expected, "{name}");
        }
    }

    #[test]
    fn fresh_snapshot_rejects_old_or_reset_windows() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("test-snapshot-{}.json", std::process::id()));
        let now = now();
        let window = |used: f64, reset: Option<u64>| Window {
            name: "five_hour".into(),
            used,
            reset,
        };
        let cases = [
            ("fresh", now - 60, window(10.0, Some(now + 600)), true),
            ("too old", now - 3_600, window(10.0, Some(now + 600)), false),
            (
                "already reset",
                now - 60,
                window(10.0, Some(now - 1)),
                false,
            ),
            ("no reset time", now - 60, window(10.0, None), true),
        ];
        let mut results = Vec::new();
        for (name, observed, window, expected) in cases {
            let snapshot = Snapshot {
                observed,
                windows: vec![window],
            };
            fs::write(&path, serde_json::to_string(&snapshot).unwrap()).unwrap();
            results.push((name, fresh_snapshot(&path, 600).is_some(), expected));
        }
        fs::remove_file(&path).unwrap();
        for (name, actual, expected) in results {
            assert_eq!(actual, expected, "{name}");
        }
    }
}
