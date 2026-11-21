//! Central command registry and keybinding system.
//!
//! Widgets never hardcode shortcuts. They translate native key events into
//! [`KeyChord`] values and ask the [`Keymap`] which [`Command`] to run.

mod command;
mod keybinding;
mod keymap;

pub use command::{Category, Command, CommandDef, CommandRegistry};
pub use keybinding::{
    KeyChord, KeyChordError, KeyName, Keybinding, parse_sequence, primary, primary_alt,
    primary_shift,
};
pub use keymap::{Conflict, KeyLookup, Keymap, KeymapError};
