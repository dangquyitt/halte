//! Command definitions shared by argument parsing, help and completion generation.

use clap::{Parser, Subcommand};
use modeldock_core::provider::Provider;
use std::ffi::OsString;

#[derive(Parser)]
#[command(
    name = "modeldock",
    version,
    about = "Manage Codex and Claude Code accounts",
    after_help = concat!(
        "Examples:\n",
        "  modeldock auth login codex\n",
        "  modeldock auth status\n",
        "  modeldock config paths\n",
        "  modeldock help auth switch",
    )
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Manage subscription logins and account selection
    #[command(
        subcommand,
        after_help = concat!(
            "Providers: codex, claude\n\n",
            "Examples:\n",
            "  modeldock auth list --ids\n",
            "  modeldock auth switch codex me@example.com",
        )
    )]
    Auth(Auth),
    /// Inspect local configuration
    #[command(subcommand, after_help = "Examples:\n  modeldock config paths")]
    Config(Config),
    /// Integrate ModelDock into your shell
    #[command(subcommand, after_help = "Examples:\n  modeldock shell zsh")]
    Shell(Shell),
    /// Launch the selected profile without shell integration
    #[command(after_help = "Examples:\n  modeldock run codex\n  modeldock run claude")]
    Run { provider: Provider },
    /// Check PATH, provider executables, shell integration and local storage
    Doctor {
        /// Check only one provider
        provider: Option<Provider>,
    },
    /// Write a completion script to stdout
    Completion {
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    /// Print the ModelDock version
    Version,
}

#[derive(Subcommand)]
pub enum Auth {
    /// Sign in through the official CLI. Only one active profile per provider and email.
    #[command(
        after_help = concat!(
            "The first login selects the profile unless native mode is explicit.\n\n",
            "Examples:\n",
            "  modeldock auth login codex\n",
            "  modeldock auth login claude",
        )
    )]
    Login { provider: Provider },
    /// Sign out the specified profile or the selected one. Keep session files.
    #[command(
        after_help = concat!(
            "If you sign out the default, the first remaining profile becomes active.\n\n",
            "Examples:\n",
            "  modeldock auth logout codex\n",
            "  modeldock auth logout claude me@example.com",
        )
    )]
    Logout {
        provider: Provider,
        #[arg(value_name = "EMAIL_OR_ID")]
        selector: Option<String>,
    },
    /// Permanently delete one local profile, including settings and session history
    #[command(after_help = "Examples:\n  modeldock auth remove codex me@example.com")]
    Remove {
        provider: Provider,
        #[arg(value_name = "EMAIL_OR_ID")]
        selector: String,
        /// Search only profiles retained after logout
        #[arg(long)]
        signed_out: bool,
        /// Skip the interactive confirmation
        #[arg(short, long)]
        yes: bool,
    },
    /// List profiles as tab-separated provider, email and default status
    #[command(
        after_help = concat!(
            "Examples:\n",
            "  modeldock auth list\n",
            "  modeldock auth list codex --ids\n",
            "  modeldock auth list --json",
        )
    )]
    List {
        provider: Option<Provider>,
        /// List only profiles retained after logout
        #[arg(long)]
        signed_out: bool,
        /// Append the profile ID to each TSV row
        #[arg(long)]
        ids: bool,
        /// Print a JSON array including profile IDs
        #[arg(long)]
        json: bool,
    },
    /// Print the selected email or 'native' for one provider
    #[command(after_help = "Examples:\n  modeldock auth current codex")]
    Current { provider: Provider },
    /// Check the selected managed identity through each provider CLI
    #[command(
        after_help = concat!(
            "Native mode is skipped. Use --local for the original selection-only format.\n\n",
            "Examples:\n",
            "  modeldock auth status\n",
            "  modeldock auth status claude --json",
        )
    )]
    Status {
        provider: Option<Provider>,
        /// Show selections only, without starting provider processes
        #[arg(long)]
        local: bool,
        /// Print a JSON array with null email and ID in native mode
        #[arg(long)]
        json: bool,
    },
    /// Select an account for future launches in integrated shells
    #[command(
        after_help = concat!(
            "Use the ID from 'modeldock auth list --ids' for ambiguous emails.\n",
            "Omit the selector in a terminal to choose from a numbered list.\n",
            "Existing sessions keep their original account.\n\n",
            "Examples:\n",
            "  modeldock auth switch codex me@example.com\n",
            "  modeldock auth switch claude --native",
        )
    )]
    Switch {
        provider: Provider,
        #[arg(value_name = "EMAIL_OR_ID")]
        selector: Option<String>,
        /// Return to the original provider configuration
        #[arg(long, conflicts_with = "selector")]
        native: bool,
    },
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

#[derive(Subcommand)]
pub enum Shell {
    /// Print the zsh functions for direct codex and claude launches
    #[command(
        after_help = concat!(
            "Existing aliases and functions take precedence.\n\n",
            "Examples:\n",
            "  eval \"$(modeldock shell zsh)\"",
        )
    )]
    Zsh,
}

// Keep older scripts working without duplicating subcommand definitions.
pub fn normalize(mut args: Vec<OsString>) -> Vec<OsString> {
    let topic = usize::from(args.first().is_some_and(|s| s == "help"));
    match args.get(topic).and_then(|arg| arg.to_str()) {
        Some("login" | "logout" | "list" | "switch" | "current") => {
            args.insert(topic, "auth".into());
        }
        Some("config") if args.len() == 1 => args.push("paths".into()),
        Some("auth" | "shell") if args.len() == 1 => args.push("--help".into()),
        None if args.is_empty() => args.push("--help".into()),
        _ => {}
    }
    args
}
