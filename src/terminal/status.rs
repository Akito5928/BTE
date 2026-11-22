//! Status bar and statistics text.

use unicode_width::UnicodeWidthStr;

use crate::render::color::ColorDepth;

/// Formats seconds as `MM:SS` or `H:MM:SS`; `None` becomes `--:--`.
pub fn format_time(seconds: Option<f64>) -> String {
    let Some(s) = seconds.filter(|s| s.is_finite() && *s >= 0.0) else {
        return "--:--".to_owned();
    };
    let total = s as u64;
    let (h, m, sec) = (total / 3600, (total / 60) % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    }
}

/// Values shown in the status bar.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusInfo {
    /// Paused?
    pub paused: bool,
    /// Current position in seconds.
    pub position: f64,
    /// Total duration if known.
    pub duration: Option<f64>,
    /// Measured presentation rate.
    pub fps: f64,
    /// Playback speed multiplier.
    pub speed: f64,
    /// Volume 0.0..=1.0.
    pub volume: f64,
    /// Muted?
    pub muted: bool,
    /// Canvas size in cells.
    pub canvas: (u16, u16),
    /// Colour depth.
    pub color: ColorDepth,
    /// Looping?
    pub looping: bool,
}

/// Builds the one-line status text (without escape codes).
pub fn status_text(info: &StatusInfo) -> String {
    let icon = if info.paused { "||" } else { ">" };
    let volume = if info.muted {
        "MUTE".to_owned()
    } else {
        format!("VOL {}%", (info.volume * 100.0).round() as u32)
    };
    let mut text = format!(
        "{icon} {} / {}  {:.2} FPS  {:.2}x  {volume}  {}x{}  {}",
        format_time(Some(info.position)),
        format_time(info.duration),
        info.fps,
        info.speed,
        info.canvas.0,
        info.canvas.1,
        info.color.label(),
    );
    if info.looping {
        text.push_str("  LOOP");
    }
    text
}

/// Truncates or pads `text` to exactly `width` display columns.
pub fn fit_width(text: &str, width: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let w = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + w > width {
            break;
        }
        out.push(ch);
        used += w;
    }
    out.extend(std::iter::repeat_n(' ', width.saturating_sub(used)));
    debug_assert!(UnicodeWidthStr::width(out.as_str()) <= width);
    out
}

/// Escape sequence drawing `text` in reverse video on terminal row `row`
/// (0-based), padded to `width` columns.
pub fn draw_line(text: &str, row: u16, width: u16) -> String {
    format!(
        "\x1b[{};1H\x1b[7m{}\x1b[0m",
        u32::from(row) + 1,
        fit_width(text, usize::from(width))
    )
}
