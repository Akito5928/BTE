//! Command implementations and the helpers they share.

pub mod config;
pub mod doctor;
pub mod info;
pub mod play;
pub mod render;

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use crate::cli::CommonArgs;
use crate::config::store::ConfigStore;
use crate::config::{Config, DitherMode, RenderMode, resolve};
use crate::error::BteError;
use crate::media::stdin::spool_stdin;
use crate::render::RenderOptions;
use crate::render::color::{ColorDepth, Rgb};
use crate::render::frame::CellFrame;
use crate::terminal::backend::CrosstermBackend;
use crate::terminal::capabilities::{TerminalCapabilities, resolve_color_depth};
use crate::terminal::{CanvasSize, TerminalSize, enable_ansi_output, query_terminal_size};

/// A usable input: a real file, or standard input spooled to a temp file.
#[derive(Debug)]
pub struct Input {
    path: PathBuf,
    _spool: Option<NamedTempFile>,
}

impl Input {
    /// Path FFmpeg / the decoders can open.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Checks that `input` is `-` (stdin) or a readable regular file.
pub fn validate_input(input: &Path) -> Result<(), BteError> {
    if input.as_os_str().is_empty() {
        return Err(BteError::InvalidArgument(
            "input must not be empty".to_owned(),
        ));
    }
    if input.as_os_str() == "-" {
        return Ok(());
    }
    let metadata = std::fs::metadata(input).map_err(|source| BteError::InputFile {
        path: input.to_path_buf(),
        source,
    })?;
    if !metadata.is_file() {
        return Err(BteError::InputNotFile(input.to_path_buf()));
    }
    Ok(())
}

/// Validates the input and, for `-`, spools standard input to a temp file.
pub fn open_input(input: &Path) -> Result<Input, BteError> {
    validate_input(input)?;
    if input.as_os_str() == "-" {
        if std::io::stdin().is_terminal() {
            return Err(BteError::Input(
                "no data on standard input (pipe a file into `bte -`)".to_owned(),
            ));
        }
        let spool = spool_stdin()?;
        Ok(Input {
            path: spool.path().to_path_buf(),
            _spool: Some(spool),
        })
    } else {
        Ok(Input {
            path: input.to_path_buf(),
            _spool: None,
        })
    }
}

/// Defaults < config file < environment < command line. No environment
/// variable maps to a setting yet, so that layer is empty. Problems in
/// command-line values are reported as argument errors (exit code 2).
pub fn effective_config(
    store: Option<&ConfigStore>,
    common: &CommonArgs,
) -> Result<Config, BteError> {
    common.validate()?;
    let file_config = match store {
        Some(store) => store.load_or_default()?,
        None => match ConfigStore::from_os() {
            Ok(store) => store.load_or_default()?,
            Err(e) => {
                tracing::warn!("{e}; using built-in defaults");
                Config::default()
            }
        },
    };
    let mut config = resolve(file_config, &[], &[])?;
    config
        .apply_overrides(&common.overrides())
        .map_err(|e| BteError::InvalidArgument(e.to_string()))?;
    Ok(config)
}

/// Colour depth for `config` on the current terminal.
pub fn color_depth(config: &Config) -> ColorDepth {
    resolve_color_depth(config.render.color, &TerminalCapabilities::detect())
}

/// Render options with the CLI's background, contrast and brightness.
pub fn render_options(config: &Config, canvas: CanvasSize, common: &CommonArgs) -> RenderOptions {
    let mut options =
        RenderOptions::from_config(config, canvas, common.background.unwrap_or(Rgb::BLACK));
    options.contrast = common.contrast.unwrap_or(1.0);
    options.brightness = common.brightness.unwrap_or(0.0);
    options
}

const FALLBACK_TERMINAL: TerminalSize = TerminalSize { cols: 80, rows: 24 };

/// Canvas from `--width/--height`, else the terminal (one row is left free
/// so the shell prompt does not scroll the picture away), else 80x24.
/// Explicit sizes are limited to the terminal unless `--force-size`.
pub fn output_canvas(common: &CommonArgs, status_rows: u16) -> CanvasSize {
    let tty = std::io::stdout().is_terminal();
    let terminal = match query_terminal_size(&CrosstermBackend) {
        Ok(size) if tty => Some(size),
        Ok(_) | Err(_) => None,
    };
    let base = terminal
        .unwrap_or(FALLBACK_TERMINAL)
        .layout(status_rows.max(1))
        .canvas;
    let pick = |wanted: Option<u16>, avail: u16| match wanted {
        Some(w) if terminal.is_none() || common.force_size => w,
        Some(w) => w.min(avail),
        None => avail,
    };
    CanvasSize {
        cols: pick(common.width, base.cols).max(1),
        rows: pick(common.height, base.rows).max(1),
    }
}

/// Writes a frame as text. Centred horizontally on a terminal, left-aligned
/// when redirected to a file or pipe.
pub fn print_frame(
    frame: &CellFrame,
    canvas: CanvasSize,
    depth: ColorDepth,
    out: &mut dyn Write,
) -> Result<(), BteError> {
    enable_ansi_output();
    let pad = if std::io::stdout().is_terminal() {
        usize::from(canvas.cols).saturating_sub(frame.cols()) / 2
    } else {
        0
    };
    out.write_all(frame.to_ansi_with_depth(pad, depth).as_bytes())?;
    out.flush()?;
    Ok(())
}

/// Prints a warning to stderr unless `--quiet`.
pub fn warn(common: &CommonArgs, message: &str) {
    if !common.quiet {
        eprintln!("warning: {message}");
    }
}

/// Warnings about option combinations that do not do what one might expect.
pub fn warn_dither(common: &CommonArgs, config: &Config, animated: bool) {
    if config.render.dither == DitherMode::None {
        return;
    }
    if matches!(config.render.mode, RenderMode::Edge | RenderMode::Solid) {
        warn(
            common,
            "dithering has no effect with the 'edge' and 'solid' render modes",
        );
    } else if animated {
        warn(common, "dithering may make animations flicker");
    }
}
