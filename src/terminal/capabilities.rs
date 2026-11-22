//! Terminal capability detection from the environment.
//!
//! Everything here is an *estimate*: terminals do not reliably report their
//! features, so results are based on conventional environment variables.

use crate::config::ColorMode;
use crate::render::color::ColorDepth;

/// What the terminal is believed to support.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalCapabilities {
    /// Best colour depth believed to work.
    pub color: ColorDepth,
    /// `true` when the colour depth was positively indicated (for example by
    /// `COLORTERM`) rather than guessed.
    pub color_certain: bool,
    /// UTF-8 locale: `Some(true/false)` when the environment says so, `None`
    /// when it cannot be determined.
    pub utf8: Option<bool>,
    /// Whether standard output is an interactive terminal.
    pub stdout_is_tty: bool,
}

impl TerminalCapabilities {
    /// Detects capabilities from the process environment.
    pub fn detect() -> Self {
        use std::io::IsTerminal;
        Self::from_env(&|k| std::env::var(k).ok(), std::io::stdout().is_terminal())
    }

    /// Detects capabilities using `env` as the variable lookup.
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>, stdout_is_tty: bool) -> Self {
        let get = |k: &str| env(k).filter(|v| !v.is_empty());
        let lower = |k: &str| get(k).map(|v| v.to_ascii_lowercase());

        let (color, color_certain) = if get("NO_COLOR").is_some() {
            (ColorDepth::Mono, true)
        } else if lower("COLORTERM").is_some_and(|v| v.contains("truecolor") || v.contains("24bit"))
            || get("WT_SESSION").is_some()
        {
            (ColorDepth::TrueColor, true)
        } else {
            match lower("TERM").as_deref() {
                Some(t) if t.contains("truecolor") || t.contains("direct") => {
                    (ColorDepth::TrueColor, true)
                }
                Some("dumb") => (ColorDepth::Mono, true),
                Some("linux") => (ColorDepth::Ansi16, false),
                Some(t) if t.contains("256color") => (ColorDepth::Ansi256, true),
                // Undetermined: the specification asks for 256 colours.
                _ => (ColorDepth::Ansi256, false),
            }
        };

        let locale = ["LC_ALL", "LC_CTYPE", "LANG"].iter().find_map(|k| get(k));
        let utf8 = locale.map(|l| {
            let l = l.to_ascii_lowercase();
            l.contains("utf-8") || l.contains("utf8")
        });
        TerminalCapabilities {
            color,
            color_certain,
            utf8,
            stdout_is_tty,
        }
    }
}

/// Picks the colour depth for a configured [`ColorMode`].
pub fn resolve_color_depth(mode: ColorMode, caps: &TerminalCapabilities) -> ColorDepth {
    match mode {
        // Output that is not an interactive terminal (a pipe or a file) gets
        // full colour unless colour is explicitly disabled.
        ColorMode::Auto if !caps.stdout_is_tty && caps.color != ColorDepth::Mono => {
            ColorDepth::TrueColor
        }
        ColorMode::Auto => caps.color,
        ColorMode::TrueColor => ColorDepth::TrueColor,
        ColorMode::Ansi256 => ColorDepth::Ansi256,
        ColorMode::Ansi16 => ColorDepth::Ansi16,
        ColorMode::Mono => ColorDepth::Mono,
    }
}
