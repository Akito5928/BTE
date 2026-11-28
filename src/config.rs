//! Typed configuration model, validation and layered resolution.
//!
//! Precedence (highest first): CLI arguments, environment variables, config
//! file, built-in defaults. Defaults and file contents are merged by serde
//! (`#[serde(default)]`): a partial file only overrides the keys it contains.
//! File persistence lives in [`store`].

#[cfg(feature = "cli")]
pub mod store;

use serde::{Deserialize, Serialize};

use crate::error::ConfigError;

/// Render mode (`render.mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RenderMode {
    /// Adaptive thresholding (default).
    Adaptive,
    /// Fixed luminance threshold.
    Luminance,
    /// Sobel edge detection.
    Edge,
    /// Dot density from luminance.
    Solid,
}

/// Colour mode (`render.color`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorMode {
    /// Detect from the terminal.
    #[serde(rename = "auto")]
    Auto,
    /// 24-bit colour.
    #[serde(rename = "truecolor")]
    TrueColor,
    /// ANSI 256 colours.
    #[serde(rename = "256")]
    Ansi256,
    /// ANSI 16 colours.
    #[serde(rename = "16")]
    Ansi16,
    /// Monochrome.
    #[serde(rename = "mono")]
    Mono,
}

/// Fit mode (`render.fit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FitMode {
    /// Keep aspect ratio, fit inside the canvas.
    Contain,
    /// Keep aspect ratio, cover the canvas.
    Cover,
    /// Stretch to the canvas.
    Fill,
}

/// Dither mode (`render.dither`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DitherMode {
    /// No dithering.
    None,
    /// Ordered (Bayer) dithering.
    Ordered,
    /// Floyd-Steinberg error diffusion.
    FloydSteinberg,
}

/// Resampling filter (`render.scale_filter`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScaleFilter {
    /// Lanczos3 (default).
    Lanczos3,
    /// Triangle / bilinear.
    Triangle,
    /// Nearest neighbour.
    Nearest,
}

/// `[render]` section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RenderConfig {
    /// Render mode.
    pub mode: RenderMode,
    /// Colour mode.
    pub color: ColorMode,
    /// Fit mode.
    pub fit: FitMode,
    /// Dither mode.
    pub dither: DitherMode,
    /// Luminance threshold, 0.0..=1.0.
    pub threshold: f64,
    /// Terminal cell width/height ratio.
    pub cell_aspect_ratio: f64,
    /// Resampling filter.
    pub scale_filter: ScaleFilter,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            mode: RenderMode::Adaptive,
            color: ColorMode::Auto,
            fit: FitMode::Contain,
            dither: DitherMode::None,
            threshold: 0.50,
            cell_aspect_ratio: 0.50,
            scale_filter: ScaleFilter::Lanczos3,
        }
    }
}

/// `[player]` section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlayerConfig {
    /// Enable audio.
    pub audio: bool,
    /// Volume, 0.0..=1.0.
    pub volume: f64,
    /// Playback speed, 0.25..=2.0.
    pub speed: f64,
    /// Loop playback.
    pub loop_playback: bool,
    /// Allow dropping late frames.
    pub frame_skip: bool,
    /// Show the status bar.
    pub status_bar: bool,
}

impl Default for PlayerConfig {
    fn default() -> Self {
        Self {
            audio: true,
            volume: 0.80,
            speed: 1.00,
            loop_playback: false,
            frame_skip: true,
            status_bar: true,
        }
    }
}

/// `[terminal]` section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TerminalConfig {
    /// Use the alternate screen during playback.
    pub alternate_screen: bool,
    /// Hide the cursor during playback.
    pub hide_cursor: bool,
    /// Resize debounce in milliseconds.
    pub resize_debounce_ms: u32,
}

impl Default for TerminalConfig {
    fn default() -> Self {
        Self {
            alternate_screen: true,
            hide_cursor: true,
            resize_debounce_ms: 150,
        }
    }
}

/// `[ffmpeg]` section. Empty strings mean "look up on `PATH`".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FfmpegConfig {
    /// Path to `ffmpeg`.
    pub path: String,
    /// Path to `ffprobe`.
    pub ffprobe_path: String,
}

/// Complete BTE configuration.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// `[render]`
    pub render: RenderConfig,
    /// `[player]`
    pub player: PlayerConfig,
    /// `[terminal]`
    pub terminal: TerminalConfig,
    /// `[ffmpeg]`
    pub ffmpeg: FfmpegConfig,
}

/// A single `key = value` override coming from an environment variable or the
/// command line. Keys use the dotted form (`render.threshold`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Override {
    /// Dotted configuration key.
    pub key: String,
    /// Raw textual value.
    pub value: String,
}

impl Override {
    /// Creates an override.
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
        }
    }
}

