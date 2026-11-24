//! Git integration through the installed Git CLI.
//!
//! Tavryne Code does not link a Git library. When `git` is installed, the
//! workspace asks it for machine-readable porcelain status in the background
//! and renders the result as decorations. A missing executable or a folder
//! that is not a repository is a normal, non-fatal condition.
//!
//! All operations are plain `git` invocations with a fixed working directory.
//! Interactive credential prompts are disabled because a GUI process has no
//! terminal to answer them. Callers are expected to run these functions on a
//! worker thread; nothing here touches application state.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{OnceLock, RwLock};

use thiserror::Error;

use crate::path::canonicalize_allow_missing;

/// One file's state relative to `HEAD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GitStatus {
    Conflicted,
    Deleted,
    Renamed,
    Copied,
    Added,
    Modified,
    Untracked,
    Ignored,
}

impl GitStatus {
    /// Single-letter marker used by the explorer, tabs and status bar.
    pub fn letter(self) -> char {
        match self {
            Self::Conflicted => '!',
            Self::Deleted => 'D',
            Self::Renamed => 'R',
            Self::Copied => 'C',
            Self::Added => 'A',
            Self::Modified => 'M',
            Self::Untracked => 'U',
            Self::Ignored => '\u{00B7}',
        }
    }

    /// Marker drawn next to a file, or `None` when no badge should appear.
    ///
    /// Ignored paths are still coloured in the tree, but the muted colour is
    /// enough; a badge would add noise for files Git is deliberately skipping.
    pub fn badge(self) -> Option<char> {
        match self {
            Self::Ignored => None,
            _ => Some(self.letter()),
        }
    }

    /// Human-readable description for tooltips.
    pub fn label(self) -> &'static str {
        match self {
            Self::Conflicted => "conflicted",
            Self::Deleted => "deleted",
            Self::Renamed => "renamed",
            Self::Copied => "copied",
            Self::Added => "added",
            Self::Modified => "modified",
            Self::Untracked => "untracked",
            Self::Ignored => "ignored",
        }
    }

    /// Ordering used when a folder inherits the strongest descendant status.
    pub fn priority(self) -> u8 {
        match self {
            Self::Conflicted => 8,
            Self::Deleted => 7,
            Self::Modified => 6,
            Self::Renamed => 5,
            Self::Copied => 4,
            Self::Added => 3,
            Self::Untracked => 2,
            Self::Ignored => 1,
        }
    }
}

/// Index and working-tree state for one path.
///
/// A file can be present in both the staged and the unstaged section at the
/// same time, which is why the two sides are stored separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GitFileStatus {
    /// State recorded in the index, shown under "Staged Changes".
    pub index: Option<GitStatus>,
    /// State in the working tree, shown under "Changes".
    pub worktree: Option<GitStatus>,
}

impl GitFileStatus {
    pub fn new(index: Option<GitStatus>, worktree: Option<GitStatus>) -> Self {
        Self { index, worktree }
    }

    /// Whether the path has a staged change.
    pub fn is_staged(&self) -> bool {
        self.index.is_some()
    }

    /// Whether the path has an unstaged change.
    pub fn is_unstaged(&self) -> bool {
        self.worktree.is_some()
    }

    pub fn is_conflicted(&self) -> bool {
        self.index == Some(GitStatus::Conflicted) || self.worktree == Some(GitStatus::Conflicted)
    }

    /// The status used for a single explorer/tab decoration.
    ///
    /// A working-tree change is more immediate than an already staged one, so
    /// it wins when both exist. Conflicts always win.
    pub fn decoration(&self) -> Option<GitStatus> {
        if self.is_conflicted() {
            return Some(GitStatus::Conflicted);
        }
        self.worktree.or(self.index)
    }

    pub fn staged(&self) -> Option<GitStatus> {
        self.index.filter(|status| *status != GitStatus::Ignored)
    }

    pub fn unstaged(&self) -> Option<GitStatus> {
        self.worktree.filter(|status| *status != GitStatus::Ignored)
    }
}

/// A repository root plus the state of every changed path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitStatuses {
    pub root: Option<PathBuf>,
    /// Current branch name, when the repository is on a branch.
    pub branch: Option<String>,
    /// Upstream branch, for example `origin/main`.
    pub upstream: Option<String>,
    /// Commits that exist locally but not upstream.
    pub ahead: usize,
    /// Commits that exist upstream but not locally.
    pub behind: usize,
    /// Whether `HEAD` is detached.
    pub detached: bool,
    /// Multi-step operation currently in progress.
    pub operation: Option<GitOperation>,
    pub files: BTreeMap<PathBuf, GitFileStatus>,
    /// Original paths for staged renames and copies, keyed by the new path.
    pub renamed_from: BTreeMap<PathBuf, PathBuf>,
}

impl GitStatuses {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn is_repository(&self) -> bool {
        self.root.is_some()
    }

    /// Number of paths with a staged change.
    pub fn staged_count(&self) -> usize {
        self.files
            .values()
            .filter(|status| status.is_staged())
            .count()
    }

    /// Number of paths with an unstaged change.
    pub fn unstaged_count(&self) -> usize {
        self.files
            .values()
            .filter(|status| status.is_unstaged())
            .count()
    }

    /// Paths shown under "Staged Changes", sorted by path.
    pub fn staged_files(&self) -> impl Iterator<Item = (&PathBuf, &GitFileStatus)> {
        self.files.iter().filter(|(_, status)| status.is_staged())
    }

    /// Paths shown under "Changes", sorted by path.
    pub fn unstaged_files(&self) -> impl Iterator<Item = (&PathBuf, &GitFileStatus)> {
        self.files.iter().filter(|(_, status)| status.is_unstaged())
    }

    /// Look up a path, tolerating symlinked and canonicalised variants.
    pub fn file_status_for(&self, path: &Path) -> Option<&GitFileStatus> {
        if let Some(status) = self.files.get(path) {
            return Some(status);
        }
        let canonical = canonicalize_allow_missing(path);
        self.files.get(&canonical)
    }

    /// Original path for a staged rename or copy, tolerating symlinked and
    /// canonicalised variants.
    pub fn renamed_from_for(&self, path: &Path) -> Option<&PathBuf> {
        if let Some(original) = self.renamed_from.get(path) {
            return Some(original);
        }
        let canonical = canonicalize_allow_missing(path);
        self.renamed_from.get(&canonical)
    }

    /// Status used for a single decoration.
    ///
    /// Files return their own state. Directories inherit the strongest status
    /// of any descendant so a collapsed `src/` still shows that it changed.
    pub fn status_for(&self, path: &Path) -> Option<GitStatus> {
        if let Some(status) = self.file_status_for(path) {
            return status.decoration();
        }
        let canonical = canonicalize_allow_missing(path);
        let mut best: Option<GitStatus> = None;
        for (candidate, status) in &self.files {
            if !(candidate.starts_with(path) || candidate.starts_with(&canonical)) {
                continue;
            }
            let Some(decoration) = status.decoration() else {
                continue;
            };
            if best.is_none_or(|current| decoration.priority() > current.priority()) {
                best = Some(decoration);
            }
        }
        best
    }
}

/// A multi-step Git operation that changes the repository state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitOperation {
    Merge,
    Rebase,
    CherryPick,
    Revert,
    Bisect,
}

impl GitOperation {
    pub fn label(self) -> &'static str {
        match self {
            Self::Merge => "Merging",
            Self::Rebase => "Rebasing",
            Self::CherryPick => "Cherry-picking",
            Self::Revert => "Reverting",
            Self::Bisect => "Bisecting",
        }
    }
}

/// A running Git command, used to label the spinner in the Source Control UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitTask {
    Stage,
    Unstage,
    Discard,
    Commit,
    Amend,
    CommitPush,
    CommitSync,
    Init,
    Fetch,
    Pull,
    Push,
    Sync,
    Checkout,
    CreateBranch,
    DeleteBranch,
    Merge,
    Resolve,
    RemoveRepository,
    Ignore,
}

