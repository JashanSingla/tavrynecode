//! One non-recursive watch per workspace root or expanded folder. Watching a
//! whole checkout would index build trees and exhaust inotify limits on Linux.
use futures::channel::mpsc;
use gpui_kit::component::notify::{
    self, event::ModifyKind, Event, EventKind, RecursiveMode, Watcher as _,
};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub(super) fn targets(
    roots: Vec<PathBuf>,
    visible: &HashSet<String>,
    expanded: &HashSet<String>,
    loading: &HashSet<String>,
) -> HashSet<PathBuf> {
    roots
        .into_iter()
        .chain(
            expanded
                .intersection(visible)
                .filter(|id| !loading.contains(*id))
                .map(PathBuf::from),
        )
        .collect()
}

#[derive(Default)]
struct Pending {
    paths: HashSet<PathBuf>,
    rescan: bool,
}

impl Pending {
    fn record(&mut self, result: notify::Result<Event>) -> bool {
        if let Ok(event) = result {
            if !event.need_rescan() {
                if !matches!(
                    event.kind,
                    EventKind::Create(_)
                        | EventKind::Remove(_)
                        | EventKind::Modify(ModifyKind::Name(_) | ModifyKind::Any)
                        | EventKind::Any
                ) {
                    // Reads and in-place writes don't change a directory listing.
                    return false;
                }
                if !event.paths.is_empty() && self.paths.len() + event.paths.len() <= 1024 {
                    self.paths.extend(event.paths);
                    return true;
                }
            }
        }
        // Backend overflow/errors or a burst of changes (e.g. a checkout):
        // reconcile the visible tree once, without an unbounded event queue.
        self.rescan = true;
        true
    }
}

pub(super) struct Watch {
    native: Option<notify::RecommendedWatcher>,
    active: HashSet<PathBuf>,
    pending: Arc<Mutex<Pending>>,
    pub(super) needs_poll: bool,
}

impl Watch {
    pub(super) fn new(mut wake: mpsc::Sender<()>, poll_only: bool) -> Self {
        let pending = Arc::new(Mutex::new(Pending::default()));
        let events = Arc::clone(&pending);
        let native = if poll_only {
            None
        } else {
            notify::RecommendedWatcher::new(
                move |event| {
                    if events.lock().unwrap().record(event) {
                        // Only the wakeup coalesces. Both sides of a move and
                        // events arriving during a read stay in Pending.
                        let _ = wake.try_send(());
                    }
                },
                notify::Config::default().with_follow_symlinks(false),
            )
            .ok()
        };
        Self {
            native,
            active: HashSet::new(),
            pending,
            needs_poll: false,
        }
    }

    /// Run on the background executor, including registration and removal.
    /// Register before reading a newly opened folder to cover the gap between
    /// its initial lazy load and the start of filesystem notifications.
    pub(super) fn changed_dirs(&mut self, targets: &HashSet<PathBuf>) -> Vec<PathBuf> {
        let pending = std::mem::take(&mut *self.pending.lock().unwrap());
        let mut dirty = HashSet::new();
        if let Some(native) = &mut self.native {
            self.active.retain(|dir| {
                // A watch follows the old inode if the directory is replaced.
                if !targets.contains(dir)
                    || pending.rescan
                    || dir.ancestors().any(|p| pending.paths.contains(p))
                {
                    let _ = native.unwatch(dir);
                    return false;
                }
                true
            });
            for path in &pending.paths {
                if let Some(parent) = path.parent().filter(|p| targets.contains(*p)) {
                    dirty.insert(parent.to_owned());
                } else if !targets.contains(path) {
                    // Backends can report canonical or case-normalized names.
                    dirty.extend(targets.iter().cloned());
                    break;
                }
            }
        }
        for dir in targets {
            if !self.active.contains(dir) {
                if let Some(native) = &mut self.native {
                    if dir.is_dir() && native.watch(dir, RecursiveMode::NonRecursive).is_ok() {
                        self.active.insert(dir.clone());
                    }
                }
                dirty.insert(dir.clone());
            }
        }
        // Missing roots, WSL and failed registrations get a slow retry. A
        // healthy native watcher never wakes periodically.
        self.needs_poll = self.active.len() != targets.len();
        let mut dirs: Vec<_> = dirty.into_iter().collect();
        dirs.sort_by_key(|p| p.components().count());
        dirs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, DataChange, Flag, RenameMode};

    #[test]
    fn watches_roots_and_visible_expansions_not_cached_or_loading_subtrees() {
        let roots = vec![PathBuf::from("a"), PathBuf::from("b")];
        let visible = HashSet::from(["a/src".into(), "b/tests".into(), "b/assets".into()]);
        let expanded = HashSet::from(["a/src".into(), "b/tests".into(), "b/hidden/sub".into()]);
        let loading = HashSet::from(["b/tests".into()]);
        assert_eq!(
            targets(roots, &visible, &expanded, &loading),
            HashSet::from(["a".into(), "b".into(), "a/src".into()])
        );
    }

