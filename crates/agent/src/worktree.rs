//! Git worktrees and agent accounts.
//!
//! Accounts are per-agent credential directories: the CLI is pointed at one
//! with an environment variable, so several sign-ins can coexist. Worktrees
//! let an agent edit a branch of the repository without touching the checkout
//! the user is looking at.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One signed-in account for an agent family.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    pub name: String,
    /// `"claude"` or `"opencode"`.
    pub family: String,
    /// Directory holding that account's credentials.
    pub dir: PathBuf,
}

/// Which credential family an agent belongs to, if it has switchable accounts.
pub fn family(agent_id: &str) -> Option<&'static str> {
    if agent_id.starts_with("claude") {
        Some("claude")
    } else if crate::catalog::is_opencode(agent_id) {
        Some("opencode")
    } else {
        None
    }
}

/// Environment variable and value that route an agent at `account`.
pub fn account_env(account: &Account) -> (&'static str, PathBuf) {
    match account.family.as_str() {
        "claude" => ("CLAUDE_CONFIG_DIR", account.dir.clone()),
        _ => ("XDG_DATA_HOME", account.dir.clone()),
    }
}

/// Whether the account's directory still looks signed in.
pub fn signed_in(account: &Account) -> bool {
    let has = |path: PathBuf, needles: &[&str]| {
        std::fs::read_to_string(path).is_ok_and(|text| needles.iter().any(|n| text.contains(n)))
    };
    match account.family.as_str() {
        "claude" => {
            account.dir.join(".credentials.json").is_file()
                || has(
                    account.dir.join(".claude.json"),
                    &["\"oauthAccount\"", "\"primaryApiKey\""],
                )
        }
        _ => has(
            account.dir.join("opencode").join("auth.json"),
            &["\"type\""],
        ),
    }
}

/// One entry from `git worktree list --porcelain`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorktreeEntry {
    pub path: PathBuf,
    pub head: Option<String>,
    /// Branch name without `refs/heads/`.
    pub branch: Option<String>,
    pub bare: bool,
    pub detached: bool,
    pub locked: bool,
    pub prunable: bool,
}

impl WorktreeEntry {
    /// The main worktree is the first entry in git's listing.
    pub fn is_main(&self) -> bool {
        self.branch.is_some() && !self.bare
    }
}

/// Parse `git worktree list --porcelain` output.
///
/// Entries are separated by blank lines. Unknown lines are ignored so a newer
/// git can add fields without breaking this.
pub fn parse_worktree_list(text: &str) -> Vec<WorktreeEntry> {
    let mut out: Vec<WorktreeEntry> = Vec::new();
    let mut current: Option<WorktreeEntry> = None;
    let push = |entry: &mut Option<WorktreeEntry>, out: &mut Vec<WorktreeEntry>| {
        if let Some(mut e) = entry.take() {
            if !e.path.as_os_str().is_empty() {
                e.head = e.head.take();
                out.push(e);
            }
        }
    };
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() {
            push(&mut current, &mut out);
            continue;
        }
        let (key, value) = match line.split_once(' ') {
            Some((k, v)) => (k, v.trim()),
            None => (line.trim(), ""),
        };
        match key {
            "worktree" => {
                push(&mut current, &mut out);
                current = Some(WorktreeEntry {
                    path: PathBuf::from(value),
                    ..Default::default()
                });
            }
            "HEAD" => {
                if let Some(e) = current.as_mut() {
                    e.head = Some(value.to_string());
                }
            }
            "branch" => {
                if let Some(e) = current.as_mut() {
                    e.branch = Some(
                        value
                            .strip_prefix("refs/heads/")
                            .unwrap_or(value)
                            .to_string(),
                    );
                }
            }
            "bare" => {
                if let Some(e) = current.as_mut() {
                    e.bare = true;
                }
            }
            "detached" => {
                if let Some(e) = current.as_mut() {
                    e.detached = true;
                }
            }
            "locked" => {
                if let Some(e) = current.as_mut() {
                    e.locked = true;
                }
            }
            "prunable" => {
                if let Some(e) = current.as_mut() {
                    e.prunable = true;
                }
            }
            _ => {}
        }
    }
    push(&mut current, &mut out);
    out
}

