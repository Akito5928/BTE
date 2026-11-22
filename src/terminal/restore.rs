//! Safe terminal restoration.
//!
//! The terminal state that BTE changes (raw mode, alternate screen, hidden
//! cursor) is recorded globally so that *any* exit path - normal return,
//! error, Ctrl+C or panic - can undo exactly what was done. Restoring is
//! idempotent: only the first call after activation does anything.

use std::io::{self, Write};
use std::sync::Mutex;

/// Which parts of the terminal state are currently modified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ActiveState {
    /// Raw mode is on.
    pub raw_mode: bool,
    /// The alternate screen is shown.
    pub alternate_screen: bool,
    /// The cursor is hidden.
    pub cursor_hidden: bool,
}

static ACTIVE: Mutex<Option<ActiveState>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<ActiveState>> {
    ACTIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Records that the terminal has been modified.
pub fn register_active(state: ActiveState) {
    *lock() = Some(state);
}

/// Whether a restore is pending.
pub fn is_active() -> bool {
    lock().is_some()
}

/// Escape sequences undoing `state`: attribute reset, cursor show, leave
/// alternate screen (raw mode is switched off separately, after these).
pub fn restore_sequence(state: ActiveState) -> String {
    let mut s = String::from("\x1b[0m");
    if state.cursor_hidden {
        s.push_str("\x1b[?25h");
    }
    if state.alternate_screen {
        s.push_str("\x1b[?1049l");
    }
    s
}

/// Restores the terminal using `out` for escape sequences and `raw_off` to
/// leave raw mode. Returns `Ok(true)` when something was restored and
/// `Ok(false)` when nothing was pending. Both steps are always attempted;
/// the first error is returned.
pub fn restore_into(
    out: &mut dyn Write,
    raw_off: &mut dyn FnMut() -> io::Result<()>,
) -> io::Result<bool> {
    let Some(state) = lock().take() else {
        return Ok(false);
    };
    let written = out
        .write_all(restore_sequence(state).as_bytes())
        .and_then(|()| out.flush());
    let raw = if state.raw_mode { raw_off() } else { Ok(()) };
    written.and(raw).map(|()| true)
}

/// Restores the real terminal (stdout, crossterm raw mode).
pub fn restore_terminal() -> io::Result<bool> {
    let mut stdout = io::stdout();
    restore_into(&mut stdout, &mut crossterm::terminal::disable_raw_mode)
}

/// Installs a panic hook that restores the terminal *before* the panic
/// message is printed, so the message stays readable.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = restore_terminal();
        previous(info);
    }));
}
