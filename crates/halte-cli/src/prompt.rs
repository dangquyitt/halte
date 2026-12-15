//! Interactive prompts use stderr so stdout remains safe to pipe.
use halte_core::Profile;
use halte_core::provider::Provider;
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
    let message = format!(
        "Permanently delete {provider} profile {} ({}) and its private data? [y/N] ",
        profile.email, profile.id
    );
    confirm_delete(&message)
}

pub fn confirm_delete(message: &str) -> io::Result<()> {
    if !io::stdin().is_terminal() {
        return Err(io::Error::other("removal requires a terminal or --yes"));
    }
    match read_answer(message)?.to_ascii_lowercase().as_str() {
        "y" | "yes" => Ok(()),
        _ => Err(io::Error::other("removal cancelled")),
    }
}

#[cfg(unix)]
pub fn confirm_uninstall() -> io::Result<()> {
    if !io::stdin().is_terminal() {
        return Err(io::Error::other("uninstall requires a terminal or --yes"));
    }
    let message = "Remove Halte and permanently delete all Halte profiles, managed logins, isolated and group histories, settings and caches? Original Codex and Claude homes will be kept. [y/N] ";
    match read_answer(message)?.to_ascii_lowercase().as_str() {
        "y" | "yes" => Ok(()),
        _ => Err(io::Error::other("uninstall cancelled")),
    }
}

#[cfg(unix)]
pub fn setup_login(provider: Provider) -> io::Result<bool> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Ok(false);
    }
    if let Ok(Some(email)) = provider.native_email() {
        eprintln!("Existing {provider} login detected ({email}). Halte will leave it untouched.");
    }
    let message = format!("Sign in to create a managed {provider} account? [y/N] ");
    Ok(matches!(
        read_answer(&message)?.to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}
