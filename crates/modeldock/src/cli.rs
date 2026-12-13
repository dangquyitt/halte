//! Command definitions shared by argument parsing, help and completion generation.

use clap::{Parser, Subcommand};
use std::ffi::OsString;

#[derive(Parser)]
#[command(
    name = "modeldock",
    version,
    about = "Manage Codex and Claude Code accounts",
    after_help = concat!(
        "Examples:\n",
        "  modeldock config paths\n",
    )
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Inspect local configuration
    #[command(subcommand, after_help = "Examples:\n  modeldock config paths")]
    Config(Config),
    /// Print the ModelDock version
    Version,
}

#[derive(Subcommand)]
pub enum Config {
    /// Print storage directories without creating them
    #[command(after_help = "Examples:\n  modeldock config paths\n  modeldock config paths --json")]
    Paths {
        /// Print a JSON object keyed by directory type
        #[arg(long)]
        json: bool,
    },
}

// Keep older scripts working without duplicating subcommand definitions.
pub fn normalize(mut args: Vec<OsString>) -> Vec<OsString> {
    let topic = usize::from(args.first().is_some_and(|s| s == "help"));
    match args.get(topic).and_then(|arg| arg.to_str()) {
        Some("config") if args.len() == 1 => args.push("paths".into()),
        None if args.is_empty() => args.push("--help".into()),
        _ => {}
    }
    args
}
