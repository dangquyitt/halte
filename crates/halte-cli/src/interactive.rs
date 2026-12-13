use crate::cli::{Auth, Command};
use crate::look::{Look, Tone};
use crate::pin;
use halte_core::accounts::Accounts;
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use halte_tui::{Outcome, Screen, Target};
use std::io::{self, Write};

pub fn screen_for(command: Option<&Command>) -> Option<Screen> {
    let command = match command {
        None => return Some(Screen::Home),
        Some(command) => command,
    };
    match command {
        Command::Use {
            provider,
            selector: None,
            native: false,
            reset: false,
            global,
        } => Some(Screen::Use {
            global: *global,
            provider: *provider,
        }),
        Command::Auth(Auth::Login { provider: None }) => Some(Screen::Login),
        Command::Auth(Auth::Logout { provider: None, .. }) => {
            Some(Screen::Logout { provider: None })
        }
        Command::Auth(Auth::Remove {
            provider,
            selector: None,
            ..
        }) => Some(Screen::Remove {
            provider: *provider,
        }),
        Command::Run { provider: None, .. } => Some(Screen::Run { provider: None }),
        _ => None,
    }
}

pub fn usage(screen: Screen) -> &'static str {
    match screen {
        Screen::Home => "run 'halte --help' to see the commands",
        Screen::Use { global: false, .. } => {
            "specify a provider and an email, a profile ID, --native or --reset, e.g. 'halte use codex me@example.com'"
        }
        Screen::Use { global: true, .. } => {
            "specify a provider and an email, a profile ID or --native, e.g. 'halte use codex --global me@example.com'"
        }
        Screen::Login => "specify a provider, e.g. 'halte auth login codex'",
        Screen::Logout { .. } => {
            "specify a provider, e.g. 'halte auth logout codex me@example.com'"
        }
        Screen::Remove { .. } => {
            "specify a provider and an email or ID, e.g. 'halte auth remove codex me@example.com'"
        }
        Screen::Run { .. } => "specify a provider, e.g. 'halte run codex'",
    }
}

fn report(summary: &str, command: &str) -> io::Result<()> {
    let look = Look::stderr();
    let mut err = io::stderr().lock();
    writeln!(err, "{} {summary}", look.paint("✓", Tone::Good))?;
    writeln!(
        err,
        "  {} {}",
        look.paint("same as:", Tone::Dim),
        look.paint(command, Tone::Accent)
    )
}

fn cli_selector(target: &Target) -> &str {
    match target {
        Target::Native => "--native",
        Target::Profile(account) => &account.email,
    }
}

pub fn run(screen: Screen, out: &mut impl Write) -> io::Result<()> {
    let Some(outcome) = halte_tui::run(screen)? else {
        return Ok(());
    };
    match outcome {
        Outcome::Done { summary, command } => report(&summary, &command),
        Outcome::Pin { provider, target } => pin_terminal(provider, &target, out),
        Outcome::Login(provider) => {
            let paths = AppPaths::discover()?;
            paths.ensure_directories()?;
            let profile = Accounts::new(&paths, provider).login()?;
            report(
                &format!("signed in to {provider} as {}", profile.email),
                &format!("halte auth login {provider}"),
            )
        }
        Outcome::Logout { provider, account } => {
            let replacement = Accounts::new(&AppPaths::discover()?, provider)
                .logout_with_replacement(Some(&account.id))?;
            report(
                &format!("signed out of {provider} as {}", account.email),
                &format!("halte auth logout {provider} {}", account.email),
            )?;
            if replacement.is_some() {
                crate::diagnostics::default_changed(provider);
            }
            Ok(())
        }
        Outcome::Run { provider, target } => launch(provider, &target),
    }
}

fn pin_terminal(provider: Provider, target: &Target, out: &mut impl Write) -> io::Result<()> {
    pin::emit(&pin::export_line(provider, target.selector()), out)?;
    report(
        &format!("{provider} in this terminal is now {}", target.label()),
        &format!("halte use {provider} {}", cli_selector(target)),
    )?;
    if !pin::shell_applies() {
        let look = Look::stderr();
        writeln!(
            io::stderr().lock(),
            "  {}",
            look.paint(
                "this shell is unchanged: eval the line above, or add eval \"$(halte shell zsh)\" to ~/.zshrc",
                Tone::Warn
            )
        )?;
    }
    Ok(())
}

fn launch(provider: Provider, target: &Target) -> io::Result<()> {
    let look = Look::stderr();
    writeln!(
        io::stderr().lock(),
        "{} {} {}",
        look.paint("→", Tone::Accent),
        look.paint(
            &format!("launching {provider} as {}", target.label()),
            Tone::Strong
        ),
        look.paint(
            &format!(
                "(same as: halte use {provider} {} && {provider})",
                cli_selector(target)
            ),
            Tone::Dim
        )
    )?;
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command
        .arg("run")
        .arg(provider.as_str())
        .env(provider.terminal_key(), target.selector());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec())
    }
    #[cfg(not(unix))]
    {
        let status = command.status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("{provider} exited with {status}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use clap::Parser;

    fn screen(args: &[&str]) -> Option<Screen> {
        let cli =
            Cli::try_parse_from(std::iter::once("halte").chain(args.iter().copied())).unwrap();
        screen_for(cli.command.as_ref())
    }

    #[test]
    fn incomplete_commands_open_the_matching_screen() {
        let cases = [
            ("bare", vec![], Some(Screen::Home)),
            (
                "use",
                vec!["use"],
                Some(Screen::Use {
                    global: false,
                    provider: None,
                }),
            ),
            (
                "use provider global",
                vec!["use", "codex", "--global"],
                Some(Screen::Use {
                    global: true,
                    provider: Some(Provider::Codex),
                }),
            ),
            ("use complete", vec!["use", "codex", "a@example.com"], None),
            ("use native", vec!["use", "codex", "--native"], None),
            ("use reset", vec!["use", "claude", "--reset"], None),
            ("login", vec!["auth", "login"], Some(Screen::Login)),
            ("login complete", vec!["auth", "login", "codex"], None),
            (
                "logout",
                vec!["auth", "logout"],
                Some(Screen::Logout { provider: None }),
            ),
            ("logout selected", vec!["auth", "logout", "codex"], None),
            (
                "remove provider",
                vec!["auth", "remove", "codex"],
                Some(Screen::Remove {
                    provider: Some(Provider::Codex),
                }),
            ),
            (
                "remove complete",
                vec!["auth", "remove", "codex", "a@example.com"],
                None,
            ),
            ("run", vec!["run"], Some(Screen::Run { provider: None })),
            ("run complete", vec!["run", "codex"], None),
            ("read only", vec!["quota"], None),
        ];
        for (name, args, expected) in cases {
            assert_eq!(screen(&args), expected, "{name}");
        }
    }
}
