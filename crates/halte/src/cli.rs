//! Command definitions shared by argument parsing, help and completion generation.

use clap::{Parser, Subcommand};
use halte_core::provider::Provider;
use std::ffi::OsString;

#[derive(Parser)]
#[command(
    name = "halte",
    version,
    about = "Manage Codex and Claude Code accounts",
    after_help = concat!(
        "Examples:\n",
        "  halte auth login codex\n",
        "  halte use                 # choose for this terminal\n",
        "  halte use --global        # choose the global default\n",
        "  halte current codex       # check this terminal",
    )
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Sign in, list accounts, check status, sign out or remove profiles
    #[command(
        subcommand,
        after_help = concat!(
            "Providers: codex, claude\n\n",
            "Examples:\n",
            "  halte auth list --ids\n",
            "  halte auth status codex",
        )
    )]
    Auth(Auth),
    /// Choose an account for this terminal or set the global default
    #[command(after_help = concat!(
        "Omit the provider or account to choose with ↑/↓ and Enter. Esc cancels.\n",
        "A terminal pin overrides the global default. Running sessions keep their account.\n",
        "For ambiguous emails, use the ID from 'halte auth list --ids'.\n\n",
        "Examples:\n",
        "  halte use codex work@example.com\n",
        "  halte use codex --global\n",
        "  halte use claude --native\n",
        "  halte use codex --reset\n\n",
        "Without zsh integration: eval \"$(halte use codex work@example.com)\"",
    ))]
    Use {
        provider: Option<Provider>,
        #[arg(value_name = "EMAIL_OR_ID")]
        selector: Option<String>,
        /// Save the default for all unpinned terminals
        #[arg(long)]
        global: bool,
        /// Use the original CLI environment
        #[arg(long, conflicts_with = "selector")]
        native: bool,
        /// Clear this terminal's pin and follow the global default
        #[arg(long, conflicts_with_all = ["selector", "native", "global"])]
        reset: bool,
    },
    /// Print the effective email in this terminal or 'native' for one provider
    #[command(after_help = "Examples:\n  halte current codex")]
    Current { provider: Provider },
    /// Print storage directories without creating them
    #[command(after_help = "Examples:\n  halte config\n  halte config --json")]
    Config {
        /// Print a JSON object keyed by directory type
        #[arg(long)]
        json: bool,
    },
    /// Integrate Halte into your shell
    #[command(subcommand, after_help = "Examples:\n  halte shell zsh")]
    Shell(Shell),
    /// Launch the selected profile without shell integration
    #[command(after_help = "Examples:\n  halte run codex\n  halte run claude")]
    Run {
        provider: Provider,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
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
    /// Share local history and settings with the default provider home (Unix)
    Share { provider: Provider, mode: Mode },
    /// Create codex and claude launchers in a new or empty directory on PATH
    Shims { directory: std::path::PathBuf },
    /// Report usage limits for the selected profile
    Quota {
        provider: Provider,
        #[arg(long)]
        json: bool,
        /// Record Claude Code status line input from a managed session
        #[arg(long)]
        record: bool,
    },
    /// Check quota before launching and select a verified alternative if exhausted
    Auto { provider: Provider, mode: Mode },
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Mode {
    On,
    Off,
}

#[derive(Subcommand)]
pub enum Auth {
    /// Sign in through the official CLI. Only one active profile per provider and email.
    #[command(
        after_help = concat!(
            "The first login selects the profile unless native mode is explicit.\n\n",
            "Examples:\n",
            "  halte auth login          # choose a provider\n",
            "  halte auth login claude",
        )
    )]
    Login { provider: Option<Provider> },
    /// Sign out the specified profile or the selected one. Keep session files.
    #[command(
        after_help = concat!(
            "If you sign out the default, the first remaining profile becomes active.\n\n",
            "Examples:\n",
            "  halte auth logout codex\n",
            "  halte auth logout claude me@example.com",
        )
    )]
    Logout {
        provider: Provider,
        #[arg(value_name = "EMAIL_OR_ID")]
        selector: Option<String>,
    },
    /// Permanently delete one local profile, including settings and session history
    #[command(after_help = "Examples:\n  halte auth remove codex me@example.com")]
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
            "  halte auth list\n",
            "  halte auth list codex --ids\n",
            "  halte auth list --json",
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
    /// Check the selected managed identity through each provider CLI
    #[command(
        after_help = concat!(
            "Native mode is skipped. Use --local for the original selection-only format.\n\n",
            "Examples:\n",
            "  halte auth status\n",
            "  halte auth status claude --json",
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
}

#[derive(Subcommand)]
pub enum Shell {
    /// Print the zsh functions for direct codex and claude launches
    #[command(
        after_help = concat!(
            "Existing aliases and functions take precedence.\n\n",
            "Examples:\n",
            "  eval \"$(halte shell zsh)\"",
        )
    )]
    Zsh,
}
