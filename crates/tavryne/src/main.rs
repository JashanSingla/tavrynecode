//! Tavryne Code entry point.

mod cli;
mod startup;

use std::process::ExitCode;

use clap::Parser;

use crate::cli::Cli;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match startup::run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error}");
            eprintln!("tavryne: {error}");
            ExitCode::FAILURE
        }
    }
}
