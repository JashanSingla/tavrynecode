use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{CodeRunError, Result};

/// The command name CodeRun installs.
pub const PROGRAM_NAME: &str = "coderun";

/// Where the located executable came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoverySource {
    /// Found by searching PATH.
    Path,
    /// Configured by the user (an absolute path or a PATH lookup).
    Manual,
}

/// A located CodeRun executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeRunInstall {
    executable: PathBuf,
    source: DiscoverySource,
}

impl CodeRunInstall {
    /// Construct an install record without touching the disk.
    ///
    /// [`resolve`] and [`discover`] validate executables; this constructor is
    /// for callers that already have a verified path.
    pub fn new(executable: impl Into<PathBuf>, source: DiscoverySource) -> Self {
        Self {
            executable: executable.into(),
            source,
        }
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }

    pub fn source(&self) -> DiscoverySource {
        self.source
    }

    /// Run `coderun --version` and return the first line of its output.
    ///
    /// This spawns a process, so callers should run it on a background worker
    /// rather than on the UI thread.
    pub fn version(&self) -> Result<String> {
        let output = Command::new(&self.executable)
            .arg("--version")
            .output()
            .map_err(|source| CodeRunError::io(&self.executable, source))?;
        if !output.status.success() {
            return Err(CodeRunError::CommandFailed {
                command: format!("{} --version", self.executable.display()),
                status: match output.status.code() {
                    Some(code) => format!(" with exit code {code}"),
                    None => " because it was terminated".to_string(),
                },
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let line = stdout.lines().next().unwrap_or_default().trim().to_string();
        if line.is_empty() {
            return Err(CodeRunError::CommandFailed {
                command: format!("{} --version", self.executable.display()),
                status: String::new(),
                stderr: "no version output".to_string(),
            });
        }
        Ok(line)
    }
}

/// A platform whose executable suffix rules should be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Unix,
    Windows,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }
}

/// Candidate file names for `name`, in lookup order.
///
/// On Windows the bare name is tried first, then the suffixes CodeRun's
/// installers produce. On Unix the bare name is the only candidate.
pub fn candidate_names(name: &str, platform: Platform) -> Vec<String> {
    let mut names = vec![name.to_string()];
    if platform == Platform::Windows && Path::new(name).extension().is_none() {
        for suffix in ["exe", "cmd", "bat", "ps1"] {
            names.push(format!("{name}.{suffix}"));
        }
    }
    names
}

/// Find a CodeRun executable by searching PATH.
pub fn discover() -> Option<CodeRunInstall> {
    discover_in(env::var_os("PATH").as_deref())
}

/// Find a CodeRun executable in an explicit PATH value.
pub fn discover_in(path_var: Option<&OsStr>) -> Option<CodeRunInstall> {
    let executable = find_in_path(PROGRAM_NAME, path_var, Platform::current())?;
    log::debug!("found CodeRun at {}", executable.display());
    Some(CodeRunInstall {
        executable,
        source: DiscoverySource::Path,
    })
}

/// Resolve a configured executable.
///
/// A value containing a path separator (or an absolute path) is validated as
/// an executable file. A bare name is searched on PATH, which is what the
/// default `executable = "coderun"` setting does.
pub fn resolve(configured: impl AsRef<Path>) -> Result<CodeRunInstall> {
    resolve_in(configured, env::var_os("PATH").as_deref())
}

/// Resolve a configured executable against an explicit PATH value.
pub fn resolve_in(
    configured: impl AsRef<Path>,
    path_var: Option<&OsStr>,
) -> Result<CodeRunInstall> {
    let configured = configured.as_ref();
    let looks_like_path = configured.is_absolute()
        || configured.components().count() > 1
        || configured
            .parent()
            .is_some_and(|parent| !parent.as_os_str().is_empty());

    let executable = if looks_like_path {
        validate_executable(configured)?
    } else {
        let name = configured.to_string_lossy().into_owned();
        find_in_path(&name, path_var, Platform::current()).ok_or(CodeRunError::NotFound { name })?
    };

    Ok(CodeRunInstall {
        executable,
        source: DiscoverySource::Manual,
    })
}

/// Search a PATH value for `name`.
pub fn find_in_path(name: &str, path_var: Option<&OsStr>, platform: Platform) -> Option<PathBuf> {
    let path_var = path_var?;
    for directory in env::split_paths(path_var) {
        if directory.as_os_str().is_empty() {
            continue;
        }
        for candidate in candidate_names(name, platform) {
            let path = directory.join(candidate);
            if is_executable(&path) {
                return Some(fs::canonicalize(&path).unwrap_or(path));
            }
        }
    }
    None
}

/// Validate that `path` is an executable file.
pub fn validate_executable(path: &Path) -> Result<PathBuf> {
    if !is_executable(path) {
        return Err(CodeRunError::NotExecutable {
            path: path.to_path_buf(),
        });
    }
    Ok(fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()))
}

