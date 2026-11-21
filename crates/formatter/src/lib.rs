//! First-party formatting engine for Tavryne Code.
//!
//! Formatting never depends on the terminal or the UI. The engine exposes a
//! small [`Formatter`] trait, ships native formatters for JSON, TOML, YAML,
//! Markdown and CSS, and can optionally delegate to installed ecosystem tools
//! through [`ExternalFormatter`] adapters.
//!
//! All offsets in [`FormatEdit`] are character offsets, matching the editor and
//! buffer crates.

mod document;
mod edits;
mod engine;
pub mod formatters;
mod options;

pub use document::{detect_newline, join_lines, normalize_newlines, split_lines};
pub use edits::{FormatEdit, FormatOutput, diff_edit};
pub use engine::{ExternalFormatter, FormatEngine, FormatError, Formatter};
pub use formatters::adapters::{
    black, clang_format_c, clang_format_cpp, default_adapters, prettier_javascript,
    prettier_typescript, rustfmt,
};
pub use options::FormatOptions;
