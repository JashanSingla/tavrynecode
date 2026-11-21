use std::io;
use std::path::PathBuf;

use thiserror::Error;

/// Errors produced by CodeRun discovery and run planning.
#[derive(Debug, Error)]
pub enum CodeRunError {
    #[error("`{name}` was not found on PATH")]
    NotFound { name: String },

    #[error("`{path}` is not an executable file")]
    NotExecutable { path: PathBuf },

    #[error("source file `{path}` does not exist")]
    SourceNotFound { path: PathBuf },

    #[error("`{path}` is not a file")]
    SourceNotFile { path: PathBuf },

    #[error("`{path}` is not a language CodeRun supports")]
    UnsupportedLanguage { path: PathBuf },

    #[error("working directory `{path}` does not exist or is not a directory")]
    InvalidWorkingDirectory { path: PathBuf },

    #[error("invalid CodeRun request: {0}")]
    InvalidRequest(String),

    #[error("`{path}` could not be accessed: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("`{command}` failed{status}: {stderr}")]
    CommandFailed {
        command: String,
        status: String,
        stderr: String,
    },
}

impl CodeRunError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

pub type Result<T> = std::result::Result<T, CodeRunError>;
