use std::io;

use thiserror::Error;

/// Errors produced by the live-share crate.
///
/// Every fallible public entry point reports one of these variants. The
/// operational-transform errors carry the same human-readable messages as the
/// reference implementation so callers can show them directly.
#[derive(Debug, Error)]
pub enum CollabError {
    #[error("edit error: {0}")]
    Ot(String),

    #[error("protocol error: {0}")]
    Protocol(String),

    #[error("invalid invite code: {0}")]
    Invite(String),

    #[error("crypto error: {0}")]
    Crypto(String),

    #[error("frame is too large ({size} bytes, limit {limit})")]
    FrameTooLarge { size: usize, limit: usize },

    #[error("connection closed: {0}")]
    Closed(String),

    #[error("relay error: {0}")]
    Relay(String),

    #[error("invalid share path: {0}")]
    Share(String),

    #[error("session error: {0}")]
    Session(String),

    #[error("i/o error: {0}")]
    Io(#[from] io::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, CollabError>;

impl CollabError {
    pub(crate) fn ot(message: impl Into<String>) -> Self {
        Self::Ot(message.into())
    }

    pub(crate) fn invite(message: impl Into<String>) -> Self {
        Self::Invite(message.into())
    }

    pub(crate) fn crypto(message: impl Into<String>) -> Self {
        Self::Crypto(message.into())
    }

    pub(crate) fn relay(message: impl Into<String>) -> Self {
        Self::Relay(message.into())
    }

    pub(crate) fn share(message: impl Into<String>) -> Self {
        Self::Share(message.into())
    }

    pub(crate) fn session(message: impl Into<String>) -> Self {
        Self::Session(message.into())
    }

    /// True when the error means the other side vanished and the caller should
    /// treat the session as finished.
    pub fn is_disconnect(&self) -> bool {
        match self {
            Self::Closed(_) => true,
            Self::Io(error) => matches!(
                error.kind(),
                io::ErrorKind::UnexpectedEof
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::NotConnected
                    | io::ErrorKind::TimedOut
            ),
            _ => false,
        }
    }
}
