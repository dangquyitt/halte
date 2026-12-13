//! Parse CLI arguments and translate command results into Unix exit codes.

mod cli;
mod commands;
mod diagnostics;
mod output;
mod prompt;

use clap::{CommandFactory, Parser};
use cli::Cli;
use modeldock_core::provider::Provider;
use std::env;
use std::io;
use std::io::IsTerminal;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let Some(provider) = env::args_os()
        .next()
        .as_deref()
        .and_then(|a| std::path::Path::new(a).file_name())
        .and_then(|s| s.to_str())
        .and_then(|s| s.parse::<Provider>().ok())
    {
        return finish(commands::dispatch(provider, &args));
    }
    // Keep provider flags and non-UTF-8 arguments out of ModelDock's parser.
    if let [mode, name, rest @ ..] = args.as_slice()
        && mode == "__exec"
    {
        let Some(provider) = name.to_str().and_then(|s| s.parse::<Provider>().ok()) else {
            return ExitCode::from(2);
        };
        return finish(commands::dispatch(provider, rest));
    }
    let cli = Cli::try_parse().unwrap_or_else(|error| {
        // Suggest the declared command without ever running it on the user's behalf.
        if error.kind() == clap::error::ErrorKind::InvalidSubcommand {
            let tree = Cli::command();
            let first = args.first().and_then(|s| s.to_str());
            if first == Some("switch") {
                eprintln!("hint: try 'mdk use --global'");
            } else if let Some(name) = first
                && tree
                    .find_subcommand("auth")
                    .and_then(|auth| auth.find_subcommand(name))
                    .is_some()
            {
                eprintln!("hint: try 'mdk auth {name}'");
            } else if first == Some("auth")
                && let Some(name) = args.get(1).and_then(|s| s.to_str())
                && tree.find_subcommand(name).is_some()
            {
                eprintln!("hint: try 'mdk {name}'");
            }
        }
        error.exit()
    });
    let Some(command) = cli.command else {
        return finish(Cli::command().print_help());
    };
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        use cli::Command;
        let usage = match &command {
            Command::Use { provider: None, .. }
            | Command::Auth(cli::Auth::Login { provider: None }) => {
                Some("specify a provider (codex or claude) outside a terminal")
            }
            Command::Use {
                selector: None,
                native: false,
                reset: false,
                global,
                ..
            } => Some(if *global {
                "provide an email, a profile ID or --native outside a terminal"
            } else {
                "provide an email, a profile ID, --native or --reset outside a terminal"
            }),
            _ => None,
        };
        if let Some(message) = usage {
            Cli::command()
                .error(clap::error::ErrorKind::MissingRequiredArgument, message)
                .exit();
        }
    }
    finish(commands::execute(command, &mut io::stdout().lock()))
}

fn finish(result: io::Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            diagnostics::report_error(&error);
            ExitCode::FAILURE
        }
    }
}