/// Whether `path` is a regular file that can be executed.
///
/// Unix checks the execute bits; Windows only checks that the file exists,
/// because executable status is determined by the file extension there.
pub fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }

    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    #[cfg(unix)]
    fn make_executable(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).unwrap();
    }

    #[cfg(unix)]
    fn fake_coderun(directory: &TempDir) -> PathBuf {
        let path = directory.path().join("coderun");
        fs::write(&path, "#!/bin/sh\necho 'coderun 2.4.1'\n").unwrap();
        make_executable(&path);
        path
    }

    #[test]
    fn candidate_names_depend_on_the_platform() {
        assert_eq!(candidate_names("coderun", Platform::Unix), vec!["coderun"]);
        assert_eq!(
            candidate_names("coderun", Platform::Windows),
            vec![
                "coderun",
                "coderun.exe",
                "coderun.cmd",
                "coderun.bat",
                "coderun.ps1"
            ]
        );
        assert_eq!(
            candidate_names("coderun.ps1", Platform::Windows),
            vec!["coderun.ps1"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn finds_an_executable_on_path() {
        let directory = tempfile::tempdir().unwrap();
        let path = fake_coderun(&directory);
        let path_var = directory.path().as_os_str();

        let install = discover_in(Some(path_var)).expect("coderun should be found");
        assert_eq!(install.executable(), fs::canonicalize(&path).unwrap());
        assert_eq!(install.source(), DiscoverySource::Path);
    }

    #[cfg(unix)]
    #[test]
    fn skips_non_executable_candidates() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("coderun"), "not executable").unwrap();
        assert!(discover_in(Some(directory.path().as_os_str())).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn searches_path_entries_in_order() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let second_path = fake_coderun(&second);
        let path_var = env::join_paths([first.path(), second.path()]).unwrap();

        let install = discover_in(Some(&path_var)).unwrap();
        assert_eq!(install.executable(), fs::canonicalize(second_path).unwrap());
    }

    #[test]
    fn missing_path_or_empty_path_has_no_result() {
        assert!(discover_in(None).is_none());
        assert!(discover_in(Some(OsString::new().as_os_str())).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn resolve_validates_explicit_paths() {
        let directory = tempfile::tempdir().unwrap();
        let path = fake_coderun(&directory);
        let install = resolve(&path).unwrap();
        assert_eq!(install.source(), DiscoverySource::Manual);
        assert_eq!(install.executable(), fs::canonicalize(&path).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn resolve_searches_path_for_bare_names() {
        let directory = tempfile::tempdir().unwrap();
        let path = fake_coderun(&directory);
        let install = resolve_in("coderun", Some(directory.path().as_os_str())).unwrap();
        assert_eq!(install.source(), DiscoverySource::Manual);
        assert_eq!(install.executable(), fs::canonicalize(path).unwrap());
    }

    #[test]
    fn resolve_rejects_a_missing_explicit_path() {
        let missing = tempfile::tempdir().unwrap().path().join("coderun");
        assert!(matches!(
            resolve(&missing),
            Err(CodeRunError::NotExecutable { .. })
        ));
    }

    #[test]
    fn resolve_rejects_a_bare_name_that_is_not_on_path() {
        let result = resolve_in("definitely-not-installed-coderun", Some(OsStr::new("")));
        assert!(matches!(result, Err(CodeRunError::NotFound { .. })));
    }

    #[cfg(unix)]
    #[test]
    fn reads_the_installed_version() {
        let directory = tempfile::tempdir().unwrap();
        let path = fake_coderun(&directory);
        let install = resolve(&path).unwrap();
        assert_eq!(install.version().unwrap(), "coderun 2.4.1");
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_version_probe_is_an_error() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("coderun");
        fs::write(&path, "#!/bin/sh\necho nope >&2\nexit 3\n").unwrap();
        make_executable(&path);
        let install = resolve(&path).unwrap();
        assert!(matches!(
            install.version(),
            Err(CodeRunError::CommandFailed { .. })
        ));
    }
}
