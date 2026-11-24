use std::fmt;
use std::io;

/// Errors produced while extracting a readable view from a document.
#[derive(Debug)]
pub enum ViewerError {
    /// The file could not be read.
    Io(io::Error),
    /// The container or one of its parts is malformed.
    Format(String),
    /// A required part is missing from the container.
    Missing(String),
    /// A part is bigger than the viewer is willing to unpack.
    TooLarge { part: String, limit: u64 },
}

impl fmt::Display for ViewerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Format(message) => f.write_str(message),
            Self::Missing(part) => write!(f, "missing {part}"),
            Self::TooLarge { part, limit } => {
                write!(
                    f,
                    "{part} is larger than the {} limit",
                    crate::human_size(*limit)
                )
            }
        }
    }
}

impl std::error::Error for ViewerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for ViewerError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<zip::result::ZipError> for ViewerError {
    fn from(error: zip::result::ZipError) -> Self {
        Self::Format(error.to_string())
    }
}
