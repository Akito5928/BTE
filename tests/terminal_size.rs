use std::io;

use bte::error::{AppExitCode, BteError};
use bte::terminal::backend::{CrosstermBackend, TerminalSizeSource};
use bte::terminal::{TerminalSize, query_terminal_size};

struct Fixed(io::Result<(u16, u16)>);

impl TerminalSizeSource for Fixed {
    fn size(&self) -> io::Result<(u16, u16)> {
        match &self.0 {
            Ok(v) => Ok(*v),
            Err(e) => Err(io::Error::new(e.kind(), e.to_string())),
        }
    }
}

#[test]
fn reports_columns_and_rows() {
    let size = query_terminal_size(&Fixed(Ok((120, 30)))).expect("size");
    assert_eq!(
        size,
        TerminalSize {
            cols: 120,
            rows: 30
        }
    );
}

#[test]
fn canvas_excludes_status_rows() {
    let size = query_terminal_size(&Fixed(Ok((120, 30)))).expect("size");
    let with_status = size.layout(1);
    assert_eq!(with_status.terminal, size);
    assert_eq!(
        (with_status.canvas.cols, with_status.canvas.rows),
        (120, 29)
    );
    assert_eq!(with_status.status_rows, 1);

    let without_status = size.layout(0);
    assert_eq!(
        (without_status.canvas.cols, without_status.canvas.rows),
        (120, 30)
    );
}

#[test]
fn tiny_terminal_does_not_underflow() {
    let size = TerminalSize { cols: 10, rows: 1 };
    let layout = size.layout(1);
    assert_eq!(layout.canvas.rows, 0);
    assert!(layout.canvas.is_empty());
    assert_eq!(size.layout(5).canvas.rows, 0);
}

#[test]
fn query_failure_maps_to_terminal_error() {
    let err = query_terminal_size(&Fixed(Err(io::Error::other("no tty")))).unwrap_err();
    assert!(matches!(err, BteError::TerminalSize { .. }));
    assert_eq!(err.exit_code(), AppExitCode::TerminalInit);
    assert!(err.to_string().contains("no tty"));
}

#[test]
fn zero_sized_terminal_is_rejected() {
    for dims in [(0, 24), (80, 0), (0, 0)] {
        let err = query_terminal_size(&Fixed(Ok(dims))).unwrap_err();
        assert!(
            matches!(err, BteError::InvalidTerminalSize { .. }),
            "{dims:?}"
        );
        assert_eq!(err.exit_code(), AppExitCode::TerminalInit);
    }
}

/// CI usually has no TTY, so both outcomes are acceptable; what matters is
/// that the real backend never panics and failures map to exit code 7.
#[test]
fn real_backend_is_stable_without_a_terminal() {
    match query_terminal_size(&CrosstermBackend) {
        Ok(size) => assert!(size.cols > 0 && size.rows > 0),
        Err(err) => assert_eq!(err.exit_code(), AppExitCode::TerminalInit),
    }
}
