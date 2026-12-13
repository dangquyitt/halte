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