    #[test]
    fn coalesces_both_sides_of_moves_without_triggering_on_reads_or_writes() {
        let mut pending = Pending::default();
        for kind in [
            EventKind::Access(AccessKind::Read),
            EventKind::Modify(ModifyKind::Data(DataChange::Content)),
        ] {
            assert!(!pending.record(Ok(Event::new(kind).add_path("a/f".into()))));
        }
        let moved = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
            .add_path("a/f".into())
            .add_path("b/f".into());
        assert!(pending.record(Ok(moved.clone())));
        assert!(pending.record(Ok(moved)));
        assert_eq!(pending.paths, HashSet::from(["a/f".into(), "b/f".into()]));
        assert!(!pending.rescan);
        assert!(pending.record(Ok(Event::new(EventKind::Other).set_flag(Flag::Rescan))));
        assert!(pending.rescan);
    }

    #[test]
    fn missing_native_backend_rechecks_visible_directories_only() {
        let (tx, _rx) = mpsc::channel(1);
        let mut watch = Watch::new(tx, true);
        let dirs = HashSet::from([PathBuf::from("workspace")]);
        assert_eq!(watch.changed_dirs(&dirs), vec![PathBuf::from("workspace")]);
        assert!(watch.needs_poll);
        assert_eq!(watch.changed_dirs(&dirs), vec![PathBuf::from("workspace")]);
        assert!(watch.changed_dirs(&HashSet::new()).is_empty());
        assert!(!watch.needs_poll);
    }

    #[test]
    fn shallow_updates_preserve_loaded_children_and_detect_file_to_folder_replacement() {
        use crate::files::{contains_node, nodes_from_remote, update_listing};
        let root = PathBuf::from("project");
        let src = root.join("src");
        let path = root.join("item");
        let listing =
            |is_dir| nodes_from_remote(&root, vec![("src".into(), true), ("item".into(), is_dir)]);
        let mut tree = listing(false);
        assert!(update_listing(
            &mut tree,
            Some(&root),
            &src,
            nodes_from_remote(&src, vec![("kept.rs".into(), false)]),
        ));
        assert!(!update_listing(
            &mut tree,
            Some(&root),
            &root,
            listing(false)
        ));
        assert!(update_listing(&mut tree, Some(&root), &root, listing(true)));
        assert!(update_listing(&mut tree, Some(&root), &path, Vec::new()));
        assert!(!update_listing(&mut tree, Some(&root), &path, Vec::new()));
        assert!(contains_node(&tree, &src.join("kept.rs").to_string_lossy()));
        assert!(update_listing(
            &mut tree,
            Some(&root),
            &root,
            listing(false)
        ));
        assert!(!update_listing(&mut tree, Some(&root), &path, Vec::new()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_native_changes_update_lazy_tree_without_a_full_refresh() {
        use crate::files;
        use std::fs;
        use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("flux-explorer-{}-{stamp}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let _fixture = Fixture(root.clone());
        let src = root.join("src");
        fs::create_dir(&src).unwrap();
        let mut tree = files::scan_dir(&root);
        let (tx, mut rx) = mpsc::channel(1);
        let mut watch = Watch::new(tx, false);
        let dirs = HashSet::from([root.clone(), src.clone()]);
        let apply = |tree: &mut Vec<files::Node>, path: &PathBuf| {
            files::update_listing(tree, Some(&root), path, files::scan_dir(path))
        };
        for dir in watch.changed_dirs(&dirs) {
            apply(&mut tree, &dir);
        }
        assert!(!watch.needs_poll);
        assert!(watch.changed_dirs(&dirs).is_empty());
        let nested = src.join("new.rs");
        let moved = root.join("renamed.rs");
        let mut wait_for = |tree: &mut Vec<files::Node>, expected: &[(&PathBuf, bool)]| {
            let until = Instant::now() + Duration::from_secs(3);
            while expected
                .iter()
                .any(|(p, exists)| files::contains_node(tree, &p.to_string_lossy()) != *exists)
            {
                assert!(
                    Instant::now() < until,
                    "missing native change: {expected:?}"
                );
                if rx.try_recv().is_ok() {
                    for dir in watch.changed_dirs(&dirs) {
                        apply(tree, &dir);
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        };
        fs::write(&nested, b"new").unwrap();
        wait_for(&mut tree, &[(&nested, true)]);
        fs::rename(&nested, &moved).unwrap();
        wait_for(&mut tree, &[(&nested, false), (&moved, true)]);
        fs::remove_file(&moved).unwrap();
        wait_for(&mut tree, &[(&moved, false)]);

        // The collapsed folder keeps its lazy cache but no OS watch. On
        // reopening, the post-registration listing must replace that cache.
        watch.changed_dirs(&HashSet::from([root.clone()]));
        assert!(!watch.active.contains(&src));
        fs::write(&nested, b"again").unwrap();
        for dir in watch.changed_dirs(&dirs) {
            apply(&mut tree, &dir);
        }
        assert!(files::contains_node(&tree, &nested.to_string_lossy()));
    }
}
