//! Interactive prompts use stderr so stdout remains safe to pipe.
use modeldock_core::Profile;
use modeldock_core::provider::Provider;
use std::io::{self, IsTerminal, Write};

fn read_answer(message: &str) -> io::Result<String> {
    let mut err = io::stderr().lock();
    write!(err, "{message}")?;
    err.flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().to_owned())
}

pub fn confirm_removal(provider: Provider, profile: &Profile) -> io::Result<()> {
    if !io::stdin().is_terminal() {
        return Err(io::Error::other("removal requires a terminal or --yes"));
    }
    let message = format!(
        "Permanently delete {provider} profile {} ({}) and its local history? [y/N] ",
        profile.email, profile.id
    );
    match read_answer(&message)?.to_ascii_lowercase().as_str() {
        "y" | "yes" => Ok(()),
        _ => Err(io::Error::other("removal cancelled")),
    }
}

fn select(label: &str, items: &[String], default: usize) -> io::Result<Option<usize>> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err(io::Error::other(
            "specify a provider and account outside a terminal",
        ));
    }
    dialoguer::Select::new()
        .with_prompt(format!("{label}  (↑/↓ move, Enter select, Esc cancel)"))
        .items(items)
        .default(default)
        .interact_opt()
        .map_err(io::Error::other)
}

pub fn provider(value: Option<Provider>) -> io::Result<Option<Provider>> {
    if value.is_some() {
        return Ok(value);
    }
    let names = Provider::ALL.map(|p| p.to_string());
    Ok(select("Provider", &names, 0)?.map(|i| Provider::ALL[i]))
}

pub fn selector(
    accounts: &modeldock_core::accounts::Accounts,
    provider: Provider,
    selector: Option<String>,
    terminal: bool,
) -> io::Result<Option<String>> {
    if selector.is_some() {
        return Ok(selector);
    }
    let profiles = accounts.list()?;
    if profiles.is_empty() {
        return Err(io::Error::other(format!(
            "no profiles available, run 'mdk auth login {provider}'"
        )));
    }
    let pin = terminal
        .then(|| std::env::var(provider.terminal_key()).ok())
        .flatten();
    let default = profiles
        .iter()
        .position(|p| pin.as_ref().map_or(p.is_default, |id| id == &p.id))
        .unwrap_or(0);
    let items = profiles
        .iter()
        .map(|p| {
            let mut label = p.email.clone();
            if profiles
                .iter()
                .any(|other| other.email == p.email && other.id != p.id)
            {
                label.push_str(&format!(" ({})", p.id));
            }
            if p.is_default {
                label.push_str("  [default]");
            }
            if pin.as_ref() == Some(&p.id) {
                label.push_str("  [terminal]");
            }
            label
        })
        .collect::<Vec<_>>();
    let scope = if terminal { "terminal" } else { "global" };
    Ok(select(&format!("{provider} · {scope}"), &items, default)?.map(|i| profiles[i].id.clone()))
}
