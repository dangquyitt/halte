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
    let argv = std::iter::once("modeldock".into()).chain(cli::normalize(args));
    let cli = Cli::parse_from(argv);
    if let cli::Command::Auth(cli::Auth::Switch {
        selector: None,
        native: false,
        ..
    }) = &cli.command
        && !io::stdin().is_terminal()
    {
        Cli::command()
            .error(
                clap::error::ErrorKind::MissingRequiredArgument,
                "provide an email, a profile ID or --native outside a terminal",
            )
            .exit();
    }
    finish(commands::execute(cli.command, &mut io::stdout().lock()))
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
