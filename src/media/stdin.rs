//! Standard input as a media source.
//!
//! FFmpeg needs a seekable input for most containers and BTE needs the
//! terminal's stdin for key presses, so piped data is spooled into a
//! temporary file first. The spool is size-limited and removed on exit.

use std::io::{self, Read, Write};

use tempfile::NamedTempFile;

use crate::error::BteError;

/// Maximum number of bytes accepted from standard input (1 GiB).
pub const MAX_STDIN_BYTES: u64 = 1 << 30;

/// Copies at most `limit` bytes from `reader` into a temporary file.
pub fn spool_reader(reader: &mut dyn Read, limit: u64) -> Result<NamedTempFile, BteError> {
    let io_err = |e: io::Error| BteError::Input(format!("failed to read standard input: {e}"));
    let mut file = tempfile::Builder::new()
        .prefix("bte-stdin-")
        .tempfile()
        .map_err(io_err)?;
    let copied = io::copy(&mut reader.take(limit + 1), &mut file).map_err(io_err)?;
    if copied == 0 {
        return Err(BteError::Input("standard input is empty".to_owned()));
    }
    if copied > limit {
        return Err(BteError::Input(format!(
            "standard input is larger than the {limit}-byte limit"
        )));
    }
    file.flush().map_err(io_err)?;
    Ok(file)
}

/// Spools the process's standard input.
pub fn spool_stdin() -> Result<NamedTempFile, BteError> {
    spool_reader(&mut io::stdin().lock(), MAX_STDIN_BYTES)
}
