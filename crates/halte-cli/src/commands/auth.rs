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
            let profile = accounts(provider).login(method)?;
            output::profiles(out, &[(provider, profile)], ListFormat::TsvWithIds)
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
            let replacement = accounts(provider).logout_with_replacement(selector.as_deref())?;
            if replacement.is_some() {
                diagnostics::default_changed(provider);
            }
            Ok(())
        }
        Auth::List {
            provider,
            signed_out,
            ids,
            json,
        } => {
            let mut rows = Vec::new();
            for provider in providers(provider) {
                let accounts = accounts(provider);
                let mut profiles = if signed_out {
                    accounts.signed_out()?
                } else {
                    accounts.list()?
                };
                if !signed_out && let Some(email) = accounts.cached_system_login() {
                    let selected = accounts.current()?.is_none();
                    if let Some(existing) = profiles
                        .iter_mut()
                        .find(|p| p.email.eq_ignore_ascii_case(&email))
                    {
                        existing.is_default |= selected;
                    } else {
                        profiles.push(halte_core::Profile {
                            id: "--native".into(),
                            email,
                            is_default: selected,
                        });
                        profiles.sort_by(|a, b| a.email.cmp(&b.email));
                    }
                }
                for profile in profiles {
                    rows.push((provider, profile));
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
        Auth::Status {
            provider,
            json,
            local,
        } => {
            if !local {
                let checks = providers(provider)
                    .into_iter()
                    .map(|provider| (provider, accounts(provider).status()))
                    .collect::<Vec<_>>();
                if look.pretty && !json {
                    return status_table(out, look, checks);
                }
                return output::live_status(out, checks, json);
            }
            let mut rows = Vec::new();
            for provider in providers(provider) {
                rows.push((provider, accounts(provider).current()?));
            }
            output::status(out, &rows, json)
        }
    }
}

fn list_tree(
    out: &mut impl Write,
    look: Look,
    shown: Vec<Provider>,
    rows: &[(Provider, halte_core::Profile)],
    ids: bool,
    signed_out: bool,
) -> io::Result<()> {
    for provider in shown {
        let profiles: Vec<_> = rows.iter().filter(|(p, _)| *p == provider).collect();
        let note = match (profiles.len(), signed_out) {
            (0, true) => "no signed-out profiles".to_owned(),
            (0, false) => format!("no accounts · run 'halte auth login {provider}'"),
            (1, _) => "1 account".to_owned(),
            (n, _) => format!("{n} accounts"),
        };
        pretty::heading(out, look, provider, &note)?;
        let tree: Vec<TreeRow> = profiles
            .iter()
            .map(|(_, p)| TreeRow {
                label: p.email.clone(),
                selected: p.is_default && !signed_out,
                tags: if p.is_default && !signed_out {
                    vec!["default"]
                } else {
                    vec![]
                },
                detail: ids.then(|| p.id.clone()),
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
            Ok(None) => (provider, "-".to_owned(), Health::Native),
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
