//! Translate account commands into library operations and terminal output.

use super::{providers, required};
use crate::cli::Auth;
use crate::diagnostics;
use crate::look::Look;
use crate::output::{self, ListFormat};
use crate::pretty::{self, Health, TreeRow};
use crate::prompt;
use halte_core::accounts::{Accounts, LoginStatus, ProfileState, SignIn};
use halte_core::paths::AppPaths;
use halte_core::provider::Provider;
use std::io::{self, Write};

pub(super) fn execute(
    command: Auth,
    paths: &AppPaths,
    look: Look,
    out: &mut impl Write,
) -> io::Result<()> {
    let accounts = |provider| Accounts::new(paths, provider);
    match command {
        Auth::Login {
            provider,
            link,
            browser,
        } => {
            let provider = required(
                provider,
                "specify a provider, e.g. 'halte auth login codex'",
            )?;
            let method = match (link, browser) {
                (true, _) => SignIn::Link,
                (_, true) => SignIn::Browser,
                _ => SignIn::for_environment(),
            };
            paths.ensure_directories()?;
            diagnostics::sign_in_link(provider, method);
            let accounts = accounts(provider);
            let profile = accounts.login(method)?;
            if let Some(group) = accounts.history_group(&profile.id)? {
                eprintln!("info: rejoined history group {group} from the earlier sign-in");
            }
            writeln!(
                out,
                "{provider}\t{}\t{}\t{}",
                profile.email, profile.is_default, profile.id
            )
        }
        Auth::Remove {
            provider,
            selector,
            signed_out,
            yes,
        } => {
            let usage = "specify a provider and an email or ID, e.g. 'halte auth remove codex me@example.com'";
            let provider = required(provider, usage)?;
            let selector = required(selector, usage)?;
            paths.ensure_directories()?;
            let state = if signed_out {
                ProfileState::SignedOut
            } else {
                ProfileState::Active
            };
            let replacement = accounts(provider).remove(&selector, state, |profile| {
                if yes {
                    Ok(())
                } else {
                    prompt::confirm_removal(provider, profile)
                }
            })?;
            if replacement.is_some() {
                diagnostics::default_changed(provider);
            }
            Ok(())
        }
        Auth::Logout { provider, selector } => {
            let provider = required(
                provider,
                "specify a provider, e.g. 'halte auth logout codex'",
            )?;
            logout(&accounts(provider), provider, selector.as_deref())
        }
        Auth::List {
            provider,
            signed_out,
            ids,
            json,
        } => {
            let mut rows = Vec::new();
            for provider in providers(provider) {
                let state = if signed_out {
                    ProfileState::SignedOut
                } else {
                    ProfileState::Active
                };
                for (profile, group) in accounts(provider).profiles_with_groups(state)? {
                    rows.push((provider, profile, group));
                }
            }
            if look.pretty && !json {
                return list_tree(out, look, providers(provider), &rows, ids, signed_out);
            }
            let format = match (json, ids) {
                (true, _) => ListFormat::Json,
                (false, true) => ListFormat::TsvWithIds,
                (false, false) => ListFormat::Tsv,
            };
            output::profiles(out, &rows, format)
        }
        Auth::Status { provider, json } => {
            let checks = providers(provider)
                .into_iter()
                .map(|provider| (provider, accounts(provider).status()))
                .collect::<Vec<_>>();
            if look.pretty && !json {
                return status_table(out, look, checks);
            }
            output::live_status(out, checks, json)
        }
    }
}

pub(super) fn logout(
    accounts: &Accounts,
    provider: Provider,
    selector: Option<&str>,
) -> io::Result<()> {
    if accounts.logout_with_replacement(selector)?.is_some() {
        diagnostics::default_changed(provider);
    }
    Ok(())
}

fn list_tree(
    out: &mut impl Write,
    look: Look,
    shown: Vec<Provider>,
    rows: &[(Provider, halte_core::Profile, Option<String>)],
    ids: bool,
    signed_out: bool,
) -> io::Result<()> {
    for provider in shown {
        let profiles: Vec<_> = rows.iter().filter(|(p, _, _)| *p == provider).collect();
        let note = match (profiles.len(), signed_out) {
            (0, true) => "no signed-out profiles".to_owned(),
            (0, false) => format!("no accounts · run 'halte auth login {provider}'"),
            (1, _) => "1 account".to_owned(),
            (n, _) => format!("{n} accounts"),
        };
        pretty::heading(out, look, provider, &note)?;
        let tree: Vec<TreeRow> = profiles
            .iter()
            .map(|(_, p, group)| TreeRow {
                label: p.email.clone(),
                selected: p.is_default && !signed_out,
                tags: if p.is_default && !signed_out {
                    vec!["default"]
                } else {
                    vec![]
                },
                detail: Some(format!(
                    "[{}]{}",
                    group.as_deref().unwrap_or("Isolated"),
                    if ids {
                        format!("  {}", p.id)
                    } else {
                        String::new()
                    }
                )),
            })
            .collect();
        pretty::tree(out, look, &tree)?;
    }
    Ok(())
}

fn status_table(
    out: &mut impl Write,
    look: Look,
    checks: Vec<output::StatusCheck>,
) -> io::Result<()> {
    let mut failed = false;
    let rows: Vec<_> = checks
        .into_iter()
        .map(|(provider, result)| match result {
            Ok(None) => (provider, "-".to_owned(), Health::Unselected),
            Ok(Some((profile, status))) => {
                let health = match status {
                    LoginStatus::SignedIn => Health::SignedIn,
                    LoginStatus::SignedOut => Health::SignedOut,
                    LoginStatus::Mismatch => Health::Mismatch,
                };
                failed |= !matches!(health, Health::SignedIn);
                (provider, profile.email, health)
            }
            Err(error) => {
                failed = true;
                (provider, error.to_string(), Health::Unavailable)
            }
        })
        .collect();
    pretty::status(out, look, &rows)?;
    if failed {
        return Err(io::Error::other(
            "check the affected profiles with 'halte auth list --ids'",
        ));
    }
    Ok(())
}
