//! Embedded syntax highlighting for Tavryne Code.
//!
//! The highlighter produces semantic [`TokenKind`] spans rather than fixed
//! colours. Themes can therefore change instantly without re-parsing the
//! document, and the editor engine stays independent of the GUI.

mod highlight;
mod language;

pub use highlight::{SyntaxHighlighter, TokenKind, TokenSpan, classify_scope, highlight_text};
pub use language::{Language, SUPPORTED_LANGUAGES};
