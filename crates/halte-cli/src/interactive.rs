use crate::cli::{Auth, Command};
use crate::look::{Look, Tone};
use halte_core::accounts::{Accounts, Launch};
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
        } => Some(Screen::Use {
            provider: *provider,
        }),
        Command::Auth(Auth::Login { provider: None, .. }) => Some(Screen::Login),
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
        _ => None,
    }
}

pub fn usage(screen: Screen) -> &'static str {
    match screen {
        Screen::Home => "run 'halte --help' to see the commands",
        Screen::Use { .. } => {
            "specify a provider and an email, a profile ID or --native, e.g. 'halte use codex me@example.com'"
        }
        Screen::Login => "specify a provider, e.g. 'halte auth login codex'",
        Screen::Logout { .. } => {
            "specify a provider, e.g. 'halte auth logout codex me@example.com'"
        }
        Screen::Remove { .. } => {
            "specify a provider and an email or ID, e.g. 'halte auth remove codex me@example.com'"
        }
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

pub fn run(screen: Screen) -> io::Result<()> {
    let Some(outcome) = halte_tui::run(screen)? else {
        return Ok(());
    };
    match outcome {
        Outcome::Done { summary, command } => report(&summary, &command),
        Outcome::Login { provider, method } => {
            let paths = AppPaths::discover()?;
            paths.ensure_directories()?;
            crate::diagnostics::sign_in_link(provider, method);
            let profile = Accounts::new(&paths, provider).login(method)?;
            let flag = match method {
                halte_core::accounts::SignIn::Browser => "",
                halte_core::accounts::SignIn::Link => " --link",
            };
            report(
                &format!("signed in to {provider} as {}", profile.email),
                &format!("halte auth login {provider}{flag}"),
            )?;
            let account = halte_tui::Account {
                id: profile.id,
                email: profile.email,
            };
            launch(provider, &Target::Profile(account))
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

fn launch(provider: Provider, target: &Target) -> io::Result<()> {
    let look = Look::stderr();
    let hint = match target {
        Target::Native => String::new(),
        Target::Profile(account) => {
            format!(" (same as: halte --account {} {provider})", account.email)
        }
    };
    writeln!(
        io::stderr().lock(),
        "{} {}{}",
        look.paint("→", Tone::Accent),
        look.paint(
            &format!("launching {provider} as {}", target.label()),
            Tone::Strong
        ),
        look.paint(&hint, Tone::Dim)
    )?;
    let launch = match target {
        Target::Native => Launch::Native,
        Target::Profile(account) => Launch::Account(&account.id),
    };
    crate::commands::launch(provider, launch, &[])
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
            ("use", vec!["use"], Some(Screen::Use { provider: None })),
            (
                "use provider",
                vec!["use", "codex"],
                Some(Screen::Use {
                    provider: Some(Provider::Codex),
                }),
            ),
            ("use complete", vec!["use", "codex", "a@example.com"], None),
            ("use native", vec!["use", "codex", "--native"], None),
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
            ("read only", vec!["quota"], None),
        ];
        for (name, args, expected) in cases {
            assert_eq!(screen(&args), expected, "{name}");
        }
    }
}
