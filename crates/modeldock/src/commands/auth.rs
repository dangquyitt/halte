//! Translate account commands into library operations and terminal output.

use crate::cli::Auth;
use crate::diagnostics;
use crate::output::{self, ListFormat};
use crate::prompt;
use modeldock_core::accounts::{Accounts, ProfileState};
use modeldock_core::paths::AppPaths;
use modeldock_core::provider::Provider;
use std::io::{self, Write};

pub(super) fn execute(command: Auth, paths: &AppPaths, out: &mut impl Write) -> io::Result<()> {
    let accounts = |provider| Accounts::new(paths, provider);
    match command {
        Auth::Login { provider } => {
            paths.ensure_directories()?;
            let profile = accounts(provider).login()?;
            output::profiles(out, &[(provider, profile)], ListFormat::TsvWithIds)
        }
        Auth::Remove {
            provider,
            selector,
            signed_out,
            yes,
        } => {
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
            let replacement = accounts(provider).logout_with_replacement(selector.as_deref())?;
            if replacement.is_some() {
                diagnostics::default_changed(provider);
            }
            Ok(())
        }
        Auth::Switch {
            provider,
            selector,
            native,
        } => {
            paths.ensure_directories()?;
            match (selector, native) {
                (Some(id), false) => accounts(provider).select(&id),
                (None, true) => accounts(provider).select_native(),
                (None, false) => {
                    let accounts = accounts(provider);
                    let profiles = accounts.list()?;
                    let chosen = prompt::choose(&profiles)?;
                    accounts.select(&chosen.id)
                }
                _ => Err(io::Error::other("choose an account or --native")),
            }
        }
        Auth::Current { provider } => {
            let profile = accounts(provider).current()?;
            writeln!(out, "{}", output::selected_email(profile.as_ref()))
        }
        Auth::List {
            provider,
            signed_out,
            ids,
            json,
        } => {
            let mut rows = Vec::new();
            for &provider in providers(&provider) {
                let accounts = accounts(provider);
                let profiles = if signed_out {
                    accounts.signed_out()?
                } else {
                    accounts.list()?
                };
                for profile in profiles {
                    rows.push((provider, profile));
                }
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
                let checks = providers(&provider)
                    .iter()
                    .map(|&provider| (provider, accounts(provider).status()))
                    .collect::<Vec<_>>();
                return output::live_status(out, checks, json);
            }
            let mut rows = Vec::new();
            for &provider in providers(&provider) {
                rows.push((provider, accounts(provider).current()?));
            }
            output::status(out, &rows, json)
        }
    }
}

fn providers(filter: &Option<Provider>) -> &[Provider] {
    match filter {
        Some(provider) => std::slice::from_ref(provider),
        None => &Provider::ALL,
    }
}
