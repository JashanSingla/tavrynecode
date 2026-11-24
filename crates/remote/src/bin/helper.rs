//! The helper binary a client runs on the remote machine.
//!
//! It speaks the framed protocol on stdin and stdout:
//!
//! ```text
//! tavryne-remote-helper --remote-server
//! ```
//!
//! The flag is optional; with no arguments the helper serves stdio as well.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let serve = args.is_empty() || args.iter().any(|arg| arg == "--remote-server");
    if !serve {
        eprintln!("usage: tavryne-remote-helper [--remote-server]");
        return ExitCode::from(2);
    }
    match tavryne_remote::serve_stdio() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tavryne-remote-helper: {error}");
            ExitCode::FAILURE
        }
    }
}
