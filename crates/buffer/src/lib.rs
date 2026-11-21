//! Tavryne's rope-backed document buffer.
//!
//! The buffer owns the single source of truth for document text. The UI renders
//! snapshots derived from this type and never keeps a second copy of the text.

mod document;
mod edit;
mod error;

pub use document::{Document, LineEnding};
pub use edit::{Change, EditKind, TextEdit, diff_text};
pub use error::{DocumentError, Result};

/// A character offset inside a [`Document`].
pub type CharIndex = usize;
