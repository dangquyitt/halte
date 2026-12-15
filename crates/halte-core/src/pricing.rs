//! API list prices from LiteLLM, kept for a day, with built-in prices as a fallback.
//!
//! The built-in table was checked on 2026-12-15 against
//! <https://platform.claude.com/docs/en/about-claude/pricing> and
//! <https://developers.openai.com/api/docs/pricing>.

use crate::paths::AppPaths;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SOURCE: &str =
    "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";
const CACHE_FILE: &str = "prices.json";
const FRESH_SECONDS: u64 = 24 * 60 * 60;
const RETRY_SECONDS: u64 = 60 * 60;
const MAX_BODY: u64 = 32 * 1024 * 1024;
const MODELS: [&str; 3] = ["claude-", "gpt-", "codex-"];

const SHORT_CACHE_WRITE: f64 = 1.25;
const LONG_CACHE_WRITE: f64 = 2.0;
const FAST_MODE: f64 = 2.0;
const FLEX_MODE: f64 = 0.5;
const MILLION: f64 = 1_000_000.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Tokens {
    pub input: u64,
    pub cache_read: u64,
    pub cache_write_short: u64,
    pub cache_write_long: u64,
    pub output: u64,
}

impl Tokens {
    fn prompt(self) -> u64 {
        self.input + self.cache_read + self.cache_write_short + self.cache_write_long
    }

    pub fn total(self) -> u64 {
        self.prompt() + self.output
    }
}

/// USD per token.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Rates {
    input: f64,
    cache_read: f64,
    cache_write_short: f64,
    cache_write_long: f64,
    output: f64,
}

impl Rates {
    fn cost(self, tokens: Tokens) -> f64 {
        tokens.input as f64 * self.input
            + tokens.cache_read as f64 * self.cache_read
            + tokens.cache_write_short as f64 * self.cache_write_short
            + tokens.cache_write_long as f64 * self.cache_write_long
            + tokens.output as f64 * self.output
    }

