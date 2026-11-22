//! Clone workflow state and target naming.
//!
//! The core owns the workflow state; the UI only asks for a URL and a
//! destination folder. Repository names and collision-free targets are pure
//! helpers so the naming rules are testable without starting a process.

use std::path::{Path, PathBuf};

/// Progress of the one clone the window is running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloneStatus {
    /// `git clone` is still running on a worker thread.
    Running,
    /// The last attempt failed. The message is shown by the Welcome tab.
    Failed(String),
}

/// The clone request currently shown by the Welcome tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneState {
    pub url: String,
    pub target: PathBuf,
    pub status: CloneStatus,
}

impl CloneState {
    pub fn is_running(&self) -> bool {
        matches!(self.status, CloneStatus::Running)
    }
}

/// Folder name derived from a repository URL or local path.
///
/// Query strings and fragments are ignored, a trailing `.git` is removed, and
/// an empty or dot-only result falls back to `repository`.
pub fn repository_name(url: &str) -> String {
    let trimmed = url.trim();
    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let trimmed = without_query.trim_end_matches(['/', '\\']);
    let segment = trimmed.rsplit(['/', '\\', ':']).next().unwrap_or(trimmed);
    let name = segment.strip_suffix(".git").unwrap_or(segment);
    if name.is_empty() || name == "." || name == ".." {
        "repository".to_string()
    } else {
        name.to_string()
    }
}

/// Pick a destination that cannot overwrite an existing file or folder.
///
/// The first choice is `<parent>/<name>`; collisions append `-1`, `-2`, and so
/// on. Cloning never reuses an existing directory, so a failed or interrupted
/// attempt can be retried without deleting anything.
pub fn target_directory(parent: &Path, name: &str) -> PathBuf {
    let base = parent.join(name);
    if !base.exists() {
        return base;
    }
    for index in 1..=9_999 {
        let candidate = parent.join(format!("{name}-{index}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    parent.join(format!("{name}-{}", std::process::id()))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn derives_repository_names_from_common_urls() {
        assert_eq!(
            repository_name("https://github.com/pjprogrammers/tavrynecode.git"),
            "tavrynecode"
        );
        assert_eq!(
            repository_name("https://github.com/pjprogrammers/tavrynecode.git/"),
            "tavrynecode"
        );
        assert_eq!(
            repository_name("git@github.com:pjprogrammers/tavrynecode.git"),
            "tavrynecode"
        );
        assert_eq!(repository_name("ssh://git@host/user/repo.git"), "repo");
        assert_eq!(repository_name("file:///tmp/example-repo"), "example-repo");
        assert_eq!(
            repository_name("https://example.com/archive.tar.gz?ref=main"),
            "archive.tar.gz"
        );
        assert_eq!(repository_name("https://example.com/"), "example.com");
        assert_eq!(repository_name("   "), "repository");
    }

    #[test]
    fn target_names_never_overwrite_existing_folders() {
        let directory = tempfile::tempdir().unwrap();
        assert_eq!(
            target_directory(directory.path(), "repo"),
            directory.path().join("repo")
        );

        fs::create_dir(directory.path().join("repo")).unwrap();
        assert_eq!(
            target_directory(directory.path(), "repo"),
            directory.path().join("repo-1")
        );

        fs::create_dir(directory.path().join("repo-1")).unwrap();
        assert_eq!(
            target_directory(directory.path(), "repo"),
            directory.path().join("repo-2")
        );
    }
}
