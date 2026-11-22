//! Environment checks for `bte doctor`.
//!
//! Terminal capabilities cannot be queried reliably, so those results are
//! labelled as estimates; only things that were actually exercised (running
//! FFmpeg, opening the audio device, reading the config) are reported as
//! verified.

use std::fmt::Write;

use crate::config::store::ConfigStore;
use crate::media::ffmpeg::{FfmpegTools, install_hint, tool_version};
use crate::player::audio::describe_default_device;
use crate::render::color::ColorDepth;
use crate::terminal::backend::CrosstermBackend;
use crate::terminal::capabilities::TerminalCapabilities;
use crate::terminal::query_terminal_size;

/// Reliability of a check result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Verified by actually trying it.
    Ok,
    /// Inferred from environment variables; may be wrong.
    Estimated,
    /// Cannot be determined from inside a program.
    Unverified,
    /// Works, but something is limited.
    Warning,
    /// Not working.
    Failed,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Estimated => "estimated",
            Status::Unverified => "unverified",
            Status::Warning => "warning",
            Status::Failed => "FAILED",
        }
    }
}

/// One line of the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// What was checked.
    pub name: &'static str,
    /// How reliable the result is.
    pub status: Status,
    /// Explanation.
    pub detail: String,
}

fn check(name: &'static str, status: Status, detail: impl Into<String>) -> Check {
    Check {
        name,
        status,
        detail: detail.into(),
    }
}

/// Runs all checks. `caps` is injected so tests do not depend on the
/// environment.
pub fn run_checks(caps: &TerminalCapabilities, store: Option<&ConfigStore>) -> Vec<Check> {
    let mut checks = Vec::new();

    checks.push(match caps.utf8 {
        Some(true) => check(
            "UTF-8",
            Status::Estimated,
            "the locale environment variables say UTF-8",
        ),
        Some(false) => check(
            "UTF-8",
            Status::Warning,
            "the locale is not UTF-8; set LANG/LC_ALL to a UTF-8 locale (for example en_US.UTF-8)",
        ),
        None => check(
            "UTF-8",
            Status::Unverified,
            if cfg!(windows) {
                "cannot be detected; use Windows Terminal (UTF-8) rather than the legacy console"
            } else {
                "no locale variables set; make sure the terminal uses UTF-8"
            },
        ),
    });

    checks.push(check(
        "Braille glyphs",
        Status::Unverified,
        "font support cannot be detected. If this sample shows boxes or gaps, choose a font \
         with Braille support (for example DejaVu Sans Mono, Cascadia Code): ⠁⠃⠇⡇⣇⣿",
    ));

    checks.push(if caps.stdout_is_tty {
        check(
            "ANSI escape codes",
            Status::Estimated,
            "standard output is an interactive terminal",
        )
    } else {
        check(
            "ANSI escape codes",
            Status::Unverified,
            "standard output is not a terminal, so nothing can be said",
        )
    });

    checks.push(match (caps.color, caps.color_certain) {
        (ColorDepth::TrueColor, true) => check(
            "True Color",
            Status::Estimated,
            "indicated by COLORTERM / TERM / Windows Terminal",
        ),
        (_, _) => check(
            "True Color",
            Status::Unverified,
            "not indicated by the environment; try `--color truecolor` to see whether it works",
        ),
    });
    checks.push(match caps.color {
        ColorDepth::TrueColor | ColorDepth::Ansi256 => check(
            "256 colours",
            Status::Estimated,
            "assumed from the terminal type",
        ),
        ColorDepth::Ansi16 => check(
            "256 colours",
            Status::Warning,
            "the terminal looks like a 16-colour one",
        ),
        ColorDepth::Mono => check(
            "256 colours",
            Status::Warning,
            "colour is disabled (NO_COLOR or TERM=dumb)",
        ),
    });

    checks.push(match query_terminal_size(&CrosstermBackend) {
        Ok(s) => check(
            "Terminal size",
            Status::Ok,
            format!("{}x{} cells", s.cols, s.rows),
        ),
        Err(e) => check("Terminal size", Status::Warning, e.to_string()),
    });

    let config = store.cloned().map(Ok).unwrap_or_else(ConfigStore::from_os);
    let loaded = config
        .as_ref()
        .map_err(ToString::to_string)
        .and_then(|s| s.load_or_default().map_err(|e| e.to_string()));
    let ffmpeg_config = loaded
        .as_ref()
        .map(|c| c.ffmpeg.clone())
        .unwrap_or_default();

    let tools = FfmpegTools::locate(&ffmpeg_config, None);
    match &tools {
        Ok(t) => {
            for (name, path) in [("FFmpeg", &t.ffmpeg), ("FFprobe", &t.ffprobe)] {
                let v = tool_version(path).unwrap_or_default();
                checks.push(check(name, Status::Ok, format!("{} - {v}", path.display())));
            }
        }
        Err(e) => {
            checks.push(check("FFmpeg", Status::Failed, e.to_string()));
            checks.push(check(
                "FFprobe",
                Status::Failed,
                "needs FFmpeg to be installed",
            ));
        }
    }
    if tools.is_err() {
        checks.push(check(
            "FFmpeg install help",
            Status::Unverified,
            install_hint(),
        ));
    }

    checks.push(match describe_default_device() {
        Ok(d) => check("Audio output", Status::Ok, d),
        Err(e) => check(
            "Audio output",
            Status::Warning,
            format!("{e}; videos will play without sound (use --strict to make this an error)"),
        ),
    });

    checks.push(match (&config, &loaded) {
        (Ok(store), Ok(_)) => {
            let state = if store.path().exists() {
                "valid"
            } else {
                "not created yet (defaults are used)"
            };
            check(
                "Config file",
                Status::Ok,
                format!("{} - {state}", store.path().display()),
            )
        }
        (_, Err(e)) => check("Config file", Status::Failed, e.clone()),
        (Err(e), _) => check("Config file", Status::Failed, e.to_string()),
    });
    checks
}

/// Formats the checks as a plain-text report.
pub fn format_report(checks: &[Check]) -> String {
    let mut out = String::from("BTE doctor\n\n");
    for c in checks {
        let _ = writeln!(out, "[{:<10}] {}: {}", c.status.label(), c.name, c.detail);
    }
    out.push_str(
        "\n'estimated' and 'unverified' results come from environment variables and \
         conventions, not from testing the terminal itself.\n",
    );
    out
}
