use super::providers;
use crate::look::{Look, Tone};
use halte_core::accounts::Accounts;
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use halte_core::usage::table::{Layout, Order, Part, Row, Table, groups};
use halte_core::usage::{Grouping, Period, Prices, Usage, compact};
use serde_json::json;
use std::io::{self, Write};

const DEFAULT_WIDTH: u16 = 120;

pub(super) fn execute(
    filter: Option<Provider>,
    grouping: Grouping,
    period: Period,
    json: bool,
    look: Look,
    out: &mut impl Write,
) -> io::Result<()> {
    let paths = AppPaths::discover()?;
    let prices = Prices::load(&paths);
    let mut usages = Vec::new();
    for provider in providers(filter) {
        usages.push((
            provider,
            Accounts::new(&paths, provider).recorded_usage(period, &prices)?,
        ));
    }
    if json {
        return write_json(&usages, grouping, out);
    }
    let groups = groups(
        usages.iter().map(|(provider, usage)| (*provider, usage)),
        grouping,
    );
    if look.pretty {
        let source = if prices.from_litellm() {
            "LiteLLM"
        } else {
            "built-in"
        };
        if !groups.is_empty() {
            let width = crossterm::terminal::size().map_or(DEFAULT_WIDTH, |(width, _)| width);
            let layout = Layout::fitting(&[&groups], width.into());
            let table = Table::new(&groups, Order::OldestFirst, &layout);
            write_table(&table, look, out)?;
        }
        return write_note(&usages, period, source, look, out);
    }
    for (date, rows) in &groups {
        for Row {
            provider,
            model,
            detail,
        } in rows
        {
            writeln!(
                out,
                "{provider}\t{date}\t{model}\t{}\t{}\t{}\t{}\t{}\t{}",
                detail.input,
                detail.output,
                detail.cache_write,
                detail.cache_read,
                detail.tokens(),
                detail
                    .cost
                    .map(|cost| format!("{cost:.2}"))
                    .unwrap_or_default()
            )?;
        }
    }
    for note in warnings(&usages) {
        let look = Look::stderr();
        writeln!(
            io::stderr().lock(),
            "{} {note}",
            look.paint("note:", Tone::Dim)
        )?;
    }
    Ok(())
}

fn write_json(
    usages: &[(Provider, Usage)],
    grouping: Grouping,
    out: &mut impl Write,
) -> io::Result<()> {
    let records: Vec<_> = usages
        .iter()
        .map(|(provider, usage)| {
            let details: Vec<_> = usage
                .grouped(grouping)
                .into_iter()
                .map(|((date, model), detail)| {
                    json!({
                        "date": date,
                        "model": model,
                        "input_tokens": detail.input,
                        "output_tokens": detail.output,
                        "cache_write_tokens": detail.cache_write,
                        "cache_read_tokens": detail.cache_read,
                        "tokens": detail.tokens(),
                        "cost_usd": detail.cost,
                    })
                })
                .collect();
            json!({
                "provider": provider.as_str(),
                "tokens": usage.tokens,
                "cost_usd": usage.cost,
                "unpriced_tokens": usage.unpriced_tokens,
                "unpriced_models": usage.unpriced_models,
                "unreadable_files": usage.unreadable,
                "details": details,
            })
        })
        .collect();
    writeln!(out, "{}", serde_json::to_string(&records)?)
}

fn write_table(table: &Table, look: Look, out: &mut impl Write) -> io::Result<()> {
    let body = table.body(0, table.body_len());
    for line in table.head.iter().chain(&body).chain(&table.foot) {
        for (part, text) in line {
            let tone = match part {
                Part::Border => Tone::Dim,
                Part::Heading => Tone::Accent,
                Part::Sum => Tone::Strong,
                Part::SumCost => Tone::Good,
                Part::Cell => {
                    write!(out, "{text}")?;
                    continue;
                }
            };
            write!(out, "{}", look.paint(text, tone))?;
        }
        writeln!(out)?;
    }
    Ok(())
}

fn write_note(
    usages: &[(Provider, Usage)],
    period: Period,
    source: &str,
    look: Look,
    out: &mut impl Write,
) -> io::Result<()> {
    let range = period.label();
    let mut note = if usages.iter().all(|(_, usage)| usage.tokens == 0) {
        format!("{range}. No usage recorded.")
    } else {
        format!("{range}. Cost is estimated at {source} API prices.")
    };
    for warning in warnings(usages) {
        note = format!("{note}\n{warning}");
    }
    for line in note.lines() {
        writeln!(out, "{}", look.paint(line, Tone::Dim))?;
    }
    Ok(())
}

fn warnings(usages: &[(Provider, Usage)]) -> Vec<String> {
    let unreadable: u64 = usages.iter().map(|(_, usage)| usage.unreadable).sum();
    let missing = (unreadable > 0).then(|| {
        format!("Totals are incomplete: {unreadable} transcript files or folders cannot be read")
    });
    missing.into_iter().chain(unpriced(usages)).collect()
}

fn unpriced(usages: &[(Provider, Usage)]) -> Option<String> {
    let tokens: u64 = usages.iter().map(|(_, usage)| usage.unpriced_tokens).sum();
    let models: Vec<_> = usages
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

    const LOOK: Look = Look {
        pretty: true,
        color: false,
    };

    #[test]
    fn note_names_the_range_and_unpriced_models() {
        let cases = [
            (
                vec![(
                    Provider::Codex,
                    Usage {
                        tokens: 2_000_000,
                        unpriced_tokens: 1_000_000,
                        unpriced_models: ["future-model".to_owned()].into(),
                        ..Usage::default()
                    },
                )],
                "Today. Cost is estimated at LiteLLM API prices.\nCost excludes 1.0M tokens without a known price: future-model\n",
            ),
            (
                vec![(Provider::Codex, Usage::default())],
                "Today. No usage recorded.\n",
            ),
            (
                vec![(
                    Provider::Claude,
                    Usage {
                        tokens: 1,
                        unreadable: 2,
                        ..Usage::default()
                    },
                )],
                "Today. Cost is estimated at LiteLLM API prices.\nTotals are incomplete: 2 transcript files or folders cannot be read\n",
            ),
        ];
        for (usages, expected) in cases {
            let mut out = Vec::new();
            write_note(&usages, Period::Today, "LiteLLM", LOOK, &mut out).unwrap();
            assert_eq!(String::from_utf8(out).unwrap(), expected);
        }
    }
}
