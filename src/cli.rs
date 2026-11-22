//! Command-line definition (clap derive).
//!
//! `bte <INPUT>` is shorthand for `bte play <INPUT>`. Options shared by
//! several commands belong in [`CommonArgs`], which is flattened into each
//! command so new shared options need only be added in one place.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use crate::config::Override;
use crate::error::BteError;
use crate::render::color::Rgb;

/// Top-level parser.
#[derive(Debug, Parser)]
#[command(
    name = "bte",
    version,
    about = "Play images, GIFs and videos in the terminal using Unicode Braille characters",
    override_usage = "bte [COMMAND] [OPTIONS] <INPUT>",
    args_conflicts_with_subcommands = true,
    arg_required_else_help = true
)]
pub struct Cli {
    /// Subcommand to run.
    #[command(subcommand)]
    pub command: Option<Command>,

    /// Input to play; shorthand for `bte play <INPUT>` (`-` reads stdin).
    #[arg(value_name = "INPUT")]
    pub input: Option<PathBuf>,

    /// Shared options (for the `bte <INPUT>` shorthand).
    #[command(flatten)]
    pub common: CommonArgs,
}

fn parse_rgb(text: &str) -> Result<Rgb, String> {
    Rgb::parse(text)
}

fn parse_time_arg(text: &str) -> Result<f64, String> {
    crate::media::parse_time(text)
}

/// Options shared by commands that take an input. Values given here have the
/// highest priority, above environment, config file and defaults.
#[derive(Debug, Clone, Default, Args)]
pub struct CommonArgs {
    /// Canvas width in terminal columns (default: terminal width).
    #[arg(long, value_name = "COLS", value_parser = clap::value_parser!(u16).range(1..=1000))]
    pub width: Option<u16>,
    /// Canvas height in terminal rows (default: terminal height - 1).
    #[arg(long, value_name = "ROWS", value_parser = clap::value_parser!(u16).range(1..=500))]
    pub height: Option<u16>,
    /// Fit mode: contain, cover or fill.
    #[arg(long, value_name = "MODE", conflicts_with = "stretch")]
    pub fit: Option<String>,
    /// Shorthand for `--fit fill`.
    #[arg(long)]
    pub stretch: bool,
    /// Render mode: adaptive, luminance, edge or solid.
    #[arg(long, value_name = "MODE")]
    pub render: Option<String>,
    /// Colour mode: auto, truecolor, 256, 16 or mono.
    #[arg(long, value_name = "MODE", conflicts_with = "no_color")]
    pub color: Option<String>,
    /// Shorthand for `--color mono`.
    #[arg(long)]
    pub no_color: bool,
    /// Colour behind transparent pixels: #RRGGBB, black or white.
    #[arg(long, value_name = "COLOR", value_parser = parse_rgb)]
    pub background: Option<Rgb>,
    /// Lightness threshold, 0.0 to 1.0.
    #[arg(long, value_name = "VALUE", allow_hyphen_values = true)]
    pub threshold: Option<String>,
    /// Contrast multiplier, 0.0 to 4.0 (1.0 = unchanged).
    #[arg(long, value_name = "VALUE", allow_hyphen_values = true)]
    pub contrast: Option<f64>,
    /// Brightness offset, -1.0 to 1.0 (0.0 = unchanged).
    #[arg(long, value_name = "VALUE", allow_hyphen_values = true)]
    pub brightness: Option<f64>,
    /// Dithering: none, ordered or floyd-steinberg.
    #[arg(long, value_name = "MODE")]
    pub dither: Option<String>,
    /// Maximum presentation rate in frames per second.
    #[arg(long, value_name = "FPS")]
    pub fps: Option<f64>,
    /// Loop playback.
    #[arg(long = "loop")]
    pub loop_playback: bool,
    /// Start muted.
    #[arg(long)]
    pub muted: bool,
    /// Volume, 0.0 to 1.0.
    #[arg(long, value_name = "VALUE", allow_hyphen_values = true)]
    pub volume: Option<String>,
    /// Playback speed, 0.25 to 2.0.
    #[arg(long, value_name = "VALUE", allow_hyphen_values = true)]
    pub speed: Option<String>,
    /// Start position: SS, MM:SS or HH:MM:SS.
    #[arg(long, value_name = "TIME", value_parser = parse_time_arg)]
    pub start: Option<f64>,
    /// Disable audio.
    #[arg(long)]
    pub no_audio: bool,
    /// Hide the status bar.
    #[arg(long)]
    pub no_status: bool,
    /// Show playback statistics.
    #[arg(long)]
    pub stats: bool,
    /// Do not use the alternate screen.
    #[arg(long)]
    pub no_alt_screen: bool,
    /// Never drop late frames.
    #[arg(long)]
    pub no_frame_skip: bool,
    /// Path to the ffmpeg executable.
    #[arg(long, value_name = "PATH")]
    pub ffmpeg: Option<PathBuf>,
    /// Only print errors.
    #[arg(long, conflicts_with = "verbose")]
    pub quiet: bool,
    /// Print debug information to stderr.
    #[arg(long)]
    pub verbose: bool,
    /// Allow --width/--height larger than the terminal.
    #[arg(long)]
    pub force_size: bool,
    /// Terminal cell width / height ratio.
    #[arg(long, value_name = "VALUE", allow_hyphen_values = true)]
    pub cell_aspect: Option<String>,
    /// Resampling filter: lanczos3, triangle or nearest.
    #[arg(long, value_name = "MODE")]
    pub scale_filter: Option<String>,
    /// Treat problems such as an unavailable audio device as errors.
    #[arg(long)]
    pub strict: bool,
}

