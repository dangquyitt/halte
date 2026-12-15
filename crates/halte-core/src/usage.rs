//! Total the tokens recorded in local transcripts and estimate their API cost.

use crate::accounts::Accounts;
pub use crate::pricing::Prices;
use crate::pricing::Tokens;
use crate::provider::Provider;
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Time range of the requests to total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    /// Since midnight in the local time zone.
    Today,
    /// Every transcript still on disk.
    All,
}

struct Since(Option<jiff::Timestamp>);

impl Since {
    fn period(period: Period) -> io::Result<Self> {
        match period {
            Period::All => Ok(Self(None)),
            Period::Today => jiff::Zoned::now()
                .start_of_day()
                .map(|midnight| Self(Some(midnight.timestamp())))
                .map_err(io::Error::other),
        }
    }

    fn includes(&self, timestamp: Option<&str>) -> bool {
        self.0.is_none_or(|start| {
            timestamp
                .and_then(|text| text.parse::<jiff::Timestamp>().ok())
                .is_some_and(|time| time >= start)
        })
    }

    fn may_include_file(&self, modified: SystemTime) -> bool {
        self.0
            .is_none_or(|start| modified >= SystemTime::from(start))
    }
}

/// Tokens and estimated cost of local transcripts.
#[derive(Debug, Default, PartialEq)]
pub struct Usage {
    /// Input, cache and output tokens.
    pub tokens: u64,
    /// Cost at standard API list prices, excluding unpriced models.
    pub cost: f64,
    /// Tokens of models without a known price.
    pub unpriced_tokens: u64,
    /// Models without a known price.
    pub unpriced_models: BTreeSet<String>,
}

impl Usage {
    fn add(&mut self, request: &Request, prices: &Prices) {
        let tokens = request.tokens.total();
        if tokens == 0 {
            return;
        }
        self.tokens += tokens;
        match prices.cost(&request.model, request.tokens, request.fast) {
            Some(cost) => self.cost += cost,
            None => {
                self.unpriced_tokens += tokens;
                self.unpriced_models.insert(request.model.clone());
            }
        }
    }
}

struct Request {
    model: String,
    tokens: Tokens,
    fast: bool,
}

#[derive(Deserialize)]
struct ClaudeLine {
    timestamp: Option<String>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    message: ClaudeMessage,
}

#[derive(Deserialize)]
struct ClaudeMessage {
    id: Option<String>,
    model: String,
    usage: ClaudeUsage,
}

#[derive(Deserialize)]
struct ClaudeUsage {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_creation: Option<ClaudeCacheWrites>,
    speed: Option<String>,
}

#[derive(Deserialize)]
struct ClaudeCacheWrites {
    ephemeral_1h_input_tokens: Option<u64>,
}

impl From<ClaudeMessage> for Request {
    fn from(message: ClaudeMessage) -> Self {
        let usage = message.usage;
        let written = usage.cache_creation_input_tokens.unwrap_or(0);
        let long = usage
            .cache_creation
            .and_then(|writes| writes.ephemeral_1h_input_tokens)
            .unwrap_or(0)
            .min(written);
        Self {
            model: message.model,
            tokens: Tokens {
                input: usage.input_tokens.unwrap_or(0),
                cache_read: usage.cache_read_input_tokens.unwrap_or(0),
                cache_write_short: written - long,
                cache_write_long: long,
                output: usage.output_tokens.unwrap_or(0),
            },
            fast: usage.speed.as_deref() == Some("fast"),
        }
    }
}

#[derive(Deserialize)]
struct CodexLine {
    timestamp: Option<String>,
    payload: CodexPayload,
}

#[derive(Deserialize)]
struct CodexPayload {
    model: Option<String>,
    info: Option<CodexInfo>,
}

#[derive(Deserialize)]
struct CodexInfo {
    total_token_usage: CodexUsage,
    last_token_usage: CodexUsage,
}

#[derive(Deserialize, PartialEq)]
struct CodexUsage {
    input_tokens: u64,
    #[serde(default)]
    cached_input_tokens: u64,
    #[serde(default)]
    cache_write_input_tokens: u64,
    output_tokens: u64,
}

impl From<&CodexUsage> for Tokens {
    fn from(usage: &CodexUsage) -> Self {
        Self {
            input: usage
                .input_tokens
                .saturating_sub(usage.cached_input_tokens + usage.cache_write_input_tokens),
            cache_read: usage.cached_input_tokens,
            cache_write_short: usage.cache_write_input_tokens,
            cache_write_long: 0,
            output: usage.output_tokens,
        }
    }
}

