//! Application-wide error types and process exit codes.
//!
//! `Display` on every error is the *user-facing* message. Internal details
//! (underlying `io::Error`, TOML errors, ...) are kept as `source()` and are
//! only surfaced through logging (`BTE_LOG=debug`).

use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use thiserror::Error;

/// Process exit codes (see the BTE specification, section "Error Handling").
///
/// The full table is defined up front so numbers never change; only the
/// codes that a given phase can actually produce are used by [`BteError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum AppExitCode {
    /// Normal termination.
    Success = 0,
    /// Generic failure (including "not implemented yet").
    General = 1,
    /// Invalid command-line arguments.
    CliArguments = 2,
    /// Input file missing or unreadable.
    InputFile = 3,
    /// Unsupported media format.
    UnsupportedFormat = 4,
    /// FFmpeg / FFprobe not found.
    FfmpegNotFound = 5,
    /// Decoding failed.
    DecodeFailed = 6,
    /// Terminal initialisation failed.
    TerminalInit = 7,
    /// Audio initialisation failed.
    AudioInit = 8,
    /// Configuration file error.
    Config = 9,
}

impl AppExitCode {
    /// Numeric value handed to the operating system.
    pub const fn code(self) -> u8 {
        self as u8
    }
}

impl From<AppExitCode> for ExitCode {
    fn from(value: AppExitCode) -> Self {
        ExitCode::from(value.code())
    }
}

