//! Route parsed commands and forward provider arguments without reinterpreting them.

mod config;

use crate::cli::Command;
use halte_core::paths::AppPaths;
use std::io::{self, Write};

pub fn execute(command: Command, out: &mut impl Write) -> io::Result<()> {
    match command {
        Command::Version => writeln!(out, "halte {}", env!("CARGO_PKG_VERSION")),
        Command::Config(command) => config::execute(command, &AppPaths::discover()?, out),
    }
}
