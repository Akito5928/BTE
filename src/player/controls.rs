//! Key bindings.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

/// Where a seek goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SeekTarget {
    /// Relative jump in seconds.
    By(f64),
    /// Start of the media.
    Start,
    /// Just before the end.
    End,
}

/// A user command.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Control {
    /// Space.
    TogglePause,
    /// q / Esc / Ctrl+C.
    Quit,
    /// Arrow keys, Home, End.
    Seek(SeekTarget),
    /// Up / Down: change volume by this amount.
    Volume(f64),
    /// m.
    ToggleMute,
    /// `[` / `]`: step through [`SPEEDS`].
    SpeedStep(i32),
    /// 0.
    SpeedReset,
    /// l.
    ToggleLoop,
    /// i.
    ToggleInfo,
    /// s.
    ToggleStats,
    /// r.
    Redraw,
    /// f.
    CycleFit,
}

/// Selectable playback speeds.
pub const SPEEDS: [f64; 7] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

/// Next speed in direction `step` (+1 / -1), staying inside [`SPEEDS`].
pub fn step_speed(current: f64, step: i32) -> f64 {
    let nearest = SPEEDS
        .iter()
        .enumerate()
        .min_by(|a, b| {
            (a.1 - current)
                .abs()
                .partial_cmp(&(b.1 - current).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map_or(3, |(i, _)| i);
    let idx = (nearest as i64 + i64::from(step)).clamp(0, SPEEDS.len() as i64 - 1);
    SPEEDS[idx as usize]
}

/// Translates a key event; `None` for keys without a binding.
pub fn map_key(key: KeyEvent) -> Option<Control> {
    if key.kind == KeyEventKind::Release {
        return None;
    }
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Char('c') if ctrl => Some(Control::Quit),
        KeyCode::Char(' ') => Some(Control::TogglePause),
        KeyCode::Char('q' | 'Q') | KeyCode::Esc => Some(Control::Quit),
        KeyCode::Left => Some(Control::Seek(SeekTarget::By(if shift {
            -30.0
        } else {
            -5.0
        }))),
        KeyCode::Right => Some(Control::Seek(SeekTarget::By(if shift {
            30.0
        } else {
            5.0
        }))),
        KeyCode::Home => Some(Control::Seek(SeekTarget::Start)),
        KeyCode::End => Some(Control::Seek(SeekTarget::End)),
        KeyCode::Up => Some(Control::Volume(0.05)),
        KeyCode::Down => Some(Control::Volume(-0.05)),
        KeyCode::Char('m' | 'M') => Some(Control::ToggleMute),
        KeyCode::Char('[') => Some(Control::SpeedStep(-1)),
        KeyCode::Char(']') => Some(Control::SpeedStep(1)),
        KeyCode::Char('0') => Some(Control::SpeedReset),
        KeyCode::Char('l' | 'L') => Some(Control::ToggleLoop),
        KeyCode::Char('i' | 'I') => Some(Control::ToggleInfo),
        KeyCode::Char('s' | 'S') => Some(Control::ToggleStats),
        KeyCode::Char('r' | 'R') => Some(Control::Redraw),
        KeyCode::Char('f' | 'F') => Some(Control::CycleFit),
        _ => None,
    }
}
