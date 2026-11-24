//! Ghost completions from the Copilot language server.
//!
//! The language server lives on the application side because requests must run
//! off the UI thread and the server keeps a child process alive. The UI only
//! reads the ghost text and the status snapshot.

use std::path::{Path, PathBuf};
use std::time::Instant;

use tavryne_copilot::{Copilot as Client, Status};

use crate::state::TabId;

/// Ghost text waiting at one caret position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineCompletion {
    pub tab: TabId,
    pub revision: u64,
    pub offset: usize,
    pub text: String,
}

/// A completion request running on a worker thread.
#[derive(Debug, Clone)]
pub(crate) struct PendingCompletion {
    pub generation: u64,
    pub tab: TabId,
    pub revision: u64,
    pub offset: usize,
    pub started: Instant,
}

/// Everything the shell needs to render Copilot state.
#[derive(Debug, Clone)]
pub struct CopilotSnapshot {
    pub enabled: bool,
    pub status: Status,
    pub user: Option<String>,
    pub user_code: Option<String>,
    pub notice: Option<String>,
    pub installing: bool,
    pub signing_in: bool,
    pub npm: bool,
}

impl CopilotSnapshot {
    /// A one-line account label.
    pub fn account(&self) -> String {
        match (&self.user, &self.status) {
            (Some(user), _) => user.clone(),
            (None, Status::Ready) => "Signed in".to_string(),
            (None, Status::NotSignedIn(_)) => "Not signed in".to_string(),
            (None, status) => status.label().to_string(),
        }
    }
}

/// Runtime state for inline completions.
pub struct CopilotState {
    pub client: Client,
    pub inline: Option<InlineCompletion>,
    pub(crate) pending: Option<PendingCompletion>,
    /// Last caret position the debounce observed.
    observed: Option<(TabId, u64, usize)>,
    observed_at: Instant,
    pub(crate) generation: u64,
    pub start_pending: bool,
    pub installing: bool,
    pub signing_in: bool,
    last_status: Option<Status>,
}

impl CopilotState {
    pub fn new(enabled: bool) -> Self {
        Self {
            client: Client::new(enabled),
            inline: None,
            pending: None,
            observed: None,
            observed_at: Instant::now(),
            generation: 0,
            start_pending: false,
            installing: false,
            signing_in: false,
            last_status: None,
        }
    }

    /// Forget any ghost text and pending request.
    pub fn dismiss(&mut self) {
        self.inline = None;
        self.pending = None;
    }

    pub(crate) fn observe(&mut self, key: (TabId, u64, usize)) -> bool {
        if self.observed == Some(key) {
            return false;
        }
        self.observed = Some(key);
        self.observed_at = Instant::now();
        true
    }

    pub(crate) fn observed_elapsed(&self) -> std::time::Duration {
        self.observed_at.elapsed()
    }

    pub(crate) fn last_status_notice_reset(&mut self) {
        self.last_status = None;
    }

    /// Record the status and return a message the first time it becomes
    /// something the user must act on.
    pub(crate) fn status_notice(&mut self) -> Option<(bool, String)> {
        let status = self.client.status();
        if self.last_status.as_ref() == Some(&status) {
            return None;
        }
        self.last_status = Some(status.clone());
        match status {
            Status::NotInstalled => Some((
                false,
                format!(
                    "GitHub Copilot server not found. Install it with: {}",
                    tavryne_copilot::INSTALL_HINT
                ),
            )),
            Status::Error(error) => Some((true, format!("GitHub Copilot: {error}"))),
            Status::Warning(warning) => Some((true, format!("GitHub Copilot: {warning}"))),
            _ => None,
        }
    }
}

/// Files larger than this are not sent to the language server.
pub const MAX_COMPLETION_BYTES: usize = 512 * 1024;

/// Whether a path can receive completions.
pub fn completions_allowed(path: Option<&Path>, language: &str, bytes: usize) -> bool {
    path.is_some() && !language.is_empty() && language != "plain" && bytes <= MAX_COMPLETION_BYTES
}

/// The folder the server should treat as its workspace root.
pub fn server_folder(path: &Path, workspace: Option<&Path>) -> Option<PathBuf> {
    workspace
        .map(Path::to_path_buf)
        .or_else(|| path.parent().map(Path::to_path_buf))
}

#[cfg(test)]
mod tests {
    use super::{completions_allowed, server_folder};
    use std::path::Path;

    #[test]
    fn plain_text_and_large_files_are_skipped() {
        assert!(completions_allowed(Some(Path::new("/x/a.rs")), "rust", 10));
        assert!(!completions_allowed(None, "rust", 10));
        assert!(!completions_allowed(
            Some(Path::new("/x/a.txt")),
            "plain",
            10
        ));
        assert!(!completions_allowed(
            Some(Path::new("/x/a.rs")),
            "rust",
            super::MAX_COMPLETION_BYTES + 1
        ));
    }

    #[test]
    fn the_workspace_wins_over_the_file_parent() {
        assert_eq!(
            server_folder(Path::new("/repo/src/a.rs"), Some(Path::new("/repo"))),
            Some(Path::new("/repo").to_path_buf())
        );
        assert_eq!(
            server_folder(Path::new("/repo/src/a.rs"), None),
            Some(Path::new("/repo/src").to_path_buf())
        );
    }
}
