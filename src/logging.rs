//! Logging setup. Logs always go to a writer separate from rendered output
//! (stderr by default), and the writer can be replaced by callers of [`init`].

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::util::{SubscriberInitExt, TryInitError};

/// Environment variable controlling the log level (`error`..`trace`).
pub const LOG_ENV_VAR: &str = "BTE_LOG";

const DEFAULT_LEVEL: &str = "warn";

/// Builds a filter from a level or directive string; `None`/empty means the
/// default (`warn`).
pub fn filter_from_spec(
    spec: Option<&str>,
) -> Result<EnvFilter, tracing_subscriber::filter::ParseError> {
    match spec.map(str::trim) {
        Some(s) if !s.is_empty() => EnvFilter::try_new(s),
        _ => EnvFilter::try_new(DEFAULT_LEVEL),
    }
}

/// Installs the global subscriber writing to `writer`.
pub fn init<W>(filter: EnvFilter, writer: W) -> Result<(), TryInitError>
where
    W: for<'w> MakeWriter<'w> + Send + Sync + 'static,
{
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(writer)
        .with_ansi(false)
        .finish()
        .try_init()
}

/// Installs logging from `BTE_LOG`, writing to stderr. An invalid value
/// produces a warning on stderr and falls back to `warn`.
pub fn init_from_env() {
    init_from_env_with_default(DEFAULT_LEVEL);
}

/// Like [`init_from_env`], but `default_level` applies when `BTE_LOG` is unset.
pub fn init_from_env_with_default(default_level: &str) {
    let spec = std::env::var(LOG_ENV_VAR)
        .ok()
        .or_else(|| Some(default_level.to_owned()));
    let filter = match filter_from_spec(spec.as_deref()) {
        Ok(filter) => filter,
        Err(e) => {
            eprintln!("warning: ignoring invalid {LOG_ENV_VAR} value: {e}");
            // The default level is a constant, valid directive.
            EnvFilter::new(DEFAULT_LEVEL)
        }
    };
    if let Err(e) = init(filter, std::io::stderr) {
        eprintln!("warning: logging was already initialised: {e}");
    }
}
