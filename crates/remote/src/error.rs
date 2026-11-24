//! Errors shared by the remote protocol, server and client.

use std::io;

use thiserror::Error;

/// Something went wrong while talking to a remote workspace.
#[derive(Debug, Error)]
pub enum RemoteError {
    /// The transport could not be read or written.
    #[error(transparent)]
    Io(#[from] io::Error),

    /// A peer sent a frame that does not follow the protocol.
    #[error("the remote helper sent a malformed message: {0}")]
    Protocol(String),

    /// The remote helper understood the request but refused it.
    #[error("the remote helper refused the request: {0}")]
    Refused(String),

    /// The other side closed the connection.
    #[error("the remote helper closed the connection")]
    Closed,

    /// The helper was built for a different protocol revision.
    #[error("the remote helper speaks protocol {got}, this build speaks {expected}")]
    VersionMismatch { got: u32, expected: u32 },

    /// A child process could not be started or was missing its pipes.
    #[error("the remote helper could not be started: {0}")]
    Spawn(String),

    /// A read or write did not finish in time.
    #[error("timed out trying to {op} after {millis} ms")]
    Timeout { op: &'static str, millis: u64 },

    /// JSON could not be encoded or decoded.
    #[error("invalid JSON on the wire: {0}")]
    Json(#[from] serde_json::Error),

    /// A request was not understood by the local side.
    #[error("{0}")]
    Message(String),
}

impl RemoteError {
    /// Build a free-form error, usually from a refused filesystem operation.
    pub fn message(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }

    /// Build a protocol error.
    pub fn protocol(message: impl Into<String>) -> Self {
        Self::Protocol(message.into())
    }

    /// The milliseconds of a timeout, saturating on extremely long durations.
    pub(crate) fn timeout(op: &'static str, timeout: std::time::Duration) -> Self {
        let millis = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
        Self::Timeout { op, millis }
    }
}

/// A result whose failure is a [`RemoteError`].
pub type Result<T> = std::result::Result<T, RemoteError>;