impl Accounts {
    /// Total the transcripts of the original CLI, every managed profile and every group.
    ///
    /// Only transcripts still on disk count. Lines that cannot be parsed are skipped.
    ///
    /// # Errors
    /// A transcript directory or file could not be read.
    pub fn recorded_usage(&self, period: Period, prices: &Prices) -> io::Result<Usage> {
        let since = Since::period(period)?;
        let home =
            std::env::home_dir().ok_or_else(|| io::Error::other("missing home directory"))?;
        let native = home.join(format!(".{}", self.provider));
        let roots: &[PathBuf] = &match self.provider {
            Provider::Claude => vec![native.join("projects"), self.store.root().to_owned()],
            Provider::Codex => vec![
                native.join("sessions"),
                native.join("archived_sessions"),
                self.store.root().to_owned(),
            ],
        };
        let mut files = BTreeSet::new();
        for root in roots {
            match root.canonicalize() {
                Ok(root) => transcripts(&root, self.provider, &since, &mut files)?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        match self.provider {
            Provider::Claude => claude_usage(&files, &since, prices),
            Provider::Codex => codex_usage(&files, &since, prices),
        }
    }
}

/// Shorten a token count, for example to `13.8M`.
pub fn compact(tokens: u64) -> String {
    let scaled = |unit: f64| tokens as f64 / unit;
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..999_950 => format!("{:.1}K", scaled(1e3)),
        999_950..999_950_000 => format!("{:.1}M", scaled(1e6)),
        _ => format!("{:.2}B", scaled(1e9)),
    }
}

/// Format USD with cents and thousands separators.
pub fn dollars(cost: f64) -> String {
    let text = format!("{cost:.2}");
    let (whole, cents) = text.split_once('.').unwrap_or((&text, "00"));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("${grouped}.{cents}")
}

fn transcripts(
    dir: &Path,
    provider: Provider,
    since: &Since,
    files: &mut BTreeSet<PathBuf>,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            transcripts(&entry.path(), provider, since, files)?;
        } else if kind.is_file() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.ends_with(".jsonl")
                && (provider == Provider::Claude || name.starts_with("rollout-"))
                && since.may_include_file(entry.metadata()?.modified()?)
            {
                files.insert(entry.path());
            }
        }
    }
    Ok(())
}

fn for_each_line(path: &Path, mut visit: impl FnMut(&str)) -> io::Result<()> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut line = Vec::new();
    while reader.read_until(b'\n', &mut line)? > 0 {
        if let Ok(text) = std::str::from_utf8(&line) {
            visit(text);
        }
        line.clear();
    }
    Ok(())
}

// Claude Code writes one line per content block and copies lines into resumed
// sessions, each time with the usage of the whole request.
fn claude_usage(files: &BTreeSet<PathBuf>, since: &Since, prices: &Prices) -> io::Result<Usage> {
    let mut usage = Usage::default();
    let mut requests = HashMap::<(String, Option<String>), Request>::new();
    for file in files {
        for_each_line(file, |line| {
            if !line.contains("\"usage\"") {
                return;
            }
            let Ok(mut line) = serde_json::from_str::<ClaudeLine>(line) else {
                return;
            };
            if !since.includes(line.timestamp.as_deref()) {
                return;
            }
            let id = line.message.id.take();
            let request = Request::from(line.message);
            let Some(id) = id else {
                usage.add(&request, prices);
                return;
            };
            let key = (id, line.request_id);
            if requests
                .get(&key)
                .is_none_or(|known| known.tokens.output < request.tokens.output)
            {
                requests.insert(key, request);
            }
        })?;
    }
    requests
        .values()
        .for_each(|request| usage.add(request, prices));
    Ok(usage)
}

