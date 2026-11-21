use std::path::PathBuf;

use thiserror::Error;

/// Errors produced by the filesystem crate.
#[derive(Debug, Error)]
pub enum FileSystemError {
    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error("path `{path}` is outside the workspace root `{root}`")]
    OutsideRoot { path: PathBuf, root: PathBuf },

    #[error("`{0}` is not a directory")]
    NotADirectory(PathBuf),

    #[error("invalid search pattern: {0}")]
    Pattern(String),

    #[error("`{path}` is not valid UTF-8")]
    NotUtf8 { path: PathBuf },

    #[error("a search match in `{path}` is stale; run the search again")]
    StaleMatch { path: PathBuf },

    #[error("filesystem watcher error: {0}")]
    Watch(String),
}

pub type Result<T> = std::result::Result<T, FileSystemError>;

impl FileSystemError {
    pub fn outside(path: impl Into<PathBuf>, root: impl Into<PathBuf>) -> Self {
        Self::OutsideRoot {
            path: path.into(),
            root: root.into(),
        }
    }
}
