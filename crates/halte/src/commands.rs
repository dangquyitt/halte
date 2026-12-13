//! Route parsed commands and forward provider arguments without reinterpreting them.

mod auth;
mod config;
mod doctor;

use crate::cli::Command;
use halte_core::accounts::Accounts;
use halte_core::paths::AppPaths;
use std::io::{self, Write};

pub fn execute(command: Command, out: &mut impl Write) -> io::Result<()> {
    match command {
        Command::Doctor { provider } => doctor::execute(provider, &AppPaths::discover()?, out),
        Command::Version => writeln!(out, "halte {}", env!("CARGO_PKG_VERSION")),
        Command::Run { provider } => Accounts::new(&AppPaths::discover()?, provider).launch(),
        Command::Auth(command) => auth::execute(command, &AppPaths::discover()?, out),
        Command::Config(command) => config::execute(command, &AppPaths::discover()?, out),
    }
}
