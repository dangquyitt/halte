use crate::cli::{Auth, Command};
use crate::look::{Look, Tone};
use halte_core::accounts::{Accounts, Launch};
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use halte_tui::{Outcome, Resume, Screen, Target};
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
    let mut resume = None;
    while let Some(outcome) = halte_tui::run(screen, resume.take())? {
        match outcome {
            Outcome::Done { summary, command } => return report(&summary, &command),
            Outcome::Run { provider, target } => return launch(provider, &target),
            Outcome::Login { provider, method } => {
                let paths = AppPaths::discover()?;
                crate::diagnostics::sign_in_link(provider, method);
                let profile = Accounts::new(&paths, provider).login(method)?;
                let message = format!("signed in to {provider} as {}", profile.email);
                if screen != Screen::Home {
                    let flag = match method {
                        halte_core::accounts::SignIn::Browser => " --browser",
                        halte_core::accounts::SignIn::Link => " --link",
                    };
                    return report(&message, &format!("halte auth login {provider}{flag}"));
                }
                resume = Some(Resume {
                    provider,
                    id: profile.id,
                    message,
                });
            }
            Outcome::LogoutNative {
                provider,
                email,
                next_default,
            } => {
                eprintln!("Signing out of {provider} as {email}…");
                if let Some(next) = &next_default {
                    eprintln!("Halte default after logout: {}", next.email);
                }
                Accounts::new(&AppPaths::discover()?, provider).logout_native(
                    &email,
                    next_default
                        .as_ref()
                        .map(|a| (a.id.as_str(), a.email.as_str())),
                )?;
                let mut message = format!("signed out of {provider} as {email}");
                if let Some(profile) = next_default {
                    message = format!("{provider} now uses {}", profile.email);
                }
                if screen != Screen::Home {
                    return writeln!(io::stderr().lock(), "✓ {message}");
                }
                resume = Some(Resume {
                    provider,
                    id: String::new(),
                    message,
                });
            }
            Outcome::Logout { provider, account } => {
                eprintln!("Signing out of {provider} as {}…", account.email);
                let replacement = Accounts::new(&AppPaths::discover()?, provider)
                    .logout_with_replacement(Some(&account.id))?;
                let mut message = format!("signed out of {provider} as {}", account.email);
                if screen != Screen::Home {
                    report(
                        &message,
                        &format!("halte auth logout {provider} {}", account.email),
                    )?;
                    if replacement.is_some() {
                        crate::diagnostics::default_changed(provider);
                    }
                    return Ok(());
                }
                if let Some(next) = replacement {
                    message.push_str(&format!(" · default: {}", next.email));
                }
                resume = Some(Resume {
                    provider,
                    id: account.id,
                    message,
                });
            }
        }
    }
    Ok(())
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
