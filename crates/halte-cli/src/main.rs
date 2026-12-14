//! Parse CLI arguments and translate command results into Unix exit codes.

mod cli;
mod commands;
mod diagnostics;
mod interactive;
mod look;
mod output;
mod pretty;
mod prompt;
#[cfg(unix)]
mod shell;
mod shims;

use clap::CommandFactory;
use cli::Cli;
use std::env;
use std::io;
use std::io::IsTerminal;
use std::process::ExitCode;

fn main() -> ExitCode {
    let argv: Vec<_> = env::args_os().collect();
    // Shims forward even --help, --version and -- verbatim to the provider.
    if let Some(provider) = argv
        .first()
        .and_then(|name| std::path::Path::new(name).file_name())
        .and_then(|name| name.to_str())
        .and_then(|name| name.parse().ok())
    {
        return finish(commands::launch(
            provider,
            halte_core::accounts::Launch::Shim,
            &argv[1..],
        ));
    }
    let cli = Cli::parse_args(&argv).unwrap_or_else(|error| {
        // Suggest the declared command without ever running it on the user's behalf.
        if error.kind() == clap::error::ErrorKind::InvalidSubcommand {
            let args = &argv[1..];
            let tree = Cli::command();
            let first = args.first().and_then(|s| s.to_str());
            if first == Some("switch") {
                eprintln!("hint: try 'halte use'");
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
            return finish(interactive::run(screen));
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
    finish(commands::execute(
        command,
        cli.account.as_deref(),
        &mut io::stdout().lock(),
    ))
}

fn finish(result: io::Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if error.kind() == io::ErrorKind::Interrupted => ExitCode::from(130),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            diagnostics::report_error(&error);
            if error
                .get_ref()
                .is_some_and(|e| e.is::<halte_core::error::LaunchError>())
            {
                return ExitCode::from(if error.kind() == io::ErrorKind::NotFound {
                    127
                } else {
                    126
                });
            }
            ExitCode::FAILURE
        }
    }
}
