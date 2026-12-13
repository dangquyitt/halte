//! Parse CLI arguments and translate command results into Unix exit codes.

mod cli;
mod commands;
mod diagnostics;
mod output;

use clap::Parser;
use cli::Cli;
use std::env;
use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let argv = std::iter::once("modeldock".into()).chain(cli::normalize(args));
    let cli = Cli::parse_from(argv);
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