    fn scaled(self, prompt: f64, output: f64) -> Self {
        Self {
            input: self.input * prompt,
            cache_read: self.cache_read * prompt,
            cache_write_short: self.cache_write_short * prompt,
            cache_write_long: self.cache_write_long * prompt,
            output: self.output * output,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct LongPrompt {
    above: u64,
    rates: Rates,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Price {
    rates: Rates,
    long: Option<LongPrompt>,
    fast: f64,
    ultrafast: f64,
    flex: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Speed {
    #[default]
    Standard,
    Fast,
    Ultrafast,
    Flex,
}

#[derive(Default, Serialize, Deserialize)]
struct Cache {
    next_check: u64,
    models: HashMap<String, Price>,
}

impl Cache {
    fn is_due(&self, now: u64) -> bool {
        now >= self.next_check || self.next_check > now + FRESH_SECONDS
    }

    fn refresh(&mut self, now: u64, fetched: io::Result<HashMap<String, Price>>) {
        match fetched {
            Ok(models) => {
                self.models = models;
                self.next_check = now + FRESH_SECONDS;
            }
            Err(_) => self.next_check = now + RETRY_SECONDS,
        }
    }
}

/// Prices used to estimate the cost of recorded requests.
pub struct Prices {
    models: HashMap<String, Price>,
    from_litellm: bool,
}

impl Prices {
    /// Read the saved LiteLLM prices and download them again once a day.
    ///
    /// A failed download keeps the saved prices and is retried after an hour. The
    /// built-in prices cover models that LiteLLM does not list.
    pub fn load(paths: &AppPaths) -> Self {
        let file = paths.cache.join(CACHE_FILE);
        let mut cache: Cache = fs::read(&file)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if cache.is_due(now) {
            cache.refresh(now, download());
            let _ = paths
                .ensure_directories()
                .and_then(|()| crate::storage::save(&file, &serde_json::to_string(&cache)?));
        }
        Self::with(cache.models)
    }

    fn with(litellm: HashMap<String, Price>) -> Self {
        let from_litellm = !litellm.is_empty();
        let mut models = built_in();
        models.extend(litellm);
        Self {
            models,
            from_litellm,
        }
    }

    /// Whether LiteLLM prices are available, instead of only the built-in ones.
    pub fn from_litellm(&self) -> bool {
        self.from_litellm
    }

    /// Price a single request, or return None for a model without a known price.
    pub(crate) fn cost(&self, model: &str, tokens: Tokens, speed: Speed) -> Option<f64> {
        let price = self
            .models
            .get(model)
            .or_else(|| self.models.get(undated(model)))?;
        let rates = price
            .long
            .filter(|long| tokens.prompt() > long.above)
            .map_or(price.rates, |long| long.rates);
        let factor = match speed {
            Speed::Standard => 1.0,
            Speed::Fast => price.fast,
            Speed::Ultrafast => price.ultrafast,
            Speed::Flex => price.flex,
        };
        Some(rates.cost(tokens) * factor)
    }
}

fn download() -> io::Result<HashMap<String, Price>> {
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .build(),
    );
    let mut response = agent.get(SOURCE).call().map_err(io::Error::other)?;
    let mut body = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_BODY)
        .read_to_end(&mut body)?;
    parse(&body)
}

fn parse(body: &[u8]) -> io::Result<HashMap<String, Price>> {
    let entries: HashMap<String, Value> = serde_json::from_slice(body)?;
    let models: HashMap<_, _> = entries
        .into_iter()
        .filter(|(name, _)| MODELS.iter().any(|prefix| name.starts_with(prefix)))
        .filter_map(|(name, entry)| Some((name, price(&entry)?)))
        .collect();
    if models.is_empty() {
        return Err(io::Error::other("LiteLLM listed no usable prices"));
    }
    Ok(models)
}

fn price(entry: &Value) -> Option<Price> {
    let rate = |key: &str| entry[key].as_f64().filter(|rate| *rate >= 0.0);
    let input = rate("input_cost_per_token").filter(|rate| *rate > 0.0)?;
    let rates = Rates {
        input,
        cache_read: rate("cache_read_input_token_cost").unwrap_or(input),
        cache_write_short: rate("cache_creation_input_token_cost")
            .unwrap_or(input * SHORT_CACHE_WRITE),
        cache_write_long: rate("cache_creation_input_token_cost_above_1hr")
            .unwrap_or(input * LONG_CACHE_WRITE),
        output: rate("output_cost_per_token")?,
    };
    let long = entry.as_object()?.keys().find_map(|key| {
        let thousands = key
            .strip_prefix("input_cost_per_token_above_")?
            .strip_suffix("k_tokens")?;
        let above = thousands.parse::<u64>().ok()?.checked_mul(1_000)?;
        let tier = |key: &str| rate(&format!("{key}_above_{thousands}k_tokens"));
        let input = tier("input_cost_per_token")?;
        let scaled = rates.scaled(input / rates.input, 1.0);
        Some(LongPrompt {
            above,
            rates: Rates {
                input,
                cache_read: tier("cache_read_input_token_cost").unwrap_or(scaled.cache_read),
                cache_write_short: tier("cache_creation_input_token_cost")
                    .unwrap_or(scaled.cache_write_short),
                cache_write_long: tier("cache_creation_input_token_cost_above_1hr")
                    .unwrap_or(scaled.cache_write_long),
                output: tier("output_cost_per_token").unwrap_or(rates.output),
            },
        })
    });
    let speed = |tier: &str| rate(&format!("input_cost_per_token_{tier}")).map(|rate| rate / input);
    let fast = entry["provider_specific_entry"]["fast"]
        .as_f64()
        .or_else(|| speed("priority"))
        .unwrap_or(FAST_MODE);
    Some(Price {
        rates,
        long,
        fast,
        ultrafast: speed("ultrafast").unwrap_or(fast),
        flex: speed("flex").unwrap_or(FLEX_MODE),
    })
}

#[derive(Clone, Copy)]
struct Surcharge {
    above: u64,
    prompt: f64,
    output: f64,
}

const GPT_LONG: Option<Surcharge> = Some(Surcharge {
    above: 272_000,
    prompt: 2.0,
    output: 1.5,
});
const HAIKU_LONG: Option<Surcharge> = Some(Surcharge {
    above: 100_000,
    prompt: 5.0,
    output: 5.0,
});

type BuiltIn = (&'static str, f64, f64, f64, Option<Surcharge>);

/// Model, USD per million input, cache read and output tokens, long prompt surcharge.
const BUILT_IN: &[BuiltIn] = &[
    ("claude-fable-5-2", 8.0, 0.20, 40.0, None),
    ("claude-mythos-5-2", 8.0, 0.20, 40.0, None),
    ("claude-fable-5-1", 10.0, 0.25, 50.0, None),
    ("claude-mythos-5-1", 10.0, 0.25, 50.0, None),
    ("claude-fable-5", 10.0, 1.0, 50.0, None),
    ("claude-mythos-5", 10.0, 1.0, 50.0, None),
    ("claude-opus-5-5", 4.0, 0.20, 20.0, None),
    ("claude-opus-5", 5.0, 0.50, 25.0, None),
    ("claude-opus-4-8", 5.0, 0.50, 25.0, None),
    ("claude-opus-4-7", 5.0, 0.50, 25.0, None),
    ("claude-opus-4-6", 5.0, 0.50, 25.0, None),
    ("claude-opus-4-5", 5.0, 0.50, 25.0, None),
    ("claude-opus-4-1", 15.0, 1.50, 75.0, None),
    ("claude-opus-4", 15.0, 1.50, 75.0, None),
    ("claude-sonnet-5-5", 2.0, 0.10, 10.0, None),
    ("claude-sonnet-5", 2.0, 0.20, 10.0, None),
    ("claude-sonnet-4-6", 3.0, 0.30, 15.0, None),
    ("claude-sonnet-4-5", 3.0, 0.30, 15.0, None),
    ("claude-sonnet-4", 3.0, 0.30, 15.0, None),
    ("claude-haiku-5-5", 0.10, 0.01, 0.50, HAIKU_LONG),
    ("claude-haiku-4-5", 1.0, 0.10, 5.0, None),
    ("gpt-6.3-astra", 8.0, 0.40, 40.0, GPT_LONG),
    ("gpt-6.2-astra", 8.0, 0.40, 40.0, GPT_LONG),
    ("gpt-6-astra", 10.0, 1.0, 50.0, GPT_LONG),
    ("gpt-6.2-sol", 2.0, 0.10, 10.0, GPT_LONG),
    ("gpt-6.1-sol", 2.0, 0.10, 10.0, GPT_LONG),
    ("gpt-6-sol", 2.0, 0.20, 10.0, GPT_LONG),
    ("gpt-6-luna", 0.10, 0.01, 0.50, GPT_LONG),
    ("gpt-5.6-sol", 5.0, 0.50, 30.0, GPT_LONG),
    ("gpt-5.6-luna", 0.20, 0.02, 1.20, GPT_LONG),
    ("gpt-5.5", 5.0, 0.50, 30.0, GPT_LONG),
    ("gpt-5.4", 2.50, 0.25, 15.0, GPT_LONG),
    ("gpt-5.3-codex", 1.75, 0.175, 14.0, None),
    ("gpt-5.2", 1.75, 0.175, 14.0, None),
    ("gpt-5.1", 1.25, 0.125, 10.0, None),
];

fn built_in() -> HashMap<String, Price> {
    BUILT_IN
        .iter()
        .map(|&(name, input, cache_read, output, long)| {
            let rates = Rates {
                input: input / MILLION,
                cache_read: cache_read / MILLION,
                cache_write_short: input * SHORT_CACHE_WRITE / MILLION,
                cache_write_long: input * LONG_CACHE_WRITE / MILLION,
                output: output / MILLION,
            };
            let long = long.map(|long| LongPrompt {
                above: long.above,
                rates: rates.scaled(long.prompt, long.output),
            });
            let price = Price {
                rates,
                long,
                fast: FAST_MODE,
                ultrafast: FAST_MODE,
                flex: FLEX_MODE,
            };
            (name.to_owned(), price)
        })
        .collect()
}

fn undated(model: &str) -> &str {
    match model.rsplit_once('-') {
        Some((name, date)) if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => model,
    }
}

#[cfg(test)]
pub(crate) fn built_in_prices() -> Prices {
    Prices::with(HashMap::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_use_the_published_rates() {
        let each = Tokens {
            input: 10_000,
            cache_read: 10_000,
            cache_write_short: 10_000,
            cache_write_long: 10_000,
            output: 10_000,
        };
        let long = Tokens {
            cache_read: 300_000,
            output: 10_000,
            ..Tokens::default()
        };
        let cases = [
            (
                "every token kind",
                "claude-opus-5-5",
                each,
                Speed::Standard,
                Some(0.372),
            ),
            (
                "fast mode",
                "claude-opus-5-5",
                each,
                Speed::Fast,
                Some(0.744),
            ),
            (
                "dated model",
                "claude-haiku-4-5-20251001",
                each,
                Speed::Standard,
                Some(0.0935),
            ),
            (
                "flat long prompt",
                "claude-opus-5-5",
                long,
                Speed::Standard,
                Some(0.26),
            ),
            (
                "long haiku prompt",
                "claude-haiku-5-5",
                long,
                Speed::Standard,
                Some(0.04),
            ),
            (
                "long gpt prompt",
                "gpt-6.2-sol",
                long,
                Speed::Standard,
                Some(0.21),
            ),
            (
                "unknown model",
                "codex-auto-review",
                each,
                Speed::Standard,
                None,
            ),
        ];
        let prices = built_in_prices();
        for (name, model, tokens, speed, expected) in cases {
            let actual = prices.cost(model, tokens, speed);
            assert_eq!(actual.is_some(), expected.is_some(), "{name}");
            let difference = actual.unwrap_or(0.0) - expected.unwrap_or(0.0);
            assert!(difference.abs() < 1e-9, "{name}: {actual:?}");
        }
    }

    const LITELLM: &str = r#"{
        "sample_spec": {"input_cost_per_token": "text"},
        "gpt-new": {
            "input_cost_per_token": 1e-6,
            "cache_read_input_token_cost": 1e-7,
            "output_cost_per_token": 1e-5,
            "input_cost_per_token_priority": 2.5e-6,
            "input_cost_per_token_ultrafast": 6e-6,
            "input_cost_per_token_above_200k_tokens": 2e-6,
            "input_cost_per_token_above_200k_tokens_batches": 9e-6,
            "output_cost_per_token_above_200k_tokens": 3e-5
        },
        "claude-opus-5-5": {
            "input_cost_per_token": 3e-6,
            "output_cost_per_token": 1e-5,
            "provider_specific_entry": {"fast": 6}
        },
        "gpt-free": {"input_cost_per_token": 0, "output_cost_per_token": 0},
        "gemini-x": {"input_cost_per_token": 1e-6, "output_cost_per_token": 1e-6}
    }"#;

    #[test]
    fn litellm_prices_override_and_extend_the_built_in_ones() {
        let models = parse(LITELLM.as_bytes()).unwrap();
        assert_eq!(models.len(), 2);
        let prices = Prices::with(models);
        assert!(prices.from_litellm());
        let input = Tokens {
            input: 100_000,
            ..Tokens::default()
        };
        let long = Tokens {
            cache_read: 300_000,
            output: 10_000,
            ..Tokens::default()
        };
        let cases = [
            ("new model", "gpt-new", input, Speed::Standard, 0.1),
            ("long prompt", "gpt-new", long, Speed::Standard, 0.36),
            ("overridden", "claude-opus-5-5", input, Speed::Standard, 0.3),
            ("fast factor", "claude-opus-5-5", input, Speed::Fast, 1.8),
            ("priority", "gpt-new", input, Speed::Fast, 0.25),
            ("ultrafast", "gpt-new", input, Speed::Ultrafast, 0.6),
            ("flex", "gpt-new", input, Speed::Flex, 0.05),
            ("built in only", "gpt-6.2-sol", input, Speed::Standard, 0.2),
        ];
        for (name, model, tokens, speed, expected) in cases {
            let actual = prices.cost(model, tokens, speed).unwrap();
            assert!((actual - expected).abs() < 1e-9, "{name}: {actual}");
        }
        for body in ["not json", "{}", "[]"] {
            assert!(parse(body.as_bytes()).is_err(), "{body}");
        }
    }

    #[test]
    fn failed_downloads_keep_saved_prices_and_retry_sooner() {
        let now = 1_000_000;
        let mut cache = Cache::default();
        assert!(cache.is_due(now));
        cache.refresh(now, parse(LITELLM.as_bytes()));
        assert!(!cache.is_due(now + FRESH_SECONDS - 1));
        let later = now + FRESH_SECONDS;
        assert!(cache.is_due(later));
        cache.refresh(later, Err(io::Error::other("offline")));
        assert_eq!(cache.models.len(), 2);
        assert!(!cache.is_due(later + RETRY_SECONDS - 1));
        assert!(cache.is_due(later + RETRY_SECONDS));
        assert!(cache.is_due(now - FRESH_SECONDS), "clock moved back");

        let text = serde_json::to_string(&cache).unwrap();
        let saved: Cache = serde_json::from_str(&text).unwrap();
        assert_eq!(saved.next_check, cache.next_check);
        let long = Tokens {
            cache_write_short: 300_000,
            ..Tokens::default()
        };
        let cost = Prices::with(saved.models).cost("gpt-new", long, Speed::Standard);
        assert!((cost.unwrap() - 0.75).abs() < 1e-9, "{cost:?}");
    }
}
