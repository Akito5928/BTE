//! Terminal backend: size queries, the playback session and frame output.

use std::io::{self, IsTerminal, Write};

use crossterm::cursor::{Hide, MoveTo};
use crossterm::execute;
use crossterm::terminal::{Clear, ClearType, EnterAlternateScreen, enable_raw_mode};

use super::restore::{ActiveState, register_active, restore_terminal};
use crate::error::BteError;

/// Provides the current terminal size as `(columns, rows)`.
///
/// Abstracted so tests do not depend on a real terminal being attached.
pub trait TerminalSizeSource {
    /// Returns `(columns, rows)`.
    fn size(&self) -> io::Result<(u16, u16)>;
}

/// [`TerminalSizeSource`] backed by `crossterm`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CrosstermBackend;

impl TerminalSizeSource for CrosstermBackend {
    fn size(&self) -> io::Result<(u16, u16)> {
        crossterm::terminal::size()
    }
}

/// How the playback session prepares the terminal.
#[derive(Debug, Clone, Copy)]
pub struct SessionOptions {
    /// Switch to the alternate screen.
    pub alternate_screen: bool,
    /// Hide the cursor.
    pub hide_cursor: bool,
}

/// RAII guard for an interactive playback session. Creating it enables raw
/// mode (and optionally the alternate screen and hidden cursor); dropping it
/// restores everything, also during unwinding.
#[derive(Debug)]
pub struct TerminalSession {
    _private: (),
}

impl TerminalSession {
    /// Prepares the terminal. Fails when stdout is not an interactive terminal.
    pub fn start(options: SessionOptions) -> Result<Self, BteError> {
        if !io::stdout().is_terminal() {
            return Err(BteError::TerminalInit(
                "standard output is not a terminal; playback needs an interactive terminal \
                 (use `bte render` to write a single frame to a file or pipe)"
                    .to_owned(),
            ));
        }
        if !super::enable_ansi_output() {
            return Err(BteError::TerminalInit(
                "this console does not support ANSI escape sequences (use Windows Terminal)"
                    .to_owned(),
            ));
        }
        let init = |e: io::Error| BteError::TerminalInit(e.to_string());
        enable_raw_mode().map_err(init)?;
        let mut state = ActiveState {
            raw_mode: true,
            ..ActiveState::default()
        };
        register_active(state);
        let mut stdout = io::stdout();
        let mut run = || -> io::Result<()> {
            if options.alternate_screen {
                execute!(stdout, EnterAlternateScreen)?;
                state.alternate_screen = true;
                register_active(state);
            }
            if options.hide_cursor {
                execute!(stdout, Hide)?;
                state.cursor_hidden = true;
                register_active(state);
            }
            execute!(stdout, Clear(ClearType::All), MoveTo(0, 0))
        };
        match run() {
            Ok(()) => Ok(TerminalSession { _private: () }),
            Err(e) => {
                let _ = restore_terminal();
                Err(init(e))
            }
        }
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        if let Err(e) = restore_terminal() {
            tracing::error!(error = %e, "failed to restore the terminal");
        }
    }
}

/// Writes whole frames to stdout in a single write and counts the traffic.
#[derive(Debug, Default)]
pub struct FrameWriter {
    /// Number of write+flush operations.
    pub writes: u64,
    /// Total bytes written.
    pub bytes: u64,
}

impl FrameWriter {
    /// Writes `data` with one `write_all` and one flush.
    pub fn write_frame(&mut self, data: &str) -> io::Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        let stdout = io::stdout();
        let mut lock = stdout.lock();
        lock.write_all(data.as_bytes())?;
        lock.flush()?;
        self.writes += 1;
        self.bytes += data.len() as u64;
        Ok(())
    }
}
