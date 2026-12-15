//! Command definitions shared by argument parsing, help and completion generation.

use clap::{Args, CommandFactory, Parser, Subcommand};
use halte_core::provider::Provider;
use std::ffi::OsString;

#[derive(Parser)]
#[command(
    name = "halte",
    version,
    about = "Manage Codex and Claude Code accounts",
    after_help = concat!(
        "Run without a command, or leave out a required argument, to choose in the interactive screen.\n\n",
        "Examples:\n",
        "  halte                                  # open the interactive screen\n",
        "  halte codex resume --last\n",
        "  halte claude --remote-control\n",
        "  halte use codex work@example.com\n",
        "  halte --account personal@example.com codex\n",
        "  halte current                          # every provider",
    )
)]
pub struct Cli {
    /// Choose a profile for one launch. Place before codex or claude.
    #[arg(long, value_name = "EMAIL_OR_ID", value_parser = clap::builder::NonEmptyStringValueParser::new())]
    pub account: Option<String>,
    #[command(subcommand)]
    pub command: Option<Command>,
}

impl Cli {
    pub fn parse_args(argv: &[OsString]) -> Result<Self, clap::Error> {
        let mut cli = Self::try_parse_from(argv)?;
        let message = match &mut cli.command {
            Some(Command::Codex(forward) | Command::Claude(forward)) => {
                // Clap consumes a leading "--" before trailing_var_arg takes effect.
                // The provider owns that separator, just like every following argument.
                if argv
                    .iter()
                    .rev()
                    .nth(forward.args.len())
                    .is_some_and(|arg| arg == "--")
                {
                    forward.args.insert(0, "--".into());
                }
                return Ok(cli);
            }
            _ if cli.account.is_some() => "--account requires a codex or claude launch",
            Some(Command::Quota {
                record: true,
                provider,
                ..
            }) if *provider != Some(Provider::Claude) => {
                "use 'halte quota claude --record' to record Claude usage"
            }
            _ => return Ok(cli),
        };
        Err(Self::command().error(clap::error::ErrorKind::ArgumentConflict, message))
    }
}

