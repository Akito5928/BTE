//! `bte doctor`.

use std::io::Write;

use crate::config::store::ConfigStore;
use crate::diagnostics::{format_report, run_checks};
use crate::error::BteError;
use crate::terminal::capabilities::TerminalCapabilities;

/// Prints the environment report. Problems are reported in the text; the
/// command itself succeeds.
pub fn run(store: Option<&ConfigStore>, out: &mut dyn Write) -> Result<(), BteError> {
    let checks = run_checks(&TerminalCapabilities::detect(), store);
    out.write_all(format_report(&checks).as_bytes())?;
    Ok(())
}
