//! Optional git status integration.
//!
//! Tavryne Code does not link a git library. When `git` is installed, the
//! workspace asks it for porcelain status in the background and renders the
//! result as small indicators. A missing executable or a folder that is not a
//! repository is a normal, non-fatal condition.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

use crate::path::canonicalize_allow_missing;

/// One file's state relative to `HEAD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GitStatus {
    Conflicted,
    Deleted,
    Renamed,
    Added,
    Modified,
    Untracked,
}

impl GitStatus {
    /// Single-letter marker used by the explorer and status bar.
    pub fn letter(self) -> char {
        match self {
            Self::Conflicted => 'C',
            Self::Deleted => 'D',
            Self::Renamed => 'R',
            Self::Added => 'A',
            Self::Modified => 'M',
            Self::Untracked => 'U',
        }
    }

    /// Human-readable description for tooltips.
    pub fn label(self) -> &'static str {
        match self {
            Self::Conflicted => "conflicted",
            Self::Deleted => "deleted",
            Self::Renamed => "renamed",
            Self::Added => "added",
            Self::Modified => "modified",
            Self::Untracked => "untracked",
        }
    }
}

/// A repository root plus the status of every changed path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitStatuses {
    pub root: Option<PathBuf>,
    /// Current branch name, when the repository has one.
    pub branch: Option<String>,
    pub files: BTreeMap<PathBuf, GitStatus>,
}

impl GitStatuses {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Look up a path, tolerating symlinked and canonicalised variants.
    pub fn status_for(&self, path: &Path) -> Option<GitStatus> {
        if let Some(status) = self.files.get(path) {
            return Some(*status);
        }
        let canonical = canonicalize_allow_missing(path);
        self.files.get(&canonical).copied()
    }
}

#[derive(Debug, Error)]
pub enum GitError {
    #[error("git is not installed")]
    Unavailable,
    #[error("not a git repository")]
    NotARepository,
    #[error("could not run git: {0}")]
    Io(#[from] io::Error),
    #[error("git failed: {0}")]
    Failed(String),
}

/// Read porcelain status for the repository containing `root`.
///
/// The workspace root may be a subdirectory of the repository; paths are
/// joined to the repository root returned by `git rev-parse`.
pub fn status(root: impl AsRef<Path>) -> Result<GitStatuses, GitError> {
    let root = root.as_ref();
    let top = run_git(root, &["rev-parse", "--show-toplevel"])?;
    let top = String::from_utf8_lossy(&top);
    let top = top.trim();
    if top.is_empty() {
        return Err(GitError::NotARepository);
    }
    let repository = std::fs::canonicalize(top).unwrap_or_else(|_| PathBuf::from(top));

    let output = run_git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
        ],
    )?;

    let mut statuses = GitStatuses {
        root: Some(repository.clone()),
        branch: branch_name(root),
        files: BTreeMap::new(),
    };

    for record in output.split(|byte| *byte == 0) {
        if record.len() < 4 {
            continue;
        }
        let index = record[0];
        let worktree = record[1];
        // The first two bytes are the index and worktree status; the third is
        // a separator, so the path starts at byte three.
        let path = String::from_utf8_lossy(&record[3..]);
        if path.is_empty() {
            continue;
        }
        if let Some(status) = classify(index, worktree) {
            statuses
                .files
                .insert(repository.join(path.as_ref()), status);
        }
    }

    Ok(statuses)
}

fn branch_name(root: &Path) -> Option<String> {
    let output = run_git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).ok()?;
    let name = String::from_utf8_lossy(&output);
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    Some(name.to_string())
}

fn run_git(root: &Path, arguments: &[&str]) -> Result<Vec<u8>, GitError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(arguments)
        .output()
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                GitError::Unavailable
            } else {
                GitError::Io(error)
            }
        })?;

    if output.status.success() {
        return Ok(output.stdout);
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("not a git repository") || stderr.contains("not a work tree") {
        return Err(GitError::NotARepository);
    }
    Err(GitError::Failed(stderr.trim().to_string()))
}

