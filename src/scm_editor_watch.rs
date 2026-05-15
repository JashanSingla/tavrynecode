use gpui_kit::component::notify::{self, Event, EventKind, RecursiveMode, Watcher as _};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, RwLock,
};

type WatchTargets = (Vec<PathBuf>, Vec<PathBuf>);

pub(super) struct Watch {
    watcher: notify::RecommendedWatcher,
    watched: HashMap<PathBuf, RecursiveMode>,
    targets: Arc<RwLock<WatchTargets>>,
    needs_rewatch: Arc<AtomicBool>,
}

impl Watch {
    pub(super) fn new() -> notify::Result<(Self, futures::channel::mpsc::Receiver<()>)> {
        let targets = Arc::new(RwLock::new((Vec::new(), Vec::new())));
        let event_targets = Arc::clone(&targets);
        let needs_rewatch = Arc::new(AtomicBool::new(false));
        let event_rewatch = Arc::clone(&needs_rewatch);
        let (mut tx, rx) = futures::channel::mpsc::channel(1);
        let watcher = notify::RecommendedWatcher::new(
            move |result: notify::Result<Event>| {
                let relevant = match result {
                    Ok(event) => {
                        if event.need_rescan() || refs_dir_changed(&event, &event_targets) {
                            event_rewatch.store(true, Ordering::Relaxed);
                        }
                        event_relevant(&event, &event_targets)
                    }
                    Err(_) => {
                        event_rewatch.store(true, Ordering::Relaxed);
                        true
                    }
                };
                if relevant {
                    let _ = tx.try_send(());
                }
            },
            notify::Config::default().with_follow_symlinks(false),
        )?;

        Ok((
            Self {
                watcher,
                watched: HashMap::new(),
                targets,
                needs_rewatch,
            },
            rx,
        ))
    }

    pub(super) fn set_paths(&mut self, files: &[PathBuf], git_dirs: &[PathBuf]) -> bool {
        let files: Vec<_> = files.iter().map(|path| normalize_path(path)).collect();
        let git_dirs: Vec<_> = git_dirs.iter().map(|path| normalize_path(path)).collect();
        if let Ok(mut targets) = self.targets.write() {
            targets.0.clear();
            targets.0.extend(files.iter().cloned());
            targets.1.clear();
            targets.1.extend(git_dirs.iter().cloned());
        }

        if self.needs_rewatch.swap(false, Ordering::Relaxed) {
            for path in self.watched.keys().cloned().collect::<Vec<_>>() {
                if self.watcher.unwatch(&path).is_ok() || !path.is_dir() {
                    self.watched.remove(&path);
                }
            }
        }

        let mut desired = Vec::new();
        for file in &files {
            if let Some(parent) = file.parent() {
                add_watch(&mut desired, parent, RecursiveMode::NonRecursive);
            }
        }
        for git_dir in &git_dirs {
            add_watch(&mut desired, git_dir, RecursiveMode::NonRecursive);
            add_watch(
                &mut desired,
                &git_dir.join("refs"),
                RecursiveMode::Recursive,
            );
        }
        desired.retain(|(path, _)| path.is_dir());

        let old: Vec<_> = self
            .watched
            .iter()
            .map(|(path, mode)| (path.clone(), *mode))
            .collect();
        for (path, mode) in old {
            if desired
                .iter()
                .any(|(next, next_mode)| same_path(next, &path) && *next_mode == mode)
            {
                continue;
            }
            if self.watcher.unwatch(&path).is_ok() || !path.is_dir() {
                self.watched.remove(&path);
            }
        }

        let mut degraded = false;
        for (path, mode) in desired {
            if self
                .watched
                .iter()
                .any(|(old, old_mode)| same_path(old, &path) && *old_mode == mode)
                || self.watched.keys().any(|old| same_path(old, &path))
            {
                continue;
            }
            if self.watcher.watch(&path, mode).is_ok() {
                self.watched.insert(path, mode);
            } else {
                degraded = true;
            }
        }
        degraded
    }
}

fn refs_dir_changed(event: &Event, targets: &RwLock<WatchTargets>) -> bool {
    if !matches!(
        event.kind,
        EventKind::Any | EventKind::Create(_) | EventKind::Remove(_)
    ) {
        return false;
    }
    let Ok(targets) = targets.read() else {
        return false;
    };
    event.paths.iter().any(|path| {
        targets
            .1
            .iter()
            .any(|git_dir| same_path(path, &git_dir.join("refs")))
    })
}

fn add_watch(watches: &mut Vec<(PathBuf, RecursiveMode)>, path: &Path, mode: RecursiveMode) {
    if let Some((_, existing)) = watches.iter_mut().find(|(old, _)| same_path(old, path)) {
        if mode == RecursiveMode::Recursive {
            *existing = mode;
        }
    } else {
        watches.push((path.to_path_buf(), mode));
    }
}

fn event_relevant(event: &Event, targets: &RwLock<WatchTargets>) -> bool {
    if event.need_rescan() {
        return true;
    }
    if !matches!(
        event.kind,
        EventKind::Any | EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    ) {
        return false;
    }
    let Ok(targets) = targets.read() else {
        return true;
    };
    event.paths.iter().any(|path| {
        targets.0.iter().any(|file| same_path(file, path))
            || targets
                .1
                .iter()
                .any(|git_dir| git_metadata_path(path, git_dir))
    })
}