impl CommonArgs {
    /// Configuration overrides expressed by these options. Values are
    /// validated later, with the same rules as the config file.
    pub fn overrides(&self) -> Vec<Override> {
        let mut out = Vec::new();
        let mut add = |key: &str, value: String| out.push(Override::new(key, value));
        if let Some(v) = &self.fit {
            add("render.fit", v.clone());
        }
        if self.stretch {
            add("render.fit", "fill".into());
        }
        if let Some(v) = &self.render {
            add("render.mode", v.clone());
        }
        if let Some(v) = &self.color {
            add("render.color", v.clone());
        }
        if self.no_color {
            add("render.color", "mono".into());
        }
        if let Some(v) = &self.dither {
            add("render.dither", v.clone());
        }
        if let Some(v) = &self.threshold {
            add("render.threshold", v.clone());
        }
        if let Some(v) = &self.cell_aspect {
            add("render.cell_aspect_ratio", v.clone());
        }
        if let Some(v) = &self.scale_filter {
            add("render.scale_filter", v.clone());
        }
        if let Some(v) = &self.volume {
            add("player.volume", v.clone());
        }
        if let Some(v) = &self.speed {
            add("player.speed", v.clone());
        }
        if self.no_audio {
            add("player.audio", "false".into());
        }
        if self.loop_playback {
            add("player.loop_playback", "true".into());
        }
        if self.no_status {
            add("player.status_bar", "false".into());
        }
        if self.no_frame_skip {
            add("player.frame_skip", "false".into());
        }
        if self.no_alt_screen {
            add("terminal.alternate_screen", "false".into());
        }
        out
    }

    /// Checks options that are not part of the configuration model.
    pub fn validate(&self) -> Result<(), BteError> {
        let bad = |msg: String| Err(BteError::InvalidArgument(msg));
        if let Some(c) = self.contrast
            && !(0.0..=4.0).contains(&c)
        {
            return bad(format!("--contrast must be between 0 and 4, got {c}"));
        }
        if let Some(b) = self.brightness
            && !(-1.0..=1.0).contains(&b)
        {
            return bad(format!("--brightness must be between -1 and 1, got {b}"));
        }
        if let Some(f) = self.fps
            && !(f > 0.0 && f <= 240.0)
        {
            return bad(format!(
                "--fps must be greater than 0 and at most 240, got {f}"
            ));
        }
        Ok(())
    }
}

/// Arguments of `bte play`.
#[derive(Debug, Clone, Args)]
pub struct PlayArgs {
    /// File to play (`-` reads stdin).
    #[arg(value_name = "INPUT")]
    pub input: PathBuf,
    /// Shared options.
    #[command(flatten)]
    pub common: CommonArgs,
}

/// Arguments of `bte render`.
#[derive(Debug, Clone, Args)]
pub struct RenderArgs {
    /// File to render once (`-` reads stdin).
    #[arg(value_name = "INPUT")]
    pub input: PathBuf,
    /// Position of the frame to render (video and GIF): SS, MM:SS or HH:MM:SS.
    #[arg(long, value_name = "TIME", value_parser = parse_time_arg)]
    pub time: Option<f64>,
    /// Shared options.
    #[command(flatten)]
    pub common: CommonArgs,
}

/// Arguments of `bte info`.
#[derive(Debug, Clone, Args)]
pub struct InfoArgs {
    /// File to inspect (`-` reads stdin).
    #[arg(value_name = "INPUT")]
    pub input: PathBuf,
    /// Shared options.
    #[command(flatten)]
    pub common: CommonArgs,
}

/// Subcommands of `bte config`.
#[derive(Debug, Clone, Subcommand)]
pub enum ConfigCommand {
    /// Print the configuration file contents (defaults filled in).
    Show,
    /// Print one value, e.g. `render.mode`.
    Get {
        /// Dotted key.
        key: String,
    },
    /// Change one value and save the file.
    Set {
        /// Dotted key.
        key: String,
        /// New value.
        #[arg(allow_hyphen_values = true)]
        value: String,
    },
    /// Replace the configuration file with defaults.
    Reset,
}

/// Subcommands.
#[derive(Debug, Clone, Subcommand)]
pub enum Command {
    /// Play an image, GIF or video.
    Play(PlayArgs),
    /// Render a single frame and print it.
    Render(RenderArgs),
    /// Show media information.
    Info(InfoArgs),
    /// Check the environment.
    Doctor,
    /// Show or change settings.
    Config {
        /// Config action.
        #[command(subcommand)]
        action: ConfigCommand,
    },
}

impl Cli {
    /// The shared options of the selected command, if it has any.
    pub fn common(&self) -> Option<&CommonArgs> {
        match &self.command {
            Some(Command::Play(a)) => Some(&a.common),
            Some(Command::Render(a)) => Some(&a.common),
            Some(Command::Info(a)) => Some(&a.common),
            Some(_) => None,
            None => Some(&self.common),
        }
    }

    /// Normalises the parsed line: `bte <INPUT>` becomes `Command::Play`.
    pub fn into_command(self) -> Result<Command, BteError> {
        match (self.command, self.input) {
            (Some(command), _) => Ok(command),
            (None, Some(input)) => Ok(Command::Play(PlayArgs {
                input,
                common: self.common,
            })),
            (None, None) => Err(BteError::InvalidArgument(
                "missing input; see `bte --help`".to_owned(),
            )),
        }
    }
}
