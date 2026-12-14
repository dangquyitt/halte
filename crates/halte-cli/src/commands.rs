//! Route parsed commands and forward provider arguments without reinterpreting them.

mod auth;
mod config;
mod doctor;
mod quota;

use crate::cli::{Cli, Command, Mode};
use crate::look::{Look, Tone};
use crate::pretty;
use clap::CommandFactory;
use halte_core::accounts::{Accounts, Launch, SignIn};
use halte_core::overview::{Overview, overview};
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use std::ffi::OsString;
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

pub fn execute(command: Command, account: Option<&str>, out: &mut impl Write) -> io::Result<()> {
    let look = Look::detect();
    let target = account.map_or(Launch::Default, Launch::Account);
    match command {
        Command::Setup => crate::shims::setup(out),
        Command::Codex(forward) => launch(Provider::Codex, target, &forward.args),
        Command::Claude(forward) => launch(Provider::Claude, target, &forward.args),
        Command::Use {
            provider,
            selector,
            native,
        } => {
            let provider = required(provider, "specify a provider")?;
            let paths = AppPaths::discover()?;
            paths.ensure_directories()?;
            let accounts = Accounts::new(&paths, provider);
            if native {
                accounts.select_native()
            } else {
                accounts.select(&required(
                    selector,
                    "specify an email, a profile ID or --native",
                )?)
            }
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
            let mut tree = Cli::command();
            clap_complete::generate(shell, &mut tree, "halte", &mut script);
            out.write_all(&script)
        }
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
            writeln!(
                out,
                "{provider}\t{}",
                crate::output::selected_email(selected)
            )?;
            continue;
        }
        pretty::heading(out, look, provider, "")?;
        let mut rows: Vec<pretty::TreeRow> = snapshot
            .active
            .iter()
            .map(|p| {
                let is_selected = snapshot.effective.as_ref() == Some(&p.id);
                pretty::TreeRow {
                    label: p.email.clone(),
                    selected: is_selected,
                    tags: vec![],
                    detail: None,
                }
            })
            .collect();
        if snapshot.effective.is_none() {
            rows.push(pretty::TreeRow {
                label: "system login".into(),
                selected: true,
                tags: vec![],
                detail: None,
            });
        }
        pretty::tree(out, look, &rows)?;
    }
    Ok(())
}

pub fn launch(provider: Provider, target: Launch<'_>, args: &[OsString]) -> io::Result<()> {
    let paths = AppPaths::discover()?;
    let accounts = Accounts::new(&paths, provider);
    if matches!(target, Launch::Shim | Launch::Default)
        && let Some((method, options)) = subscription_login(provider, args)
    {
        paths.ensure_directories()?;
        return accounts.login_and_select(method, options);
    }
    accounts.launch(target, args)
}

fn subscription_login(provider: Provider, args: &[OsString]) -> Option<(SignIn, &[OsString])> {
    match (provider, args) {
        (Provider::Codex, [cmd]) if cmd == "login" => Some((SignIn::Browser, &[])),
        (Provider::Codex, [cmd, flag]) if cmd == "login" && flag == "--device-auth" => {
            Some((SignIn::Link, &[]))
        }
        (Provider::Claude, args) => {
            let options = match args {
                [cmd, rest @ ..] if cmd == "login" => rest,
                [auth, cmd, rest @ ..] if auth == "auth" && cmd == "login" => rest,
                _ => return None,
            };
            if options
                .iter()
                .any(|a| a == "--help" || a == "-h" || a == "--console")
            {
                return None;
            }
            Some((SignIn::Browser, options))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use halte_core::Profile;

    fn snapshot(provider: Provider) -> Overview {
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
            effective: Some("1".into()),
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
        let snapshots = [snapshot(Provider::Codex), snapshot(Provider::Claude)];
        let pretty = Look {
            pretty: true,
            color: false,
        };
        let cases = [
            (
                "plain",
                Look::PLAIN,
                "codex\tone@example.com\nclaude\tone@example.com\n",
            ),
            (
                "pretty",
                pretty,
                concat!(
                    "codex\n",
                    "├── ● one@example.com\n",
                    "└── ○ two@example.com\n",
                    "claude\n",
                    "├── ● one@example.com\n",
                    "└── ○ two@example.com\n",
                ),
            ),
        ];
        for (name, look, expected) in cases {
            assert_eq!(render(&snapshots, look), expected, "{name}");
        }
    }
}
