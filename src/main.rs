use std::process::ExitCode;

use bte::cli::Cli;
use bte::error::{AppExitCode, BteError};
use clap::Parser;

fn main() -> ExitCode {
    let cli = match Cli::try_parse_from(std::env::args_os()) {
        Ok(cli) => cli,
        Err(e) => {
            // --help / --version are reported on stdout with success.
            let code = if e.use_stderr() {
                AppExitCode::CliArguments
            } else {
                AppExitCode::Success
            };
            let _ = e.print();
            return code.into();
        }
    };

    let default_level = match cli.common() {
        Some(c) if c.verbose => "debug",
        Some(c) if c.quiet => "error",
        _ => "warn",
    };
    bte::logging::init_from_env_with_default(default_level);

    match bte::app::run(cli) {
        Ok(()) => AppExitCode::Success.into(),
        Err(err) => {
            // Debug details go to the log (BTE_LOG=debug); users see the message.
            tracing::debug!(error = ?err, "command failed");
            eprintln!("error: {err}");
            match err.downcast_ref::<BteError>() {
                Some(bte_err) => bte_err.exit_code().into(),
                None => AppExitCode::General.into(),
            }
        }
    }
}
