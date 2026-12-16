//! Total the tokens recorded in local transcripts and estimate their API cost.

pub mod table;

use crate::accounts::Accounts;
pub use crate::pricing::Prices;
use crate::pricing::{Speed, Tokens};
use crate::provider::Provider;
use jiff::ToSpan;
use jiff::tz::TimeZone;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Time range of the requests to total, in the local time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Period {
    /// Since midnight.
    Today,
    /// Since Monday at midnight.
    Week,
    /// Since midnight on the first day of the month.
    Month,
    /// Every transcript still on disk.
    All,
}

impl Period {
    /// Short name for display.
    pub fn label(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Week => "This week",
            Self::Month => "This month",
            Self::All => "All transcripts on this computer",
        }
    }

    fn start(self, now: &jiff::Zoned) -> Result<Option<jiff::Timestamp>, jiff::Error> {
        let today = now.date();
        let first = match self {
            Self::Today => today,
            Self::Week => monday(today)?,
            Self::Month => today.first_of_month(),
            Self::All => return Ok(None),
        };
        let midnight = first.to_zoned(now.time_zone().clone())?;
        Ok(Some(midnight.timestamp()))
    }
}

struct Since(Option<jiff::Timestamp>);

impl Since {
    fn period(period: Period) -> io::Result<Self> {
        period
            .start(&jiff::Zoned::now())
            .map(Self)
            .map_err(io::Error::other)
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
    /// The same usage split by local date (`YYYY-MM-DD`) and model.
    ///
    /// Requests without a readable time use the date `unknown`.
    pub details: BTreeMap<(String, String), Detail>,
    /// Files and directories that could not be read, so their usage is missing.
    pub unreadable: u64,
}

/// Calendar unit that groups [`Usage::details`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grouping {
    /// One group per day, named `YYYY-MM-DD`.
    Daily,
    /// One group per week, named after its Monday.
    Weekly,
    /// One group per month, named `YYYY-MM`.
    Monthly,
}

impl Grouping {
    fn name(self, day: &str) -> String {
        let Ok(date) = day.parse::<jiff::civil::Date>() else {
            return day.to_owned();
        };
        match self {
            Self::Daily => day.to_owned(),
            Self::Weekly => monday(date).map_or_else(|_| day.to_owned(), |date| date.to_string()),
            Self::Monthly => date.strftime("%Y-%m").to_string(),
        }
    }
}

fn monday(date: jiff::civil::Date) -> Result<jiff::civil::Date, jiff::Error> {
    date.checked_sub(i64::from(date.weekday().to_monday_zero_offset()).days())
}

/// Usage of one model in one day, week or month.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Detail {
    /// Input tokens outside the cache.
    pub input: u64,
    /// Output tokens.
    pub output: u64,
    /// Tokens written to the cache.
    pub cache_write: u64,
    /// Tokens read from the cache.
    pub cache_read: u64,
    /// Cost at standard API list prices, or `None` without a known price.
    pub cost: Option<f64>,
}

impl Detail {
    /// Input, cache and output tokens.
    pub fn tokens(&self) -> u64 {
        self.input + self.output + self.cache_write + self.cache_read
    }

    /// Add the usage of another row. An unknown cost adds nothing.
    pub fn add(&mut self, other: &Self) {
        self.input += other.input;
        self.output += other.output;
        self.cache_write += other.cache_write;
        self.cache_read += other.cache_read;
        if let Some(cost) = other.cost {
            *self.cost.get_or_insert(0.0) += cost;
        }
    }
}

impl Usage {
    /// Combine [`details`](Self::details) by day, week or month, then by model.
    pub fn grouped(&self, grouping: Grouping) -> BTreeMap<(String, String), Detail> {
        let mut groups = BTreeMap::<_, Detail>::new();
        for ((day, model), detail) in &self.details {
            groups
                .entry((grouping.name(day), model.clone()))
                .or_default()
                .add(detail);
        }
        groups
    }

    fn add(&mut self, request: &Request, prices: &Prices) {
        let tokens = request.tokens.total();
        if tokens == 0 {
            return;
        }
        self.tokens += tokens;
        let detail = self
            .details
            .entry((request.day.clone(), request.model.clone()))
            .or_default();
        detail.input += request.tokens.input;
        detail.output += request.tokens.output;
        detail.cache_write += request.tokens.cache_write_short + request.tokens.cache_write_long;
        detail.cache_read += request.tokens.cache_read;
        match prices.cost(&request.model, request.tokens, request.speed) {
            Some(cost) => {
                self.cost += cost;
                *detail.cost.get_or_insert(0.0) += cost;
            }
            None => {
                self.unpriced_tokens += tokens;
                self.unpriced_models.insert(request.model.clone());
            }
        }
    }
}

