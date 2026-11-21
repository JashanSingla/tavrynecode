use std::path::{Path, PathBuf};
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError};
use notify::event::ModifyKind;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::error::{FileSystemError, Result};
use crate::path::canonicalize_allow_missing;

/// Coarse classification of a filesystem change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchKind {
    Created,
    Modified,
    Removed,
    Renamed,
    Other,
}

/// A debounced-enough filesystem notification for the explorer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchEvent {
    pub kind: WatchKind,
    pub paths: Vec<PathBuf>,
    pub error: Option<String>,
}

/// Controls which paths a watcher reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchOptions {
    pub recursive: bool,
    pub ignored_dirs: Vec<String>,
}

impl Default for WatchOptions {
    fn default() -> Self {
        Self {
            recursive: true,
            ignored_dirs: vec![
                ".git".to_string(),
                "target".to_string(),
                "node_modules".to_string(),
                ".tavryne".to_string(),
            ],
        }
    }
}

/// A background filesystem watcher.
///
/// The watcher owns a `notify` handle and a channel. Dropping it stops
/// notifications. The application polls [`FileWatcher::try_recv`] once per
/// frame, so no background thread ever touches UI state.
pub struct FileWatcher {
    _watcher: RecommendedWatcher,
    receiver: Receiver<WatchEvent>,
    root: PathBuf,
}

impl FileWatcher {
    pub fn new(root: impl AsRef<Path>) -> Result<Self> {
        Self::with_options(root, WatchOptions::default())
    }

