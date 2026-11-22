//! Reading and writing the configuration file.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use directories::BaseDirs;

use super::Config;
use crate::error::ConfigError;

/// Default config path for the current OS:
///
/// * Windows: `%APPDATA%\bte\config.toml`
/// * Linux: `$XDG_CONFIG_HOME/bte/config.toml` (else `~/.config/bte/config.toml`)
/// * macOS: `~/Library/Application Support/bte/config.toml`
pub fn default_config_path() -> Result<PathBuf, ConfigError> {
    let dirs = BaseDirs::new().ok_or(ConfigError::NoConfigDir)?;
    Ok(dirs.config_dir().join("bte").join("config.toml"))
}

/// Handle to one configuration file location.
#[derive(Debug, Clone)]
pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    /// Store backed by an explicit path (used by tests).
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Store at the OS default location.
    pub fn from_os() -> Result<Self, ConfigError> {
        Ok(Self::new(default_config_path()?))
    }

    /// Path of the configuration file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn file_error(&self, source: ConfigError) -> ConfigError {
        ConfigError::File {
            path: self.path.clone(),
            source: Box::new(source),
        }
    }

    /// Loads the file. A missing file is *not* an error and yields defaults
    /// (nothing is written). A broken file is an error and is never modified.
    pub fn load_or_default(&self) -> Result<Config, ConfigError> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(source) => {
                return Err(ConfigError::Io {
                    path: self.path.clone(),
                    source,
                });
            }
        };
        Config::from_toml_str(&text).map_err(|e| self.file_error(e))
    }

    /// Writes `config` atomically (temporary file in the same directory, then
    /// rename) so a crash cannot leave a half-written config behind.
    pub fn save(&self, config: &Config) -> Result<(), ConfigError> {
        config.validate()?;
        let text = config.to_toml_string()?;
        self.write_atomic(text.as_bytes())
            .map_err(|source| ConfigError::Io {
                path: self.path.clone(),
                source,
            })
    }

    /// Replaces the file with default settings (explicit user request only).
    pub fn reset(&self) -> Result<Config, ConfigError> {
        let config = Config::default();
        self.save(&config)?;
        Ok(config)
    }

    fn write_atomic(&self, bytes: &[u8]) -> io::Result<()> {
        let parent = match self.path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        fs::create_dir_all(parent)?;
        let file_name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "config.toml".to_owned());
        let tmp = parent.join(format!(".{file_name}.{}.tmp", std::process::id()));

        let result = (|| {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, &self.path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }
}
