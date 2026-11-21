use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use crate::error::{FileSystemError, Result};

/// Read a UTF-8 text file.
pub fn read_text(path: impl AsRef<Path>) -> Result<String> {
    let path = path.as_ref();
    let bytes = fs::read(path)?;
    String::from_utf8(bytes).map_err(|_| FileSystemError::NotUtf8 { path: path.into() })
}

/// Write a file by creating a sibling temporary file and renaming it into
/// place. A crash mid-write therefore leaves either the old file or the new
/// one, never a partially written document.
pub fn write_atomic(path: impl AsRef<Path>, contents: &str) -> Result<()> {
    let path = path.as_ref();
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "cannot write a file without a parent directory",
        )
    })?;
    let mut temporary = NamedTempFile::new_in(parent)?;
    temporary.write_all(contents.as_bytes())?;
    temporary.flush()?;
    temporary.as_file().sync_all()?;

    if let Ok(metadata) = fs::metadata(path) {
        let _ = temporary.as_file().set_permissions(metadata.permissions());
    }

    temporary
        .persist(path)
        .map_err(|error| FileSystemError::Io(error.error))?;
    Ok(())
}

/// File operations rooted at a workspace directory.
///
/// Every mutating operation resolves its path against the root and rejects
/// paths that escape it. The UI calls these methods through the application
/// core; it never touches `std::fs` itself.
#[derive(Debug, Clone)]
pub struct WorkspaceFiles {
    root: PathBuf,
}