impl GitTask {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stage => "Staging",
            Self::Unstage => "Unstaging",
            Self::Discard => "Discarding",
            Self::Commit => "Committing",
            Self::Amend => "Amending",
            Self::CommitPush => "Committing and pushing",
            Self::CommitSync => "Committing and syncing",
            Self::Init => "Initializing repository",
            Self::Fetch => "Fetching",
            Self::Pull => "Pulling",
            Self::Push => "Pushing",
            Self::Sync => "Syncing",
            Self::Checkout => "Checking out",
            Self::CreateBranch => "Creating branch",
            Self::DeleteBranch => "Deleting branch",
            Self::Merge => "Merging",
            Self::Resolve => "Resolving conflicts",
            Self::RemoveRepository => "Removing Git",
            Self::Ignore => "Updating .gitignore",
        }
    }
}

/// What to do when a commit succeeds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CommitAfter {
    /// Only commit.
    #[default]
    Nothing,
    /// Commit, then push the current branch.
    Push,
    /// Commit, then pull and push.
    Sync,
}

/// A repository operation that can be executed on a worker thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitAction {
    Stage(Vec<PathBuf>),
    Unstage(Vec<PathBuf>),
    StageAll,
    UnstageAll,
    Discard(Vec<PathBuf>),
    Commit {
        message: String,
        amend: bool,
        /// Optionally push or sync once the commit succeeds.
        after: CommitAfter,
    },
    Init,
    Fetch,
    Pull,
    Push,
    Sync,
    /// Delete the repository's `.git` directory, leaving the working files.
    RemoveRepository,
    /// Append a pattern to the repository's `.gitignore`.
    Ignore(String),
    Checkout(String),
    CreateBranch {
        name: String,
        checkout: bool,
    },
    DeleteBranch(String),
    Merge(String),
    Resolve {
        paths: Vec<PathBuf>,
        resolution: ConflictResolution,
    },
}

/// How to settle the conflict markers in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictResolution {
    /// Keep the version from the current branch.
    Ours,
    /// Keep the version from the branch being merged.
    Theirs,
    /// Keep both sides, current version first.
    Both,
}

impl GitAction {
    pub fn task(&self) -> GitTask {
        match self {
            Self::Stage(_) | Self::StageAll => GitTask::Stage,
            Self::Unstage(_) | Self::UnstageAll => GitTask::Unstage,
            Self::Discard(_) => GitTask::Discard,
            Self::Commit {
                amend: true,
                after: CommitAfter::Nothing,
                ..
            } => GitTask::Amend,
            Self::Commit {
                amend: true,
                after: CommitAfter::Push,
                ..
            } => GitTask::CommitPush,
            Self::Commit {
                amend: true,
                after: CommitAfter::Sync,
                ..
            } => GitTask::CommitSync,
            Self::Commit {
                after: CommitAfter::Push,
                ..
            } => GitTask::CommitPush,
            Self::Commit {
                after: CommitAfter::Sync,
                ..
            } => GitTask::CommitSync,
            Self::Commit { .. } => GitTask::Commit,
            Self::Init => GitTask::Init,
            Self::Fetch => GitTask::Fetch,
            Self::Pull => GitTask::Pull,
            Self::Push => GitTask::Push,
            Self::Sync => GitTask::Sync,
            Self::RemoveRepository => GitTask::RemoveRepository,
            Self::Ignore(_) => GitTask::Ignore,
            Self::Checkout(_) => GitTask::Checkout,
            Self::CreateBranch { .. } => GitTask::CreateBranch,
            Self::DeleteBranch(_) => GitTask::DeleteBranch,
            Self::Merge(_) => GitTask::Merge,
            Self::Resolve { .. } => GitTask::Resolve,
        }
    }

    /// Run this action and return a short human-readable summary.
    pub fn run(&self, root: &Path) -> Result<String, GitError> {
        match self {
            Self::Stage(paths) => {
                if paths.is_empty() {
                    return Ok("Nothing to stage".to_string());
                }
                run_git_with_paths(root, &["add"], paths)?;
                Ok(format!("Staged {} path(s)", paths.len()))
            }
            Self::Unstage(paths) => {
                if paths.is_empty() {
                    return Ok("Nothing to unstage".to_string());
                }
                unstage_paths(root, paths)?;
                Ok(format!("Unstaged {} path(s)", paths.len()))
            }
            Self::StageAll => {
                run_git_message(root, &["add", "-A", "--", "."])?;
                Ok("Staged all changes".to_string())
            }
            Self::UnstageAll => {
                unstage_all(root)?;
                Ok("Unstaged all changes".to_string())
            }
            Self::Discard(paths) => discard_paths(root, paths),
            Self::Commit {
                message,
                amend,
                after,
            } => {
                let message = message.trim();
                if message.is_empty() && !*amend {
                    return Err(GitError::Failed("enter a commit message".to_string()));
                }
                // Like the reference's smart commit: when nothing is staged,
                // stage every change so the typed message commits them all.
                if !*amend && !has_staged_changes(root)? {
                    run_git_message(root, &["add", "-A", "--", "."])?;
                }
                let mut command = base_command(root);
                command.arg("commit");
                if *amend {
                    command.arg("--amend");
                }
                if message.is_empty() {
                    command.arg("--no-edit");
                } else {
                    command.arg("-m").arg(message);
                }
                let committed = finish_message(command)?;
                match after {
                    CommitAfter::Nothing => Ok(if committed.is_empty() {
                        "Committed changes".to_string()
                    } else {
                        committed
                    }),
                    CommitAfter::Push => {
                        let pushed = push(root)?;
                        Ok(join_summaries(
                            &committed,
                            &pushed,
                            "Committed and pushed",
                        ))
                    }
                    CommitAfter::Sync => {
                        let synced = sync(root)?;
                        Ok(join_summaries(
                            &committed,
                            &synced,
                            "Committed and synced",
                        ))
                    }
                }
            }
            Self::Init => {
                let message = run_git_message(root, &["init"])?;
                if message.is_empty() {
                    Ok("Initialized Git repository".to_string())
                } else {
                    Ok(message)
                }
            }
            Self::Fetch => {
                let message = run_git_message(root, &["fetch", "--all", "--prune"])?;
                Ok(if message.is_empty() {
                    "Fetched remote updates".to_string()
                } else {
                    message
                })
            }
            Self::Pull => {
                let message = run_git_message(root, &["pull"])?;
                Ok(if message.is_empty() {
                    "Pulled remote changes".to_string()
                } else {
                    message
                })
            }
            Self::Push => {
                let message = push(root)?;
                Ok(if message.is_empty() {
                    "Pushed commits".to_string()
                } else {
                    message
                })
            }
            Self::Sync => sync(root),
            Self::RemoveRepository => remove_repository(root),
            Self::Ignore(pattern) => ignore_pattern(root, pattern),
            Self::Checkout(name) => {
                validate_branch_name(name)?;
                let message = run_git_message(root, &["checkout", name])?;
                Ok(if message.is_empty() {
                    format!("Checked out {name}")
                } else {
                    message
                })
            }
            Self::CreateBranch { name, checkout } => {
                validate_branch_name(name)?;
                let args: Vec<&str> = if *checkout {
                    vec!["checkout", "-b", name]
                } else {
                    vec!["branch", name]
                };
                let message = run_git_message(root, &args)?;
                Ok(if message.is_empty() {
                    format!("Created branch {name}")
                } else {
                    message
                })
            }
            Self::DeleteBranch(name) => {
                validate_branch_name(name)?;
                let message = run_git_message(root, &["branch", "-d", name])?;
                Ok(if message.is_empty() {
                    format!("Deleted branch {name}")
                } else {
                    message
                })
            }
            Self::Merge(name) => {
                validate_branch_name(name)?;
                let message = run_git_message(root, &["merge", name])?;
                Ok(if message.is_empty() {
                    format!("Merged {name}")
                } else {
                    message
                })
            }
            Self::Resolve { paths, resolution } => resolve_conflicts(root, paths, *resolution),
        }
    }
}