/// Clone `url` into `target` with the `git` executable.
///
/// The caller chooses a target that does not exist yet. Interactive credential
/// prompts are disabled because a GUI process has no terminal to answer them;
/// SSH falls back to batch mode when the user has not configured a command.
pub fn clone_repository(url: &str, target: &Path) -> Result<(), GitError> {
    let mut command = Command::new("git");
    command
        .arg("clone")
        .arg("--")
        .arg(url)
        .arg(target)
        .env("GIT_TERMINAL_PROMPT", "0");
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        command.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    }
    let output = command.output().map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            GitError::Unavailable
        } else {
            GitError::Io(error)
        }
    })?;

    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let message = stderr.trim();
    if message.is_empty() {
        return Err(GitError::Failed(format!(
            "git exited with status {}",
            output.status
        )));
    }
    Err(GitError::Failed(message.to_string()))
}

fn classify(index: u8, worktree: u8) -> Option<GitStatus> {
    if index == b'?' && worktree == b'?' {
        return Some(GitStatus::Untracked);
    }
    if index == b'!' && worktree == b'!' {
        return None;
    }
    if matches!(index, b'U')
        || matches!(worktree, b'U')
        || (index == b'A' && worktree == b'A')
        || (index == b'D' && worktree == b'D')
    {
        return Some(GitStatus::Conflicted);
    }
    if index == b'D' || worktree == b'D' {
        return Some(GitStatus::Deleted);
    }
    if index == b'R' || worktree == b'R' {
        return Some(GitStatus::Renamed);
    }
    if index == b'A' {
        return Some(GitStatus::Added);
    }
    Some(GitStatus::Modified)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn git_available() -> bool {
        Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    }

    fn git(directory: &Path, arguments: &[&str]) {
        let output = Command::new("git")
            .current_dir(directory)
            .args(arguments)
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {arguments:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn repository() -> Option<tempfile::TempDir> {
        if !git_available() {
            return None;
        }
        let directory = tempfile::tempdir().expect("temp directory");
        git(directory.path(), &["init", "--quiet"]);
        git(
            directory.path(),
            &["config", "user.email", "test@example.com"],
        );
        git(directory.path(), &["config", "user.name", "Tavryne Test"]);
        fs::write(directory.path().join("tracked.txt"), "one\n").expect("tracked");
        fs::write(directory.path().join("removed.txt"), "gone\n").expect("removed");
        git(directory.path(), &["add", "."]);
        git(directory.path(), &["commit", "--quiet", "-m", "initial"]);
        Some(directory)
    }

    #[test]
    fn reports_modified_untracked_and_deleted_files() {
        let Some(directory) = repository() else {
            return;
        };
        fs::write(directory.path().join("tracked.txt"), "two\n").expect("modify");
        fs::write(directory.path().join("new.txt"), "new\n").expect("new");
        fs::remove_file(directory.path().join("removed.txt")).expect("remove");

        let statuses = status(directory.path()).expect("status");
        assert_eq!(
            statuses.status_for(&directory.path().join("tracked.txt")),
            Some(GitStatus::Modified)
        );
        assert_eq!(
            statuses.status_for(&directory.path().join("new.txt")),
            Some(GitStatus::Untracked)
        );
        assert_eq!(
            statuses.status_for(&directory.path().join("removed.txt")),
            Some(GitStatus::Deleted)
        );
        assert!(statuses.root.is_some());
    }

    #[test]
    fn clean_repository_has_no_indicators() {
        let Some(directory) = repository() else {
            return;
        };
        let statuses = status(directory.path()).expect("status");
        assert!(statuses.is_empty());
    }

    #[test]
    fn a_plain_directory_is_not_a_repository() {
        if !git_available() {
            return;
        }
        let directory = tempfile::tempdir().expect("temp directory");
        let error = status(directory.path()).expect_err("not a repository");
        assert!(matches!(error, GitError::NotARepository));
    }

    #[test]
    fn clones_a_local_repository_into_a_new_folder() {
        let Some(source) = repository() else {
            return;
        };
        let destination = tempfile::tempdir().expect("destination");
        let target = destination.path().join("cloned");
        clone_repository(&source.path().to_string_lossy(), &target).expect("clone");
        assert!(target.join("tracked.txt").is_file());
        assert!(target.join(".git").is_dir());
    }
}
