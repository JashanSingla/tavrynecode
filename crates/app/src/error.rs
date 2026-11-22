use std::io;
use std::path::PathBuf;

use thiserror::Error;

use crate::state::TabId;

/// Errors produced by the application core.
#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Document(#[from] tavryne_buffer::DocumentError),

    #[error(transparent)]
    FileSystem(#[from] tavryne_filesystem::FileSystemError),

    #[error(transparent)]
    Config(#[from] tavryne_config::ConfigError),

    #[error(transparent)]
    Theme(#[from] tavryne_theme::ThemeError),

    #[error(transparent)]
    Keymap(#[from] tavryne_commands::KeymapError),

    #[error(transparent)]
    Terminal(#[from] tavryne_terminal::TerminalError),

    #[error(transparent)]
    CodeRun(#[from] tavryne_coderun::CodeRunError),

    #[error(transparent)]
    Format(#[from] tavryne_formatter::FormatError),

    #[error(transparent)]
    Storage(#[from] crate::storage::StorageError),

    #[error("could not access `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("`{path}` is {size} bytes, larger than the configured {limit}-byte limit")]
    FileTooLarge {
        path: PathBuf,
        size: u64,
        limit: u64,
    },

    #[error("no workspace is open")]
    NoWorkspace,

    #[error("no editor tab is active")]
    NoActiveTab,

    #[error("editor tab {0:?} was not found")]
    TabNotFound(TabId),

    #[error("no formatter is available for `{0}`")]
    UnsupportedFormatter(String),

    #[error("the active document has no path; save it first")]
    UnsavedDocument,

    #[error("a workspace search is already running")]
    SearchInProgress,

    #[error("enter a repository URL")]
    EmptyCloneUrl,

    #[error("that repository URL is not valid: {0}")]
    InvalidCloneUrl(String),

    #[error("a repository is already being cloned")]
    CloneInProgress,

    #[error("`{0}` is not a folder")]
    CloneDestination(PathBuf),

    #[error("CodeRun installation failed: {0}")]
    CodeRunInstall(String),
}

impl AppError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

pub type Result<T> = std::result::Result<T, AppError>;
