//! Parse CLI arguments and translate command results into Unix exit codes.

mod cli;
mod commands;
mod diagnostics;
mod output;
mod prompt;

use clap::{CommandFactory, Parser};
use cli::Cli;
use std::env;
use std::io;
use std::io::IsTerminal;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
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
