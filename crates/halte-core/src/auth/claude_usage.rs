//! Claude subscription usage from Anthropic's OAuth usage endpoint.
//!
//! The endpoint is undocumented and rate limited. Callers cache results and
//! respect the retry delay returned in [`Live::RateLimited`]. The access token is
//! read for one request and never stored. Halte never refreshes it, because a
//! refresh would rotate the token that Claude Code itself depends on.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const OAUTH_BETA: &str = "oauth-2025-04-20";
const KEYCHAIN_SERVICE: &str = "Claude Code-credentials";
const DEFAULT_RETRY_SECONDS: u64 = 15 * 60;

pub(crate) enum Live {
    Usage(Value),
    RateLimited(u64),
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

pub(crate) fn keychain_service(config_dir: Option<&Path>) -> String {
    let Some(dir) = config_dir else {
        return KEYCHAIN_SERVICE.to_owned();
    };
    let digest = Sha256::digest(dir.as_os_str().as_encoded_bytes());
    let hex: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("{KEYCHAIN_SERVICE}-{hex}")
}

fn claude_home(config_dir: Option<&Path>) -> io::Result<PathBuf> {
    match config_dir {
        Some(dir) => Ok(dir.to_path_buf()),
        None => std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(".claude"))
            .ok_or_else(|| io::Error::other("HOME is not set")),
    }
}

#[cfg(target_os = "macos")]
fn keychain(service: &str) -> io::Result<Vec<u8>> {
    let output = std::process::Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", service, "-w"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            "no Claude login in the Keychain, or access was denied",
        ));
    }
    Ok(output.stdout)
}

#[cfg(not(target_os = "macos"))]
fn keychain(_: &str) -> io::Result<Vec<u8>> {
    Err(io::Error::other("no Claude credentials file"))
}

fn access_token(config_dir: Option<&Path>) -> io::Result<String> {
    let file = claude_home(config_dir)?.join(".credentials.json");
    let raw = match std::fs::read(&file) {
        Ok(raw) => raw,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            keychain(&keychain_service(config_dir))?
        }
        Err(error) => return Err(error),
    };
    token_from(&raw, now_millis())
}

pub(crate) fn token_from(raw: &[u8], now: u128) -> io::Result<String> {
    let credentials: Value = serde_json::from_slice(raw)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "unreadable Claude credentials"))?;
    let oauth = &credentials["claudeAiOauth"];
    let token = oauth["accessToken"]
        .as_str()
        .filter(|token| !token.is_empty())
        .ok_or_else(|| io::Error::other("Claude credentials have no subscription token"))?;
    if oauth["expiresAt"]
        .as_u64()
        .is_some_and(|expires| u128::from(expires) <= now + 60_000)
    {
        return Err(io::Error::other(
            "the Claude login token expired; open Claude once to refresh it",
        ));
    }
    Ok(token.to_owned())
}

pub(crate) fn fetch(config_dir: Option<&Path>) -> io::Result<Live> {
    let token = access_token(config_dir)?;
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .http_status_as_error(false)
            .build(),
    );
    let mut response = agent
        .get(USAGE_URL)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Accept", "application/json")
        .header("anthropic-beta", OAUTH_BETA)
        .header("User-Agent", concat!("halte/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|error| io::Error::other(format!("could not reach Anthropic: {error}")))?;
    let status = response.status().as_u16();
    if status == 429 {
        let retry = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(DEFAULT_RETRY_SECONDS);
        return Ok(Live::RateLimited(retry.max(60)));
    }
    if status == 401 || status == 403 {
        return Err(io::Error::other(
            "Anthropic rejected the Claude login; sign in to Claude again",
        ));
    }
    if !(200..300).contains(&status) {
        return Err(io::Error::other(format!(
            "Anthropic usage request failed ({status})"
        )));
    }
    let mut body = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(1024 * 1024)
        .read_to_end(&mut body)?;
    let usage = serde_json::from_slice(&body)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid usage response"))?;
    Ok(Live::Usage(usage))
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub(crate) fn timestamp(value: &Value) -> Option<u64> {
    if let Some(seconds) = value.as_u64() {
        return Some(if seconds > 10_000_000_000 {
            seconds / 1000
        } else {
            seconds
        });
    }
    let text = value.as_str()?;
    let field = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (field(0..4)?, field(5..7)?, field(8..10)?);
    let (hour, minute, second) = (field(11..13)?, field(14..16)?, field(17..19)?);
    let rest = text
        .get(19..)?
        .trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match rest {
        "" | "Z" | "z" => 0,
        zone => {
            let sign = match zone.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let hours = zone.get(1..3)?.parse::<i64>().ok()?;
            let minutes = zone.get(4..6).map_or(Some(0), |m| m.parse::<i64>().ok())?;
            sign * (hours * 3600 + minutes * 60)
        }
    };
    let seconds =
        days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second - offset;
    u64::try_from(seconds).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keychain_service_follows_the_config_directory() {
        let cases = [
            ("default home", None, "Claude Code-credentials"),
            (
                "profile",
                Some(Path::new("/tmp/profile/data")),
                "Claude Code-credentials-",
            ),
        ];
        for (name, dir, prefix) in cases {
            let service = keychain_service(dir);
            assert!(service.starts_with(prefix), "{name}: {service}");
        }
        let hashed = keychain_service(Some(Path::new("/tmp/profile/data")));
        assert_eq!(hashed.len(), "Claude Code-credentials-".len() + 8);
    }

    #[test]
    fn token_must_exist_and_be_current() {
        let now = 1_000_000;
        let cases = [
            (
                "valid",
                json!({"claudeAiOauth": {"accessToken": "t", "expiresAt": 2_000_000}}),
                Some("t"),
            ),
            (
                "no expiry",
                json!({"claudeAiOauth": {"accessToken": "t"}}),
                Some("t"),
            ),
            (
                "expired",
                json!({"claudeAiOauth": {"accessToken": "t", "expiresAt": 1_030_000}}),
                None,
            ),
            ("missing", json!({"claudeAiOauth": {}}), None),
            ("api key login", json!({}), None),
        ];
        for (name, credentials, expected) in cases {
            let token = token_from(credentials.to_string().as_bytes(), now).ok();
            assert_eq!(token.as_deref(), expected, "{name}");
        }
    }

    #[test]
    fn timestamps_accept_iso_and_epoch() {
        let cases = [
            ("utc", json!("2026-12-13T15:00:00Z"), Some(1_797_174_000)),
            (
                "fraction and offset",
                json!("2026-12-13T22:00:00.123456+07:00"),
                Some(1_797_174_000),
            ),
            (
                "negative offset",
                json!("2026-12-13T10:00:00-05:00"),
                Some(1_797_174_000),
            ),
            (
                "epoch seconds",
                json!(1_797_174_000_u64),
                Some(1_797_174_000),
            ),
            (
                "epoch millis",
                json!(1_797_174_000_000_u64),
                Some(1_797_174_000),
            ),
            ("garbage", json!("soon"), None),
        ];
        for (name, value, expected) in cases {
            assert_eq!(timestamp(&value), expected, "{name}");
        }
    }
}
