use super::providers;
use crate::look::{Look, Tone};
use halte_core::accounts::Accounts;
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use halte_core::usage::{Period, Prices, Usage, compact, dollars};
use serde_json::json;
use std::io::{self, Write};

pub(super) fn execute(
    filter: Option<Provider>,
    period: Period,
    json: bool,
    look: Look,
    out: &mut impl Write,
) -> io::Result<()> {
    let paths = AppPaths::discover()?;
    let prices = Prices::load(&paths);
    let mut rows = Vec::new();
    for provider in providers(filter) {
        rows.push((
            provider,
            Accounts::new(&paths, provider).recorded_usage(period, &prices)?,
        ));
    }
    if json {
        return write_json(&rows, out);
    }
    if look.pretty {
        let source = if prices.from_litellm() {
            "LiteLLM"
        } else {
            "built-in"
        };
        return write_table(&rows, period, source, look, out);
    }
    for (provider, usage) in &rows {
        writeln!(out, "{provider}\t{}\t{:.2}", usage.tokens, usage.cost)?;
    }
    if let Some(note) = unpriced(&rows) {
        let look = Look::stderr();
        writeln!(
            io::stderr().lock(),
            "{} {note}",
            look.paint("note:", Tone::Dim)
        )?;
    }
    Ok(())
}

fn write_json(rows: &[(Provider, Usage)], out: &mut impl Write) -> io::Result<()> {
    let records: Vec<_> = rows
        .iter()
        .map(|(provider, usage)| {
            json!({
                "provider": provider.as_str(),
                "tokens": usage.tokens,
                "cost_usd": usage.cost,
                "unpriced_tokens": usage.unpriced_tokens,
                "unpriced_models": usage.unpriced_models,
            })
        })
        .collect();
    writeln!(out, "{}", serde_json::to_string(&records)?)
}

fn write_table(
    rows: &[(Provider, Usage)],
    period: Period,
    source: &str,
    look: Look,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut lines: Vec<_> = rows
        .iter()
        .map(|(provider, usage)| (provider.as_str(), usage.tokens, usage.cost))
        .collect();
    if rows.len() > 1 {
        let tokens = rows.iter().map(|(_, usage)| usage.tokens).sum();
        let cost = rows.iter().map(|(_, usage)| usage.cost).sum();
        lines.push(("total", tokens, cost));
    }
    let lines: Vec<_> = lines
        .into_iter()
        .map(|(name, tokens, cost)| (name, compact(tokens), dollars(cost)))
        .collect();
    let width = |text: fn(&(&str, String, String)) -> usize| lines.iter().map(text).max();
    let tokens_width = width(|line| line.1.len()).unwrap_or(0);
    let cost_width = width(|line| line.2.len()).unwrap_or(0);
    for (name, tokens, cost) in &lines {
        writeln!(
            out,
            "{}  {} tokens  {}",
            look.padded(name, 6, Tone::Accent),
            look.paint(&format!("{tokens:>tokens_width$}"), Tone::Strong),
            look.paint(&format!("{cost:>cost_width$}"), Tone::Good)
        )?;
    }
    let range = match period {
        Period::Today => "Today",
        Period::All => "All transcripts on this computer",
    };
    let mut note = format!("{range}. Cost is estimated at {source} API prices.");
    if let Some(unpriced) = unpriced(rows) {
        note = format!("{note}\n{unpriced}");
    }
    for line in note.lines() {
        writeln!(out, "{}", look.paint(line, Tone::Dim))?;
    }
    Ok(())
}

fn unpriced(rows: &[(Provider, Usage)]) -> Option<String> {
    let tokens: u64 = rows.iter().map(|(_, usage)| usage.unpriced_tokens).sum();
    let models: Vec<_> = rows
        .iter()
        .flat_map(|(_, usage)| &usage.unpriced_models)
        .map(String::as_str)
        .collect();
    (!models.is_empty()).then(|| {
        format!(
            "Cost excludes {} tokens without a known price: {}",
            compact(tokens),
            models.join(", ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_adds_a_total_and_names_unpriced_models() {
        let rows = [
            (
                Provider::Codex,
                Usage {
                    tokens: 2_000_000,
                    cost: 5.0,
                    unpriced_tokens: 500_000,
                    unpriced_models: ["future-model".to_owned()].into(),
                },
            ),
            (
                Provider::Claude,
                Usage {
                    tokens: 10_000_000,
                    cost: 1_200.0,
                    ..Usage::default()
                },
            ),
        ];
        let look = Look {
            pretty: true,
            color: false,
        };
        let mut out = Vec::new();
        write_table(&rows, Period::Today, "LiteLLM", look, &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            concat!(
                "codex    2.0M tokens      $5.00\n",
                "claude  10.0M tokens  $1,200.00\n",
                "total   12.0M tokens  $1,205.00\n",
                "Today. Cost is estimated at LiteLLM API prices.\n",
                "Cost excludes 500.0K tokens without a known price: future-model\n",
            )
        );
    }
}