// Codex repeats an event when only its rate limits change. Forks start with the
// total of their parent, so each request counts through its own usage.
fn codex_usage(files: &BTreeSet<PathBuf>, since: &Since, prices: &Prices) -> io::Result<Usage> {
    let mut usage = Usage::default();
    for file in files {
        let mut model = None;
        let mut previous = None;
        for_each_line(file, |line| {
            let context = line.contains("\"type\":\"turn_context\"");
            if !context && !line.contains("\"type\":\"token_count\"") {
                return;
            }
            let Ok(CodexLine { timestamp, payload }) = serde_json::from_str(line) else {
                return;
            };
            if context {
                model = payload.model.or(model.take());
            }
            let Some(info) = payload.info else {
                return;
            };
            if previous.as_ref() == Some(&info.total_token_usage) {
                return;
            }
            if since.includes(timestamp.as_deref()) {
                usage.add(
                    &Request {
                        model: model.clone().unwrap_or_else(|| "unknown".to_owned()),
                        tokens: Tokens::from(&info.last_token_usage),
                        fast: false,
                    },
                    prices,
                );
            }
            previous = Some(info.total_token_usage);
        })?;
    }
    Ok(usage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pricing::built_in_prices;

    fn sample(name: &str, files: &[&[String]]) -> (PathBuf, BTreeSet<PathBuf>) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("test-usage-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let mut paths = BTreeSet::new();
        for (index, lines) in files.iter().enumerate() {
            let path = root.join(format!("rollout-{index}.jsonl"));
            fs::write(&path, lines.join("\n")).unwrap();
            paths.insert(path);
        }
        (root, paths)
    }

    fn claude(id: &str, model: &str, output: u64) -> String {
        format!(
            r#"{{"type":"assistant","requestId":"r","message":{{"id":"{id}","model":"{model}","usage":{{"input_tokens":100,"cache_read_input_tokens":1000,"cache_creation_input_tokens":50,"cache_creation":{{"ephemeral_1h_input_tokens":50}},"output_tokens":{output}}}}}}}"#
        )
    }

    fn context(model: &str) -> String {
        format!(r#"{{"type":"turn_context","payload":{{"model":"{model}"}}}}"#)
    }

    fn count(total: u64, last: u64) -> String {
        let usage = |input| {
            format!(r#"{{"input_tokens":{input},"cached_input_tokens":0,"output_tokens":10}}"#)
        };
        format!(
            r#"{{"type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{},"last_token_usage":{}}}}}}}"#,
            usage(total),
            usage(last)
        )
    }

    #[test]
    fn claude_requests_count_once_across_lines_and_files() {
        let (root, files) = sample(
            "claude",
            &[
                &[
                    claude("a", "claude-opus-5-5", 1),
                    claude("a", "claude-opus-5-5", 200),
                    "{\"usage\" broken".to_owned(),
                    r#"{"type":"user","message":{"content":"\"usage\""}}"#.to_owned(),
                ],
                &[
                    claude("a", "claude-opus-5-5", 200),
                    claude("b", "future-model", 10),
                ],
            ],
        );
        let usage = claude_usage(&files, &Since(None), &built_in_prices()).unwrap();
        assert_eq!(usage.tokens, 1_350 + 1_160);
        assert_eq!(usage.unpriced_tokens, 1_160);
        assert!(usage.unpriced_models.contains("future-model"));
        assert!((usage.cost - 0.005).abs() < 1e-9, "{}", usage.cost);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn codex_counts_each_request_under_its_model() {
        let (root, files) = sample(
            "codex",
            &[
                &[
                    context("gpt-6.2-sol"),
                    count(1_000, 1_000),
                    count(1_000, 1_000),
                    context("future-model"),
                    count(3_000, 2_000),
                    r#"{"type":"event_msg","payload":{"type":"token_count","info":null}}"#
                        .to_owned(),
                ],
                &[context("gpt-6.2-sol"), count(900_000, 500)],
            ],
        );
        let usage = codex_usage(&files, &Since(None), &built_in_prices()).unwrap();
        assert_eq!(usage.tokens, 1_010 + 2_010 + 510);
        assert_eq!(usage.unpriced_tokens, 2_010);
        assert!((usage.cost - 0.0032).abs() < 1e-9, "{}", usage.cost);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn requests_before_the_start_are_left_out() {
        let start = Since(Some("2026-12-14T17:00:00Z".parse().unwrap()));
        let cases = [
            ("just before", Some("2026-12-14T16:59:59.999Z"), false),
            ("at the start", Some("2026-12-14T17:00:00.000Z"), true),
            ("other offset", Some("2026-12-15T00:30:00+07:00"), true),
            ("missing", None, false),
            ("invalid", Some("yesterday"), false),
        ];
        for (name, timestamp, expected) in cases {
            assert_eq!(start.includes(timestamp), expected, "{name}");
            assert!(Since(None).includes(timestamp), "{name}");
        }
    }

    #[test]
    fn codex_keeps_the_model_chosen_before_the_start() {
        let at = |time: &str, line: String| {
            line.replacen('{', &format!(r#"{{"timestamp":"{time}","#), 1)
        };
        let (root, files) = sample(
            "midnight",
            &[&[
                at("2026-12-14T16:00:00Z", context("gpt-6.2-sol")),
                at("2026-12-14T16:00:01Z", count(1_000, 1_000)),
                at("2026-12-14T18:00:00Z", count(1_000, 1_000)),
                at("2026-12-14T18:00:01Z", count(1_500, 500)),
            ]],
        );
        let start = Since(Some("2026-12-14T17:00:00Z".parse().unwrap()));
        let usage = codex_usage(&files, &start, &built_in_prices()).unwrap();
        assert_eq!(usage.tokens, 510);
        assert_eq!(usage.unpriced_tokens, 0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn amounts_are_readable() {
        let tokens = [
            (999, "999"),
            (1_500, "1.5K"),
            (999_960, "1.0M"),
            (12_340_000, "12.3M"),
            (2_810_000_000, "2.81B"),
        ];
        for (value, expected) in tokens {
            assert_eq!(compact(value), expected);
        }
        let costs = [
            (0.0, "$0.00"),
            (999.5, "$999.50"),
            (1_234_567.891, "$1,234,567.89"),
        ];
        for (value, expected) in costs {
            assert_eq!(dollars(value), expected);
        }
    }
}
