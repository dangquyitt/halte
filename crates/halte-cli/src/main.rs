//! Parse CLI arguments and translate command results into Unix exit codes.

mod cli;
mod commands;
mod diagnostics;
mod interactive;
mod look;
mod output;
mod pin;
mod pretty;
mod prompt;

use clap::{CommandFactory, Parser};
use cli::Cli;
use halte_core::provider::Provider;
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
    // Keep provider flags and non-UTF-8 arguments out of Halte's parser.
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
                eprintln!("hint: try 'halte use --global'");
            } else if let Some(name) = first
                && tree
                    .find_subcommand("auth")
                    .and_then(|auth| auth.find_subcommand(name))
                    .is_some()
            {
                eprintln!("hint: try 'halte auth {name}'");
            } else if first == Some("auth")
                && let Some(name) = args.get(1).and_then(|s| s.to_str())
                && tree.find_subcommand(name).is_some()
            {
                eprintln!("hint: try 'halte {name}'");
            }
        }
        error.exit()
    });
    if let Some(screen) = interactive::screen_for(cli.command.as_ref()) {
        if io::stdin().is_terminal() && io::stderr().is_terminal() {
            return finish(interactive::run(screen, &mut io::stdout().lock()));
        }
        if cli.command.is_none() {
            return finish(Cli::command().print_help());
        }
        Cli::command()
            .error(
                clap::error::ErrorKind::MissingRequiredArgument,
                interactive::usage(screen),
            )
            .exit();
    }
    let Some(command) = cli.command else {
        return finish(Cli::command().print_help());
    };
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