fn local_day(timestamp: Option<&str>, zone: TimeZone) -> String {
    timestamp
        .and_then(|text| text.parse::<jiff::Timestamp>().ok())
        .map_or_else(
            || "unknown".to_owned(),
            |time| time.to_zoned(zone).date().to_string(),
        )
}

struct Request {
    day: String,
    model: String,
    tokens: Tokens,
    speed: Speed,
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

impl Request {
    fn claude(timestamp: Option<&str>, message: ClaudeMessage) -> Self {
        let usage = message.usage;
        let written = usage.cache_creation_input_tokens.unwrap_or(0);
        let long = usage
            .cache_creation
            .and_then(|writes| writes.ephemeral_1h_input_tokens)
            .unwrap_or(0)
            .min(written);
        Self {
            day: local_day(timestamp, TimeZone::system()),
            model: message.model,
            tokens: Tokens {
                input: usage.input_tokens.unwrap_or(0),
                cache_read: usage.cache_read_input_tokens.unwrap_or(0),
                cache_write_short: written - long,
                cache_write_long: long,
                output: usage.output_tokens.unwrap_or(0),
            },
            speed: match usage.speed.as_deref() {
                Some("fast") => Speed::Fast,
                _ => Speed::Standard,
            },
        }
    }
}

#[derive(Deserialize)]
struct CodexLine {
    timestamp: Option<String>,
    #[serde(rename = "type")]
    kind: String,
    payload: CodexPayload,
}

#[derive(Deserialize)]
struct CodexPayload {
    model: Option<String>,
    info: Option<CodexInfo>,
    thread_settings: Option<HashMap<String, Value>>,
    response_id: Option<String>,
    usage: Option<CodexUsage>,
    compaction_response_id: Option<String>,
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
    /// [`Usage::unreadable`] counts files and directories that could not be read.
    ///
    /// # Errors
    /// The home directory is unknown or the period cannot be computed.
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
        let mut scan = Scan {
            provider: self.provider,
            since: &since,
            files: BTreeSet::new(),
            unreadable: 0,
        };
        for root in roots {
            let found = root.canonicalize().and_then(|root| scan.directory(&root));
            scan.unreadable += failures(&found);
        }
        let mut usage = match self.provider {
            Provider::Claude => claude_usage(&scan.files, &since, prices),
            Provider::Codex => codex_usage(&scan.files, &since, prices),
        };
        usage.unreadable += scan.unreadable;
        Ok(usage)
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
    format!("${}.{cents}", thousands(whole))
}

/// Format a token count with thousands separators.
pub fn exact(tokens: u64) -> String {
    thousands(&tokens.to_string())
}

fn thousands(whole: &str) -> String {
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

// Transcripts can disappear during a scan because the providers delete old ones.
fn failures(result: &io::Result<()>) -> u64 {
    match result {
        Err(e) if e.kind() != io::ErrorKind::NotFound => 1,
        _ => 0,
    }
}

struct Scan<'a> {
    provider: Provider,
    since: &'a Since,
    files: BTreeSet<PathBuf>,
    unreadable: u64,
}

impl Scan<'_> {
    fn directory(&mut self, dir: &Path) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let visited = self.entry(&entry?);
            self.unreadable += failures(&visited);
        }
        Ok(())
    }

    fn entry(&mut self, entry: &fs::DirEntry) -> io::Result<()> {
        let kind = entry.file_type()?;
        if kind.is_dir() {
            return self.directory(&entry.path());
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if kind.is_file()
            && name.ends_with(".jsonl")
            && (self.provider == Provider::Claude || name.starts_with("rollout-"))
            && self.since.may_include_file(entry.metadata()?.modified()?)
        {
            self.files.insert(entry.path());
        }
        Ok(())
    }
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
fn claude_usage(files: &BTreeSet<PathBuf>, since: &Since, prices: &Prices) -> Usage {
    let mut usage = Usage::default();
    let mut requests = HashMap::<(String, Option<String>), Request>::new();
    for file in files {
        let read = for_each_line(file, |line| {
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
            let request = Request::claude(line.timestamp.as_deref(), line.message);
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
        });
        usage.unreadable += failures(&read);
    }
    requests
        .values()
        .for_each(|request| usage.add(request, prices));
    usage
}

const CODEX_LINES: [&str; 5] = [
    "\"type\":\"turn_context\"",
    "\"type\":\"token_count\"",
    "\"type\":\"thread_settings_applied\"",
    "\"type\":\"token_usage_record\"",
    "\"type\":\"compacted\"",
];

const AUTO_REVIEW: &str = "codex-auto-review";
const AUTO_REVIEW_ON_LUNA: &str = "2026-07-30";

// The log names only an alias for automatic reviews. OpenAI announced the move
// from GPT-5.4 to GPT-5.6 Luna for that day.
fn billed_model(model: &str, timestamp: Option<&str>) -> String {
    match timestamp {
        _ if model != AUTO_REVIEW => model,
        Some(time) if time < AUTO_REVIEW_ON_LUNA => "gpt-5.4",
        _ => "gpt-5.6-luna",
    }
    .to_owned()
}

fn codex_speed(tier: &Value) -> Speed {
    match tier.as_str() {
        Some("priority" | "fast") => Speed::Fast,
        Some("ultrafast") => Speed::Ultrafast,
        Some("flex") => Speed::Flex,
        _ => Speed::Standard,
    }
}

struct Recorded {
    usage: CodexUsage,
    request: Request,
    included: bool,
}

#[derive(Default)]
struct Rollout {
    model: Option<String>,
    speed: Speed,
    total: Option<CodexUsage>,
    last_record: Option<String>,
    records: HashMap<String, Recorded>,
    compactions: Vec<String>,
}

impl Rollout {
    fn request(&self, timestamp: Option<&str>, usage: &CodexUsage) -> Request {
        Request {
            day: local_day(timestamp, TimeZone::system()),
            model: billed_model(self.model.as_deref().unwrap_or("unknown"), timestamp),
            tokens: Tokens::from(usage),
            speed: self.speed,
        }
    }

    // Codex repeats an event when only its rate limits change. Forks start with
    // the total of their parent, so each request counts through its own usage.
    fn read(&mut self, line: CodexLine, since: &Since) -> Option<Request> {
        let CodexLine {
            timestamp,
            kind,
            payload,
        } = line;
        let timestamp = timestamp.as_deref();
        match kind.as_str() {
            "turn_context" => self.model = payload.model.or(self.model.take()),
            "token_usage_record" => {
                let (id, usage) = payload.response_id.zip(payload.usage)?;
                if since.includes(timestamp) {
                    let request = self.request(timestamp, &usage);
                    let recorded = Recorded {
                        usage,
                        request,
                        included: false,
                    };
                    self.records.insert(id.clone(), recorded);
                }
                self.last_record = Some(id);
            }
            "compacted" => self.compactions.extend(payload.compaction_response_id),
            _ => {
                if let Some(tier) = payload
                    .thread_settings
                    .as_ref()
                    .and_then(|settings| settings.get("service_tier"))
                {
                    self.speed = codex_speed(tier);
                }
                let info = payload.info?;
                if self.total.as_ref() == Some(&info.total_token_usage) {
                    return None;
                }
                if let Some(recorded) = self
                    .last_record
                    .as_ref()
                    .and_then(|id| self.records.get_mut(id))
                {
                    recorded.included |= recorded.usage == info.last_token_usage;
                }
                self.total = Some(info.total_token_usage);
                return since
                    .includes(timestamp)
                    .then(|| self.request(timestamp, &info.last_token_usage));
            }
        }
        None
    }

    // Remote compactions appear only in their own record, never in a token count.
    fn separate_compactions(mut self) -> impl Iterator<Item = (String, Request)> {
        self.compactions.into_iter().filter_map(move |id| {
            let recorded = self.records.remove(&id)?;
            (!recorded.included).then_some((id, recorded.request))
        })
    }
}

fn codex_usage(files: &BTreeSet<PathBuf>, since: &Since, prices: &Prices) -> Usage {
    let mut usage = Usage::default();
    let mut compactions = HashSet::new();
    for file in files {
        let mut rollout = Rollout::default();
        let read = for_each_line(file, |line| {
            if !CODEX_LINES.iter().any(|kind| line.contains(kind)) {
                return;
            }
            if let Some(request) = serde_json::from_str(line)
                .ok()
                .and_then(|line| rollout.read(line, since))
            {
                usage.add(&request, prices);
            }
        });
        usage.unreadable += failures(&read);
        for (id, request) in rollout.separate_compactions() {
            if compactions.insert(id) {
                usage.add(&request, prices);
            }
        }
    }
    usage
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
        let usage = claude_usage(&files, &Since(None), &built_in_prices());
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
        let usage = codex_usage(&files, &Since(None), &built_in_prices());
        assert_eq!(usage.tokens, 1_010 + 2_010 + 510);
        assert_eq!(usage.unpriced_tokens, 2_010);
        assert!((usage.cost - 0.0032).abs() < 1e-9, "{}", usage.cost);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn details_split_usage_by_day_and_model() {
        let at = |day: &str, line: String| {
            line.replacen('{', &format!(r#"{{"timestamp":"{day}T12:00:00Z","#), 1)
        };
        let (root, files) = sample(
            "details",
            &[&[
                at("2026-12-10", claude("a", "claude-opus-5-5", 200)),
                at("2026-12-10", claude("b", "claude-opus-5-5", 100)),
                at("2026-12-10", claude("c", "future-model", 10)),
                at("2026-12-13", claude("d", "claude-opus-5-5", 200)),
            ]],
        );
        let usage = claude_usage(&files, &Since(None), &built_in_prices());
        assert_eq!(usage.details.len(), 3);
        let first = usage.details.first_key_value().unwrap();
        assert_eq!(first.0.1, "claude-opus-5-5");
        assert_eq!(
            first.1,
            &Detail {
                input: 200,
                output: 300,
                cache_write: 100,
                cache_read: 2_000,
                cost: first.1.cost,
            }
        );
        let tokens: u64 = usage.details.values().map(Detail::tokens).sum();
        assert_eq!(tokens, usage.tokens);
        let cost: f64 = usage
            .details
            .values()
            .filter_map(|detail| detail.cost)
            .sum();
        assert!((cost - usage.cost).abs() < 1e-9, "{cost}");
        let unpriced = usage
            .details
            .iter()
            .find(|(key, _)| key.1 == "future-model");
        assert_eq!(unpriced.unwrap().1.cost, None);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn grouping_combines_days_by_calendar_unit() {
        let cases = [
            (
                Grouping::Daily,
                vec!["2026-11-30", "2026-12-06", "2026-12-07", "unknown"],
            ),
            (
                Grouping::Weekly,
                vec!["2026-11-30", "2026-12-07", "unknown"],
            ),
            (Grouping::Monthly, vec!["2026-11", "2026-12", "unknown"]),
        ];
        let days = ["2026-11-30", "2026-12-06", "2026-12-07", "unknown"];
        let row = Detail {
            input: 10,
            cost: Some(1.0),
            ..Detail::default()
        };
        let usage = Usage {
            details: days
                .map(|day| ((day.to_owned(), "m".to_owned()), row.clone()))
                .into(),
            ..Usage::default()
        };
        for (grouping, expected) in cases {
            let groups = usage.grouped(grouping);
            let names: Vec<_> = groups.keys().map(|key| key.0.as_str()).collect();
            assert_eq!(names, expected, "{grouping:?}");
            let tokens: u64 = groups.values().map(Detail::tokens).sum();
            assert_eq!(tokens, 40, "{grouping:?}");
            let cost: f64 = groups.values().filter_map(|detail| detail.cost).sum();
            assert_eq!(cost, 4.0, "{grouping:?}");
        }
    }

    #[test]
    fn days_follow_the_local_time_zone() {
        let cases = [
            (Some("2026-12-14T16:59:59Z"), "2026-12-14"),
            (Some("2026-12-14T17:00:00Z"), "2026-12-15"),
            (Some("yesterday"), "unknown"),
            (None, "unknown"),
        ];
        for (timestamp, expected) in cases {
            let vietnam = jiff::tz::offset(7).to_time_zone();
            assert_eq!(local_day(timestamp, vietnam), expected, "{timestamp:?}");
        }
    }

    #[test]
    fn periods_start_at_local_midnight() {
        let vietnam = jiff::tz::offset(7).to_time_zone();
        let cases = [
            (
                "late evening in UTC",
                Period::Today,
                "2026-12-14T18:00:00Z",
                "2026-12-14T17:00:00Z",
            ),
            (
                "tuesday",
                Period::Week,
                "2026-12-15T10:00:00Z",
                "2026-12-13T17:00:00Z",
            ),
            (
                "monday",
                Period::Week,
                "2026-12-13T17:00:00Z",
                "2026-12-13T17:00:00Z",
            ),
            (
                "sunday",
                Period::Week,
                "2026-12-13T16:59:59Z",
                "2026-12-06T17:00:00Z",
            ),
            (
                "across a year",
                Period::Week,
                "2027-01-01T05:00:00Z",
                "2026-12-27T17:00:00Z",
            ),
            (
                "mid month",
                Period::Month,
                "2026-12-15T10:00:00Z",
                "2026-11-30T17:00:00Z",
            ),
            (
                "first day",
                Period::Month,
                "2026-11-30T17:00:00Z",
                "2026-11-30T17:00:00Z",
            ),
        ];
        for (name, period, now, expected) in cases {
            let now = now.parse::<jiff::Timestamp>().unwrap();
            let start = period.start(&now.to_zoned(vietnam.clone())).unwrap();
            assert_eq!(start, Some(expected.parse().unwrap()), "{name}");
        }
        assert_eq!(Period::All.start(&jiff::Zoned::now()).unwrap(), None);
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
        let usage = codex_usage(&files, &start, &built_in_prices());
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

    fn tier(value: &str) -> String {
        format!(
            r#"{{"type":"event_msg","payload":{{"type":"thread_settings_applied","thread_settings":{{{value}}}}}}}"#
        )
    }

    #[test]
    fn codex_prices_the_speed_in_effect() {
        let fast = tier(r#""service_tier":"priority""#);
        let cases = [
            ("standard", vec![], 0.0021),
            ("fast", vec![fast.clone()], 0.0042),
            (
                "unrelated setting",
                vec![fast.clone(), tier(r#""model":"x""#)],
                0.0042,
            ),
            (
                "back to default",
                vec![fast.clone(), tier(r#""service_tier":"default""#)],
                0.0021,
            ),
            (
                "cleared",
                vec![fast, tier(r#""service_tier":null"#)],
                0.0021,
            ),
        ];
        for (name, settings, expected) in cases {
            let mut lines = vec![context("gpt-6.2-sol")];
            lines.extend(settings);
            lines.push(count(1_000, 1_000));
            let (root, files) = sample("speed", &[&lines]);
            let usage = codex_usage(&files, &Since(None), &built_in_prices());
            assert!(
                (usage.cost - expected).abs() < 1e-9,
                "{name}: {}",
                usage.cost
            );
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn codex_adds_only_compactions_missing_from_token_counts() {
        let record = |id: &str, input: u64| {
            format!(
                r#"{{"type":"token_usage_record","payload":{{"response_id":"{id}","usage":{{"input_tokens":{input},"output_tokens":10}}}}}}"#
            )
        };
        let compacted = |id: &str| {
            format!(r#"{{"type":"compacted","payload":{{"compaction_response_id":"{id}"}}}}"#)
        };
        let remote = [record("remote", 500), compacted("remote")];
        let local = [record("local", 700), count(1_700, 700), compacted("local")];
        let mut first = vec![
            context("gpt-6.2-sol"),
            record("turn", 1_000),
            count(1_000, 1_000),
        ];
        first.extend(local);
        first.extend(remote.clone());
        let (root, files) = sample("compaction", &[&first, &remote]);
        let usage = codex_usage(&files, &Since(None), &built_in_prices());
        assert_eq!(usage.tokens, 1_010 + 710 + 510);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn automatic_reviews_use_the_model_of_their_day() {
        let cases = [
            ("gpt-6.2-sol", Some("2026-12-15T00:00:00Z"), "gpt-6.2-sol"),
            (AUTO_REVIEW, Some("2026-07-29T23:59:59Z"), "gpt-5.4"),
            (AUTO_REVIEW, Some("2026-07-30T00:00:00Z"), "gpt-5.6-luna"),
            (AUTO_REVIEW, None, "gpt-5.6-luna"),
        ];
        for (model, timestamp, expected) in cases {
            assert_eq!(billed_model(model, timestamp), expected, "{timestamp:?}");
        }
    }
}
