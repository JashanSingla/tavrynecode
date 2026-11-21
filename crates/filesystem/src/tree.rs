use std::fs;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;
use ignore::overrides::OverrideBuilder;

use crate::error::{FileSystemError, Result};
use crate::path::{display_relative, ensure_within};

/// The kind of entry shown in the file tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Directory,
    Symlink,
}

/// One child of a directory in the workspace tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub kind: EntryKind,
}

impl FileEntry {
    pub fn is_dir(&self) -> bool {
        self.kind == EntryKind::Directory
    }

    pub fn is_file(&self) -> bool {
        self.kind == EntryKind::File
    }

    pub fn extension(&self) -> Option<&str> {
        self.path
            .extension()
            .and_then(|extension| extension.to_str())
    }

    pub fn relative_path(&self, root: &Path) -> String {
        display_relative(root, &self.path)
    }
}

/// Controls which entries appear in the explorer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeOptions {
    pub show_hidden: bool,
    pub respect_gitignore: bool,
    pub excludes: Vec<String>,
}

impl Default for TreeOptions {
    fn default() -> Self {
        Self {
            show_hidden: false,
            respect_gitignore: true,
            excludes: Vec::new(),
        }
    }
}

/// A lazily expanded workspace file tree.
///
/// Only the children of directories the user actually opens are read, so a
/// large repository does not delay startup. Git-ignore rules and configured
/// excludes are honoured by the same walker used for workspace search.
#[derive(Debug, Clone)]
pub struct FileTree {
    root: PathBuf,
    options: TreeOptions,
}

impl FileTree {
    pub fn new(root: impl AsRef<Path>) -> Result<Self> {
        Self::with_options(root, TreeOptions::default())
    }

    pub fn with_options(root: impl AsRef<Path>, options: TreeOptions) -> Result<Self> {
        let root = fs::canonicalize(root.as_ref())?;
        if !root.is_dir() {
            return Err(FileSystemError::NotADirectory(root));
        }
        Ok(Self { root, options })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn options(&self) -> &TreeOptions {
        &self.options
    }

    pub fn set_options(&mut self, options: TreeOptions) {
        self.options = options;
    }

    /// Direct children of `directory`, directories first.
    pub fn children(&self, directory: impl AsRef<Path>) -> Result<Vec<FileEntry>> {
        let directory = ensure_within(&self.root, directory.as_ref())?;
        if !directory.is_dir() {
            return Err(FileSystemError::NotADirectory(directory));
        }

        let mut builder = WalkBuilder::new(&directory);
        builder
            .max_depth(Some(1))
            .hidden(!self.options.show_hidden)
            .git_ignore(self.options.respect_gitignore)
            .git_global(self.options.respect_gitignore)
            .git_exclude(self.options.respect_gitignore)
            .parents(self.options.respect_gitignore)
            .require_git(false)
            .follow_links(false);

        if !self.options.excludes.is_empty() {
            let mut overrides = OverrideBuilder::new(&directory);
            for pattern in &self.options.excludes {
                overrides
                    .add(&format!("!{pattern}"))
                    .map_err(|error| FileSystemError::Pattern(error.to_string()))?;
            }
            let overrides = overrides
                .build()
                .map_err(|error| FileSystemError::Pattern(error.to_string()))?;
            builder.overrides(overrides);
        }

        let mut entries = Vec::new();
        for result in builder.build() {
            let entry = match result {
                Ok(entry) => entry,
                Err(error) => {
                    log::debug!("skipping unreadable tree entry: {error}");
                    continue;
                }
            };
            if entry.depth() == 0 || entry.path() == directory {
                continue;
            }
            let Some(file_type) = entry.file_type() else {
                continue;
            };
            let kind = if file_type.is_symlink() {
                EntryKind::Symlink
            } else if file_type.is_dir() {
                EntryKind::Directory
            } else {
                EntryKind::File
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            entries.push(FileEntry {
                path: entry.into_path(),
                name,
                kind,
            });
        }

        entries.sort_by(|left, right| {
            let left_dir = left.kind == EntryKind::Directory;
            let right_dir = right.kind == EntryKind::Directory;
            right_dir
                .cmp(&left_dir)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.name.cmp(&right.name))
        });
        Ok(entries)
    }

    /// Whether the explorer should show `path` at all.
    ///
    /// This is a cheap check used for root-level validation and tests; the
    /// authoritative filtering happens in [`FileTree::children`].
    pub fn contains(&self, path: impl AsRef<Path>) -> bool {
        ensure_within(&self.root, path.as_ref()).is_ok()
    }
}

/// Recursively list every file under `root` for quick open.
///
/// The walker uses exactly the same ignore, hidden-file and exclude rules as
/// [`FileTree::children`], so quick open never offers a file the explorer hides.
/// Results are sorted by path and capped at `max_files` to keep an accidental
/// walk of a huge directory bounded.
pub fn list_files(
    root: impl AsRef<Path>,
    options: &TreeOptions,
    max_files: usize,
) -> Result<Vec<PathBuf>> {
    let root = fs::canonicalize(root.as_ref())?;
    if !root.is_dir() {
        return Err(FileSystemError::NotADirectory(root));
    }

    let mut builder = WalkBuilder::new(&root);
    builder
        .hidden(!options.show_hidden)
        .git_ignore(options.respect_gitignore)
        .git_global(options.respect_gitignore)
        .git_exclude(options.respect_gitignore)
        .parents(options.respect_gitignore)
        .require_git(false)
        .follow_links(false);

    if !options.excludes.is_empty() {
        let mut overrides = OverrideBuilder::new(&root);
        for pattern in &options.excludes {
            overrides
                .add(&format!("!{pattern}"))
                .map_err(|error| FileSystemError::Pattern(error.to_string()))?;
        }
        let overrides = overrides
            .build()
            .map_err(|error| FileSystemError::Pattern(error.to_string()))?;
        builder.overrides(overrides);
    }

    let limit = max_files.max(1);
    let mut files = Vec::new();
    for result in builder.build() {
        let entry = match result {
            Ok(entry) => entry,
            Err(error) => {
                log::debug!("skipping unreadable quick-open entry: {error}");
                continue;
            }
        };
        if entry.depth() == 0 || !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        files.push(entry.into_path());
        if files.len() >= limit {
            break;
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    fn workspace() -> TempDir {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir(directory.path().join("src")).unwrap();
        fs::create_dir(directory.path().join("assets")).unwrap();
        fs::write(directory.path().join("README.md"), "hello").unwrap();
        fs::write(directory.path().join("src").join("main.rs"), "fn main() {}").unwrap();
        fs::write(directory.path().join(".hidden"), "secret").unwrap();
        directory
    }

    #[test]
    fn lists_directories_before_files() {
        let workspace = workspace();
        let tree = FileTree::new(workspace.path()).unwrap();
        let children = tree.children(workspace.path()).unwrap();
        let names: Vec<&str> = children.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["assets", "src", "README.md"]);
        assert!(children[0].is_dir());
        assert!(children[2].is_file());
    }

    #[test]
    fn lists_files_recursively_with_the_tree_rules() {
        let workspace = workspace();
        let tree = FileTree::new(workspace.path()).unwrap();
        let files = list_files(workspace.path(), tree.options(), 100).unwrap();
        let names: Vec<String> = files
            .iter()
            .map(|path| {
                path.strip_prefix(fs::canonicalize(workspace.path()).unwrap())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(names, vec!["README.md", "src/main.rs"]);
        assert!(!names.iter().any(|name| name.contains(".hidden")));
    }

    #[test]
    fn quick_open_respects_excludes_and_the_limit() {
        let workspace = workspace();
        let options = TreeOptions {
            excludes: vec!["src".to_string()],
            ..TreeOptions::default()
        };
        let files = list_files(workspace.path(), &options, 100).unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0].ends_with("README.md"));

        let limited = list_files(workspace.path(), &TreeOptions::default(), 1).unwrap();
        assert_eq!(limited.len(), 1);
    }

    #[test]
    fn quick_open_rejects_missing_directories() {
        let directory = tempfile::tempdir().unwrap();
        assert!(
            list_files(
                directory.path().join("missing"),
                &TreeOptions::default(),
                10
            )
            .is_err()
        );
    }

    #[test]
    fn hides_dotfiles_by_default_and_can_show_them() {
        let workspace = workspace();
        let tree = FileTree::new(workspace.path()).unwrap();
        assert!(
            !tree
                .children(workspace.path())
                .unwrap()
                .iter()
                .any(|entry| entry.name == ".hidden")
        );

        let tree = FileTree::with_options(
            workspace.path(),
            TreeOptions {
                show_hidden: true,
                ..TreeOptions::default()
            },
        )
        .unwrap();
        assert!(
            tree.children(workspace.path())
                .unwrap()
                .iter()
                .any(|entry| entry.name == ".hidden")
        );
    }

    #[test]
    fn expands_subdirectories_lazily() {
        let workspace = workspace();
        let tree = FileTree::new(workspace.path()).unwrap();
        let children = tree.children(workspace.path().join("src")).unwrap();
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].name, "main.rs");
        assert_eq!(children[0].relative_path(tree.root()), "src/main.rs");
    }