    pub fn with_options(root: impl AsRef<Path>, options: WatchOptions) -> Result<Self> {
        let root = std::fs::canonicalize(root.as_ref())?;
        if !root.is_dir() {
            return Err(FileSystemError::NotADirectory(root));
        }

        let (sender, receiver) = crossbeam_channel::unbounded();
        let ignored = options.ignored_dirs.clone();
        let recursive = options.recursive;
        let watched_root = root.clone();
        let mut watcher = notify::recommended_watcher(
            move |result: std::result::Result<notify::Event, notify::Error>| match result {
                Ok(event) => {
                    let paths: Vec<PathBuf> = event
                        .paths
                        .into_iter()
                        .filter(|path| !is_ignored(path, &ignored))
                        .filter(|path| recursive || is_direct_child(&watched_root, path))
                        .collect();
                    if paths.is_empty() {
                        return;
                    }
                    let _ = sender.send(WatchEvent {
                        kind: classify(&event.kind),
                        paths,
                        error: None,
                    });
                }
                Err(error) => {
                    let _ = sender.send(WatchEvent {
                        kind: WatchKind::Other,
                        paths: Vec::new(),
                        error: Some(error.to_string()),
                    });
                }
            },
        )
        .map_err(|error| FileSystemError::Watch(error.to_string()))?;

        let mode = if options.recursive {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        watcher
            .watch(&root, mode)
            .map_err(|error| FileSystemError::Watch(error.to_string()))?;

        Ok(Self {
            _watcher: watcher,
            receiver,
            root,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Non-blocking receive. Returns `None` when no event is queued.
    pub fn try_recv(&self) -> Option<WatchEvent> {
        self.receiver.try_recv().ok()
    }

    /// Wait for one event, returning `None` on timeout.
    pub fn recv_timeout(&self, timeout: Duration) -> Option<WatchEvent> {
        match self.receiver.recv_timeout(timeout) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => None,
        }
    }

    /// Drain every queued event without blocking.
    pub fn drain(&self) -> Vec<WatchEvent> {
        let mut events = Vec::new();
        while let Some(event) = self.try_recv() {
            events.push(event);
        }
        events
    }
}

fn classify(kind: &EventKind) -> WatchKind {
    match kind {
        EventKind::Create(_) => WatchKind::Created,
        EventKind::Modify(ModifyKind::Name(_)) => WatchKind::Renamed,
        EventKind::Modify(_) => WatchKind::Modified,
        EventKind::Remove(_) => WatchKind::Removed,
        EventKind::Access(_) | EventKind::Any | EventKind::Other => WatchKind::Other,
    }
}

fn is_ignored(path: &Path, ignored: &[String]) -> bool {
    path.components().any(|component| {
        let name = component.as_os_str().to_string_lossy();
        ignored.iter().any(|ignored| ignored == name.as_ref())
    })
}

/// Whether `path` is the watched root or one of its direct children.
///
/// Some backends only offer recursive watches, so enforce the requested mode
/// here as well.
fn is_direct_child(root: &Path, path: &Path) -> bool {
    let path = canonicalize_allow_missing(path);
    path == root || path.parent() == Some(root)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use tempfile::TempDir;

    use super::*;

    fn wait_for<F>(watcher: &FileWatcher, mut predicate: F) -> Option<WatchEvent>
    where
        F: FnMut(&WatchEvent) -> bool,
    {
        for _ in 0..20 {
            let event = watcher.recv_timeout(Duration::from_millis(500))?;
            if predicate(&event) {
                return Some(event);
            }
        }
        None
    }

    #[test]
    fn reports_created_files() {
        let workspace = tempfile::tempdir().unwrap();
        let watcher = FileWatcher::new(workspace.path()).unwrap();
        let file = workspace.path().join("created.txt");
        fs::write(&file, "hello").unwrap();

        let event = wait_for(&watcher, |event| {
            event.paths.iter().any(|path| path.ends_with("created.txt"))
        })
        .expect("watcher did not report the new file");
        assert!(matches!(
            event.kind,
            WatchKind::Created | WatchKind::Modified
        ));
    }

    #[test]
    fn ignores_configured_directories() {
        let workspace = tempfile::tempdir().unwrap();
        fs::create_dir(workspace.path().join("target")).unwrap();
        let watcher = FileWatcher::new(workspace.path()).unwrap();
        fs::write(workspace.path().join("target").join("build.txt"), "x").unwrap();

        // The event may or may not arrive depending on the backend; if it does,
        // it must never mention the ignored directory.
        if let Some(event) = watcher.recv_timeout(Duration::from_millis(500)) {
            assert!(
                !event
                    .paths
                    .iter()
                    .any(|path| path.to_string_lossy().contains("target"))
            );
        }
    }

    #[test]
    fn non_recursive_watchers_only_see_the_root() {
        let workspace = tempfile::tempdir().unwrap();
        fs::create_dir(workspace.path().join("src")).unwrap();
        let watcher = FileWatcher::with_options(
            workspace.path(),
            WatchOptions {
                recursive: false,
                ..WatchOptions::default()
            },
        )
        .unwrap();
        fs::write(workspace.path().join("src").join("nested.txt"), "x").unwrap();

        // Some backends report the parent directory instead of the changed
        // file; the nested file itself must never be reported.
        let nested = fs::canonicalize(workspace.path().join("src").join("nested.txt")).unwrap();
        while let Some(event) = watcher.recv_timeout(Duration::from_millis(300)) {
            assert!(
                !event
                    .paths
                    .iter()
                    .any(|path| canonicalize_allow_missing(path) == nested),
                "non-recursive watcher reported {}",
                nested.display()
            );
        }
    }

    #[test]
    fn ignores_paths_by_component_name() {
        let ignored = vec!["target".to_string()];
        assert!(is_ignored(Path::new("/work/target/debug/app"), &ignored));
        assert!(!is_ignored(Path::new("/work/src/main.rs"), &ignored));
        assert!(!is_ignored(Path::new("/work/targeted/main.rs"), &ignored));
    }

    #[test]
    fn rejects_missing_roots() {
        let missing = TempDir::new().unwrap().path().join("missing");
        assert!(FileWatcher::new(missing).is_err());
    }
}
