use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError};
use ignore::Match;
use ignore::WalkBuilder;
use ignore::overrides::{Override, OverrideBuilder};
use notify::event::ModifyKind;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::error::{FileSystemError, Result};
use crate::path::canonicalize_allow_missing;
use crate::tree::TreeOptions;

/// Upper bound on the number of directories watched recursively.
///
/// Every watched directory is an inotify watch on Linux and a file descriptor
/// on some other platforms. Walking and watching an entire build tree can take
/// long enough for the desktop to mark the window as "not responding", so the
/// watcher stops after this many directories and leaves the rest to manual
/// refreshes.
const MAX_WATCH_DIRS: usize = 2_048;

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

/// Controls which paths a watcher reports and watches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchOptions {
    pub recursive: bool,
    pub ignored_dirs: Vec<String>,
    /// Watch dotfiles and dot-directories (except the built-in ignores).
    pub show_hidden: bool,
    /// Honour `.gitignore`, `.ignore` and global git excludes while walking.
    pub respect_gitignore: bool,
    /// Additional glob patterns to leave unwatched.
    pub excludes: Vec<String>,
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
            show_hidden: false,
            respect_gitignore: true,
            excludes: Vec::new(),
        }
    }
}

impl WatchOptions {
    /// Follow the explorer's ignore and visibility rules.
    ///
    /// The watcher must see exactly the directories the tree can show. Walking
    /// ignored build trees such as `target/` used to register thousands of
    /// watches during startup, which made desktops report the window as "not
    /// responding" before the first frame.
    pub fn from_tree(options: &TreeOptions) -> Self {
        Self {
            show_hidden: options.show_hidden,
            respect_gitignore: options.respect_gitignore,
            excludes: options.excludes.clone(),
            ..Self::default()
        }
    }
}

/// A background filesystem watcher.
///
/// The watcher owns a `notify` handle and a channel. Dropping it stops
/// notifications. The application polls [`FileWatcher::drain`] once per frame,
/// so no background thread ever touches UI state.
///
/// Recursive watching is implemented as one non-recursive watch per directory
/// instead of a single backend-recursive watch. That lets ignored trees stay
/// completely unwatched, and [`MAX_WATCH_DIRS`] bounds the startup cost.
pub struct FileWatcher {
    watcher: RecommendedWatcher,
    receiver: Receiver<WatchEvent>,
    root: PathBuf,
    ignored_dirs: Vec<String>,
    excludes: Override,
    show_hidden: bool,
    respect_gitignore: bool,
    recursive: bool,
    watched: HashSet<PathBuf>,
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

