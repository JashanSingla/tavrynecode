use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use tavryne_filesystem::{
    FileEntry, FileSystemError, FileTree, FileWatcher, SearchOptions, SearchResults, TreeOptions,
    WatchEvent, WatchOptions, WorkspaceFiles, display_relative, list_files, search_workspace,
};

use crate::state::QuickOpenEntry;

/// Cap on files indexed for quick open. Large monorepos remain usable because
/// the walk is bounded rather than exhaustive.
pub const QUICK_OPEN_LIMIT: usize = 50_000;

/// The open folder: explorer tree, workspace-confined file operations, search
/// and an optional filesystem watcher.
pub struct Workspace {
    root: PathBuf,
    tree: FileTree,
    files: WorkspaceFiles,
    watcher: Option<FileWatcher>,
    expanded: BTreeSet<PathBuf>,
    children: HashMap<PathBuf, Vec<FileEntry>>,
    quick_open: Option<Vec<QuickOpenEntry>>,
}

impl Workspace {
    pub fn open(
        root: impl AsRef<Path>,
        options: TreeOptions,
        watch: bool,
    ) -> Result<Self, FileSystemError> {
        let tree = FileTree::with_options(root.as_ref(), options)?;
        let root = tree.root().to_path_buf();
        let files = WorkspaceFiles::new(&root)?;
        let watcher = if watch {
            // Match the explorer's filters so ignored build trees are never
            // walked or watched during startup.
            match FileWatcher::with_options(&root, WatchOptions::from_tree(tree.options())) {
                Ok(watcher) => Some(watcher),
                Err(error) => {
                    log::warn!("could not watch {}: {error}", root.display());
                    None
                }
            }
        } else {
            None
        };

        let mut expanded = BTreeSet::new();
        expanded.insert(root.clone());

        Ok(Self {
            root,
            tree,
            files,
            watcher,
            expanded,
            children: HashMap::new(),
            quick_open: None,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn tree(&self) -> &FileTree {
        &self.tree
    }

    pub fn files(&self) -> &WorkspaceFiles {
        &self.files
    }

    pub fn options(&self) -> &TreeOptions {
        self.tree.options()
    }

    pub fn set_options(&mut self, options: TreeOptions) {
        self.tree.set_options(options);
        self.refresh();
    }

    /// Direct children of a directory, cached until [`Workspace::refresh`].
    pub fn children(
        &mut self,
        directory: impl AsRef<Path>,
    ) -> Result<&[FileEntry], FileSystemError> {
        let directory = directory.as_ref();
        if !self.children.contains_key(directory) {
            let entries = self.tree.children(directory)?;
            self.children.insert(directory.to_path_buf(), entries);
        }
        // A directory restored from a session or created after startup may not
        // have been part of the bounded startup walk. Watch it as soon as the
        // explorer actually shows it.
        if let Some(watcher) = self.watcher.as_mut() {
            watcher.watch_dir(directory);
        }
        Ok(self
            .children
            .get(directory)
            .map(Vec::as_slice)
            .unwrap_or(&[]))
    }

    pub fn cached_children(&self, directory: impl AsRef<Path>) -> Option<&[FileEntry]> {
        self.children.get(directory.as_ref()).map(Vec::as_slice)
    }

    /// Drop every cached directory listing and the quick-open index.
    pub fn refresh(&mut self) {
        self.children.clear();
        self.quick_open = None;
    }

    pub fn refresh_dir(&mut self, directory: impl AsRef<Path>) {
        self.children.remove(directory.as_ref());
        self.quick_open = None;
    }

    pub fn is_expanded(&self, directory: impl AsRef<Path>) -> bool {
        self.expanded.contains(directory.as_ref())
    }

    pub fn expand(&mut self, directory: impl AsRef<Path>) {
        let directory = directory.as_ref();
        self.expanded.insert(directory.to_path_buf());
        if let Some(watcher) = self.watcher.as_mut() {
            watcher.watch_dir(directory);
        }
    }

    pub fn collapse(&mut self, directory: impl AsRef<Path>) {
        self.expanded.remove(directory.as_ref());
    }

    /// Expand every ancestor of `path` so it is visible in the explorer.
    pub fn reveal(&mut self, path: impl AsRef<Path>) {
        let path = path.as_ref();
        let mut current = path.parent();
        while let Some(directory) = current {
            if !directory.starts_with(&self.root) {
                break;
            }
            self.expanded.insert(directory.to_path_buf());
            if directory == self.root {
                break;
            }
            current = directory.parent();
        }
    }

    /// Toggle a directory and return its new expanded state.
    pub fn toggle_expanded(&mut self, directory: impl AsRef<Path>) -> bool {
        let directory = directory.as_ref();
        if self.expanded.contains(directory) {
            self.expanded.remove(directory);
            false
        } else {
            self.expanded.insert(directory.to_path_buf());
            if let Some(watcher) = self.watcher.as_mut() {
                watcher.watch_dir(directory);
            }
            true
        }
    }

    pub fn expanded_dirs(&self) -> Vec<PathBuf> {
        self.expanded.iter().cloned().collect()
    }

    pub fn restore_expanded(&mut self, directories: impl IntoIterator<Item = PathBuf>) {
        self.expanded.clear();
        self.expanded.insert(self.root.clone());
        for directory in directories {
            if directory.starts_with(&self.root) {
                self.expanded.insert(directory);
            }
        }
        self.children.clear();
    }

    /// Build (or return) the quick-open index.
    pub fn quick_open(&mut self) -> Result<&[QuickOpenEntry], FileSystemError> {
        if self.quick_open.is_none() {
            let paths = list_files(&self.root, self.tree.options(), QUICK_OPEN_LIMIT)?;
            let entries = paths
                .into_iter()
                .map(|path| {
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());
                    let relative = display_relative(&self.root, &path);
                    QuickOpenEntry {
                        path,
                        relative,
                        name,
                    }
                })
                .collect();
            self.quick_open = Some(entries);
        }
        Ok(self.quick_open.as_deref().unwrap_or(&[]))
    }

    pub fn refresh_quick_open(&mut self) {
        self.quick_open = None;
    }

    pub fn search(&self, options: &SearchOptions) -> Result<SearchResults, FileSystemError> {
        search_workspace(&self.root, options)
    }

    pub fn poll_watch(&mut self) -> Vec<WatchEvent> {
        self.watcher
            .as_mut()
            .map(FileWatcher::drain)
            .unwrap_or_default()
    }

    pub fn has_watcher(&self) -> bool {
        self.watcher.is_some()
    }

    /// Validate that a path is inside this workspace.
    pub fn contains(&self, path: impl AsRef<Path>) -> bool {
        self.tree.contains(path)
    }

    /// Canonicalize an existing workspace path.
    pub fn resolve_existing(&self, path: impl AsRef<Path>) -> Result<PathBuf, FileSystemError> {
        self.files.resolve_existing(path)
    }

    /// Create a file inside the workspace and return its canonical path.
    pub fn create_file(&self, path: impl AsRef<Path>) -> Result<PathBuf, FileSystemError> {
        self.files.create_file(path)
    }

    /// Create a directory inside the workspace.
    pub fn create_directory(&self, path: impl AsRef<Path>) -> Result<PathBuf, FileSystemError> {
        self.files.create_directory(path)
    }

    /// Rename a path inside the workspace.
    pub fn rename(
        &self,
        from: impl AsRef<Path>,
        to: impl AsRef<Path>,
    ) -> Result<PathBuf, FileSystemError> {
        self.files.rename(from, to)
    }

    /// Delete a file or empty directory inside the workspace.
    pub fn delete(&self, path: impl AsRef<Path>) -> Result<(), FileSystemError> {
        self.files.delete(path)
    }

    /// The workspace root, canonicalized.
    pub fn canonical_root(&self) -> PathBuf {
        fs::canonicalize(&self.root).unwrap_or_else(|_| self.root.clone())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tavryne_filesystem::TreeOptions;

    use super::*;

    fn project() -> tempfile::TempDir {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir(directory.path().join("src")).unwrap();
        fs::write(directory.path().join("README.md"), "hello\n").unwrap();
        fs::write(
            directory.path().join("src").join("main.rs"),
            "fn main() {}\n",
        )
        .unwrap();
        fs::write(directory.path().join(".hidden"), "secret\n").unwrap();
        directory
    }

    #[test]
    fn opens_and_lists_directories_lazily() {
        let project = project();
        let mut workspace = Workspace::open(project.path(), TreeOptions::default(), false).unwrap();
        let root = workspace.root().to_path_buf();
        let children = workspace.children(&root).unwrap();
        let names: Vec<&str> = children.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["src", "README.md"]);
        assert!(workspace.cached_children(&root).is_some());
    }

    #[test]
    fn reveal_expands_every_ancestor_of_a_file() {
        let project = project();
        let mut workspace = Workspace::open(project.path(), TreeOptions::default(), false).unwrap();
        let file = workspace.root().join("src").join("main.rs");
        workspace.reveal(&file);
        assert!(workspace.is_expanded(workspace.root().join("src")));
        assert!(workspace.is_expanded(workspace.root()));
    }

    #[test]
    fn toggles_expanded_directories() {
        let project = project();
        let mut workspace = Workspace::open(project.path(), TreeOptions::default(), false).unwrap();
        let src = workspace.root().join("src");
        assert!(!workspace.is_expanded(&src));
        assert!(workspace.toggle_expanded(&src));
        assert!(workspace.is_expanded(&src));
        assert!(!workspace.toggle_expanded(&src));
    }

    #[test]
    fn quick_open_hides_ignored_and_hidden_files() {
        let project = project();
        let mut workspace = Workspace::open(project.path(), TreeOptions::default(), false).unwrap();
        let entries = workspace.quick_open().unwrap();
        let names: Vec<&str> = entries
            .iter()
            .map(|entry| entry.relative.as_str())
            .collect();
        assert_eq!(names, vec!["README.md", "src/main.rs"]);
        assert!(entries.iter().all(|entry| !entry.name.starts_with('.')));
    }

    #[test]
    fn refresh_drops_cached_children_and_quick_open() {
        let project = project();
        let mut workspace = Workspace::open(project.path(), TreeOptions::default(), false).unwrap();
        let root = workspace.root().to_path_buf();
        workspace.children(&root).unwrap();
        workspace.quick_open().unwrap();
        fs::write(project.path().join("new.txt"), "new\n").unwrap();
        workspace.refresh();
        assert!(workspace.cached_children(&root).is_none());
        let entries = workspace.quick_open().unwrap();
        assert!(entries.iter().any(|entry| entry.name == "new.txt"));
    }

    #[test]
    fn workspace_search_and_path_confinement_work() {
        let project = project();
        let workspace = Workspace::open(project.path(), TreeOptions::default(), false).unwrap();
        let results = workspace.search(&SearchOptions::new("main")).unwrap();
        assert_eq!(results.len(), 1);
        assert!(workspace.contains(workspace.root().join("README.md")));
        assert!(!workspace.contains(project.path().join("../outside")));
    }

    #[test]
    fn restores_only_directories_inside_the_root() {
        let project = project();
        let mut workspace = Workspace::open(project.path(), TreeOptions::default(), false).unwrap();
        let src = workspace.root().join("src");
        workspace.restore_expanded([src.clone(), PathBuf::from("/tmp/elsewhere")]);
        assert!(workspace.is_expanded(&src));
        assert!(workspace.is_expanded(workspace.root()));
        assert!(!workspace.is_expanded("/tmp/elsewhere"));
    }
}
