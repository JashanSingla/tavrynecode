use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tavryne_config::ConfigPaths;
use tavryne_filesystem::write_atomic;

/// Session state restored on the next launch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub workspace: Option<PathBuf>,
    pub open_files: Vec<PathBuf>,
    pub primary_file: Option<PathBuf>,
    pub secondary_file: Option<PathBuf>,
    pub expanded_dirs: Vec<PathBuf>,
}

/// Recently opened files and workspaces, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recent {
    pub files: Vec<PathBuf>,
    pub workspaces: Vec<PathBuf>,
}

impl Recent {
    pub fn record_file(&mut self, path: impl Into<PathBuf>, limit: usize) {
        record(&mut self.files, path.into(), limit);
    }

    pub fn record_workspace(&mut self, path: impl Into<PathBuf>, limit: usize) {
        record(&mut self.workspaces, path.into(), limit);
    }
}

fn record(list: &mut Vec<PathBuf>, path: PathBuf, limit: usize) {
    list.retain(|existing| existing != &path);
    list.insert(0, path);
    list.truncate(limit.max(1));
}

/// Persistent session and recent-file storage.
///
/// Session and recent lists live beside `settings.toml`, so portable mode keeps
/// every piece of user state in the same directory.
#[derive(Debug, Clone)]
pub struct Storage {
    paths: ConfigPaths,
}

impl Storage {
    pub fn new(paths: ConfigPaths) -> Self {
        Self { paths }
    }

    pub fn paths(&self) -> &ConfigPaths {
        &self.paths
    }

    pub fn session_file(&self) -> PathBuf {
        self.paths.root().join("session.json")
    }

    pub fn recent_file(&self) -> PathBuf {
        self.paths.recent_file()
    }

    /// Load the session, falling back to an empty one for missing or corrupt
    /// files. A broken state file must never prevent the editor from starting.
    pub fn load_session(&self) -> Session {
        self.load(&self.session_file())
    }

    pub fn save_session(&self, session: &Session) -> Result<(), StorageError> {
        self.save(&self.session_file(), session)
    }

    pub fn load_recent(&self) -> Recent {
        self.load(&self.recent_file())
    }

    pub fn save_recent(&self, recent: &Recent) -> Result<(), StorageError> {
        self.save(&self.recent_file(), recent)
    }

    fn load<T: DeserializeOwned + Default>(&self, path: &Path) -> T {
        match fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(value) => value,
                Err(error) => {
                    log::warn!("ignoring corrupt state file {}: {error}", path.display());
                    T::default()
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => T::default(),
            Err(error) => {
                log::warn!("could not read {}: {error}", path.display());
                T::default()
            }
        }
    }

    fn save<T: Serialize>(&self, path: &Path, value: &T) -> Result<(), StorageError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| StorageError::Write {
                path: path.to_path_buf(),
                source,
            })?;
        }
        let text = serde_json::to_string_pretty(value)
            .map_err(|source| StorageError::Serialize { source })?;
        write_atomic(path, &text).map_err(|source| StorageError::Write {
            path: path.to_path_buf(),
            source: io::Error::other(source.to_string()),
        })
    }
}

/// Errors produced while persisting session state.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("failed to write `{path}`: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to serialize state: {source}")]
    Serialize {
        #[source]
        source: serde_json::Error,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn storage() -> (tempfile::TempDir, Storage) {
        let directory = tempfile::tempdir().unwrap();
        let paths = ConfigPaths::portable(directory.path().join("portable"));
        paths.ensure_dirs().unwrap();
        (directory, Storage::new(paths))
    }

    #[test]
    fn missing_state_files_load_as_defaults() {
        let (_directory, storage) = storage();
        assert_eq!(storage.load_session(), Session::default());
        assert_eq!(storage.load_recent(), Recent::default());
    }

    #[test]
    fn sessions_round_trip_through_json() {
        let (_directory, storage) = storage();
        let session = Session {
            workspace: Some(PathBuf::from("/work/project")),
            open_files: vec![
                PathBuf::from("/work/project/src/main.rs"),
                PathBuf::from("/work/project/README.md"),
            ],
            primary_file: Some(PathBuf::from("/work/project/src/main.rs")),
            secondary_file: Some(PathBuf::from("/work/project/README.md")),
            expanded_dirs: vec![PathBuf::from("/work/project/src")],
        };
        storage.save_session(&session).unwrap();
        assert_eq!(storage.load_session(), session);
        assert!(storage.session_file().is_file());
    }

    #[test]
    fn recent_lists_are_deduplicated_and_bounded() {
        let (_directory, storage) = storage();
        let mut recent = Recent::default();
        recent.record_file("/work/a.rs", 3);
        recent.record_file("/work/b.rs", 3);
        recent.record_file("/work/a.rs", 3);
        recent.record_file("/work/c.rs", 3);
        recent.record_file("/work/d.rs", 3);
        assert_eq!(
            recent.files,
            vec![
                PathBuf::from("/work/d.rs"),
                PathBuf::from("/work/c.rs"),
                PathBuf::from("/work/a.rs")
            ]
        );

        recent.record_workspace("/work/project", 5);
        storage.save_recent(&recent).unwrap();
        assert_eq!(storage.load_recent(), recent);
    }

    #[test]
    fn corrupt_state_is_ignored() {
        let (_directory, storage) = storage();
        fs::write(storage.session_file(), "{not json").unwrap();
        assert_eq!(storage.load_session(), Session::default());
    }

    #[test]
    fn saving_creates_missing_directories() {
        let directory = tempfile::tempdir().unwrap();
        let paths = ConfigPaths::portable(directory.path().join("nested/portable"));
        let storage = Storage::new(paths);
        storage.save_session(&Session::default()).unwrap();
        assert!(storage.session_file().is_file());
    }
}