        let excludes = build_overrides(&root, &options.excludes)?;
        let (sender, receiver) = crossbeam_channel::unbounded();
        let ignored = options.ignored_dirs.clone();
        let recursive = options.recursive;
        let watched_root = root.clone();
        let watcher = notify::recommended_watcher(
            move |result: std::result::Result<notify::Event, notify::Error>| match result {
                Ok(event) => {
                    let paths: Vec<PathBuf> = event
                        .paths
                        .into_iter()
                        .filter(|path| !is_ignored_below(&watched_root, path, &ignored))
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

        let mut watcher = Self {
            watcher,
            receiver,
            root: root.clone(),
            ignored_dirs: options.ignored_dirs,
            excludes,
            show_hidden: options.show_hidden,
            respect_gitignore: options.respect_gitignore,
            recursive: options.recursive,
            watched: HashSet::new(),
        };
        watcher.watch_tree(&root)?;
        Ok(watcher)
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
    ///
    /// Directories created after the watcher started are registered here so
    /// files written into them are reported. Without this, a `git checkout` or
    /// a newly created folder would only be visible after a manual refresh.
    pub fn drain(&mut self) -> Vec<WatchEvent> {
        let mut events = Vec::new();
        while let Some(event) = self.try_recv() {
            if self.recursive && matches!(event.kind, WatchKind::Created | WatchKind::Renamed) {
                for path in &event.paths {
                    if path.is_dir() && self.contains(path) {
                        if let Err(error) = self.watch_tree(path) {
                            log::debug!("could not watch {}: {error}", path.display());
                        }
                    }
                }
            }
            events.push(event);
        }
        events
    }

    /// Watch one directory, if it is visible and inside the workspace.
    ///
    /// Used by the explorer when the user expands a directory that was created
    /// after startup or fell outside the [`MAX_WATCH_DIRS`] budget.
    pub fn watch_dir(&mut self, directory: impl AsRef<Path>) -> bool {
        self.watch_one(directory.as_ref())
    }

    fn contains(&self, path: &Path) -> bool {
        path.starts_with(&self.root)
    }

    fn watch_one(&mut self, directory: &Path) -> bool {
        let directory = canonicalize_allow_missing(directory);
        // A symlink inside the workspace can point anywhere; never let it pull
        // watches outside the root.
        if !self.contains(&directory) {
            return false;
        }
        if self.watched.contains(&directory) {
            return true;
        }
        if self.watched.len() >= MAX_WATCH_DIRS {
            return false;
        }
        if !directory.is_dir() || !self.is_watchable(&directory) {
            return false;
        }
        match self.watcher.watch(&directory, RecursiveMode::NonRecursive) {
            Ok(()) => {
                self.watched.insert(directory);
                true
            }
            Err(error) => {
                log::debug!("could not watch {}: {error}", directory.display());
                false
            }
        }
    }

    /// Watch `directory` and, in recursive mode, its visible descendants.
    fn watch_tree(&mut self, directory: &Path) -> Result<()> {
        let directory = canonicalize_allow_missing(directory);
        if !self.watch_one(&directory) {
            if directory == self.root {
                return Err(FileSystemError::Watch(format!(
                    "could not watch {}",
                    directory.display()
                )));
            }
            return Ok(());
        }
        if !self.recursive || self.watched.len() >= MAX_WATCH_DIRS {
            return Ok(());
        }

        let walk_root = directory.clone();
        let root = self.root.clone();
        let ignored = self.ignored_dirs.clone();
        let excludes = self.excludes.clone();
        let show_hidden = self.show_hidden;
        let respect_gitignore = self.respect_gitignore;
        let mut builder = WalkBuilder::new(&walk_root);
        builder
            .hidden(!show_hidden)
            .git_ignore(respect_gitignore)
            .git_global(respect_gitignore)
            .git_exclude(respect_gitignore)
            .parents(respect_gitignore)
            .require_git(false)
            .follow_links(false)
            .filter_entry(move |entry| {
                let path = entry.path();
                if path == walk_root {
                    return true;
                }
                if !entry.file_type().is_some_and(|kind| kind.is_dir()) {
                    return true;
                }
                is_watchable(path, &root, &ignored, &excludes, show_hidden)
            });

        for result in builder.build() {
            let entry = match result {
                Ok(entry) => entry,
                Err(error) => {
                    log::debug!("watcher walk skipped an entry: {error}");
                    continue;
                }
            };
            if !entry.file_type().is_some_and(|kind| kind.is_dir()) {
                continue;
            }
            if self.watched.len() >= MAX_WATCH_DIRS {
                log::debug!(
                    "watcher stopped after {MAX_WATCH_DIRS} directories; deeper changes need a refresh"
                );
                break;
            }
            self.watch_one(entry.path());
        }
        Ok(())
    }

    fn is_watchable(&self, path: &Path) -> bool {
        is_watchable(
            path,
            &self.root,
            &self.ignored_dirs,
            &self.excludes,
            self.show_hidden,
        )
    }
}

fn build_overrides(root: &Path, excludes: &[String]) -> Result<Override> {
    if excludes.is_empty() {
        return Ok(Override::empty());
    }
    let mut builder = OverrideBuilder::new(root);
    for pattern in excludes {
        builder
            .add(&format!("!{pattern}"))
            .map_err(|error| FileSystemError::Watch(error.to_string()))?;
    }
    builder
        .build()
        .map_err(|error| FileSystemError::Watch(error.to_string()))
}

/// Whether a directory should receive a watch.
///
/// The workspace root is always watched, even when it lives under a hidden
/// path such as `~/.config`.
fn is_watchable(
    path: &Path,
    root: &Path,
    ignored: &[String],
    excludes: &Override,
    show_hidden: bool,
) -> bool {
    if path == root {
        return true;
    }
    if is_ignored_below(root, path, ignored) {
        return false;
    }
    if !show_hidden && has_hidden_component(root, path) {
        return false;
    }
    !matches!(excludes.matched(path, true), Match::Ignore(_))
}

fn has_hidden_component(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .any(|component| component.as_os_str().to_string_lossy().starts_with('.'))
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

/// Ignore rules apply to names inside the workspace, not to the workspace path
/// itself. A project opened from `~/target/my-app` must still report changes.
fn is_ignored_below(root: &Path, path: &Path, ignored: &[String]) -> bool {
    is_ignored(path.strip_prefix(root).unwrap_or(path), ignored)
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
    fn follows_the_tree_visibility_rules() {
        let tree = TreeOptions {
            show_hidden: true,
            respect_gitignore: false,
            excludes: vec!["build".to_string()],
        };
        let options = WatchOptions::from_tree(&tree);
        assert!(options.recursive);
        assert!(options.show_hidden);
        assert!(!options.respect_gitignore);
        assert_eq!(options.excludes, vec!["build".to_string()]);
        assert!(options.ignored_dirs.iter().any(|dir| dir == "target"));
    }

    #[test]
    fn watches_directories_created_after_start() {
        let workspace = tempfile::tempdir().unwrap();
        let mut watcher = FileWatcher::new(workspace.path()).unwrap();
        let nested = workspace.path().join("fresh");
        fs::create_dir(&nested).unwrap();

        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut created = false;
        while !created && std::time::Instant::now() < deadline {
            created = watcher
                .drain()
                .iter()
                .any(|event| event.paths.iter().any(|path| path.ends_with("fresh")));
            if !created {
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        assert!(created, "watcher did not report the new directory");

        fs::write(nested.join("inside.txt"), "x").unwrap();
        let event = wait_for(&watcher, |event| {
            event.paths.iter().any(|path| path.ends_with("inside.txt"))
        });
        assert!(event.is_some(), "new directory was not watched");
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
        assert!(!is_ignored_below(
            Path::new("/work/target/app"),
            Path::new("/work/target/app/src/main.rs"),
            &ignored
        ));
        assert!(is_ignored_below(
            Path::new("/work/app"),
            Path::new("/work/app/target/debug/main.rs"),
            &ignored
        ));
    }

    #[test]
    fn watches_roots_named_like_ignored_directories() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("target");
        fs::create_dir(&root).unwrap();
        let watcher = FileWatcher::new(&root).unwrap();
        fs::write(root.join("inside.txt"), "x").unwrap();

        let event = wait_for(&watcher, |event| {
            event.paths.iter().any(|path| path.ends_with("inside.txt"))
        });
        assert!(event.is_some(), "root named `target` was not watched");
    }

    #[test]
    fn rejects_missing_roots() {
        let missing = TempDir::new().unwrap().path().join("missing");
        assert!(FileWatcher::new(missing).is_err());
    }
}