/// One local branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitBranch {
    pub name: String,
    pub current: bool,
    pub upstream: Option<String>,
}

/// What a decoration on a commit points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitRefKind {
    /// A symbolic reference such as `HEAD` on a detached checkout.
    Head,
    LocalBranch,
    RemoteBranch,
    Tag,
}

/// A branch, remote branch or tag that points at a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRef {
    /// Display name, without the `HEAD ->` or `tag:` prefixes.
    pub name: String,
    pub kind: GitRefKind,
    /// Whether `HEAD` currently points at this reference.
    pub head: bool,
}

/// One commit from `git log`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitCommit {
    pub id: String,
    pub short: String,
    pub author: String,
    pub date: String,
    pub subject: String,
    /// Branches, remotes and tags pointing at this commit, in Git's order.
    pub refs: Vec<GitRef>,
}

/// One annotated line from `git blame`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitBlameLine {
    pub line: usize,
    pub hash: String,
    pub author: String,
    pub date: String,
    pub content: String,
}

/// Side-by-side contents for the diff editor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitDiff {
    pub original: String,
    pub modified: String,
    pub binary: bool,
    pub staged: bool,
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

/// Read porcelain v2 status for the repository containing `root`.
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
    let repository = fs::canonicalize(top).unwrap_or_else(|_| PathBuf::from(top));

    let output = run_git(
        &repository,
        &[
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--untracked-files=all",
        ],
    )?;

    let mut statuses = parse_status(&repository, &output)?;
    statuses.operation = operation_state(&repository);
    Ok(statuses)
}

fn parse_status(repository: &Path, output: &[u8]) -> Result<GitStatuses, GitError> {
    let mut statuses = GitStatuses {
        root: Some(repository.to_path_buf()),
        ..GitStatuses::default()
    };

    let records: Vec<&[u8]> = output.split(|byte| *byte == 0).collect();
    let mut index = 0;
    while index < records.len() {
        let record = records[index];
        index += 1;
        if record.is_empty() {
            continue;
        }
        if record[0] == b'#' {
            parse_header(&mut statuses, record);
            continue;
        }
        match record[0] {
            b'1' => {
                if let Some((xy, path)) = ordinary_record(record, 9) {
                    insert_path(
                        &mut statuses,
                        repository,
                        path,
                        GitFileStatus::new(map_code(xy[0]), map_code(xy[1])),
                        None,
                    );
                }
            }
            b'2' => {
                let original = records.get(index).copied().unwrap_or_default();
                index += 1;
                if let Some((xy, path)) = ordinary_record(record, 10) {
                    let original = if original.is_empty() {
                        None
                    } else {
                        Some(repository.join(String::from_utf8_lossy(original).as_ref()))
                    };
                    insert_path(
                        &mut statuses,
                        repository,
                        path,
                        GitFileStatus::new(map_code(xy[0]), map_code(xy[1])),
                        original,
                    );
                }
            }
            b'u' => {
                if let Some((_, path)) = ordinary_record(record, 11) {
                    insert_path(
                        &mut statuses,
                        repository,
                        path,
                        GitFileStatus::new(None, Some(GitStatus::Conflicted)),
                        None,
                    );
                }
            }
            b'?' => {
                let path = record.get(2..).unwrap_or_default();
                insert_path(
                    &mut statuses,
                    repository,
                    path,
                    GitFileStatus::new(None, Some(GitStatus::Untracked)),
                    None,
                );
            }
            b'!' => {
                let path = record.get(2..).unwrap_or_default();
                insert_path(
                    &mut statuses,
                    repository,
                    path,
                    GitFileStatus::new(None, Some(GitStatus::Ignored)),
                    None,
                );
            }
            _ => {}
        }
    }

    Ok(statuses)
}

fn parse_header(statuses: &mut GitStatuses, record: &[u8]) {
    let text = String::from_utf8_lossy(record);
    let Some(header) = text.strip_prefix("# ") else {
        return;
    };
    if let Some(value) = header.strip_prefix("branch.head ") {
        let value = value.trim();
        if value == "(detached)" || value.is_empty() {
            statuses.detached = true;
            statuses.branch = None;
        } else {
            statuses.detached = false;
            statuses.branch = Some(value.to_string());
        }
    } else if let Some(value) = header.strip_prefix("branch.upstream ") {
        let value = value.trim();
        if !value.is_empty() {
            statuses.upstream = Some(value.to_string());
        }
    } else if let Some(value) = header.strip_prefix("branch.ab ") {
        for field in value.split_whitespace() {
            if let Some(ahead) = field.strip_prefix('+') {
                statuses.ahead = ahead.parse().unwrap_or(0);
            } else if let Some(behind) = field.strip_prefix('-') {
                statuses.behind = behind.parse().unwrap_or(0);
            }
        }
    }
}

/// Split a porcelain v2 record into its `XY` field and path.
///
/// The record format puts a variable number of metadata fields before the
/// path, so the caller supplies the total number of space-separated fields.
fn ordinary_record(record: &[u8], fields: usize) -> Option<(&[u8], &[u8])> {
    let mut parts = record.splitn(fields, |byte| *byte == b' ');
    parts.next()?; // record type
    let xy = parts.next()?;
    if xy.len() < 2 {
        return None;
    }
    for _ in 2..fields - 1 {
        parts.next()?;
    }
    let path = parts.next()?;
    Some((xy, path))
}

fn insert_path(
    statuses: &mut GitStatuses,
    repository: &Path,
    path: &[u8],
    status: GitFileStatus,
    original: Option<PathBuf>,
) {
    if path.is_empty() {
        return;
    }
    let path = String::from_utf8_lossy(path);
    if path.is_empty() {
        return;
    }
    if status.index.is_none() && status.worktree.is_none() {
        return;
    }
    let path = repository.join(path.as_ref());
    if let Some(original) = original {
        statuses.renamed_from.insert(path.clone(), original);
    }
    statuses.files.insert(path, status);
}

fn map_code(code: u8) -> Option<GitStatus> {
    match code {
        b'M' | b'T' => Some(GitStatus::Modified),
        b'A' => Some(GitStatus::Added),
        b'D' => Some(GitStatus::Deleted),
        b'R' => Some(GitStatus::Renamed),
        b'C' => Some(GitStatus::Copied),
        b'U' => Some(GitStatus::Conflicted),
        b'?' => Some(GitStatus::Untracked),
        b'!' => Some(GitStatus::Ignored),
        _ => None,
    }
}

fn operation_state(root: &Path) -> Option<GitOperation> {
    let output = run_git(root, &["rev-parse", "--git-dir"]).ok()?;
    let text = String::from_utf8_lossy(&output);
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let git_dir = PathBuf::from(text);
    let git_dir = if git_dir.is_absolute() {
        git_dir
    } else {
        root.join(git_dir)
    };
    if git_dir.join("MERGE_HEAD").is_file() {
        Some(GitOperation::Merge)
    } else if git_dir.join("rebase-merge").is_dir() || git_dir.join("rebase-apply").is_dir() {
        Some(GitOperation::Rebase)
    } else if git_dir.join("CHERRY_PICK_HEAD").is_file() {
        Some(GitOperation::CherryPick)
    } else if git_dir.join("REVERT_HEAD").is_file() {
        Some(GitOperation::Revert)
    } else if git_dir.join("BISECT_LOG").is_file() {
        Some(GitOperation::Bisect)
    } else {
        None
    }
}

