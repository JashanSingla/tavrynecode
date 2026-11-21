//! First-class CodeRun integration for Tavryne Code.
//!
//! The crate locates an installed `coderun`, validates run requests, and
//! produces the exact command line the UI types into the integrated terminal.
//! Installation is handled by the application's bundled installer; this crate
//! never downloads, installs, or bundles CodeRun itself.
//!
//! Discovery searches `PATH` (including Windows `.exe`, `.cmd`, `.bat` and
//! `.ps1` suffixes) and also accepts a manually configured executable. Run
//! requests are checked against CodeRun's supported languages and options, so
//! a bad invocation fails before a process is spawned.
//!
//! Stopping a run is deliberately not implemented here: the command runs in
//! the integrated terminal, so the user stops it with the terminal's interrupt
//! key or the terminal API's `kill`, exactly like any other foreground process.

mod discovery;
mod error;
mod languages;
mod run;

pub use discovery::{
    CodeRunInstall, DiscoverySource, PROGRAM_NAME, Platform, bundled_candidates, candidate_names,
    discover, discover_bundled, discover_bundled_from, discover_in, discover_managed,
    discover_managed_from, find_in_path, is_executable, managed_pointer_paths, resolve, resolve_in,
    validate_executable,
};
pub use error::{CodeRunError, Result};
pub use languages::{LANGUAGES, Language, language_by_id, language_for_path};
pub use run::{JsRuntime, QuoteStyle, RunMode, RunPlan, RunRequest, WorkingDirectory};
