//! Python discovery for the terminal header.
//!
//! The reference editor shows which Python a project will use once a Python
//! command has run. A real PTY does not expose command boundaries, so the UI
//! first checks whether recent output looks Python-shaped and only then asks
//! this module to probe the interpreter.

use std::path::{Path, PathBuf};
use std::process::Command;

/// A Python interpreter and, when present, its virtual environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonInfo {
    /// A short label such as `Python 3.12.3` or `Python 3.12.3 · .venv`.
    pub label: String,
    /// The interpreter that answered `--version`.
    pub executable: PathBuf,
    /// The virtual environment folder name, when one was found.
    pub venv: Option<String>,
}

/// Interpreters to try, in priority order.
///
/// A virtual environment in the working directory wins, matching the reference
/// editor: `.venv`, `venv`, then `env`. Otherwise the platform's usual Python
/// launcher is used.
pub fn python_candidates(cwd: &Path) -> Vec<(PathBuf, Option<String>)> {
    let mut candidates = Vec::new();
    let (bin, exe) = if cfg!(windows) {
        ("Scripts", "python.exe")
    } else {
        ("bin", "python")
    };
    for venv in [".venv", "venv", "env"] {
        let path = cwd.join(venv).join(bin).join(exe);
        if path.is_file() {
            candidates.push((path, Some(venv.to_string())));
        }
    }
    #[cfg(windows)]
    let fallbacks = ["py", "python"];
    #[cfg(not(windows))]
    let fallbacks = ["python3", "python"];
    for name in fallbacks {
        let path = PathBuf::from(name);
        if !candidates.iter().any(|(candidate, _)| candidate == &path) {
            candidates.push((path, None));
        }
    }
    candidates
}

/// Probe the interpreter a project should use.
///
/// Returns `None` when no candidate answers with a Python version. Probing is
/// intentionally cheap: one process per candidate, stopped at the first
/// success.
pub fn detect_python(cwd: &Path) -> Option<PythonInfo> {
    for (executable, venv) in python_candidates(cwd) {
        let Ok(output) = command(&executable).arg("--version").output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let Some(version) = parse_version(&stdout).or_else(|| parse_version(&stderr)) else {
            continue;
        };
        let label = match &venv {
            Some(venv) => format!("{version} · {venv}"),
            None => version,
        };
        return Some(PythonInfo {
            label,
            executable,
            venv,
        });
    }
    None
}

/// Extract `Python 3.12.3` from a `--version` stream.
fn parse_version(text: &str) -> Option<String> {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("Python "))?;
    let version: String = line["Python ".len()..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit() || *ch == '.')
        .collect();
    let mut parts = version.split('.');
    let major = parts.next()?;
    let minor = parts.next()?;
    if major.is_empty() || minor.is_empty() {
        return None;
    }
    let patch = parts.next().unwrap_or("0");
    Some(format!("Python {major}.{minor}.{patch}"))
}

fn command(executable: &Path) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        let mut command = Command::new(executable);
        // Do not flash a console window from the GUI process.
        command.creation_flags(0x0800_0000);
        command
    }
    #[cfg(not(windows))]
    {
        Command::new(executable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parses_a_version_from_stdout_or_stderr() {
        assert_eq!(
            parse_version("Python 3.12.3\n").as_deref(),
            Some("Python 3.12.3")
        );
        assert_eq!(
            parse_version("Python 2.7.18\r\n").as_deref(),
            Some("Python 2.7.18")
        );
        assert_eq!(
            parse_version("Python 3.13.0rc2").as_deref(),
            Some("Python 3.13.0")
        );
        assert_eq!(parse_version("no python here"), None);
    }

    #[test]
    fn virtual_environments_come_first() {
        let directory = tempfile::tempdir().unwrap();
        let bin =
            directory
                .path()
                .join(".venv")
                .join(if cfg!(windows) { "Scripts" } else { "bin" });
        fs::create_dir_all(&bin).unwrap();
        fs::write(
            bin.join(if cfg!(windows) {
                "python.exe"
            } else {
                "python"
            }),
            b"",
        )
        .unwrap();
        let candidates = python_candidates(directory.path());
        assert_eq!(candidates[0].1.as_deref(), Some(".venv"));
        assert!(candidates.len() >= 2);
        assert!(candidates[1..].iter().all(|(_, venv)| venv.is_none()));
    }

    #[cfg(unix)]
    #[test]
    fn detects_a_virtualenv_interpreter() {
        use std::os::unix::fs::PermissionsExt;

        let directory = tempfile::tempdir().unwrap();
        let python = directory.path().join(".venv").join("bin").join("python");
        fs::create_dir_all(python.parent().unwrap()).unwrap();
        fs::write(&python, "#!/bin/sh\necho 'Python 3.12.3'\n").unwrap();
        fs::set_permissions(&python, fs::Permissions::from_mode(0o755)).unwrap();

        let info = detect_python(directory.path()).unwrap();
        assert_eq!(info.label, "Python 3.12.3 · .venv");
        assert_eq!(info.executable, python);
        assert_eq!(info.venv.as_deref(), Some(".venv"));
    }

    #[cfg(unix)]
    #[test]
    fn accepts_a_version_printed_on_stderr() {
        use std::os::unix::fs::PermissionsExt;

        let directory = tempfile::tempdir().unwrap();
        let python = directory.path().join(".venv").join("bin").join("python");
        fs::create_dir_all(python.parent().unwrap()).unwrap();
        fs::write(&python, "#!/bin/sh\necho 'Python 2.7.18' >&2\n").unwrap();
        fs::set_permissions(&python, fs::Permissions::from_mode(0o755)).unwrap();

        let info = detect_python(directory.path()).unwrap();
        assert_eq!(info.label, "Python 2.7.18 · .venv");
    }
}
