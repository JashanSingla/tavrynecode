//! First-run installation of CodeRun from GitHub Releases.
//!
//! The editor never downloads CodeRun itself: it runs the installer script
//! bundled with the platform package. The script selects the release asset,
//! verifies its SHA-256 checksum and writes the managed copy. Keeping the
//! download logic in one script means the Debian post-install step, the
//! Windows installer and the editor's retry button all behave identically.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{AppError, Result};

/// Which installation scope the installer should use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    User,
    System,
}

impl InstallMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::System => "system",
        }
    }
}

/// What the installer reported on stdout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstallOutcome {
    pub version: Option<String>,
    pub executable: Option<String>,
    pub link_skipped: bool,
    pub stdout: String,
}

impl InstallOutcome {
    /// A short message for a notification.
    pub fn summary(&self) -> String {
        match (&self.version, &self.executable) {
            (Some(version), Some(path)) => {
                format!("CodeRun {version} is ready ({path})")
            }
            (Some(version), None) => format!("CodeRun {version} is ready"),
            (None, Some(path)) => format!("CodeRun is ready ({path})"),
            (None, None) => "CodeRun is ready".to_string(),
        }
    }
}

/// Locate the installer bundled with this build.
pub fn installer_path() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    installer_path_for(&executable)
}

/// Locate the installer relative to a known application executable.
pub fn installer_path_for(executable: &Path) -> Option<PathBuf> {
    let directory = executable.parent()?;
    let name = if cfg!(windows) {
        "install-coderun.ps1"
    } else {
        "install-coderun.sh"
    };
    [
        directory.join(name),
        directory.join("bin").join(name),
        directory.join("..").join("Resources").join(name),
        directory
            .join("..")
            .join("lib")
            .join("tavryne-code")
            .join(name),
        directory
            .join("..")
            .join("share")
            .join("tavryne-code")
            .join(name),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

/// Run the bundled installer and parse its machine-readable output.
pub fn install(script: &Path, mode: InstallMode) -> Result<InstallOutcome> {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("powershell.exe");
        command
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(script)
            .arg("-Mode")
            .arg(mode.as_str())
            .arg("-Quiet");
        command
    } else {
        let mut command = Command::new("bash");
        command
            .arg(script)
            .arg("--mode")
            .arg(mode.as_str())
            .arg("--quiet");
        command
    };

    let output = command
        .output()
        .map_err(|source| AppError::io(script, source))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let message = if stderr.is_empty() {
            format!("installer exited with {}", output.status)
        } else {
            stderr
        };
        return Err(AppError::CodeRunInstall(message));
    }

    Ok(parse_outcome(&stdout))
}

fn parse_outcome(stdout: &str) -> InstallOutcome {
    let mut outcome = InstallOutcome {
        stdout: stdout.trim().to_string(),
        ..InstallOutcome::default()
    };
    for line in stdout.lines() {
        if let Some(version) = line.strip_prefix("CODERUN_VERSION=") {
            outcome.version = Some(version.trim().to_string());
        } else if let Some(path) = line.strip_prefix("CODERUN_PATH=") {
            outcome.executable = Some(path.trim().to_string());
        } else if let Some(skipped) = line.strip_prefix("CODERUN_LINK_SKIPPED=") {
            outcome.link_skipped = skipped.trim() == "1";
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn parses_installer_output() {
        let outcome = parse_outcome(
            "CODERUN_VERSION=2.4.1\n\
             CODERUN_PATH=/home/user/.local/share/tavryne-code/coderun\n\
             CODERUN_LINK_SKIPPED=1\n",
        );
        assert_eq!(outcome.version.as_deref(), Some("2.4.1"));
        assert_eq!(
            outcome.executable.as_deref(),
            Some("/home/user/.local/share/tavryne-code/coderun")
        );
        assert!(outcome.link_skipped);
        assert_eq!(
            outcome.summary(),
            "CodeRun 2.4.1 is ready (/home/user/.local/share/tavryne-code/coderun)"
        );
    }

    #[test]
    fn finds_the_installer_beside_the_executable() {
        let directory = tempdir().unwrap();
        let executable = directory.path().join(if cfg!(windows) {
            "tavryne.exe"
        } else {
            "tavryne"
        });
        fs::write(&executable, "").unwrap();
        let name = if cfg!(windows) {
            "install-coderun.ps1"
        } else {
            "install-coderun.sh"
        };
        let script = directory.path().join(name);
        fs::write(&script, "").unwrap();

        assert_eq!(installer_path_for(&executable), Some(script));
    }

    #[cfg(unix)]
    #[test]
    fn runs_the_installer_and_reads_its_result() {
        let directory = tempdir().unwrap();
        let script = directory.path().join("install-coderun.sh");
        fs::write(
            &script,
            "#!/bin/sh\necho CODERUN_VERSION=2.4.1\necho CODERUN_PATH=/tmp/coderun\n",
        )
        .unwrap();

        let outcome = install(&script, InstallMode::User).unwrap();
        assert_eq!(outcome.version.as_deref(), Some("2.4.1"));
        assert_eq!(outcome.executable.as_deref(), Some("/tmp/coderun"));
    }

    #[cfg(unix)]
    #[test]
    fn reports_installer_failure() {
        let directory = tempdir().unwrap();
        let script = directory.path().join("install-coderun.sh");
        fs::write(&script, "#!/bin/sh\necho 'no network' >&2\nexit 3\n").unwrap();

        let error = install(&script, InstallMode::User).unwrap_err();
        assert!(matches!(error, AppError::CodeRunInstall(message) if message == "no network"));
    }
}