/// List local branches.
pub fn branches(root: impl AsRef<Path>) -> Result<Vec<GitBranch>, GitError> {
    let output = run_git(
        root.as_ref(),
        &[
            "for-each-ref",
            "--format=%(refname:short)%09%(HEAD)%09%(upstream:short)",
            "refs/heads",
        ],
    )?;
    let text = String::from_utf8_lossy(&output);
    let mut branches = Vec::new();
    for line in text.lines() {
        let mut fields = line.split('\t');
        let Some(name) = fields.next().map(str::trim) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let current = fields.next().map(str::trim) == Some("*");
        let upstream = fields
            .next()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        branches.push(GitBranch {
            name: name.to_string(),
            current,
            upstream,
        });
    }
    Ok(branches)
}

/// Recent commits, newest first.
///
/// With `all_branches` disabled the log follows `HEAD`, matching the source
/// control graph's automatic scope. Enabling it shows every local and remote
/// branch, which is what the scope picker asks for.
pub fn history(
    root: impl AsRef<Path>,
    limit: usize,
    all_branches: bool,
) -> Result<Vec<GitCommit>, GitError> {
    let count = format!("--max-count={}", limit.max(1));
    let mut arguments = vec!["log", &count];
    if all_branches {
        arguments.push("--all");
    }
    arguments.push("--pretty=format:%H%x1f%h%x1f%an%x1f%ar%x1f%s%x1f%D");
    let output = match run_git(root.as_ref(), &arguments) {
        Ok(output) => output,
        Err(GitError::Failed(message))
            if message.contains("does not have any commits")
                || message.contains("unknown revision") =>
        {
            return Ok(Vec::new());
        }
        Err(error) => return Err(error),
    };

    Ok(parse_commit_lines(&String::from_utf8_lossy(&output)))
}

/// Commits that exist upstream but not in `HEAD`.
pub fn incoming(root: impl AsRef<Path>, limit: usize) -> Result<Vec<GitCommit>, GitError> {
    let count = format!("--max-count={}", limit.max(1));
    let arguments = [
        "log",
        "HEAD..@{u}",
        &count,
        "--pretty=format:%H%x1f%h%x1f%an%x1f%ar%x1f%s%x1f%D",
    ];
    let output = match run_git(root.as_ref(), &arguments) {
        Ok(output) => output,
        Err(GitError::Failed(message))
            if message.contains("no upstream")
                || message.contains("unknown revision")
                || message.contains("does not have any commits") =>
        {
            return Ok(Vec::new());
        }
        Err(error) => return Err(error),
    };
    Ok(parse_commit_lines(&String::from_utf8_lossy(&output)))
}

fn parse_commit_lines(text: &str) -> Vec<GitCommit> {
    let mut commits = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\u{1f}').collect();
        if fields.len() < 5 {
            continue;
        }
        commits.push(GitCommit {
            id: fields[0].to_string(),
            short: fields[1].to_string(),
            author: fields[2].to_string(),
            date: fields[3].to_string(),
            subject: fields[4].to_string(),
            refs: parse_refs(fields.get(5).copied().unwrap_or_default()),
        });
    }
    commits
}

/// Parse the `%D` decoration field into displayable refs.
fn parse_refs(decorations: &str) -> Vec<GitRef> {
    let mut refs = Vec::new();
    for decoration in decorations.split(',').map(str::trim) {
        if decoration.is_empty() {
            continue;
        }
        if let Some(tag) = decoration.strip_prefix("tag: ") {
            let name = tag.strip_prefix("refs/tags/").unwrap_or(tag);
            refs.push(GitRef {
                name: name.to_string(),
                kind: GitRefKind::Tag,
                head: false,
            });
            continue;
        }
        let (head, name) = match decoration.strip_prefix("HEAD -> ") {
            Some(name) => (true, name),
            None => (false, decoration),
        };
        if name == "HEAD" {
            refs.push(GitRef {
                name: name.to_string(),
                kind: GitRefKind::Head,
                head: true,
            });
            continue;
        }
        let kind = if name.contains('/') {
            GitRefKind::RemoteBranch
        } else {
            GitRefKind::LocalBranch
        };
        refs.push(GitRef {
            name: name.strip_prefix("refs/heads/").unwrap_or(name).to_string(),
            kind,
            head,
        });
    }
    refs
}

/// Annotate every line of a file with the last commit that changed it.
pub fn blame(root: impl AsRef<Path>, path: &Path) -> Result<Vec<GitBlameLine>, GitError> {
    let root = root.as_ref();
    let relative = relative_path(root, path)?;
    let relative = relative.to_string_lossy();
    let output = run_git(
        root,
        &["blame", "--line-porcelain", "--", relative.as_ref()],
    )?;

    let text = String::from_utf8_lossy(&output);
    let mut lines = Vec::new();
    let mut hash = String::new();
    let mut author = String::new();
    let mut date = String::new();
    for line in text.lines() {
        if let Some(content) = line.strip_prefix('\t') {
            lines.push(GitBlameLine {
                line: lines.len() + 1,
                hash: hash.clone(),
                author: author.clone(),
                date: date.clone(),
                content: content.to_string(),
            });
            continue;
        }
        if line.len() >= 40 && line.as_bytes()[..40].iter().all(u8::is_ascii_hexdigit) {
            hash = line[..40].to_string();
        } else if let Some(value) = line.strip_prefix("author ") {
            author = value.to_string();
        } else if let Some(value) = line.strip_prefix("author-time ") {
            if let Ok(seconds) = value.trim().parse::<i64>() {
                date = format_epoch_date(seconds);
            }
        }
    }
    Ok(lines)
}

/// Read the original and modified contents for the diff editor.
pub fn diff(root: impl AsRef<Path>, path: &Path, staged: bool) -> Result<GitDiff, GitError> {
    let root = root.as_ref();
    let relative = relative_path(root, path)?;
    let relative = relative.to_string_lossy();
    let head = show_revision(root, "HEAD", relative.as_ref()).unwrap_or_default();
    let index = show_revision(root, "", relative.as_ref()).unwrap_or_default();

    let (original, modified) = if staged {
        (head, index)
    } else if path.exists() {
        (index, fs::read(path).unwrap_or_default())
    } else {
        (head, Vec::new())
    };

    let binary = is_binary(&original) || is_binary(&modified);
    if original.len() > MAX_DIFF_BYTES || modified.len() > MAX_DIFF_BYTES {
        return Err(GitError::Failed(
            "the file is too large to display a diff".to_string(),
        ));
    }
    Ok(GitDiff {
        original: if binary {
            String::new()
        } else {
            String::from_utf8_lossy(&original).into_owned()
        },
        modified: if binary {
            String::new()
        } else {
            String::from_utf8_lossy(&modified).into_owned()
        },
        binary,
        staged,
    })
}

const MAX_DIFF_BYTES: usize = 4 * 1024 * 1024;

fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8_000).any(|byte| *byte == 0)
}

fn show_revision(root: &Path, revision: &str, path: &str) -> Result<Vec<u8>, GitError> {
    let object = if revision.is_empty() {
        format!(":{path}")
    } else {
        format!("{revision}:{path}")
    };
    run_git(root, &["show", &object])
}

fn unstage_paths(root: &Path, paths: &[PathBuf]) -> Result<(), GitError> {
    if run_git_with_paths(root, &["restore", "--staged"], paths).is_ok() {
        return Ok(());
    }
    if run_git_with_paths(root, &["reset", "-q", "HEAD"], paths).is_ok() {
        return Ok(());
    }
    run_git_with_paths(root, &["rm", "--cached", "-r", "--ignore-unmatch"], paths)?;
    Ok(())
}