    #[test]
    fn respects_gitignore() {
        let workspace = workspace();
        fs::write(workspace.path().join(".gitignore"), "generated/\n*.log\n").unwrap();
        fs::create_dir(workspace.path().join("generated")).unwrap();
        fs::write(workspace.path().join("generated").join("out.rs"), "").unwrap();
        fs::write(workspace.path().join("debug.log"), "").unwrap();

        let tree = FileTree::new(workspace.path()).unwrap();
        let names: Vec<String> = tree
            .children(workspace.path())
            .unwrap()
            .into_iter()
            .map(|entry| entry.name)
            .collect();
        assert!(!names.contains(&"generated".to_string()));
        assert!(!names.contains(&"debug.log".to_string()));
        assert!(names.contains(&"README.md".to_string()));
    }

    #[test]
    fn honours_configured_excludes() {
        let workspace = workspace();
        let tree = FileTree::with_options(
            workspace.path(),
            TreeOptions {
                excludes: vec!["assets".to_string()],
                ..TreeOptions::default()
            },
        )
        .unwrap();
        let names: Vec<String> = tree
            .children(workspace.path())
            .unwrap()
            .into_iter()
            .map(|entry| entry.name)
            .collect();
        assert!(!names.contains(&"assets".to_string()));
        assert!(names.contains(&"src".to_string()));
    }

    #[test]
    fn rejects_paths_outside_the_root() {
        let workspace = workspace();
        let tree = FileTree::new(workspace.path()).unwrap();
        assert!(tree.children("../").is_err());
        assert!(!tree.contains("/etc"));
    }

    #[test]
    fn reports_missing_roots() {
        let missing = tempfile::tempdir().unwrap().path().join("missing");
        assert!(FileTree::new(missing).is_err());
    }
}
