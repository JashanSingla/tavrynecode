//! Command-line interface for the `tavryne` binary.

use std::path::PathBuf;

use clap::Parser;
use tavryne_config::PortableMode;

/// A lightweight, native, Rust-first code editor.
#[derive(Debug, Parser)]
#[command(name = "tavryne", version, about, long_about = None)]
pub struct Cli {
    /// Files or folders to open.
    #[arg(value_name = "PATH")]
    pub paths: Vec<PathBuf>,

    /// Store settings and state in a `portable/` folder beside the executable.
    #[arg(long, conflicts_with = "no_portable")]
    pub portable: bool,

    /// Always use the platform configuration directories.
    #[arg(long)]
    pub no_portable: bool,

    /// Open a file and run it with CodeRun once the editor starts.
    #[arg(long, value_name = "FILE")]
    pub run_with: Option<PathBuf>,

    /// Open a new window. Each invocation already starts a new process.
    #[arg(long)]
    pub new_window: bool,

    /// Log filter, overriding `RUST_LOG` (for example `debug` or `tavryne=debug`).
    #[arg(long, value_name = "FILTER")]
    pub log_level: Option<String>,
}

impl Cli {
    /// Resolve the requested portable-mode policy.
    pub fn portable_mode(&self) -> PortableMode {
        if self.portable {
            PortableMode::Always
        } else if self.no_portable {
            PortableMode::Never
        } else {
            PortableMode::Auto
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_paths_and_new_window() {
        let cli = Cli::try_parse_from(["tavryne", "--new-window", ".", "src/main.rs"])
            .expect("the documented CLI should parse");
        assert!(cli.new_window);
        assert_eq!(
            cli.paths,
            vec![PathBuf::from("."), PathBuf::from("src/main.rs")]
        );
    }

    #[test]
    fn new_window_defaults_to_false() {
        let cli = Cli::try_parse_from(["tavryne"]).expect("no arguments is valid");
        assert!(!cli.new_window);
        assert!(cli.paths.is_empty());
    }
}
