//! Command dispatch.

use std::io::Write;

use crate::cli::{Cli, Command};
use crate::commands;
use crate::config::store::ConfigStore;
use crate::error::BteError;

pub use crate::commands::validate_input;

/// Runs the application for a parsed command line, writing normal output to
/// stdout. Errors carry a [`BteError`] that `main` maps to an exit code.
pub fn run(cli: Cli) -> anyhow::Result<()> {
    let command = cli.into_command()?;
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    dispatch(command, None, &mut out)?;
    Ok(())
}

/// Executes one command. `store` overrides the config file location (used by
/// tests); `None` selects the OS default.
pub fn dispatch(
    command: Command,
    store: Option<&ConfigStore>,
    out: &mut dyn Write,
) -> Result<(), BteError> {
    tracing::debug!(?command, "dispatching command");
    match command {
        Command::Play(args) => commands::play::run(args, store, out),
        Command::Render(args) => commands::render::run(args, store, out),
        Command::Info(args) => commands::info::run(args, store, out),
        Command::Doctor => commands::doctor::run(store, out),
        Command::Config { action } => {
            let store = match store {
                Some(s) => s.clone(),
                None => ConfigStore::from_os()?,
            };
            commands::config::run(action, &store, out)
        }
    }
}