/// Errors raised while reading, validating or writing configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// No per-user configuration directory could be determined.
    #[error("could not determine the configuration directory (is the home directory set?)")]
    NoConfigDir,
    /// Reading or writing the configuration file failed.
    #[error("cannot access config file '{}': {source}", path.display())]
    Io {
        /// File that could not be accessed.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: io::Error,
    },
    /// The text is not valid TOML or does not match the config schema.
    #[error("{0}")]
    Parse(#[from] toml::de::Error),
    /// The configuration could not be serialised to TOML.
    #[error("failed to serialize configuration: {0}")]
    Serialize(#[from] toml::ser::Error),
    /// A problem found in a specific config file (file is left untouched).
    #[error("invalid config file '{}': {source}", path.display())]
    File {
        /// Path of the offending file.
        path: PathBuf,
        /// What is wrong with it.
        #[source]
        source: Box<ConfigError>,
    },
    /// The requested key does not exist.
    #[error("unknown configuration key '{0}'")]
    UnknownKey(String),
    /// The key names a whole section rather than a single value.
    #[error("'{0}' is a section, not a value; use a key such as '{0}.<name>'")]
    KeyIsSection(String),
    /// A value is outside the permitted range or has the wrong type.
    #[error("invalid value for '{key}': {reason}")]
    InvalidValue {
        /// Dotted key, for example `render.threshold`.
        key: String,
        /// Human readable explanation.
        reason: String,
    },
}

/// Top-level application error.
#[derive(Debug, Error)]
pub enum BteError {
    /// The command line is well-formed but its values are unusable.
    #[error("{0}")]
    InvalidArgument(String),
    /// The input file does not exist or cannot be read.
    #[error("cannot open input '{}': {source}", path.display())]
    InputFile {
        /// Path that was requested.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: io::Error,
    },
    /// The input path exists but is not a regular file.
    #[error("input '{}' is not a regular file", .0.display())]
    InputNotFile(PathBuf),
    /// The feature is planned but not part of the current development phase.
    #[error("{feature} is not implemented yet (it is planned for a later development phase)")]
    NotImplemented {
        /// Name of the missing feature, e.g. `bte play`.
        feature: &'static str,
    },
    /// The file is not a supported image format.
    #[error("unsupported or unrecognized media format: '{}'", path.display())]
    UnsupportedFormat {
        /// File that was rejected.
        path: PathBuf,
    },
    /// The file has a supported format but could not be decoded.
    #[error("failed to decode '{}': {source}", path.display())]
    Decode {
        /// File that failed to decode.
        path: PathBuf,
        /// Underlying decoder error.
        #[source]
        source: image::ImageError,
    },
    /// FFmpeg or FFprobe could not be found or run.
    #[error("{tool} was not found: {detail}\n{hint}")]
    FfmpegNotFound {
        /// `ffmpeg` or `ffprobe`.
        tool: &'static str,
        /// What was tried.
        detail: String,
        /// Installation guidance.
        hint: String,
    },
    /// FFmpeg / FFprobe ran but failed or produced unusable output.
    #[error("media decoding failed: {0}")]
    Ffmpeg(String),
    /// The audio device could not be initialised.
    #[error("audio initialization failed: {0}")]
    AudioInit(String),
    /// The terminal could not be set up for playback.
    #[error("terminal initialization failed: {0}")]
    TerminalInit(String),
    /// The input (for example standard input) could not be used.
    #[error("{0}")]
    Input(String),
    /// Querying the terminal size failed.
    #[error("failed to query the terminal size: {source}")]
    TerminalSize {
        /// Underlying I/O error.
        #[source]
        source: io::Error,
    },
    /// The terminal reported a size of zero columns or rows.
    #[error("the terminal reported an unusable size ({cols}x{rows})")]
    InvalidTerminalSize {
        /// Reported column count.
        cols: u16,
        /// Reported row count.
        rows: u16,
    },
    /// Configuration problem.
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// Writing normal command output failed.
    #[error("failed to write output: {0}")]
    Output(#[from] io::Error),
}

impl BteError {
    /// Exit code the process should terminate with for this error.
    pub fn exit_code(&self) -> AppExitCode {
        match self {
            Self::InvalidArgument(_) => AppExitCode::CliArguments,
            Self::InputFile { .. } | Self::InputNotFile(_) => AppExitCode::InputFile,
            Self::UnsupportedFormat { .. } => AppExitCode::UnsupportedFormat,
            Self::FfmpegNotFound { .. } => AppExitCode::FfmpegNotFound,
            Self::Ffmpeg(_) => AppExitCode::DecodeFailed,
            Self::AudioInit(_) => AppExitCode::AudioInit,
            Self::TerminalInit(_) => AppExitCode::TerminalInit,
            Self::Input(_) => AppExitCode::InputFile,
            Self::Decode { .. } => AppExitCode::DecodeFailed,
            Self::TerminalSize { .. } | Self::InvalidTerminalSize { .. } => {
                AppExitCode::TerminalInit
            }
            Self::Config(_) => AppExitCode::Config,
            Self::NotImplemented { .. } | Self::Output(_) => AppExitCode::General,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_code_values_match_specification() {
        assert_eq!(AppExitCode::Success.code(), 0);
        assert_eq!(AppExitCode::General.code(), 1);
        assert_eq!(AppExitCode::CliArguments.code(), 2);
        assert_eq!(AppExitCode::InputFile.code(), 3);
        assert_eq!(AppExitCode::UnsupportedFormat.code(), 4);
        assert_eq!(AppExitCode::FfmpegNotFound.code(), 5);
        assert_eq!(AppExitCode::DecodeFailed.code(), 6);
        assert_eq!(AppExitCode::TerminalInit.code(), 7);
        assert_eq!(AppExitCode::AudioInit.code(), 8);
        assert_eq!(AppExitCode::Config.code(), 9);
    }

    #[test]
    fn errors_map_to_expected_exit_codes() {
        let not_impl = BteError::NotImplemented {
            feature: "bte play",
        };
        assert_eq!(not_impl.exit_code(), AppExitCode::General);
        let arg = BteError::InvalidArgument("bad".into());
        assert_eq!(arg.exit_code(), AppExitCode::CliArguments);
        let cfg = BteError::from(ConfigError::UnknownKey("x".into()));
        assert_eq!(cfg.exit_code(), AppExitCode::Config);
        let term = BteError::InvalidTerminalSize { cols: 0, rows: 0 };
        assert_eq!(term.exit_code(), AppExitCode::TerminalInit);
    }
}