impl WorkspaceFiles {
    pub fn new(root: impl AsRef<Path>) -> Result<Self> {
        let root = fs::canonicalize(root.as_ref())?;
        if !root.is_dir() {
            return Err(FileSystemError::NotADirectory(root));
        }
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Canonicalize an existing path and verify it is inside the workspace.
    pub fn resolve_existing(&self, path: impl AsRef<Path>) -> Result<PathBuf> {
        let path = self.absolute(path.as_ref());
        let resolved = fs::canonicalize(&path)?;
        if resolved.starts_with(&self.root) {
            Ok(resolved)
        } else {
            Err(FileSystemError::outside(resolved, &self.root))
        }
    }

    /// Resolve a path that may not exist yet, verifying its parent is inside
    /// the workspace. This also prevents symlinked directories from escaping
    /// the root.
    pub fn resolve_new(&self, path: impl AsRef<Path>) -> Result<PathBuf> {
        let path = self.absolute(path.as_ref());
        let parent = path.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "path has no parent directory")
        })?;
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
        let parent = fs::canonicalize(parent)?;
        if !parent.starts_with(&self.root) {
            return Err(FileSystemError::outside(&parent, &self.root));
        }
        Ok(parent.join(name))
    }

    fn absolute(&self, path: &Path) -> PathBuf {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        }
    }

    pub fn exists(&self, path: impl AsRef<Path>) -> bool {
        self.absolute(path.as_ref()).exists()
    }

    pub fn read(&self, path: impl AsRef<Path>) -> Result<String> {
        read_text(self.resolve_existing(path)?)
    }

    pub fn read_bytes(&self, path: impl AsRef<Path>) -> Result<Vec<u8>> {
        Ok(fs::read(self.resolve_existing(path)?)?)
    }

    /// Atomically write a file inside the workspace.
    pub fn write(&self, path: impl AsRef<Path>, contents: &str) -> Result<PathBuf> {
        let resolved = match self.resolve_existing(path.as_ref()) {
            Ok(existing) => existing,
            Err(FileSystemError::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                self.resolve_new(path.as_ref())?
            }
            Err(error) => return Err(error),
        };
        write_atomic(&resolved, contents)?;
        Ok(resolved)
    }

    /// Create an empty file, failing if it already exists.
    pub fn create_file(&self, path: impl AsRef<Path>) -> Result<PathBuf> {
        let resolved = self.resolve_new(path.as_ref())?;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&resolved)?;
        Ok(resolved)
    }

    /// Create a single directory. The parent must already exist.
    pub fn create_directory(&self, path: impl AsRef<Path>) -> Result<PathBuf> {
        let resolved = self.resolve_new(path.as_ref())?;
        fs::create_dir(&resolved)?;
        Ok(resolved)
    }

    pub fn rename(&self, from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<PathBuf> {
        let from = self.resolve_existing(from.as_ref())?;
        let to = self.resolve_new(to.as_ref())?;
        fs::rename(&from, &to)?;
        Ok(to)
    }

    /// Delete a file, symlink, or directory tree.
    pub fn delete(&self, path: impl AsRef<Path>) -> Result<()> {
        let resolved = self.resolve_existing(path.as_ref())?;
        if resolved == self.root {
            return Err(FileSystemError::outside(resolved, &self.root));
        }
        let metadata = fs::symlink_metadata(&resolved)?;
        if metadata.is_dir() {
            fs::remove_dir_all(&resolved)?;
        } else {
            fs::remove_file(&resolved)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    fn workspace() -> TempDir {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("existing.txt"), "old").unwrap();
        fs::create_dir(directory.path().join("src")).unwrap();
        directory
    }

    #[test]
    fn reads_and_writes_text_files() {
        let workspace = workspace();
        let files = WorkspaceFiles::new(workspace.path()).unwrap();
        assert_eq!(files.read("existing.txt").unwrap(), "old");
        files.write("existing.txt", "new").unwrap();
        assert_eq!(
            fs::read_to_string(workspace.path().join("existing.txt")).unwrap(),
            "new"
        );
    }

    #[test]
    fn writes_new_files_inside_existing_directories() {
        let workspace = workspace();
        let files = WorkspaceFiles::new(workspace.path()).unwrap();
        let path = files.write("src/main.rs", "fn main() {}").unwrap();
        assert_eq!(
            path,
            fs::canonicalize(workspace.path())
                .unwrap()
                .join("src/main.rs")
        );
        assert_eq!(files.read("src/main.rs").unwrap(), "fn main() {}");
    }

    #[test]
    fn creates_files_and_directories() {
        let workspace = workspace();
        let files = WorkspaceFiles::new(workspace.path()).unwrap();
        files.create_file("src/new.rs").unwrap();
        assert!(workspace.path().join("src/new.rs").is_file());
        assert!(files.create_file("src/new.rs").is_err());

        files.create_directory("src/nested").unwrap();
        assert!(workspace.path().join("src/nested").is_dir());
    }

    #[test]
    fn renames_and_deletes_entries() {
        let workspace = workspace();
        let files = WorkspaceFiles::new(workspace.path()).unwrap();
        files.rename("existing.txt", "src/moved.txt").unwrap();
        assert!(!workspace.path().join("existing.txt").exists());
        assert_eq!(files.read("src/moved.txt").unwrap(), "old");

        files.delete("src").unwrap();
        assert!(!workspace.path().join("src").exists());
    }

    #[test]
    fn refuses_to_escape_the_root() {
        let workspace = workspace();
        let files = WorkspaceFiles::new(workspace.path()).unwrap();
        assert!(files.read("../outside.txt").is_err());
        assert!(files.write("../outside.txt", "nope").is_err());
        assert!(files.write("/etc/tavryne-test", "nope").is_err());
        assert!(files.delete("..").is_err());
    }

    #[test]
    fn rejects_non_utf8_text() {
        let workspace = workspace();
        fs::write(workspace.path().join("binary.dat"), [0xff, 0xfe]).unwrap();
        let files = WorkspaceFiles::new(workspace.path()).unwrap();
        assert!(matches!(
            files.read("binary.dat"),
            Err(FileSystemError::NotUtf8 { .. })
        ));
    }

    #[test]
    fn atomic_writes_replace_the_whole_file() {
        let workspace = workspace();
        let path = workspace.path().join("existing.txt");
        write_atomic(&path, "a much longer replacement").unwrap();
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "a much longer replacement"
        );
    }
}
