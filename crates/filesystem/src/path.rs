use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::error::{FileSystemError, Result};

/// Lexically normalize `.` and `..` components without touching the disk.
pub fn normalize(path: &Path) -> PathBuf {
    let mut output = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                output.pop();
            }
            Component::Prefix(prefix) => output.push(prefix.as_os_str()),
            Component::RootDir => output.push(component.as_os_str()),
            Component::Normal(part) => output.push(part),
        }
    }
    output
}

/// Resolve a path against `root` when it is relative.
pub fn resolve(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        normalize(path)
    } else {
        normalize(&root.join(path))
    }
}

/// Whether `path` is `root` or lives underneath it, after lexical cleanup.
pub fn is_within(root: &Path, path: &Path) -> bool {
    let root = normalize(root);
    let path = normalize(path);
    path == root || path.starts_with(&root)
}

/// A root-relative path using forward slashes, suitable for display.
pub fn display_relative(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(relative) if relative.as_os_str().is_empty() => ".".to_string(),
        Ok(relative) => relative.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string_lossy().replace('\\', "/"),
    }
}

/// Ensure a lexically resolved path stays inside the root.
///
/// A caller may spell the root differently from the canonical root used by
/// [`crate::FileTree`] (for example `/var` versus `/private/var` on macOS, or
/// an 8.3 short name on Windows). When the lexical check fails, compare the
/// canonical forms as well so those equivalent paths are accepted.
pub fn ensure_within(root: &Path, path: &Path) -> Result<PathBuf> {
    let path = resolve(root, path);
    if is_within(root, &path) {
        return Ok(path);
    }
    let canonical_root = canonicalize_allow_missing(root);
    let canonical_path = canonicalize_allow_missing(&path);
    if is_within(&canonical_root, &canonical_path) {
        return Ok(canonical_path);
    }
    Err(FileSystemError::outside(path, root))
}

/// Canonicalize a path whose final component may already have been removed.
///
/// The parent is canonicalized when the path itself no longer exists, which
/// keeps deleted files comparable on macOS and Windows.
pub(crate) fn canonicalize_allow_missing(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
        if let Ok(parent) = fs::canonicalize(parent) {
            return parent.join(name);
        }
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_dot_and_dotdot_components() {
        assert_eq!(normalize(Path::new("a/./b/../c")), PathBuf::from("a/c"));
        assert_eq!(normalize(Path::new("/a/b/../../c")), PathBuf::from("/c"));
        assert_eq!(normalize(Path::new("../a")), PathBuf::from("a"));
    }

    #[test]
    fn resolves_relative_paths_against_the_root() {
        assert_eq!(
            resolve(Path::new("/work"), Path::new("src/main.rs")),
            PathBuf::from("/work/src/main.rs")
        );
        assert_eq!(
            resolve(Path::new("/work"), Path::new("/etc/passwd")),
            PathBuf::from("/etc/passwd")
        );
    }

    #[test]
    fn rejects_paths_that_escape_the_root() {
        let root = Path::new("/work");
        assert!(ensure_within(root, Path::new("src/lib.rs")).is_ok());
        assert!(ensure_within(root, Path::new("../secret")).is_err());
        assert!(ensure_within(root, Path::new("/etc/passwd")).is_err());
    }

    #[test]
    fn displays_relative_paths_with_forward_slashes() {
        assert_eq!(
            display_relative(Path::new("/work"), Path::new("/work/src/main.rs")),
            "src/main.rs"
        );
        assert_eq!(
            display_relative(Path::new("/work"), Path::new("/work")),
            "."
        );
    }
}
