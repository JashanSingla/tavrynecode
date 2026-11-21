use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use directories::ProjectDirs;

use crate::error::{ConfigError, Result};

/// How to choose between portable and platform configuration directories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PortableMode {
    /// Use `portable/` next to the executable when it exists and is writable.
    #[default]
    Auto,
    /// Require `portable/` next to the executable, creating it when needed.
    Always,
    /// Always use the platform's standard configuration directories.
    Never,
}

/// Resolved directories for settings, state and logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigPaths {
    root: PathBuf,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    logs_dir: PathBuf,
    themes_dir: PathBuf,
    portable: bool,
}

impl ConfigPaths {
    /// Resolve paths for the current executable.
    ///
    /// In automatic mode a `portable/` directory beside the executable wins
    /// when it exists and is writable; otherwise the platform directories are
    /// used.
    pub fn resolve(mode: PortableMode) -> Result<Self> {
        match env::current_exe() {
            Ok(executable) => Self::for_executable(&executable, mode),
            Err(error) if mode == PortableMode::Always => {
                Err(ConfigError::CurrentExecutable(error))
            }
            Err(_) => Self::platform(),
        }
    }

    /// Resolve paths relative to an executable location.
    pub fn for_executable(executable: &Path, mode: PortableMode) -> Result<Self> {
        let portable = executable
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("portable");

        match mode {
            PortableMode::Never => Self::platform(),
            PortableMode::Auto => {
                if portable.is_dir() && is_writable(&portable) {
                    Ok(Self::portable(portable))
                } else {
                    Self::platform()
                }
            }
            PortableMode::Always => {
                fs::create_dir_all(&portable).map_err(|source| ConfigError::Write {
                    path: portable.clone(),
                    source,
                })?;
                if !is_writable(&portable) {
                    return Err(ConfigError::PortableNotWritable { path: portable });
                }
                Ok(Self::portable(portable))
            }
        }
    }

    /// Use the operating system's standard configuration locations.
    pub fn platform() -> Result<Self> {
        let project = ProjectDirs::from("com", "Tavryne", "TavryneCode")
            .ok_or(ConfigError::NoPlatformDirectories)?;
        let root = project.config_dir().to_path_buf();
        Ok(Self {
            data_dir: project.data_dir().to_path_buf(),
            cache_dir: project.cache_dir().to_path_buf(),
            logs_dir: project.data_dir().join("logs"),
            themes_dir: root.join("themes"),
            root,
            portable: false,
        })
    }

    /// Build portable paths rooted at an explicit `portable/` directory.
    pub fn portable(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            data_dir: root.clone(),
            cache_dir: root.join("cache"),
            logs_dir: root.join("logs"),
            themes_dir: root.join("themes"),
            root,
            portable: true,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    pub fn logs_dir(&self) -> &Path {
        &self.logs_dir
    }

    pub fn themes_dir(&self) -> &Path {
        &self.themes_dir
    }

    pub fn is_portable(&self) -> bool {
        self.portable
    }

    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.toml")
    }

    pub fn keybindings_file(&self) -> PathBuf {
        self.root.join("keybindings.toml")
    }

    pub fn recent_file(&self) -> PathBuf {
        self.root.join("recent.json")
    }

    /// Create every directory the application writes to.
    pub fn ensure_dirs(&self) -> Result<()> {
        for directory in [
            &self.root,
            &self.data_dir,
            &self.cache_dir,
            &self.logs_dir,
            &self.themes_dir,
        ] {
            fs::create_dir_all(directory).map_err(|source| ConfigError::Write {
                path: directory.clone(),
                source,
            })?;
        }
        Ok(())
    }
}

/// Whether a directory accepts new files.
///
/// This probes the filesystem instead of trusting permission bits, because
/// read-only mounts and ACLs are not visible in `metadata().permissions()`.
pub fn is_writable(directory: &Path) -> bool {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let probe = directory.join(format!(".tavryne-write-{}-{stamp}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => true,
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    #[test]
    fn portable_paths_follow_the_planned_layout() {
        let paths = ConfigPaths::portable("/opt/TavryneCode/portable");
        assert!(paths.is_portable());
        assert_eq!(paths.root(), Path::new("/opt/TavryneCode/portable"));
        assert_eq!(
            paths.settings_file(),
            Path::new("/opt/TavryneCode/portable/settings.toml")
        );
        assert_eq!(
            paths.keybindings_file(),
            Path::new("/opt/TavryneCode/portable/keybindings.toml")
        );
        assert_eq!(
            paths.recent_file(),
            Path::new("/opt/TavryneCode/portable/recent.json")
        );
        assert_eq!(
            paths.themes_dir(),
            Path::new("/opt/TavryneCode/portable/themes")
        );
        assert_eq!(
            paths.logs_dir(),
            Path::new("/opt/TavryneCode/portable/logs")
        );
        assert_eq!(
            paths.cache_dir(),
            Path::new("/opt/TavryneCode/portable/cache")
        );
    }

    #[test]
    fn creates_every_portable_directory() {
        let directory = tempfile::tempdir().unwrap();
        let paths = ConfigPaths::portable(directory.path().join("portable"));
        paths.ensure_dirs().unwrap();
        assert!(paths.root().is_dir());
        assert!(paths.themes_dir().is_dir());
        assert!(paths.logs_dir().is_dir());
        assert!(paths.cache_dir().is_dir());
    }

    #[test]
    fn auto_mode_uses_an_existing_writable_portable_directory() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("TavryneCode");
        fs::write(&executable, "").unwrap();
        fs::create_dir(directory.path().join("portable")).unwrap();

        let paths = ConfigPaths::for_executable(&executable, PortableMode::Auto).unwrap();
        assert!(paths.is_portable());
        assert_eq!(paths.root(), directory.path().join("portable"));
    }

    #[test]
    fn auto_mode_falls_back_when_portable_is_missing() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("TavryneCode");
        fs::write(&executable, "").unwrap();

        let paths = ConfigPaths::for_executable(&executable, PortableMode::Auto).unwrap();
        assert!(!paths.is_portable());
    }

    #[test]
    fn never_mode_ignores_an_existing_portable_directory() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("TavryneCode");
        fs::write(&executable, "").unwrap();
        fs::create_dir(directory.path().join("portable")).unwrap();

        let paths = ConfigPaths::for_executable(&executable, PortableMode::Never).unwrap();
        assert!(!paths.is_portable());
    }

    #[test]
    fn always_mode_creates_the_portable_directory() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("TavryneCode");
        fs::write(&executable, "").unwrap();

        let paths = ConfigPaths::for_executable(&executable, PortableMode::Always).unwrap();
        assert!(paths.is_portable());
        assert!(directory.path().join("portable").is_dir());
    }

    #[test]
    fn platform_paths_are_not_portable() {
        let paths = ConfigPaths::platform().unwrap();
        assert!(!paths.is_portable());
        assert!(paths.settings_file().ends_with("settings.toml"));
        assert!(paths.themes_dir().ends_with("themes"));
    }

    #[test]
    fn writability_probe_rejects_missing_directories() {
        let directory = TempDir::new().unwrap();
        assert!(is_writable(directory.path()));
        assert!(!is_writable(&directory.path().join("missing")));
    }
}
