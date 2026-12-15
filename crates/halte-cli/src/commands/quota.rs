use super::providers;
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
        let windows = Accounts::new(&paths, Provider::Claude).record_usage(io::stdin().lock())?;
        if json {
            return writeln!(out, "{}", serde_json::to_string(&windows)?);
        }
        return write_windows(out, Provider::Claude, &windows);
    }
    let mut reports = Vec::new();
    for provider in providers(filter) {
        let accounts = Accounts::new(&paths, provider);
        let email = accounts.current()?.map(|p| p.email);
        let windows = match accounts.quota() {
            Ok(windows) => Ok(windows),
            Err(error) if filter.is_some() => return Err(error),
            Err(error) => Err(error.to_string()),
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
            let email = report.email.as_deref().unwrap_or("no profile selected");
            pretty::heading(out, look, report.provider, email)?;
            pretty::quota(out, look, &report.windows, now())?;
            continue;
        }
        match &report.windows {
            Ok(windows) => write_windows(out, report.provider, windows)?,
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

fn write_windows(out: &mut impl Write, provider: Provider, windows: &[Window]) -> io::Result<()> {
    for w in windows {
        writeln!(
            out,
            "{provider}\t{}\t{}% used\treset {}",
            w.name,
            w.used,
            w.reset
                .map_or_else(|| "unknown".to_string(), |s| s.to_string())
        )?;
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
