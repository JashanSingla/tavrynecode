//! VS Code extension support for Tavryne Code.
//!
//! Searches and installs from the VS Code Marketplace, reads VSIX archives,
//! converts VSX color themes to Tavryne themes and loads native extension
//! manifests from the user's extension folders.
//!
//! The crate is UI-agnostic: it performs network and filesystem work behind
//! small synchronous functions that callers run on a worker thread.

#![forbid(unsafe_code)]

pub mod compile;
pub mod jsonc;
pub mod market;
pub mod native;
pub mod vsx_theme;
pub mod zip;

use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

/// Result type used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong while talking to the Marketplace, reading a
/// VSIX, parsing a theme or touching an installed extension.
#[derive(Debug, Error)]
pub enum Error {
    /// The request could not be made or the response could not be read.
    #[error("network request failed: {0}")]
    Network(#[from] ureq::Error),

    /// The server answered with a non-success status.
    #[error("the server answered HTTP {status}: {message}")]
    Http { status: u16, message: String },

    /// The payload did not look like what the Marketplace promises.
    #[error("unexpected response: {0}")]
    Response(String),

    /// A JSON document could not be parsed.
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),

    /// A file could not be read.
    #[error("failed to read `{path}`: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    /// A file or directory could not be written.
    #[error("failed to write `{path}`: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    /// The archive is not a readable ZIP/VSIX file.
    #[error("invalid archive: {0}")]
    InvalidArchive(String),

    /// An archive entry tries to leave the extraction directory.
    #[error("unsafe archive entry `{0}`")]
    UnsafeEntry(String),

    /// An entry or archive exceeds a safety limit.
    #[error("`{entry}` is {size} bytes, over the {limit} byte limit")]
    TooLarge {
        entry: String,
        size: u64,
        limit: u64,
    },

    /// The requested extension or asset is not present.
    #[error("not found: {0}")]
    NotFound(String),

    /// An extension id, folder name or version is not safe to use on disk.
    #[error("invalid name: {0}")]
    InvalidName(String),

    /// The Marketplace item does not advertise the requested asset.
    #[error("the extension does not provide {0}")]
    MissingAsset(String),

    /// A theme file is not a usable VS Code theme.
    #[error("invalid theme: {0}")]
    Theme(String),

    /// A native extension manifest is not usable.
    #[error("invalid extension manifest: {0}")]
    Manifest(String),
}

impl Error {
    /// Wrap a filesystem read error with the path that caused it.
    pub fn read(path: impl AsRef<Path>, source: io::Error) -> Self {
        Self::Read {
            path: path.as_ref().to_path_buf(),
            source,
        }
    }

    /// Wrap a filesystem write error with the path that caused it.
    pub fn write(path: impl AsRef<Path>, source: io::Error) -> Self {
        Self::Write {
            path: path.as_ref().to_path_buf(),
            source,
        }
    }
}

pub use compile::validate_manifest;
pub use market::{CATEGORIES, Item, Marketplace, PAGE_SIZE, Sort};
pub use native::NativeExt;
pub use vsx_theme::{ExtTheme, ThemeKind, TokenColor};

/// Folder under the user's home directory where installed VS Code extensions
/// live. Callers may keep their own root instead; every function takes one.
pub fn default_extensions_dir() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".tavryne").join("extensions")
}

/// Folder used to cache Marketplace icons.
pub fn default_icon_dir() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".tavryne").join("vsx-icons")
}
