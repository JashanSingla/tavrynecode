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
mod inspect;
mod integration;
mod manager;
mod python;
mod session;
mod size;
mod snapshot;

pub use error::{Result, TerminalError};
pub use input::{KeyModifiers, TerminalKey, TerminalModes, encode_key};
pub use inspect::{
    CwdScanner, Failure, LineKind, Link, LinkTarget, Location, classify, failure, file_url_path,
    fit_path_left, last_folder, links, pip_package, python_failure, ran_python, short_cwd,
};
pub use integration::shell_integration;
pub use manager::TerminalManager;
pub use python::{PythonInfo, detect_python, python_candidates};
pub use session::{ScrollDirection, TerminalOptions, TerminalSession, default_shell};
pub use size::{MIN_COLUMNS, MIN_ROWS, TerminalSize};
pub use snapshot::{
    CellStyle, CursorShape, NamedColor, TerminalCell, TerminalColor, TerminalCursor,
    TerminalSnapshot,
};