#[derive(Args)]
pub struct Forward {
    /// Arguments passed to the provider, including --help and --version
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub args: Vec<OsString>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Launch Codex with its native arguments
    #[command(disable_help_flag = true)]
    Codex(Forward),
    /// Launch Claude Code with its native arguments
    #[command(disable_help_flag = true)]
    Claude(Forward),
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
    /// Configure shell integration and sign in to managed accounts
    Setup,
    /// Remove Halte, its shell integration and all local Halte profiles and settings
    Uninstall {
        /// Confirm permanent removal, including managed logins
        #[arg(short, long)]
        yes: bool,
    },
    /// List, join, leave, rename or delete history groups
    #[command(
        after_help = "Examples:\n  halte group\n  halte group codex\n  halte group codex me@example.com work\n  halte group codex me@example.com --leave\n  halte group rename codex work team\n  halte group delete codex team"
    )]
    #[command(args_conflicts_with_subcommands = true)]
    Group {
        #[command(subcommand)]
        action: Option<GroupAction>,
        provider: Option<Provider>,
        #[arg(value_name = "EMAIL_OR_ID")]
        selector: Option<String>,
        /// Join this group, creating it if needed
        #[arg(value_name = "NAME", conflicts_with = "leave")]
        name: Option<String>,
        /// Return to isolated history
        #[arg(long, requires = "selector")]
        leave: bool,
    },
    /// Set the default for Halte and its shims
    #[command(
        after_help = "Examples:\n  halte use codex work@example.com\n  halte use claude me@example.com"
    )]
    Use {
        provider: Option<Provider>,
        #[arg(value_name = "EMAIL_OR_ID")]
        selector: Option<String>,
    },
    /// Show the saved default without contacting the provider
    #[command(after_help = "Examples:\n  halte current\n  halte current codex --json")]
    Current {
        provider: Option<Provider>,
        /// Include profile IDs in a JSON array
        #[arg(long)]
        json: bool,
    },
    /// Check PATH and storage or show resolved directories
    #[command(
        after_help = "Examples:\n  halte doctor codex\n  halte doctor --json\n  halte doctor --paths"
    )]
    Doctor {
        provider: Option<Provider>,
        /// Print only storage paths and skip health checks
        #[arg(long, conflicts_with = "provider")]
        paths: bool,
        #[arg(long)]
        json: bool,
    },
    /// Write a completion script to stdout
    Completion {
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    /// Report usage limits for the selected profile of each provider
    #[command(after_help = "Examples:\n  halte quota\n  halte quota codex --json")]
    Quota {
        provider: Option<Provider>,
        #[arg(long)]
        json: bool,
        /// Save and print usage from the current Claude status line
        #[arg(long)]
        record: bool,
    },
    /// Show tokens and their estimated API cost by day, week or month
    #[command(
        args_conflicts_with_subcommands = true,
        after_help = "Examples:\n  halte usage\n  halte usage weekly\n  halte usage monthly claude\n  halte usage daily --month\n  halte usage --today --json"
    )]
    Usage {
        #[command(subcommand)]
        report: Option<UsageReport>,
        #[command(flatten)]
        options: UsageOptions,
    },
    /// Check quota before launching and select a verified alternative if exhausted
    #[command(after_help = "Examples:\n  halte auto\n  halte auto codex on")]
    Auto {
        provider: Option<Provider>,
        #[arg(requires = "provider")]
        mode: Option<Mode>,
    },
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
            "A successful login selects the new profile as default.\n",
            "Over SSH Halte prints a sign-in link instead of opening a browser.\n\n",
            "Examples:\n",
            "  halte auth login                # choose a provider\n",
            "  halte auth login claude\n",
            "  halte auth login codex --link   # someone else signs in from the link",
        )
    )]
    Login {
        provider: Option<Provider>,
        /// Print a link that another person or device opens to sign in
        #[arg(long, conflicts_with = "browser")]
        link: bool,
        /// Open a browser on this computer even in an SSH session
        #[arg(long)]
        browser: bool,
    },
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
        provider: Option<Provider>,
        #[arg(value_name = "EMAIL_OR_ID")]
        selector: Option<String>,
    },
    /// Permanently delete one profile and its private data
    #[command(after_help = "Examples:\n  halte auth remove codex me@example.com")]
    Remove {
        provider: Option<Provider>,
        #[arg(value_name = "EMAIL_OR_ID")]
        selector: Option<String>,
        /// Search only profiles retained after logout
        #[arg(long)]
        signed_out: bool,
        /// Skip the interactive confirmation
        #[arg(short, long)]
        yes: bool,
    },
    /// List accounts, default selection and history group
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
        /// Include profile IDs before the group column
        #[arg(long)]
        ids: bool,
        /// Print a JSON array including profile IDs
        #[arg(long)]
        json: bool,
    },
    /// Check the selected managed identity through each provider CLI
    #[command(
        after_help = concat!(
            "Use halte current for the saved selection without a live check.\n\n",
            "Examples:\n",
            "  halte auth status\n",
            "  halte auth status claude --json",
        )
    )]
    Status {
        provider: Option<Provider>,
        /// Print a JSON array with null email and ID when unselected
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
pub enum GroupAction {
    /// Rename a group and preserve its members and history
    Rename {
        provider: Provider,
        name: String,
        new_name: String,
    },
    /// Permanently delete an empty group and its history
    Delete {
        provider: Provider,
        name: String,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
pub enum UsageReport {
    /// Group usage by day (default)
    Daily(UsageOptions),
    /// Group usage by week, starting on Monday
    Weekly(UsageOptions),
    /// Group usage by month
    Monthly(UsageOptions),
}

#[derive(Args)]
pub struct UsageOptions {
    pub provider: Option<Provider>,
    /// Count only today
    #[arg(long, group = "period")]
    pub today: bool,
    /// Count only from Monday
    #[arg(long, group = "period")]
    pub week: bool,
    /// Count only from the first day of this month
    #[arg(long, group = "period")]
    pub month: bool,
    /// Print a JSON array with exact token counts
    #[arg(long)]
    pub json: bool,
}
