//! Editor engine for Tavryne Code.
//!
//! The editor owns a [`tavryne_buffer::Document`] plus one or more carets,
//! selections, a viewport and search state. It deliberately has no dependency
//! on egui, eframe or any windowing system, so editing behaviour can be tested
//! headlessly and reused by a future CLI.
//!
//! Offsets exposed by this crate are **character** offsets, matching the
//! buffer. Syntax highlighting uses byte offsets within a line; the UI is
//! responsible for translating between the two.

mod bracket;
mod cursor;
mod editing;
mod editor;
mod find;
mod movement;
mod selection;
mod viewport;

pub use bracket::{
    BracketMatch, auto_close_pair, can_auto_close_quote, is_closing_bracket, is_opening_bracket,
    matching_bracket, matching_closer, matching_opener, should_skip_over,
};
pub use cursor::Cursor;
pub use editor::{Editor, EditorSettings};
pub use find::{FindMatch, FindOptions, FindState, MAX_MATCHES};
pub use movement::{
    Motion, apply_motion, column_for_visual, move_vertical, next_grapheme, prev_grapheme,
    visual_column, word_left, word_range, word_right,
};
pub use selection::Selection;
pub use viewport::Viewport;
