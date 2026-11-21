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
    /// Installed into a Tavryne Code-managed directory by the bundled installer.
    Managed,
    /// Found beside the application executable.
    Bundled,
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

/// Find a CodeRun executable on PATH, then a managed installation, then a
/// copy placed beside the application.
pub fn discover() -> Option<CodeRunInstall> {
    discover_in(env::var_os("PATH").as_deref())
        .or_else(discover_managed)
        .or_else(discover_bundled)
}

/// Follow the pointer written by the bundled CodeRun installer.
///
/// The pointer keeps the Run button working immediately after installation,
/// before the user opens a new terminal and before a PATH change reaches the
/// running editor process.
pub fn discover_managed() -> Option<CodeRunInstall> {
    managed_pointer_paths()
        .into_iter()
        .find_map(|pointer| discover_managed_from(&pointer))
}

/// Read a managed-install pointer file and validate its target.
pub fn discover_managed_from(pointer: &Path) -> Option<CodeRunInstall> {
    let contents = fs::read_to_string(pointer).ok()?;
    let executable = PathBuf::from(contents.trim());
    if executable.as_os_str().is_empty() || !is_executable(&executable) {
        log::debug!("ignoring stale CodeRun pointer at {}", pointer.display());
        return None;
    }
    log::debug!("found managed CodeRun at {}", executable.display());
    Some(CodeRunInstall {
        executable: fs::canonicalize(&executable).unwrap_or(executable),
        source: DiscoverySource::Managed,
    })
}

/// Pointer files written by the CodeRun installers, in lookup order.
pub fn managed_pointer_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if cfg!(windows) {
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            paths.push(
                PathBuf::from(local)
                    .join("TavryneCode")
                    .join("coderun.path"),
            );
        }
        if let Some(program_data) = env::var_os("ProgramData") {
            paths.push(
                PathBuf::from(program_data)
                    .join("TavryneCode")
                    .join("coderun.path"),
            );
        }
    } else {
        if let Some(data) = env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
            paths.push(
                PathBuf::from(data)
                    .join("tavryne-code")
                    .join("coderun.path"),
            );
        }
        if let Some(home) = env::var_os("HOME") {
            let home = PathBuf::from(home);
            paths.push(
                home.join(".local")
                    .join("share")
                    .join("tavryne-code")
                    .join("coderun.path"),
            );
            if cfg!(target_os = "macos") {
                paths.push(
                    home.join("Library")
                        .join("Application Support")
                        .join("TavryneCode")
                        .join("coderun.path"),
                );
            }
        }
        paths.push(PathBuf::from("/usr/lib/tavryne-code/coderun.path"));
    }
    paths
}

/// Find a CodeRun copy placed beside the application.
///
/// This supports portable layouts and manual installs. The bundled installer
/// normally uses [`discover_managed`] instead.
pub fn discover_bundled() -> Option<CodeRunInstall> {
    let executable = env::current_exe().ok()?;
    discover_bundled_from(&executable)
}

/// Locate a bundled CodeRun relative to a known application executable.
pub fn discover_bundled_from(executable: &Path) -> Option<CodeRunInstall> {
    let directory = executable.parent()?;
    for candidate in bundled_candidates(directory) {
        if is_executable(&candidate) {
            log::debug!("found bundled CodeRun at {}", candidate.display());
            return Some(CodeRunInstall {
                executable: fs::canonicalize(&candidate).unwrap_or(candidate),
                source: DiscoverySource::Bundled,
            });
        }
    }
    None
}

/// Candidate locations for the bundled runner, relative to the application
/// executable's directory.
pub fn bundled_candidates(executable_directory: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if cfg!(windows) {
        candidates.push(executable_directory.join("bin").join("coderun.cmd"));
        candidates.push(executable_directory.join("coderun.cmd"));
        candidates.push(executable_directory.join("bin").join("coderun.ps1"));
        candidates.push(executable_directory.join("coderun.ps1"));
    } else {
        candidates.push(executable_directory.join("coderun"));
        if cfg!(target_os = "macos") {
            if let Some(contents) = executable_directory.parent() {
                candidates.push(contents.join("Resources").join("coderun"));
            }
        }
    }
    candidates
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

    #[test]
    fn bundled_candidates_are_platform_specific() {
        let directory = Path::new("/opt/tavryne");
        let candidates = bundled_candidates(directory);

        #[cfg(windows)]
        {
            assert_eq!(candidates[0], directory.join("bin").join("coderun.cmd"));
            assert!(candidates.contains(&directory.join("coderun.cmd")));
        }

        #[cfg(not(windows))]
        {
            assert_eq!(candidates[0], directory.join("coderun"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn finds_a_bundled_runner_beside_the_executable() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("tavryne");
        fs::write(&executable, "").unwrap();
        let bundled = fake_coderun(&directory);

        let install = discover_bundled_from(&executable).expect("bundled coderun should be found");
        assert_eq!(install.source(), DiscoverySource::Bundled);
        assert_eq!(install.executable(), fs::canonicalize(bundled).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn reports_no_bundled_runner_when_missing() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("tavryne");
        fs::write(&executable, "").unwrap();

        assert!(discover_bundled_from(&executable).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn follows_a_managed_install_pointer() {
        let directory = tempfile::tempdir().unwrap();
        let path = fake_coderun(&directory);
        let pointer = directory.path().join("coderun.path");
        fs::write(&pointer, format!("{}\n", path.display())).unwrap();

        let install = discover_managed_from(&pointer).expect("managed coderun should be found");
        assert_eq!(install.source(), DiscoverySource::Managed);
        assert_eq!(install.executable(), fs::canonicalize(path).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn ignores_a_stale_managed_pointer() {
        let directory = tempfile::tempdir().unwrap();
        let pointer = directory.path().join("coderun.path");
        fs::write(
            &pointer,
            directory.path().join("missing").display().to_string(),
        )
        .unwrap();

        assert!(discover_managed_from(&pointer).is_none());
    }

    #[test]
    fn ignores_a_missing_or_empty_managed_pointer() {
        let directory = tempfile::tempdir().unwrap();
        assert!(discover_managed_from(&directory.path().join("missing.path")).is_none());

        let pointer = directory.path().join("empty.path");
        fs::write(&pointer, "\n").unwrap();
        assert!(discover_managed_from(&pointer).is_none());
    }
}
