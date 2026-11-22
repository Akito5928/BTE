use std::io::{self, Write};

use bte::terminal::restore::{
    ActiveState, is_active, register_active, restore_into, restore_sequence,
};

#[test]
fn restore_sequence_undoes_exactly_what_was_changed() {
    let all = ActiveState {
        raw_mode: true,
        alternate_screen: true,
        cursor_hidden: true,
    };
    assert_eq!(restore_sequence(all), "\x1b[0m\x1b[?25h\x1b[?1049l");
    let alt_only = ActiveState {
        raw_mode: true,
        alternate_screen: true,
        cursor_hidden: false,
    };
    assert_eq!(restore_sequence(alt_only), "\x1b[0m\x1b[?1049l");
    let cursor_only = ActiveState {
        raw_mode: false,
        alternate_screen: false,
        cursor_hidden: true,
    };
    assert_eq!(restore_sequence(cursor_only), "\x1b[0m\x1b[?25h");
    assert_eq!(restore_sequence(ActiveState::default()), "\x1b[0m");
}

struct FailingWriter;
impl Write for FailingWriter {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("write failed"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

// The pending state is process-global, so everything that touches it lives
// in one test to avoid interference between parallel tests.
#[test]
fn restoring_is_idempotent_and_never_skips_a_step() {
    // Nothing pending: no output, no raw-mode call.
    let mut out = Vec::new();
    let mut raw_calls = 0;
    let restored = restore_into(&mut out, &mut || {
        raw_calls += 1;
        Ok(())
    })
    .unwrap();
    assert!(!restored);
    assert!(out.is_empty());
    assert_eq!(raw_calls, 0);

    // Pending: the first call restores, the second does nothing.
    register_active(ActiveState {
        raw_mode: true,
        alternate_screen: true,
        cursor_hidden: true,
    });
    assert!(is_active());
    let mut out = Vec::new();
    let mut raw_calls = 0;
    assert!(
        restore_into(&mut out, &mut || {
            raw_calls += 1;
            Ok(())
        })
        .unwrap()
    );
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "\x1b[0m\x1b[?25h\x1b[?1049l"
    );
    assert_eq!(raw_calls, 1);
    assert!(!is_active());
    let mut again = Vec::new();
    assert!(
        !restore_into(&mut again, &mut || {
            raw_calls += 1;
            Ok(())
        })
        .unwrap()
    );
    assert!(again.is_empty());
    assert_eq!(raw_calls, 1, "raw mode must not be disabled twice");

    // Raw mode is left alone when it was never enabled.
    register_active(ActiveState {
        raw_mode: false,
        alternate_screen: true,
        cursor_hidden: false,
    });
    let mut calls = 0;
    restore_into(&mut Vec::new(), &mut || {
        calls += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(calls, 0);

    // A failing write is reported, but raw mode is still switched off.
    register_active(ActiveState {
        raw_mode: true,
        alternate_screen: true,
        cursor_hidden: true,
    });
    let mut raw_calls = 0;
    let err = restore_into(&mut FailingWriter, &mut || {
        raw_calls += 1;
        Ok(())
    })
    .unwrap_err();
    assert_eq!(err.to_string(), "write failed");
    assert_eq!(
        raw_calls, 1,
        "raw mode must be restored even if writing failed"
    );
    assert!(!is_active());

    // A failing raw-mode switch is reported too.
    register_active(ActiveState {
        raw_mode: true,
        ..ActiveState::default()
    });
    let err =
        restore_into(&mut Vec::new(), &mut || Err(io::Error::other("raw failed"))).unwrap_err();
    assert_eq!(err.to_string(), "raw failed");
}
