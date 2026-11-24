//! Files, folders, ignore-aware search and watching for Tavryne Code.
//!
//! The UI never calls `std::fs` directly. It asks [`FileTree`] for explorer
//! children, [`search_workspace`] for search results, and [`WorkspaceFiles`]
//! for reads and writes. This keeps path validation in one place and makes the
//! filesystem layer testable without a window.
//!
//! Search is lazy: nothing is indexed at startup, and ignored, binary and
//! oversized files are skipped as the walker reaches them.

mod error;
mod files;
mod git;
mod path;
mod search;
mod tree;
mod watcher;

pub use error::{FileSystemError, Result};
pub use files::{WorkspaceFiles, read_text, write_atomic};
pub use git::{
    CommitAfter, ConflictResolution, GitAction, GitBlameLine, GitBranch, GitCommit, GitDiff,
    GitError, GitFileStatus, GitOperation, GitRef, GitRefKind, GitStatus, GitStatuses, GitTask,
    blame as git_blame, branches as git_branches, clone_repository, diff as git_diff,
    history as git_history, incoming as git_incoming, set_credentials as git_set_credentials,
    status as git_status,
};
pub use path::{display_relative, ensure_within, is_within, normalize, resolve};
pub use search::{
    DEFAULT_MAX_FILE_SIZE, DEFAULT_MAX_RESULTS, SearchMatch, SearchOptions, SearchResults,
    replace_in_file, search_workspace,
};
pub use tree::{EntryKind, FileEntry, FileTree, TreeOptions, list_files};
pub use watcher::{FileWatcher, WatchEvent, WatchKind, WatchOptions};
