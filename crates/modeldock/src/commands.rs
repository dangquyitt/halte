//! Route parsed commands and forward provider arguments without reinterpreting them.

mod auth;
mod config;
mod doctor;
mod shims;

use crate::cli::{Cli, Command, Shell};
use clap::CommandFactory;
use modeldock_core::accounts::Accounts;
use modeldock_core::paths::AppPaths;
use modeldock_core::provider::Provider;
use std::io::{self, Write};

pub fn execute(command: Command, out: &mut impl Write) -> io::Result<()> {
    match command {
        Command::Shell(Shell::Zsh) => write!(out, "{}", include_str!("../shell/modeldock.zsh")),
        Command::Use {
            provider,
            selector,
            global,
            native,
            reset,
        } => {
            let Some(provider) = crate::prompt::provider(provider)? else {
                return Ok(());
            };
            let key = provider.terminal_key();
            if reset {
                return writeln!(out, "unset {key}");
            }
            let paths = AppPaths::discover()?;
            let accounts = Accounts::new(&paths, provider);
            let selector = if native {
                "--native".to_owned()
            } else {
                let Some(selector) =
                    crate::prompt::selector(&accounts, provider, selector, !global)?
                else {
                    return Ok(());
                };
                selector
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
            // Legacy IDs may contain shell metacharacters, including single quotes.
            writeln!(out, "export {key}='{}'", id.replace('\'', "'\\''"))
        }
        Command::Current { provider } => {
            let profile = Accounts::new(&AppPaths::discover()?, provider).current()?;
            writeln!(out, "{}", crate::output::selected_email(profile.as_ref()))
        }
        Command::Doctor { provider } => doctor::execute(provider, &AppPaths::discover()?, out),
        Command::Completion { shell } => {
            let mut script = Vec::new();
            clap_complete::generate(shell, &mut Cli::command(), "mdk", &mut script);
            out.write_all(&script)
        }
        Command::Run { provider, args } => {
            Accounts::new(&AppPaths::discover()?, provider).launch_args(&args)
        }
        Command::Shims { directory } => shims::install(&directory, out),
        Command::Share { provider, mode } | Command::Auto { provider, mode } => {
            let paths = AppPaths::discover()?;
            paths.ensure_directories()?;
            let accounts = Accounts::new(&paths, provider);
            let enabled = matches!(mode, crate::cli::Mode::On);
            if matches!(command, Command::Share { .. }) {
                accounts.share(enabled)?;
            } else {
                accounts.auto(enabled)?;
            }
            writeln!(
                out,
                "{provider} {} {}",
                if matches!(command, Command::Share { .. }) {
                    "sharing"
                } else {
                    "auto"
                },
                if enabled { "on" } else { "off" }
            )
        }
        Command::Quota {
            provider,
            json,
            record,
        } => {
            let accounts = Accounts::new(&AppPaths::discover()?, provider);
            if record {
                return accounts.record_usage(std::io::stdin().lock());
            }
            let usage = accounts.quota()?;
            if json {
                return writeln!(out, "{}", serde_json::to_string(&usage)?);
            }
            for w in usage {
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
        Command::Auth(command) => auth::execute(command, &AppPaths::discover()?, out),
        Command::Config { json } => config::execute(json, &AppPaths::discover()?, out),
    }
}

pub fn dispatch(provider: Provider, args: &[std::ffi::OsString]) -> io::Result<()> {
    Accounts::new(&AppPaths::discover()?, provider).dispatch(args)
}
