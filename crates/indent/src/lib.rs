//! Indentation engine for Tavryne Code.
//!
//! This crate is deliberately independent of the UI and the editor buffer. It
//! accepts plain text and returns the indentation that should be inserted,
//! which keeps indentation behaviour testable and reusable.

mod editorconfig;
mod engine;
mod options;
mod profile;

pub use editorconfig::{EditorConfig, EditorConfigProperties};
pub use engine::{IndentEngine, NewLinePlan};
pub use options::{IndentOptions, IndentStyle};
pub use profile::{LanguageProfile, language_profile, profile_for_path};
