//! Route parsed commands and forward provider arguments without reinterpreting them.

mod auth;
mod config;
mod doctor;
mod quota;
mod shims;

use crate::cli::{Cli, Command, Mode, Shell};
use crate::look::{Look, Tone};
use crate::{pin, pretty};
use clap::CommandFactory;
use halte_core::accounts::Accounts;
use halte_core::overview::{Overview, overview};
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use std::io::{self, Write};

pub fn required<T>(value: Option<T>, usage: &str) -> io::Result<T> {
    value.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, usage.to_owned()))
}

pub fn providers(filter: Option<Provider>) -> Vec<Provider> {
    match filter {
        Some(provider) => vec![provider],
        None => Provider::ALL.to_vec(),
    }
}

pub fn execute(command: Command, out: &mut impl Write) -> io::Result<()> {
    let look = Look::detect();
    match command {
        Command::Shell(Shell::Zsh) => write!(out, "{}", include_str!("../shell/halte.zsh")),
        Command::Use {
            provider,
            selector,
            global,
            native,
            reset,
        } => {
            let provider = required(
                provider,
                "specify a provider, e.g. 'halte use codex me@example.com'",
            )?;
            if reset {
                return pin::emit(&pin::unset_line(provider), out);
            }
            let paths = AppPaths::discover()?;
            let accounts = Accounts::new(&paths, provider);
            let selector = if native {
                "--native".to_owned()
            } else {
                required(selector, "specify an email, a profile ID or --native")?
            };
            if global {
                paths.ensure_directories()?;
                return accounts.select(&selector);
            }
            let id = if native {
                selector
            } else {
                accounts.terminal_id(&selector)?
            };
            pin::emit(&pin::export_line(provider, &id), out)
        }
        Command::Current {
            provider: Some(provider),
        } => {
            let profile = Accounts::new(&AppPaths::discover()?, provider).current()?;
            writeln!(out, "{}", crate::output::selected_email(profile.as_ref()))
        }
        Command::Current { provider: None } => {
            current(&overview(&AppPaths::discover()?)?, look, out)
        }
        Command::Doctor { provider } => {
            doctor::execute(provider, &AppPaths::discover()?, look, out)
        }
        Command::Completion { shell } => {
            let mut script = Vec::new();
            clap_complete::generate(shell, &mut Cli::command(), "halte", &mut script);
            out.write_all(&script)
        }
        Command::Run { provider, args } => {
            let provider = required(provider, "specify a provider, e.g. 'halte run codex'")?;
            Accounts::new(&AppPaths::discover()?, provider).launch_args(&args)
        }
        Command::Shims { directory } => shims::install(&directory, out),
        Command::Auto {
            provider: Some(provider),
            mode: Some(mode),
        } => {
            let paths = AppPaths::discover()?;
            paths.ensure_directories()?;
            let enabled = matches!(mode, Mode::On);
            Accounts::new(&paths, provider).auto(enabled)?;
            writeln!(
                out,
                "{provider} auto {}",
                if enabled { "on" } else { "off" }
            )
        }
        Command::Auto { provider, mode: _ } => {
            let paths = AppPaths::discover()?;
            for provider in providers(provider) {
                let enabled = Accounts::new(&paths, provider).auto_enabled()?;
                let state = if enabled { "on" } else { "off" };
                if look.pretty {
                    writeln!(
                        out,
                        "{}  auto-switch {}",
                        look.padded(provider.as_str(), 6, Tone::Accent),
                        look.paint(state, if enabled { Tone::Good } else { Tone::Dim })
                    )?;
                } else {
                    writeln!(out, "{provider}\t{state}")?;
                }
            }
            Ok(())
        }
        Command::Quota {
            provider,
            json,
            record,
        } => quota::execute(provider, json, record, look, out),
        Command::Auth(command) => auth::execute(command, &AppPaths::discover()?, look, out),
        Command::Config { json } => config::execute(json, &AppPaths::discover()?, out),
    }
}

fn current(snapshots: &[Overview], look: Look, out: &mut impl Write) -> io::Result<()> {
    for snapshot in snapshots {
        let provider = snapshot.provider;
        let selected = snapshot
            .active
            .iter()
            .find(|p| snapshot.effective.as_ref() == Some(&p.id));
        if !look.pretty {
            let label = if snapshot.stale_pin {
                "unavailable"
            } else {
                crate::output::selected_email(selected)
            };
            writeln!(out, "{provider}\t{label}")?;
            continue;
        }
        let note = if snapshot.stale_pin {
            "terminal pin points to a removed profile"
        } else {
            ""
        };
        pretty::heading(out, look, provider, note)?;
        let tags = |is_selected: bool, is_global: bool| {
            let mut tags = vec![];
            if is_selected && snapshot.pinned {
                tags.push("this terminal");
            }
            if is_global {
                tags.push("global");
            }
            tags
        };
        let mut rows: Vec<pretty::TreeRow> = snapshot
            .active
            .iter()
            .map(|p| {
                let is_selected = snapshot.effective.as_ref() == Some(&p.id);
                pretty::TreeRow {
                    label: p.email.clone(),
                    selected: is_selected,
                    tags: tags(is_selected, p.is_default),
                    detail: None,
                }
            })
            .collect();
        let native_selected = snapshot.effective.is_none() && !snapshot.stale_pin;
        if native_selected || snapshot.global.is_none() {
            rows.push(pretty::TreeRow {
                label: "system login".into(),
                selected: native_selected,
                tags: tags(native_selected, snapshot.global.is_none()),
                detail: None,
            });
        }
        pretty::tree(out, look, &rows)?;
    }
    if snapshots.iter().any(|s| s.stale_pin) {
        return Err(halte_core::error::AccountError::Unavailable.into());
    }
    Ok(())
}

pub fn dispatch(provider: Provider, args: &[std::ffi::OsString]) -> io::Result<()> {
    Accounts::new(&AppPaths::discover()?, provider).dispatch(args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use halte_core::Profile;

    fn snapshot(provider: Provider, pinned: bool) -> Overview {
        Overview {
            provider,
            active: vec![
                Profile {
                    id: "1".into(),
                    email: "one@example.com".into(),
                    is_default: true,
                },
                Profile {
                    id: "2".into(),
                    email: "two@example.com".into(),
                    is_default: false,
                },
            ],
            retained: vec![],
            effective: Some(if pinned { "2" } else { "1" }.into()),
            global: Some("1".into()),
            pinned,
            stale_pin: false,
            auto: false,
        }
    }

    fn render(snapshots: &[Overview], look: Look) -> String {
        let mut out = Vec::new();
        current(snapshots, look, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn current_lists_every_provider() {
        let snapshots = [
            snapshot(Provider::Codex, true),
            snapshot(Provider::Claude, false),
        ];
        let pretty = Look {
            pretty: true,
            color: false,
        };
        let cases = [
            (
                "plain",
                Look::PLAIN,
                "codex\ttwo@example.com\nclaude\tone@example.com\n",
            ),
            (
                "pretty",
                pretty,
                concat!(
                    "codex\n",
                    "├── ○ one@example.com  global\n",
                    "└── ● two@example.com  this terminal\n",
                    "claude\n",
                    "├── ● one@example.com  global\n",
                    "└── ○ two@example.com\n",
                ),
            ),
        ];
        for (name, look, expected) in cases {
            assert_eq!(render(&snapshots, look), expected, "{name}");
        }
    }
}
