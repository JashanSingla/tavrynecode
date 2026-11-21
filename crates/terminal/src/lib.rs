//! PTY-backed terminal sessions for Tavryne Code.
//!
//! Each session couples a `portable-pty` child process with an Alacritty
//! terminal emulator. Output is parsed on a reader thread and exposed as
//! render-ready [`TerminalSnapshot`] values, so the UI never blocks on the
//! terminal and never needs to know about escape sequences.
//!
//! Sessions are created lazily through [`TerminalManager`]; importing this
//! crate does not start a shell. The crate has no dependency on CodeRun.

mod error;
mod input;
mod manager;
mod session;
mod size;
mod snapshot;

pub use error::{Result, TerminalError};
pub use input::{KeyModifiers, TerminalKey, TerminalModes, encode_key};
pub use manager::TerminalManager;
pub use session::{ScrollDirection, TerminalOptions, TerminalSession, default_shell};
pub use size::{MIN_COLUMNS, MIN_ROWS, TerminalSize};
pub use snapshot::{
    CellStyle, CursorShape, NamedColor, TerminalCell, TerminalColor, TerminalCursor,
    TerminalSnapshot,
};
