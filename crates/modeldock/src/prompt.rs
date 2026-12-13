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

pub fn choose(profiles: &[Profile]) -> io::Result<&Profile> {
    if profiles.is_empty() {
        return Err(io::Error::other(
            "no profiles available, run 'modeldock auth login <provider>'",
        ));
    }
    for (index, profile) in profiles.iter().enumerate() {
        let marker = if profile.is_default { "*" } else { " " };
        writeln!(
            io::stderr().lock(),
            "{marker} {}. {} ({})",
            index + 1,
            profile.email,
            profile.id
        )?;
    }
    let answer = read_answer("Select a profile number (Enter to cancel): ")?;
    if answer.is_empty() {
        return Err(io::Error::other("selection cancelled"));
    }
    answer
        .parse::<usize>()
        .ok()
        .and_then(|number| number.checked_sub(1))
        .and_then(|index| profiles.get(index))
        .ok_or_else(|| io::Error::other("invalid profile number"))
}
