//! Route parsed commands and forward provider arguments without reinterpreting them.

mod auth;
mod doctor;
mod group;
mod quota;
mod usage;

use crate::cli::{Cli, Command, Mode, UsageReport};
use crate::look::{Look, Tone};
use clap::CommandFactory;
use halte_core::accounts::{Accounts, Launch, SignIn};
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use halte_core::usage::{Grouping, Period};
use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};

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
        Command::Group {
            action: Some(action),
            ..
        } => group::manage(action, out),
        Command::Group {
            action: None,
            provider,
            selector,
            name,
            leave,
        } => group::execute(provider, selector, name, leave, look, out),
        Command::Use { provider, selector } => {
            let provider = required(provider, "specify a provider")?;
            let paths = AppPaths::discover()?;
            paths.ensure_directories()?;
            let accounts = Accounts::new(&paths, provider);
            accounts.select(&required(selector, "specify an email or a profile ID")?)
        }
        Command::Current { provider, json } => {
            let paths = AppPaths::discover()?;
            let mut rows = Vec::new();
            for p in providers(provider) {
                rows.push((p, Accounts::new(&paths, p).current()?));
            }
            if provider.is_some() && !json {
                return writeln!(out, "{}", crate::output::selected_email(rows[0].1.as_ref()));
            }
            crate::output::status(out, &rows, json)
        }
        Command::Doctor {
            provider,
            paths,
            json,
        } => doctor::execute(provider, &AppPaths::discover()?, paths, json, look, out),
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
        Command::Usage { report, options } => {
            let (grouping, options) = match report {
                None => (Grouping::Daily, options),
                Some(UsageReport::Daily(options)) => (Grouping::Daily, options),
                Some(UsageReport::Weekly(options)) => (Grouping::Weekly, options),
                Some(UsageReport::Monthly(options)) => (Grouping::Monthly, options),
            };
            let period = match (options.today, options.week, options.month) {
                (true, _, _) => Period::Today,
                (_, true, _) => Period::Week,
                (_, _, true) => Period::Month,
                _ => Period::All,
            };
            usage::execute(options.provider, grouping, period, options.json, look, out)
        }
        Command::Auth(command) => auth::execute(command, &AppPaths::discover()?, look, out),
    }
}

pub fn launch(provider: Provider, target: Launch<'_>, args: &[OsString]) -> io::Result<()> {
    let paths = AppPaths::discover()?;
    let accounts = Accounts::new(&paths, provider);
    if matches!(target, Launch::Shim | Launch::Default)
        && let Some((method, options)) = subscription_login(provider, args)
    {
        paths.ensure_directories()?;
        return accounts.login_and_select(method, options).map(|_| ());
    }
    let logout = match (provider, args) {
        (Provider::Codex, [cmd]) => cmd == "logout",
        (Provider::Claude, [auth, cmd]) => auth == "auth" && cmd == "logout",
        _ => false,
    };
    if logout {
        let selector = match target {
            Launch::Account(id) => Some(id),
            Launch::Shim | Launch::Default => None,
        };
        return auth::logout(&accounts, provider, selector);
    }
    accounts.launch_picking(target, args, |sessions, everywhere| {
        if io::stdin().is_terminal() && io::stderr().is_terminal() {
            halte_tui::pick_session(sessions, everywhere)
        } else {
            Ok(sessions.first().map(|session| session.id.clone()))
        }
    })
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