const SPEED_RANGE: (f64, f64) = (0.25, 2.0);
const CELL_ASPECT_RANGE: (f64, f64) = (0.1, 2.0);
const MAX_RESIZE_DEBOUNCE_MS: u32 = 10_000;

fn check_range(key: &str, value: f64, (min, max): (f64, f64)) -> Result<(), ConfigError> {
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(ConfigError::InvalidValue {
            key: key.to_owned(),
            reason: format!("must be between {min} and {max}, got {value}"),
        })
    }
}

impl Config {
    /// Parses TOML text. Missing keys fall back to defaults; unknown keys,
    /// wrong types and out-of-range values are rejected.
    pub fn from_toml_str(text: &str) -> Result<Self, ConfigError> {
        let config: Config = toml::from_str(text)?;
        config.validate()?;
        Ok(config)
    }

    /// Serialises to pretty TOML.
    pub fn to_toml_string(&self) -> Result<String, ConfigError> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Checks value ranges that the type system cannot express.
    pub fn validate(&self) -> Result<(), ConfigError> {
        check_range("render.threshold", self.render.threshold, (0.0, 1.0))?;
        check_range(
            "render.cell_aspect_ratio",
            self.render.cell_aspect_ratio,
            CELL_ASPECT_RANGE,
        )?;
        check_range("player.volume", self.player.volume, (0.0, 1.0))?;
        check_range("player.speed", self.player.speed, SPEED_RANGE)?;
        if self.terminal.resize_debounce_ms > MAX_RESIZE_DEBOUNCE_MS {
            return Err(ConfigError::InvalidValue {
                key: "terminal.resize_debounce_ms".to_owned(),
                reason: format!(
                    "must be at most {MAX_RESIZE_DEBOUNCE_MS}, got {}",
                    self.terminal.resize_debounce_ms
                ),
            });
        }
        Ok(())
    }

    /// Returns the value of a dotted key as display text (strings unquoted).
    pub fn get(&self, key: &str) -> Result<String, ConfigError> {
        let tree = toml::Value::try_from(self)?;
        let mut current = &tree;
        for part in key.split('.') {
            current = current
                .get(part)
                .ok_or_else(|| ConfigError::UnknownKey(key.to_owned()))?;
        }
        match current {
            toml::Value::Table(_) => Err(ConfigError::KeyIsSection(key.to_owned())),
            toml::Value::String(s) => Ok(s.clone()),
            other => Ok(other.to_string()),
        }
    }

    /// Sets a dotted key from text. The text is interpreted according to the
    /// type of the existing value. On error `self` is left unchanged.
    pub fn set(&mut self, key: &str, raw: &str) -> Result<(), ConfigError> {
        let mut tree = toml::Value::try_from(&*self)?;
        let mut current = &mut tree;
        for part in key.split('.') {
            current = current
                .get_mut(part)
                .ok_or_else(|| ConfigError::UnknownKey(key.to_owned()))?;
        }
        let invalid = |reason: String| ConfigError::InvalidValue {
            key: key.to_owned(),
            reason,
        };
        let new_value = match current {
            toml::Value::Table(_) => return Err(ConfigError::KeyIsSection(key.to_owned())),
            toml::Value::String(_) => toml::Value::String(raw.to_owned()),
            toml::Value::Boolean(_) => toml::Value::Boolean(
                raw.parse::<bool>()
                    .map_err(|_| invalid(format!("expected true or false, got '{raw}'")))?,
            ),
            toml::Value::Integer(_) => toml::Value::Integer(
                raw.parse::<i64>()
                    .map_err(|_| invalid(format!("expected an integer, got '{raw}'")))?,
            ),
            toml::Value::Float(_) => toml::Value::Float(
                raw.parse::<f64>()
                    .map_err(|_| invalid(format!("expected a number, got '{raw}'")))?,
            ),
            toml::Value::Datetime(_) | toml::Value::Array(_) => {
                return Err(invalid("unsupported value type".to_owned()));
            }
        };
        *current = new_value;

        let updated: Config = tree
            .try_into()
            .map_err(|e: toml::de::Error| invalid(e.message().to_owned()))?;
        updated.validate()?;
        *self = updated;
        Ok(())
    }

    /// Applies overrides in order (later entries win).
    pub fn apply_overrides(&mut self, overrides: &[Override]) -> Result<(), ConfigError> {
        for item in overrides {
            self.set(&item.key, &item.value)?;
        }
        Ok(())
    }
}

/// Resolves the effective configuration: `file` (already merged over the
/// defaults) < `env` < `cli`.
pub fn resolve(file: Config, env: &[Override], cli: &[Override]) -> Result<Config, ConfigError> {
    let mut config = file;
    config.apply_overrides(env)?;
    config.apply_overrides(cli)?;
    Ok(config)
}
