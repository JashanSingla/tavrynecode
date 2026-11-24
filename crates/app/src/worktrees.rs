//! Git worktree manager state.
//!
//! Worktrees let a second checkout of the repository exist on another branch
//! beside the one the editor already has open. The commands are quick enough
//! to run on the UI thread; the modal shows the error Git reported when one
//! fails.

use std::path::{Path, PathBuf};

use tavryne_agent::worktree::{
    WorktreeEntry, add_worktree, list_worktrees, prune_worktrees, remove_worktree, worktree_base,
};

/// State rendered by the worktree modal.
#[derive(Debug, Default)]
pub struct WorktreeState {
    pub entries: Vec<WorktreeEntry>,
    pub loading: bool,
    pub error: Option<String>,
    pub notice: Option<String>,
    /// Branch typed into the create row.
    pub new_branch: String,
    /// Destination typed into the create row; empty uses the default folder.
    pub new_path: String,
    /// Create the branch when it does not exist yet.
    pub create_branch: bool,
    /// Pass `--force` when removing a checkout with local changes.
    pub force_remove: bool,
    /// Repository the list was read from.
    pub root: Option<PathBuf>,
    loaded: bool,
}

impl crate::Application {
    pub fn worktrees(&self) -> &WorktreeState {
        &self.worktrees
    }

    /// Open the modal and read the list once.
    pub fn open_worktrees(&mut self) {
        self.set_overlay(crate::state::Overlay::Worktrees);
        if !self.worktrees.loaded {
            self.refresh_worktrees();
        }
    }

    /// Read `git worktree list` for the repository root.
    pub fn refresh_worktrees(&mut self) {
        let root = self.git_root().map(Path::to_path_buf).or_else(|| {
            self.workspace()
                .map(|workspace| workspace.root().to_path_buf())
        });
        let Some(root) = root else {
            self.worktrees.error = Some("Open a repository first".to_string());
            self.worktrees.entries.clear();
            self.worktrees.loading = false;
            self.worktrees.loaded = false;
            return;
        };
        match list_worktrees(&root) {
            Ok(entries) => {
                if self.worktrees.new_branch.trim().is_empty() {
                    self.worktrees.new_branch = default_branch(&entries);
                }
                if self.worktrees.new_path.trim().is_empty() {
                    self.worktrees.new_path =
                        worktree_base(&root).join("new").display().to_string();
                }
                self.worktrees.entries = entries;
                self.worktrees.root = Some(root);
                self.worktrees.error = None;
                self.worktrees.loaded = true;
            }
            Err(error) => self.worktrees.error = Some(error),
        }
        self.worktrees.loading = false;
    }

    /// Create a worktree from the fields in the modal.
    pub fn worktree_create(&mut self) {
        self.worktrees.error = None;
        self.worktrees.notice = None;
        let Some(root) = self
            .worktrees
            .root
            .clone()
            .or_else(|| self.git_root().map(Path::to_path_buf))
        else {
            self.worktrees.error = Some("Open a repository first".to_string());
            return;
        };
        let branch = self.worktrees.new_branch.trim().to_string();
        if branch.is_empty() {
            self.worktrees.error = Some("Enter a branch name".to_string());
            return;
        }
        let path = {
            let typed = self.worktrees.new_path.trim();
            if typed.is_empty() {
                worktree_base(&root).join(slug(&branch))
            } else {
                expand_user(typed)
            }
        };
        match add_worktree(&root, &path, &branch, self.worktrees.create_branch) {
            Ok(()) => {
                self.worktrees.notice = Some(format!("Created {} on {branch}", path.display()));
                self.worktrees.new_branch.clear();
                self.worktrees.new_path.clear();
                self.refresh_worktrees();
            }
            Err(error) => self.worktrees.error = Some(error),
        }
    }

    /// Remove one checkout and refresh the list.
    pub fn worktree_remove(&mut self, path: PathBuf) {
        self.worktrees.error = None;
        self.worktrees.notice = None;
        let Some(root) = self.worktrees.root.clone() else {
            self.worktrees.error = Some("Open a repository first".to_string());
            return;
        };
        let force = self.worktrees.force_remove;
        match remove_worktree(&root, &path, force) {
            Ok(()) => {
                self.worktrees.notice = Some(format!("Removed {}", path.display()));
                self.refresh_worktrees();
            }
            Err(error) => self.worktrees.error = Some(error),
        }
    }

    /// Forget checkouts whose folders have been deleted.
    pub fn worktree_prune(&mut self) {
        self.worktrees.error = None;
        let Some(root) = self.worktrees.root.clone() else {
            return;
        };
        match prune_worktrees(&root) {
            Ok(()) => {
                self.worktrees.notice = Some("Pruned stale worktrees".to_string());
                self.refresh_worktrees();
            }
            Err(error) => self.worktrees.error = Some(error),
        }
    }

    /// Follow the modal's path field while the user types a branch name.
    pub fn worktree_suggest_path(&mut self) {
        let Some(root) = self.worktrees.root.clone() else {
            return;
        };
        let branch = self.worktrees.new_branch.trim();
        if branch.is_empty() {
            return;
        }
        self.worktrees.new_path = worktree_base(&root)
            .join(slug(branch))
            .display()
            .to_string();
    }

    /// Replace the branch field from the modal.
    pub fn worktree_set_branch(&mut self, branch: String) {
        self.worktrees.new_branch = branch;
    }

    /// Replace the destination field from the modal.
    pub fn worktree_set_path(&mut self, path: String) {
        self.worktrees.new_path = path;
    }

    /// Toggle whether creation adds `-b`.
    pub fn worktree_set_create_branch(&mut self, create: bool) {
        self.worktrees.create_branch = create;
    }

    /// Toggle `--force` for removal.
    pub fn worktree_set_force_remove(&mut self, force: bool) {
        self.worktrees.force_remove = force;
    }
}

/// Branch name for an empty field: `worktree/1`, `worktree/2`, and so on.
fn default_branch(entries: &[WorktreeEntry]) -> String {
    for index in 1..=99 {
        let candidate = format!("worktree/{index}");
        if !entries
            .iter()
            .any(|entry| entry.branch.as_deref() == Some(candidate.as_str()))
        {
            return candidate;
        }
    }
    "worktree/new".to_string()
}

/// Turn `fix/login-page` into `fix-login-page` for a folder name.
pub fn slug(branch: &str) -> String {
    let mut out = String::with_capacity(branch.len());
    for ch in branch.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            out.push(ch);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "worktree".to_string()
    } else {
        trimmed.to_string()
    }
}

fn expand_user(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return Path::new(&home).join(rest);
        }
    }
    PathBuf::from(path)
}

#[cfg(test)]
mod tests {
    use super::slug;

    #[test]
    fn slugs_keep_readable_branch_names() {
        assert_eq!(slug("fix/login-page"), "fix-login-page");
        assert_eq!(slug("  feature/new  "), "feature-new");
        assert_eq!(slug("a//b"), "a-b");
        assert_eq!(slug("///"), "worktree");
    }
}