fn unstage_all(root: &Path) -> Result<(), GitError> {
    if run_git(root, &["restore", "--staged", "--", "."]).is_ok() {
        return Ok(());
    }
    if run_git(root, &["reset", "-q", "HEAD", "--", "."]).is_ok() {
        return Ok(());
    }
    run_git(
        root,
        &["rm", "--cached", "-r", "--ignore-unmatch", "--", "."],
    )?;
    Ok(())
}

/// Push the current branch, publishing it to `origin` when it has no upstream.
fn push(root: &Path) -> Result<String, GitError> {
    match run_git_message(root, &["push"]) {
        Ok(message) => Ok(message),
        Err(GitError::Failed(message)) if message.contains("has no upstream branch") => {
            let output = run_git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
            let branch = String::from_utf8_lossy(&output).trim().to_string();
            if branch.is_empty() {
                return Err(GitError::Failed(
                    "cannot publish a detached HEAD".to_string(),
                ));
            }
            let message = run_git_message(root, &["push", "--set-upstream", "origin", &branch])?;
            Ok(if message.is_empty() {
                format!("Published {branch}")
            } else {
                message
            })
        }
        Err(error) => Err(error),
    }
}

/// Whether the index holds changes relative to `HEAD`.
fn has_staged_changes(root: &Path) -> Result<bool, GitError> {
    let output = run_git(root, &["diff", "--cached", "--name-only"])?;
    Ok(!String::from_utf8_lossy(&output).trim().is_empty())
}

/// Pull with autostash, then push. Returns a combined summary.
fn sync(root: &Path) -> Result<String, GitError> {
    let pull = match run_git_message(root, &["pull", "--autostash"]) {
        Ok(message) => message,
        Err(GitError::Failed(message))
            if message.contains("There is no tracking information")
                || message.contains("no upstream branch") =>
        {
            String::new()
        }
        Err(error) => return Err(error),
    };
    let pushed = push(root)?;
    Ok(join_summaries(&pull, &pushed, "Synchronized changes"))
}

/// Join non-empty command summaries, falling back to `fallback`.
fn join_summaries(first: &str, second: &str, fallback: &str) -> String {
    let parts: Vec<&str> = [first.trim(), second.trim()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        fallback.to_string()
    } else {
        parts.join("\n")
    }
}

/// Delete the repository's `.git` directory while keeping the working files.
fn remove_repository(root: &Path) -> Result<String, GitError> {
    let output = run_git(root, &["rev-parse", "--show-toplevel"])?;
    let top = String::from_utf8_lossy(&output).trim().to_string();
    if top.is_empty() {
        return Err(GitError::NotARepository);
    }
    let git = Path::new(&top).join(".git");
    if git.is_dir() {
        fs::remove_dir_all(&git).map_err(GitError::Io)?;
    } else if git.is_file() {
        fs::remove_file(&git).map_err(GitError::Io)?;
    }
    Ok("Git removed from this folder".to_string())
}

/// Append `pattern` to `.gitignore`, ignoring duplicates.
fn ignore_pattern(root: &Path, pattern: &str) -> Result<String, GitError> {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return Err(GitError::Failed("enter a path to ignore".to_string()));
    }
    let output = run_git(root, &["rev-parse", "--show-toplevel"])?;
    let top = String::from_utf8_lossy(&output).trim().to_string();
    if top.is_empty() {
        return Err(GitError::NotARepository);
    }
    let path = Path::new(&top).join(".gitignore");
    let mut text = fs::read_to_string(&path).unwrap_or_default();
    if text.lines().any(|line| line.trim() == pattern) {
        return Ok(format!("{pattern} is already in .gitignore"));
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(pattern);
    text.push('\n');
    fs::write(&path, text).map_err(GitError::Io)?;
    Ok(format!("{pattern} added to .gitignore"))
}

fn discard_paths(root: &Path, paths: &[PathBuf]) -> Result<String, GitError> {
    if paths.is_empty() {
        return Ok("Nothing to discard".to_string());
    }
    let statuses = status(root)?;
    let mut restore = Vec::new();
    let mut restore_originals = Vec::new();
    let mut remove = Vec::new();
    for path in paths {
        let entry = statuses.file_status_for(path);
        if entry.is_some_and(|status| status.worktree == Some(GitStatus::Ignored)) {
            continue;
        }
        if let Some(original) = statuses.renamed_from_for(path) {
            // A staged rename is undone by restoring the original path and
            // removing the new one from both the index and the working tree.
            restore_originals.push(original.clone());
            remove.push(path.clone());
            continue;
        }
        let new_file = entry.is_some_and(|status| {
            status.worktree == Some(GitStatus::Untracked) || status.index == Some(GitStatus::Added)
        });
        let conflicted_without_head = entry.is_some_and(GitFileStatus::is_conflicted)
            && !path_in_head(root, path).unwrap_or(false);
        if new_file || conflicted_without_head {
            remove.push(path.clone());
        } else {
            restore.push(path.clone());
        }
    }

    if !restore_originals.is_empty() {
        restore_paths(root, &restore_originals)?;
    }
    if !restore.is_empty() {
        restore_paths(root, &restore)?;
    }
    for path in remove {
        if let Ok(relative) = relative_path(root, &path) {
            let relative = relative.to_string_lossy().into_owned();
            let _ = run_git(
                root,
                &["rm", "--cached", "-r", "--ignore-unmatch", "--", &relative],
            );
        }
        if path.is_dir() {
            fs::remove_dir_all(&path).map_err(GitError::Io)?;
        } else if path.exists() {
            fs::remove_file(&path).map_err(GitError::Io)?;
        }
    }
    Ok(format!("Discarded changes in {} path(s)", paths.len()))
}

/// Settle conflicts in one or more paths and stage the result.
fn resolve_conflicts(
    root: &Path,
    paths: &[PathBuf],
    resolution: ConflictResolution,
) -> Result<String, GitError> {
    if paths.is_empty() {
        return Ok("Nothing to resolve".to_string());
    }
    for path in paths {
        let relative = relative_path(root, path)?;
        let relative = relative.to_string_lossy().into_owned();
        match resolution {
            ConflictResolution::Ours | ConflictResolution::Theirs => {
                let side = if resolution == ConflictResolution::Ours {
                    "--ours"
                } else {
                    "--theirs"
                };
                run_git(root, &["checkout", side, "--", &relative])?;
                run_git(root, &["add", "--", &relative])?;
            }
            ConflictResolution::Both => {
                let text = fs::read_to_string(path).map_err(GitError::Io)?;
                let merged = accept_both_sides(&text).ok_or_else(|| {
                    GitError::Failed(format!(
                        "{} has no complete conflict markers",
                        path.display()
                    ))
                })?;
                fs::write(path, merged).map_err(GitError::Io)?;
                run_git(root, &["add", "--", &relative])?;
            }
        }
    }
    Ok(format!("Resolved {} conflict(s)", paths.len()))
}

/// Replace every conflict block with both sides, current side first.
///
/// `merge.conflictStyle` may be `diff3` or `zdiff3`, so the optional base
/// section between `|||||||` and `=======` is skipped.
fn accept_both_sides(text: &str) -> Option<String> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Section {
        Normal,
        Ours,
        Base,
        Theirs,
    }

    let mut section = Section::Normal;
    let mut ours = String::new();
    let mut theirs = String::new();
    let mut output = String::new();
    let mut found = false;
    for line in text.split_inclusive('\n') {
        let marker = line.trim_end_matches(['\r', '\n']);
        match section {
            Section::Normal => {
                if is_conflict_marker(marker, "<<<<<<<") {
                    section = Section::Ours;
                    found = true;
                    ours.clear();
                    theirs.clear();
                } else {
                    output.push_str(line);
                }
            }
            Section::Ours => {
                if is_conflict_marker(marker, "|||||||") {
                    section = Section::Base;
                } else if marker == "=======" {
                    section = Section::Theirs;
                } else if is_conflict_marker(marker, ">>>>>>>") {
                    output.push_str(&ours);
                    section = Section::Normal;
                } else {
                    ours.push_str(line);
                }
            }
            Section::Base => {
                if marker == "=======" {
                    section = Section::Theirs;
                } else if is_conflict_marker(marker, ">>>>>>>") {
                    output.push_str(&ours);
                    section = Section::Normal;
                }
            }
            Section::Theirs => {
                if is_conflict_marker(marker, ">>>>>>>") {
                    output.push_str(&ours);
                    output.push_str(&theirs);
                    section = Section::Normal;
                } else {
                    theirs.push_str(line);
                }
            }
        }
    }
    if section != Section::Normal {
        return None;
    }
    found.then_some(output)
}