/// Run `git worktree list --porcelain` in `repo`.
pub fn list_worktrees(repo: &Path) -> Result<Vec<WorktreeEntry>, String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(err.trim().to_string());
    }
    Ok(parse_worktree_list(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

/// Default folder for worktrees created from the editor.
pub fn worktree_base(repo: &Path) -> PathBuf {
    repo.join(".tavryne").join("worktrees")
}

/// Create a worktree at `path` on `branch`.
///
/// With `create_branch` the branch is created from `HEAD`; otherwise it must
/// already exist. The parent folder is created when missing.
pub fn add_worktree(
    repo: &Path,
    path: &Path,
    branch: &str,
    create_branch: bool,
) -> Result<(), String> {
    let branch = branch.trim();
    if branch.is_empty() {
        return Err("Enter a branch name".to_string());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut command = std::process::Command::new("git");
    command.arg("-C").arg(repo).args(["worktree", "add"]);
    if create_branch {
        command.arg("-b").arg(branch);
    }
    command.arg(path);
    if !create_branch {
        command.arg(branch);
    }
    let output = command.output().map_err(|error| error.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let message = if stderr.trim().is_empty() {
            stdout
        } else {
            stderr
        };
        return Err(message.trim().to_string());
    }
    Ok(())
}

/// Remove a worktree. `force` discards local changes in that checkout.
pub fn remove_worktree(repo: &Path, path: &Path, force: bool) -> Result<(), String> {
    let mut command = std::process::Command::new("git");
    command.arg("-C").arg(repo).args(["worktree", "remove"]);
    if force {
        command.arg("--force");
    }
    command.arg(path);
    let output = command.output().map_err(|error| error.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let message = if stderr.trim().is_empty() {
            stdout
        } else {
            stderr
        };
        return Err(message.trim().to_string());
    }
    Ok(())
}

/// Drop bookkeeping for worktrees whose folders are gone.
pub fn prune_worktrees(repo: &Path) -> Result<(), String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "prune"])
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(stderr.trim().to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Account, parse_worktree_list, signed_in};

    const LIST: &str = "worktree /home/me/app\nHEAD 1111111111111111111111111111111111111111\nbranch refs/heads/main\n\nworktree /home/me/app/.fluxcode/worktrees/1\nHEAD 2222222222222222222222222222222222222222\nbranch refs/heads/fluxcode/agent-1\nlocked agent is here\n\nworktree /tmp/detached\nHEAD 3333333333333333333333333333333333333333\ndetached\nprunable gitdir file points to non-existent location\n\n";

    #[test]
    fn porcelain_lists_each_worktree() {
        let list = parse_worktree_list(LIST);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].branch.as_deref(), Some("main"));
        assert!(list[0].is_main());
        assert_eq!(
            list[1].path,
            std::path::PathBuf::from("/home/me/app/.fluxcode/worktrees/1")
        );
        assert_eq!(list[1].branch.as_deref(), Some("fluxcode/agent-1"));
        assert!(list[1].locked && !list[1].detached);
        assert!(list[2].detached && list[2].prunable);
        assert_eq!(
            list[2].head.as_deref(),
            Some("3333333333333333333333333333333333333333")
        );
        assert!(parse_worktree_list("").is_empty());
    }

    #[test]
    fn accounts_are_signed_in_by_their_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = Account {
            name: "work".into(),
            family: "claude".into(),
            dir: dir.path().to_path_buf(),
        };
        assert!(!signed_in(&a));
        std::fs::write(dir.path().join(".credentials.json"), "{}").unwrap();
        assert!(signed_in(&a));
        a.family = "opencode".into();
        assert!(!signed_in(&a));
        std::fs::create_dir_all(dir.path().join("opencode")).unwrap();
        std::fs::write(
            dir.path().join("opencode").join("auth.json"),
            r#"{"type":"oauth"}"#,
        )
        .unwrap();
        assert!(signed_in(&a));
        assert_eq!(super::account_env(&a).0, "XDG_DATA_HOME");
    }
}