fn git_metadata_path(path: &Path, git_dir: &Path) -> bool {
    let Some(relative) = relative_path(path, git_dir) else {
        return false;
    };
    let mut parts = relative.components();
    let Some(first) = parts.next() else {
        return false;
    };
    let first = first.as_os_str();
    if path_name_eq(first, "refs")
        || path_name_eq(first, "rebase-apply")
        || path_name_eq(first, "rebase-merge")
    {
        return true;
    }
    if parts.next().is_some() {
        return false;
    }
    [
        "index",
        "HEAD",
        "packed-refs",
        "MERGE_HEAD",
        "MERGE_MSG",
        "MERGE_MODE",
        "MERGE_RR",
        "ORIG_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "REBASE_HEAD",
        "AUTO_MERGE",
    ]
    .iter()
    .any(|name| path_name_eq(first, name))
}

pub(super) fn normalize_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    let path_buf = {
        let raw = path.as_os_str().to_string_lossy();
        if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            PathBuf::from(format!(r"\\{rest}"))
        } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
            PathBuf::from(rest)
        } else {
            path.to_path_buf()
        }
    };
    #[cfg(not(windows))]
    let path_buf = path.to_path_buf();

    let mut clean = PathBuf::new();
    for part in path_buf.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(clean.components().next_back(), Some(Component::Normal(_))) {
                    clean.pop();
                } else if !clean.has_root() {
                    clean.push(part.as_os_str());
                }
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                clean.push(part.as_os_str());
            }
        }
    }
    clean
}

pub(super) fn relative_path(path: &Path, root: &Path) -> Option<PathBuf> {
    let path = normalize_path(path);
    let root = normalize_path(root);
    let path_parts: Vec<_> = path.components().collect();
    let root_parts: Vec<_> = root.components().collect();
    if root_parts.len() > path_parts.len()
        || !root_parts
            .iter()
            .zip(&path_parts)
            .all(|(a, b)| component_eq(a.as_os_str(), b.as_os_str()))
    {
        return None;
    }
    let mut suffix = PathBuf::new();
    for part in &path_parts[root_parts.len()..] {
        suffix.push(part.as_os_str());
    }
    Some(suffix)
}

fn same_path(left: &Path, right: &Path) -> bool {
    relative_path(left, right).is_some_and(|suffix| suffix.as_os_str().is_empty())
}

fn component_eq(left: &std::ffi::OsStr, right: &std::ffi::OsStr) -> bool {
    #[cfg(windows)]
    {
        left.to_string_lossy().to_lowercase() == right.to_string_lossy().to_lowercase()
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

fn path_name_eq(value: &std::ffi::OsStr, name: &str) -> bool {
    component_eq(value, std::ffi::OsStr::new(name))
}

#[cfg(test)]
mod tests {
    use super::notify::event::{AccessKind, CreateKind, DataChange, ModifyKind};
    use super::*;

    #[test]
    fn classifies_open_files_and_git_metadata_only() {
        let root = PathBuf::from("/repo/.git");
        let file = PathBuf::from("/repo/src/main.rs");
        let targets = RwLock::new((vec![file.clone()], vec![root.clone()]));
        let event = |path: &Path, kind| Event {
            kind,
            paths: vec![path.to_path_buf()],
            attrs: Default::default(),
        };

        assert!(event_relevant(
            &event(&file, EventKind::Modify(ModifyKind::Data(DataChange::Any))),
            &targets
        ));
        assert!(event_relevant(
            &event(
                &root.join("refs/heads/main"),
                EventKind::Create(CreateKind::File)
            ),
            &targets
        ));
        assert!(!event_relevant(
            &event(&file, EventKind::Access(AccessKind::Read)),
            &targets
        ));
        assert!(!event_relevant(
            &event(
                &root.join("config.lock"),
                EventKind::Create(CreateKind::File)
            ),
            &targets
        ));
        assert!(event_relevant(
            &event(
                &root.join("packed-refs"),
                EventKind::Modify(ModifyKind::Data(DataChange::Any))
            ),
            &targets
        ));
        let linked = PathBuf::from("/repo/worktrees/feat/../../.git");
        let linked_targets = RwLock::new((vec![file], vec![normalize_path(&linked)]));
        assert!(event_relevant(
            &event(
                &PathBuf::from("/repo/.git/refs/heads/feat"),
                EventKind::Create(CreateKind::File)
            ),
            &linked_targets
        ));
        assert!(refs_dir_changed(
            &event(&root.join("refs"), EventKind::Create(CreateKind::Folder)),
            &targets
        ));
    }

    #[cfg(windows)]
    #[test]
    fn normalizes_windows_verbatim_and_parent_paths() {
        assert_eq!(
            relative_path(
                Path::new(r"\\?\d:\APP\Tavryne Code\src\main.rs"),
                Path::new("D:/APP/Tavryne Code/work/../")
            ),
            Some(PathBuf::from(r"src\main.rs"))
        );
    }
}
