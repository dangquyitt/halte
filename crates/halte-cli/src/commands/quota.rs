use super::{providers, required};
use crate::look::{Look, Tone};
use crate::pretty;
use halte_core::accounts::Accounts;
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use halte_core::quota::Window;
use serde_json::json;
use std::io::{self, Write};
use std::time::{SystemTime, UNIX_EPOCH};

struct Report {
    provider: Provider,
    email: Option<String>,
    windows: Result<Vec<Window>, String>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(super) fn execute(
    filter: Option<Provider>,
    json: bool,
    record: bool,
    look: Look,
    out: &mut impl Write,
) -> io::Result<()> {
    let paths = AppPaths::discover()?;
    if record {
        let provider = required(
            filter,
            "specify a provider, e.g. 'halte quota claude --record'",
        )?;
        return Accounts::new(&paths, provider).record_usage(io::stdin().lock());
    }
    let mut reports = Vec::new();
    for provider in providers(filter) {
        let accounts = Accounts::new(&paths, provider);
        let email = accounts.current()?.map(|p| p.email);
        let windows = match (&email, accounts.quota()) {
            (_, Ok(windows)) => Ok(windows),
            (_, Err(error)) if filter.is_some() => return Err(error),
            (_, Err(error)) => Err(error.to_string()),
        };
        reports.push(Report {
            provider,
            email,
            windows,
        });
    }
    if json {
        return write_json(&reports, filter.is_some(), out);
    }
    for report in &reports {
        if look.pretty {
            let email = report.email.as_deref().unwrap_or("system login");
            pretty::heading(out, look, report.provider, email)?;
            pretty::quota(out, look, &report.windows, now())?;
            continue;
        }
        match &report.windows {
            Ok(windows) => {
                for w in windows {
                    writeln!(
                        out,
                        "{}\t{}\t{}% used\treset {}",
                        report.provider,
                        w.name,
                        w.used,
                        w.reset
                            .map_or_else(|| "unknown".to_string(), |s| s.to_string())
                    )?;
                }
            }
            Err(message) => {
                let look = Look::stderr();
                writeln!(
                    io::stderr().lock(),
                    "{} {}: {message}",
                    look.paint("note:", Tone::Dim),
                    report.provider
                )?;
            }
        }
    }
    Ok(())
}

fn write_json(reports: &[Report], single: bool, out: &mut impl Write) -> io::Result<()> {
    if single && let Some(Report { windows: Ok(w), .. }) = reports.first() {
        return writeln!(out, "{}", serde_json::to_string(w)?);
    }
    let records: Vec<_> = reports
        .iter()
        .map(|r| match &r.windows {
            Ok(windows) => {
                json!({"provider": r.provider.as_str(), "email": r.email, "windows": windows})
            }
            Err(message) => {
                json!({"provider": r.provider.as_str(), "email": r.email, "error": message})
            }
        })
        .collect();
    writeln!(out, "{}", serde_json::to_string(&records)?)
}