fn is_conflict_marker(line: &str, marker: &str) -> bool {
    line.strip_prefix(marker)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

/// Restore paths from `HEAD`, falling back to a forced checkout for unmerged
/// paths, where `git restore` refuses to act.
fn restore_paths(root: &Path, paths: &[PathBuf]) -> Result<(), GitError> {
    if run_git_with_paths(
        root,
        &["restore", "--source=HEAD", "--staged", "--worktree"],
        paths,
    )
    .is_ok()
    {
        return Ok(());
    }
    run_git_with_paths(root, &["checkout", "-f", "HEAD"], paths)?;
    Ok(())
}

/// Whether a path exists in the `HEAD` tree.
fn path_in_head(root: &Path, path: &Path) -> Result<bool, GitError> {
    let relative = relative_path(root, path)?;
    let object = format!("HEAD:{}", relative.to_string_lossy());
    Ok(run_git(root, &["cat-file", "-e", &object]).is_ok())
}

fn validate_branch_name(name: &str) -> Result<(), GitError> {
    let invalid = name.is_empty()
        || name.starts_with('-')
        || name.starts_with('.')
        || name.ends_with('.')
        || name.ends_with('/')
        || name.ends_with(".lock")
        || name.contains("..")
        || name.contains("@{")
        || name.contains("//")
        || name
            .chars()
            .any(|character| character.is_control() || " ~^:?*[\\".contains(character));
    if invalid {
        return Err(GitError::Failed(format!(
            "'{name}' is not a valid branch name"
        )));
    }
    Ok(())
}

fn relative_path(root: &Path, path: &Path) -> Result<PathBuf, GitError> {
    let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let canonical = canonicalize_allow_missing(path);
    canonical
        .strip_prefix(&canonical_root)
        .or_else(|_| path.strip_prefix(root))
        .map(Path::to_path_buf)
        .map_err(|_| GitError::Failed(format!("{} is outside the repository", path.display())))
}

/// Environment variables handed to every Git process.
///
/// The application sets these after a GitHub sign-in so HTTPS fetches and
/// pushes use the stored token without prompting in a GUI process.
static CREDENTIALS: OnceLock<RwLock<Vec<(String, String)>>> = OnceLock::new();

fn credentials() -> &'static RwLock<Vec<(String, String)>> {
    CREDENTIALS.get_or_init(|| RwLock::new(Vec::new()))
}

/// Replace the credentials applied to future Git commands.
pub fn set_credentials(vars: Vec<(String, String)>) {
    let mut guard = match credentials().write() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = vars;
}

fn apply_credentials(command: &mut Command) {
    let guard = match credentials().read() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    for (key, value) in guard.iter() {
        command.env(key, value);
    }
}

fn base_command(root: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0");
    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        command.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    }
    apply_credentials(&mut command);
    command
}

fn run_git(root: &Path, arguments: &[&str]) -> Result<Vec<u8>, GitError> {
    let mut command = base_command(root);
    command.args(arguments);
    finish(command)
}

fn run_git_message(root: &Path, arguments: &[&str]) -> Result<String, GitError> {
    let mut command = base_command(root);
    command.args(arguments);
    finish_message(command)
}

fn run_git_with_paths(
    root: &Path,
    arguments: &[&str],
    paths: &[PathBuf],
) -> Result<Vec<u8>, GitError> {
    let mut command = base_command(root);
    command.args(arguments);
    command.arg("--");
    for path in paths {
        let relative = relative_path(root, path)?;
        command.arg(relative);
    }
    finish(command)
}

fn finish(mut command: Command) -> Result<Vec<u8>, GitError> {
    let output = command.output().map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            GitError::Unavailable
        } else {
            GitError::Io(error)
        }
    })?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    Err(failure(&output))
}

fn finish_message(mut command: Command) -> Result<String, GitError> {
    let output = command.output().map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            GitError::Unavailable
        } else {
            GitError::Io(error)
        }
    })?;
    if output.status.success() {
        return Ok(summarize(&output.stdout, &output.stderr));
    }
    Err(failure(&output))
}

fn summarize(stdout: &[u8], stderr: &[u8]) -> String {
    let mut text = String::new();
    let stdout = String::from_utf8_lossy(stdout);
    let stderr = String::from_utf8_lossy(stderr);
    for part in [stdout.trim(), stderr.trim()] {
        if part.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(part);
    }
    if text.len() > 2_000 {
        text.truncate(2_000);
        text.push('\u{2026}');
    }
    text
}

fn failure(output: &std::process::Output) -> GitError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let message = stderr.trim();
    if message.contains("not a git repository") || message.contains("not a work tree") {
        return GitError::NotARepository;
    }
    if message.is_empty() {
        return GitError::Failed(format!("git exited with status {}", output.status));
    }
    GitError::Failed(message.to_string())
}

