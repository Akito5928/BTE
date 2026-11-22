//! `bte config`.

use std::io::Write;

use crate::cli::ConfigCommand;
use crate::config::store::ConfigStore;
use crate::error::BteError;

/// Runs a config subcommand against `store`.
pub fn run(
    action: ConfigCommand,
    store: &ConfigStore,
    out: &mut dyn Write,
) -> Result<(), BteError> {
    match action {
        ConfigCommand::Show => {
            let config = store.load_or_default()?;
            out.write_all(config.to_toml_string()?.as_bytes())?;
        }
        ConfigCommand::Get { key } => {
            let config = store.load_or_default()?;
            writeln!(out, "{}", config.get(&key)?)?;
        }
        ConfigCommand::Set { key, value } => {
            let mut config = store.load_or_default()?;
            config.set(&key, &value)?;
            store.save(&config)?;
            writeln!(out, "{key} = {}", config.get(&key)?)?;
        }
        ConfigCommand::Reset => {
            store.reset()?;
            writeln!(out, "configuration reset to defaults")?;
        }
    }
    Ok(())
}
