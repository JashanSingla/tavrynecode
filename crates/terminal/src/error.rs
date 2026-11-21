use thiserror::Error;

/// Errors produced by terminal sessions.
#[derive(Debug, Error)]
pub enum TerminalError {
    #[error("failed to open a pseudo-terminal: {0}")]
    Open(String),

    #[error("failed to spawn `{shell}`: {message}")]
    Spawn { shell: String, message: String },

    #[error("failed to resize the pseudo-terminal: {0}")]
    Resize(String),

    #[error("terminal session {0} was not found")]
    NotFound(u64),

    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, TerminalError>;