fn format_epoch_date(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Convert days since the Unix epoch to a Gregorian date.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month as u32, day as u32)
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
    apply_credentials(&mut command);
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
        // Keep test files byte-for-byte stable on Windows, where the runner's
        // global core.autocrlf would otherwise rewrite LF as CRLF.
        git(directory.path(), &["config", "core.autocrlf", "false"]);
        git(directory.path(), &["config", "core.eol", "lf"]);
        fs::write(directory.path().join("tracked.txt"), "one\n").expect("tracked");
        fs::write(directory.path().join("removed.txt"), "gone\n").expect("removed");
        git(directory.path(), &["add", "."]);
        git(directory.path(), &["commit", "--quiet", "-m", "initial"]);
        Some(directory)
    }

    fn conflicting_repository() -> Option<(tempfile::TempDir, PathBuf)> {
        let directory = repository()?;
        let path = directory.path().join("tracked.txt");
        let output = Command::new("git")
            .current_dir(directory.path())
            .args(["symbolic-ref", "--short", "HEAD"])
            .output()
            .expect("current branch");
        let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();

        git(directory.path(), &["checkout", "-b", "other"]);
        fs::write(&path, "theirs\n").expect("theirs");
        git(directory.path(), &["commit", "--quiet", "-am", "theirs"]);
        git(directory.path(), &["checkout", &branch]);
        fs::write(&path, "ours\n").expect("ours");
        git(directory.path(), &["commit", "--quiet", "-am", "ours"]);

        let output = Command::new("git")
            .current_dir(directory.path())
            .args(["merge", "other"])
            .output()
            .expect("merge");
        assert!(!output.status.success(), "the merge should conflict");
        Some((directory, path))
    }

    #[test]
    fn ignored_files_have_no_badge_but_every_other_status_does() {
        assert_eq!(GitStatus::Ignored.badge(), None);
        for status in [
            GitStatus::Untracked,
            GitStatus::Modified,
            GitStatus::Added,
            GitStatus::Deleted,
            GitStatus::Renamed,
            GitStatus::Copied,
            GitStatus::Conflicted,
        ] {
            assert_eq!(status.badge(), Some(status.letter()));
        }
    }

    #[test]
    fn resolves_conflicts_with_the_current_side() {
        let Some((directory, path)) = conflicting_repository() else {
            return;
        };
        GitAction::Resolve {
            paths: vec![path.clone()],
            resolution: ConflictResolution::Ours,
        }
        .run(directory.path())
        .expect("resolve");
        assert_eq!(fs::read_to_string(&path).unwrap(), "ours\n");
        let statuses = status(directory.path()).expect("status");
        assert!(statuses.is_empty(), "the resolved path should be staged");
    }

    #[test]
    fn resolves_conflicts_with_the_incoming_side() {
        let Some((directory, path)) = conflicting_repository() else {
            return;
        };
        GitAction::Resolve {
            paths: vec![path.clone()],
            resolution: ConflictResolution::Theirs,
        }
        .run(directory.path())
        .expect("resolve");
        assert_eq!(fs::read_to_string(&path).unwrap(), "theirs\n");
        let statuses = status(directory.path()).expect("status");
        let entry = statuses.file_status_for(&path).expect("staged resolution");
        assert!(!entry.is_conflicted());
        assert_eq!(entry.index, Some(GitStatus::Modified));
    }

    #[test]
    fn resolves_conflicts_with_both_sides() {
        let Some((directory, path)) = conflicting_repository() else {
            return;
        };
        let text = fs::read_to_string(&path).expect("conflicted file");
        assert!(text.contains("<<<<<<<"), "expected conflict markers");
        assert!(text.contains("======="), "expected conflict markers");

        GitAction::Resolve {
            paths: vec![path.clone()],
            resolution: ConflictResolution::Both,
        }
        .run(directory.path())
        .expect("resolve");
        assert_eq!(fs::read_to_string(&path).unwrap(), "ours\ntheirs\n");
        let statuses = status(directory.path()).expect("status");
        let entry = statuses.file_status_for(&path).expect("staged resolution");
        assert!(!entry.is_conflicted());
        assert_eq!(entry.index, Some(GitStatus::Modified));
    }

    #[test]
    fn both_sides_skips_a_diff3_base_section() {
        let text = "before\n<<<<<<< HEAD\nours\n||||||| base\nbase\n=======\ntheirs\n>>>>>>> other\nafter\n";
        assert_eq!(
            accept_both_sides(text).as_deref(),
            Some("before\nours\ntheirs\nafter\n")
        );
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
        assert!(statuses.branch.is_some());
        assert!(statuses.root.is_some());
        assert!(statuses.is_repository());
    }

    #[test]
    fn clean_repository_has_no_indicators() {
        let Some(directory) = repository() else {
            return;
        };
        let statuses = status(directory.path()).expect("status");
        assert!(statuses.is_empty());
        assert_eq!(statuses.staged_count(), 0);
        assert_eq!(statuses.unstaged_count(), 0);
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
    fn staged_and_unstaged_states_are_separate() {
        let Some(directory) = repository() else {
            return;
        };
        let path = directory.path().join("tracked.txt");
        fs::write(&path, "two\n").expect("modify");
        git(directory.path(), &["add", "tracked.txt"]);
        fs::write(&path, "three\n").expect("modify again");

        let statuses = status(directory.path()).expect("status");
        let entry = statuses.file_status_for(&path).expect("entry");
        assert_eq!(entry.index, Some(GitStatus::Modified));
        assert_eq!(entry.worktree, Some(GitStatus::Modified));
        assert_eq!(statuses.staged_count(), 1);
        assert_eq!(statuses.unstaged_count(), 1);
        assert_eq!(entry.decoration(), Some(GitStatus::Modified));
    }

    #[test]
    fn folders_inherit_the_strongest_descendant_status() {
        let Some(directory) = repository() else {
            return;
        };
        fs::create_dir(directory.path().join("src")).expect("src");
        fs::write(
            directory.path().join("src").join("main.rs"),
            "fn main() {}\n",
        )
        .expect("main");
        fs::write(directory.path().join("src").join("new.rs"), "fn new() {}\n").expect("new");
        git(directory.path(), &["add", "src/main.rs"]);
        fs::write(
            directory.path().join("src").join("main.rs"),
            "fn main() { changed(); }\n",
        )
        .expect("modify");

        let statuses = status(directory.path()).expect("status");
        assert_eq!(
            statuses.status_for(&directory.path().join("src")),
            Some(GitStatus::Modified)
        );
    }

    #[test]
    fn stages_and_unstages_paths() {
        let Some(directory) = repository() else {
            return;
        };
        let path = directory.path().join("tracked.txt");
        fs::write(&path, "two\n").expect("modify");
        GitAction::Stage(vec![path.clone()])
            .run(directory.path())
            .expect("stage");
        let statuses = status(directory.path()).expect("status");
        assert_eq!(
            statuses
                .file_status_for(&path)
                .and_then(|entry| entry.index),
            Some(GitStatus::Modified)
        );
        assert_eq!(statuses.unstaged_count(), 0);

        GitAction::Unstage(vec![path.clone()])
            .run(directory.path())
            .expect("unstage");
        let statuses = status(directory.path()).expect("status");
        assert_eq!(
            statuses
                .file_status_for(&path)
                .and_then(|entry| entry.worktree),
            Some(GitStatus::Modified)
        );
        assert_eq!(statuses.staged_count(), 0);
    }

    #[test]
    fn commits_and_amends() {
        let Some(directory) = repository() else {
            return;
        };
        let path = directory.path().join("tracked.txt");
        fs::write(&path, "two\n").expect("modify");
        GitAction::StageAll.run(directory.path()).expect("stage");
        GitAction::Commit {
            message: "second".to_string(),
            amend: false,
            after: CommitAfter::Nothing,
        }
        .run(directory.path())
        .expect("commit");
        let statuses = status(directory.path()).expect("status");
        assert!(statuses.is_empty());

        fs::write(&path, "three\n").expect("modify");
        GitAction::StageAll.run(directory.path()).expect("stage");
        GitAction::Commit {
            message: "second amended".to_string(),
            amend: true,
            after: CommitAfter::Nothing,
        }
        .run(directory.path())
        .expect("amend");
        let commits = history(directory.path(), 10, false).expect("history");
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].subject, "second amended");
    }

    #[test]
    fn commits_everything_when_nothing_is_staged() {
        let Some(directory) = repository() else {
            return;
        };
        fs::write(directory.path().join("tracked.txt"), "two\n").expect("modify");
        fs::write(directory.path().join("untracked.txt"), "new\n").expect("untracked");
        GitAction::Commit {
            message: "smart commit".to_string(),
            amend: false,
            after: CommitAfter::Nothing,
        }
        .run(directory.path())
        .expect("commit all");
        let statuses = status(directory.path()).expect("status");
        assert!(statuses.is_empty());
        let commits = history(directory.path(), 10, false).expect("history");
        assert_eq!(commits[0].subject, "smart commit");
    }

    #[test]
    fn adds_patterns_to_gitignore() {
        let Some(directory) = repository() else {
            return;
        };
        let message = GitAction::Ignore("target/".to_string())
            .run(directory.path())
            .expect("ignore");
        assert!(message.contains("target/"));
        let contents = fs::read_to_string(directory.path().join(".gitignore")).expect("read");
        assert!(contents.lines().any(|line| line == "target/"));
        GitAction::Ignore("target/".to_string())
            .run(directory.path())
            .expect("duplicate ignore");
        let contents = fs::read_to_string(directory.path().join(".gitignore")).expect("read");
        assert_eq!(
            contents.lines().filter(|line| *line == "target/").count(),
            1
        );
    }

    #[test]
    fn removes_git_while_keeping_working_files() {
        let Some(directory) = repository() else {
            return;
        };
        GitAction::RemoveRepository
            .run(directory.path())
            .expect("remove repository");
        assert!(!directory.path().join(".git").exists());
        assert!(directory.path().join("tracked.txt").is_file());
        assert!(matches!(
            status(directory.path()),
            Err(GitError::NotARepository)
        ));
    }

    #[test]
    fn push_publishes_a_branch_without_an_upstream() {
        let Some(directory) = repository() else {
            return;
        };
        let remote = tempfile::tempdir().expect("remote");
        git(remote.path(), &["init", "--bare", "--quiet"]);
        git(
            directory.path(),
            &[
                "remote",
                "add",
                "origin",
                remote.path().to_str().expect("utf-8 remote"),
            ],
        );

        GitAction::Push.run(directory.path()).expect("publish");
        let statuses = status(directory.path()).expect("status");
        assert!(
            statuses.upstream.is_some(),
            "push should set the upstream branch"
        );
    }

    #[test]
    fn branches_can_be_created_checked_out_and_deleted() {
        let Some(directory) = repository() else {
            return;
        };
        GitAction::CreateBranch {
            name: "feature".to_string(),
            checkout: true,
        }
        .run(directory.path())
        .expect("create");
        let list = branches(directory.path()).expect("branches");
        assert!(
            list.iter()
                .any(|branch| branch.name == "feature" && branch.current)
        );
        GitAction::Checkout("master".to_string())
            .run(directory.path())
            .or_else(|_| GitAction::Checkout("main".to_string()).run(directory.path()))
            .expect("checkout main");
        GitAction::DeleteBranch("feature".to_string())
            .run(directory.path())
            .expect("delete");
        let list = branches(directory.path()).expect("branches");
        assert!(!list.iter().any(|branch| branch.name == "feature"));
    }

    #[test]
    fn diffs_history_and_blame_are_available() {
        let Some(directory) = repository() else {
            return;
        };
        let path = directory.path().join("tracked.txt");
        let blame = blame(directory.path(), &path).expect("blame");
        assert_eq!(blame.len(), 1);
        assert_eq!(blame[0].author, "Tavryne Test");
        assert_eq!(blame[0].content, "one");

        fs::write(&path, "two\n").expect("modify");
        let diff = diff(directory.path(), &path, false).expect("diff");
        assert_eq!(diff.original, "one\n");
        assert_eq!(diff.modified, "two\n");
        assert!(!diff.binary);

        let commits = history(directory.path(), 10, false).expect("history");
        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].subject, "initial");
    }

    #[test]
    fn history_exposes_branch_and_tag_decorations() {
        let head = parse_refs("HEAD -> main, origin/main, tag: v1.2.3");
        assert_eq!(head.len(), 3);
        assert!(head[0].head);
        assert_eq!(head[0].name, "main");
        assert_eq!(head[0].kind, GitRefKind::LocalBranch);
        assert_eq!(head[1].kind, GitRefKind::RemoteBranch);
        assert_eq!(head[2].kind, GitRefKind::Tag);
        assert_eq!(head[2].name, "v1.2.3");
        assert!(parse_refs("").is_empty());
        assert_eq!(parse_refs("HEAD")[0].kind, GitRefKind::Head);
    }

    #[test]
    fn discards_tracked_and_untracked_changes() {
        let Some(directory) = repository() else {
            return;
        };
        let tracked = directory.path().join("tracked.txt");
        let untracked = directory.path().join("new.txt");
        fs::write(&tracked, "two\n").expect("modify");
        fs::write(&untracked, "new\n").expect("new");

        GitAction::Discard(vec![tracked.clone(), untracked.clone()])
            .run(directory.path())
            .expect("discard");
        assert_eq!(fs::read_to_string(&tracked).unwrap(), "one\n");
        assert!(!untracked.exists());
    }

    #[test]
    fn discards_a_staged_rename() {
        let Some(directory) = repository() else {
            return;
        };
        let original = directory.path().join("tracked.txt");
        let renamed = directory.path().join("moved.txt");
        fs::rename(&original, &renamed).expect("rename");
        git(directory.path(), &["add", "-A"]);

        GitAction::Discard(vec![renamed.clone()])
            .run(directory.path())
            .expect("discard");
        assert!(original.is_file());
        assert_eq!(fs::read_to_string(&original).unwrap(), "one\n");
        assert!(!renamed.exists());
        assert!(status(directory.path()).expect("status").is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn discards_a_staged_rename_through_a_symlinked_root() {
        let Some(directory) = repository() else {
            return;
        };
        let original = directory.path().join("tracked.txt");
        let renamed = directory.path().join("moved.txt");
        fs::rename(&original, &renamed).expect("rename");
        git(directory.path(), &["add", "-A"]);

        let links = tempfile::tempdir().expect("links");
        let linked = links.path().join("repository");
        std::os::unix::fs::symlink(directory.path(), &linked).expect("symlink");

        GitAction::Discard(vec![linked.join("moved.txt")])
            .run(&linked)
            .expect("discard");
        assert!(original.is_file());
        assert_eq!(fs::read_to_string(&original).unwrap(), "one\n");
        assert!(!renamed.exists());
        assert!(status(directory.path()).expect("status").is_empty());
    }

    #[test]
    fn ignores_are_reported_when_requested_by_git() {
        let Some(directory) = repository() else {
            return;
        };
        fs::write(directory.path().join(".gitignore"), "ignored.txt\n").expect("gitignore");
        fs::write(directory.path().join("ignored.txt"), "ignored\n").expect("ignored");
        let output = run_git(
            directory.path(),
            &["status", "--porcelain=v2", "-z", "--ignored=matching"],
        )
        .expect("status");
        let statuses = parse_status(directory.path(), &output).expect("parse");
        assert_eq!(
            statuses.status_for(&directory.path().join("ignored.txt")),
            Some(GitStatus::Ignored)
        );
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

    #[test]
    fn parses_porcelain_v2_records() {
        let output = b"# branch.oid abc\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\0\
1 .M N... 100644 100644 100644 aaaaaaa bbbbbbb src/main.rs\0\
1 A. N... 000000 100644 100644 0000000 ccccccc src/new.rs\0\
2 R. N... 100644 100644 100644 aaaaaaa ddddddd R100 src/renamed.rs\0src/original.rs\0\
u UU N... 100644 100644 100644 100644 aaaaaaa bbbbbbb ccccccc conflict.rs\0\
? notes.txt\0";
        let statuses = parse_status(Path::new("/repo"), output).expect("parse");
        assert_eq!(statuses.branch.as_deref(), Some("main"));
        assert_eq!(statuses.upstream.as_deref(), Some("origin/main"));
        assert_eq!(statuses.ahead, 2);
        assert_eq!(statuses.behind, 1);
        assert_eq!(
            statuses.file_status_for(Path::new("/repo/src/main.rs")),
            Some(&GitFileStatus::new(None, Some(GitStatus::Modified)))
        );
        assert_eq!(
            statuses.file_status_for(Path::new("/repo/src/new.rs")),
            Some(&GitFileStatus::new(Some(GitStatus::Added), None))
        );
        assert_eq!(
            statuses.file_status_for(Path::new("/repo/src/renamed.rs")),
            Some(&GitFileStatus::new(Some(GitStatus::Renamed), None))
        );
        assert_eq!(
            statuses.status_for(Path::new("/repo/conflict.rs")),
            Some(GitStatus::Conflicted)
        );
        assert_eq!(
            statuses.status_for(Path::new("/repo/notes.txt")),
            Some(GitStatus::Untracked)
        );
    }

    #[test]
    fn converts_epoch_dates() {
        assert_eq!(format_epoch_date(0), "1970-01-01");
        assert_eq!(format_epoch_date(1_700_000_000), "2023-11-14");
    }

    #[test]
    fn rejects_unsafe_branch_names() {
        for name in ["", "-x", "a b", "a..b", "a~b", "a:b", "a?", "a*", "a[b"] {
            assert!(
                validate_branch_name(name).is_err(),
                "{name} should be rejected"
            );
        }
        assert!(validate_branch_name("feature/git-status").is_ok());
    }
}
