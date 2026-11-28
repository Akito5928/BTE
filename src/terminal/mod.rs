//! Terminal geometry. Phase 1 only queries the size; there is no raw mode,
//! alternate screen or resize handling yet.

#[cfg(feature = "cli")]
pub mod backend;
pub mod capabilities;
pub mod diff;
#[cfg(feature = "cli")]
pub mod restore;
#[cfg(feature = "cli")]
pub mod status;

#[cfg(feature = "cli")]
use crate::error::BteError;
#[cfg(feature = "cli")]
use backend::TerminalSizeSource;

/// Size of the whole terminal window in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalSize {
    /// Number of columns.
    pub cols: u16,
    /// Number of rows.
    pub rows: u16,
}

/// Size of the area available for drawing (terminal minus status rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanvasSize {
    /// Number of columns.
    pub cols: u16,
    /// Number of rows (may be 0 on a very small terminal).
    pub rows: u16,
}

impl CanvasSize {
    /// Whether nothing can be drawn.
    pub fn is_empty(self) -> bool {
        self.cols == 0 || self.rows == 0
    }
}

/// Split of the terminal into canvas and status rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// Whole terminal.
    pub terminal: TerminalSize,
    /// Drawing area.
    pub canvas: CanvasSize,
    /// Rows reserved below the canvas.
    pub status_rows: u16,
}

impl TerminalSize {
    /// Splits the terminal, reserving `status_rows` rows at the bottom.
    ///
    /// A 120x30 terminal with one status row yields a 120x29 canvas.
    pub fn layout(self, status_rows: u16) -> Layout {
        Layout {
            terminal: self,
            canvas: CanvasSize {
                cols: self.cols,
                rows: self.rows.saturating_sub(status_rows),
            },
            status_rows,
        }
    }
}

/// Queries `source` and validates the result.
#[cfg(feature = "cli")]
pub fn query_terminal_size(source: &dyn TerminalSizeSource) -> Result<TerminalSize, BteError> {
    let (cols, rows) = source
        .size()
        .map_err(|source| BteError::TerminalSize { source })?;
    if cols == 0 || rows == 0 {
        return Err(BteError::InvalidTerminalSize { cols, rows });
    }
    Ok(TerminalSize { cols, rows })
}

/// Makes sure ANSI escape sequences are interpreted on stdout.
///
/// Windows consoles need virtual terminal processing switched on; on other
/// systems this is a no-op. Returns `false` when ANSI output is not
/// supported.
#[cfg(feature = "cli")]
pub fn enable_ansi_output() -> bool {
    #[cfg(windows)]
    {
        crossterm::ansi_support::supports_ansi()
    }
    #[cfg(not(windows))]
    {
        true
    }
}
