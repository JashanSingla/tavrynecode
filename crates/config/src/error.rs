use std::io;
use std::path::PathBuf;

use thiserror::Error;

/// Errors produced while resolving configuration paths or loading settings.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to read `{path}`: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to write `{path}`: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("invalid TOML in `{path}`: {message}")]
    Parse { path: PathBuf, message: String },

    #[error("failed to serialize settings: {0}")]
    Serialize(String),

    #[error("the current executable path is unavailable: {0}")]
    CurrentExecutable(#[source] io::Error),

    #[error("no platform configuration directory is available")]
    NoPlatformDirectories,

    #[error("portable directory `{path}` is not writable")]
    PortableNotWritable { path: PathBuf },
}

pub type Result<T> = std::result::Result<T, ConfigError>;
