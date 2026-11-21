use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum DocumentError {
    #[error("I/O error for {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("I/O error: {0}")]
    PlainIo(#[from] std::io::Error),

    #[error("edit range {start}..{end} is outside the document (length {len})")]
    OutOfBounds {
        start: usize,
        end: usize,
        len: usize,
    },

    #[error("edit ranges overlap or are not ordered")]
    OverlappingEdits,

    #[error("the file is not valid UTF-8: {path}")]
    InvalidUtf8 { path: PathBuf },
}

pub type Result<T> = std::result::Result<T, DocumentError>;
