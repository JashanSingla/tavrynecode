//! Startup sequence: configuration, logging and the UI window.
//!
//! Startup is intentionally short. CodeRun discovery, the file watcher and
//! terminal sessions all start lazily, so opening a folder never waits on an
//! external tool.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;

use tavryne_config::{Config, ConfigPaths};

use crate::cli::Cli;

/// Load configuration and open the editor.
pub fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    let paths = ConfigPaths::resolve(cli.portable_mode())?;
    if let Err(error) = paths.ensure_dirs() {
        eprintln!(
            "tavryne: could not create configuration directories in {}: {error}",
            paths.root().display()
        );
    }
    init_logging(cli.log_level.as_deref(), &paths);
    log::info!(
        "starting Tavryne Code {} (config: {})",
        env!("CARGO_PKG_VERSION"),
        paths.root().display()
    );

    let config = Config::with_paths(paths)?;

    // Resolve relative command-line paths against the working directory now,
    // before any dialog or file watcher can change the process directory.
    let open_paths = cli
        .paths
        .iter()
        .map(|path| absolute(path))
        .collect::<Vec<_>>();
    let run_file = cli.run_with.as_ref().map(|path| absolute(path));

    tavryne_ui::run_with_paths(config, open_paths, run_file)?;
    log::info!("Tavryne Code exited cleanly");
    Ok(())
}

fn absolute(path: &std::path::Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Keep first-party diagnostics at `info` while dependency handshakes stay at
/// `warn`. The old global `info` filter wrote dozens of zbus/winit lines to
/// stderr and the log file during every launch.
const DEFAULT_LOG_FILTER: &str = "warn,tavryne=info,tavryne_ui=info,tavryne_app=info,tavryne_agent=info,tavryne_config=info,tavryne_ext=info,tavryne_collab=info,tavryne_remote=info,tavryne_viewer=info,tavryne_coderun=info,tavryne_filesystem=info,tavryne_terminal=info";

fn init_logging(filter: Option<&str>, paths: &ConfigPaths) {
    let default_filter = filter.unwrap_or(DEFAULT_LOG_FILTER).to_string();
    let mut builder =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(default_filter));
    builder.format_timestamp_millis();

    let log_file = paths.logs_dir().join("tavryne.log");
    match OpenOptions::new().create(true).append(true).open(&log_file) {
        Ok(file) => {
            builder.target(env_logger::Target::Pipe(Box::new(Tee { file })));
        }
        Err(error) => {
            eprintln!(
                "tavryne: could not open {}: {error}; logging to stderr only",
                log_file.display()
            );
        }
    }

    // A host embedding the editor may already have installed a logger.
    let _ = builder.try_init();
}

/// Writes each log line to stderr and to the log file.
struct Tee {
    file: File,
}

impl Write for Tee {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let _ = io::stderr().write_all(buffer);
        self.file.write_all(buffer)?;
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = io::stderr().flush();
        self.file.flush()
    }
}
