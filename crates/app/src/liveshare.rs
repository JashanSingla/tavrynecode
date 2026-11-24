//! Live Share session ownership.
//!
//! `tavryne-collab` runs the network threads; the application core holds the
//! session, polls its events and exposes a small projection for the modal.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tavryne_collab::{HostConfig, Invite, Session, SessionEvent, ShareStatus};

use crate::state::TabId;

/// Events and status shown by the Live Share modal.
pub struct LiveShareState {
    session: Option<Session>,
    pub status: Option<ShareStatus>,
    pub activity: Vec<String>,
    pub name: String,
    pub error: Option<String>,
    pub busy: bool,
    pub join_code: String,
    /// Relative shared path -> local file the tab edits.
    shared: HashMap<String, PathBuf>,
    /// Relative path -> tab revision already sent.
    sent: HashMap<String, u64>,
    /// The tab and relative path currently being shared.
    active: Option<(TabId, String)>,
}

impl Default for LiveShareState {
    fn default() -> Self {
        let name = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .ok()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "You".to_string());
        Self {
            session: None,
            status: None,
            activity: Vec::new(),
            name,
            error: None,
            busy: false,
            join_code: String::new(),
            shared: HashMap::new(),
            sent: HashMap::new(),
            active: None,
        }
    }
}

impl LiveShareState {
    pub fn invite(&self) -> Option<String> {
        self.session.as_ref().map(Session::invite_code)
    }

    pub fn is_active(&self) -> bool {
        self.session.is_some()
    }
}

impl crate::Application {
    /// Start hosting the current workspace.
    pub fn liveshare_host(&mut self) {
        self.liveshare_leave();
        self.liveshare.busy = true;
        self.liveshare.error = None;
        let folder = self
            .workspace()
            .and_then(|workspace| workspace.root().file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Shared workspace".to_string());
        let root = self
            .workspace()
            .map(|workspace| workspace.root().to_path_buf());
        let mut config = HostConfig::new(&self.liveshare.name, folder);
        config.addr = "0.0.0.0:0".to_string();
        if let Some(root) = root {
            config = config.with_root(root);
        }
        match Session::host(config) {
            Ok(session) => {
                self.liveshare.status = Some(session.status());
                self.liveshare.activity.push("Session started.".to_string());
                self.liveshare.session = Some(session);
            }
            Err(error) => self.liveshare.error = Some(error.to_string()),
        }
        self.liveshare.busy = false;
    }

    /// Join a session from an invite code.
    pub fn liveshare_join(&mut self, code: &str) {
        self.liveshare_leave();
        self.liveshare.busy = true;
        self.liveshare.error = None;
        let invite = match Invite::parse(code.trim()) {
            Ok(invite) => invite,
            Err(error) => {
                self.liveshare.busy = false;
                self.liveshare.error = Some(error.to_string());
                return;
            }
        };
        match Session::new_peer(&invite, &self.liveshare.name) {
            Ok(session) => {
                self.liveshare.status = Some(session.status());
                self.liveshare
                    .activity
                    .push("Connecting\u{2026}".to_string());
                self.liveshare.session = Some(session);
                self.liveshare.join_code.clear();
            }
            Err(error) => self.liveshare.error = Some(error.to_string()),
        }
        self.liveshare.busy = false;
    }

    /// End the session.
    pub fn liveshare_leave(&mut self) {
        if let Some(session) = self.liveshare.session.take() {
            let _ = session.close();
            if let Some(status) = self.liveshare.status.as_mut() {
                status.connected = false;
            }
            self.liveshare.activity.push("Session ended.".to_string());
        }
        self.liveshare.status = None;
        self.liveshare.shared.clear();
        self.liveshare.sent.clear();
        self.liveshare.active = None;
    }

    pub fn liveshare(&self) -> &LiveShareState {
        &self.liveshare
    }

    /// Change the display name used by the next session.
    pub fn liveshare_set_name(&mut self, name: &str) {
        let name = name.trim();
        if !name.is_empty() {
            self.liveshare.name = name.to_string();
        }
    }

    /// Copy the current invite code to the clipboard.
    pub fn liveshare_copy_invite(&mut self) {
        if let Some(code) = self.liveshare.invite() {
            self.push_request(crate::AppRequest::CopyToClipboard(code));
        }
    }

    /// Poll the session and refresh the projection. Returns true on change.
    pub fn pump_liveshare(&mut self) -> bool {
        let Some(session) = self.liveshare.session.as_ref() else {
            return false;
        };
        let mut events = Vec::new();
        for _ in 0..64 {
            match session.poll() {
                Some(event) => events.push(event),
                None => break,
            }
        }
        let mut changed = !events.is_empty();
        for event in events {
            match event {
                SessionEvent::Welcome {
                    host,
                    folder,
                    files,
                    peers,
                    ..
                } => {
                    self.liveshare.activity.push(format!(
                        "Joined {host} \u{2014} {folder} ({} files)",
                        files.len()
                    ));
                    self.liveshare
                        .activity
                        .push(format!("{} people connected", peers.len()));
                    changed = true;
                }
                SessionEvent::Peers { peers } => {
                    if let Some(status) = self.liveshare.status.as_mut() {
                        status.connected = !peers.is_empty();
                        status.peers = peers;
                    }
                    changed = true;
                }
                SessionEvent::Opened { path, text, .. } => {
                    self.liveshare.activity.push(format!("Opened {path}"));
                    // The host's own `open_file` echoes the text it just read;
                    // applying it would clobber unsaved editor changes.
                    let own = self
                        .liveshare
                        .session
                        .as_ref()
                        .is_some_and(Session::is_host)
                        && self
                            .liveshare
                            .active
                            .as_ref()
                            .is_some_and(|(_, relative)| relative == &path);
                    if !own {
                        self.liveshare_apply(&path, &text);
                    }
                    changed = true;
                }
                SessionEvent::Applied { path, author, .. } => {
                    self.liveshare
                        .activity
                        .push(format!("Edit in {path} from {author}"));
                    if let Some(text) = self
                        .liveshare
                        .session
                        .as_ref()
                        .and_then(|session| session.text(&path))
                    {
                        self.liveshare_apply(&path, &text);
                    }
                    changed = true;
                }
                SessionEvent::Refused { why } => {
                    self.liveshare.activity.push(format!("Refused: {why}"));
                    self.liveshare.error = Some(why);
                    changed = true;
                }
                SessionEvent::Closed { why } => {
                    self.liveshare.activity.push(format!("Closed: {why}"));
                    self.liveshare.session = None;
                    self.liveshare.status = None;
                    changed = true;
                }
            }
        }
        if let Some(status) = self.liveshare.session.as_ref().map(Session::status) {
            if self.liveshare.status.as_ref() != Some(&status) {
                self.liveshare.status = Some(status);
                changed = true;
            }
        }
        if self.liveshare_sync() {
            changed = true;
        }
        changed
    }

    /// Share the active tab and push local edits since the last frame.
    pub fn liveshare_sync(&mut self) -> bool {
        if self.liveshare.session.is_none() {
            return false;
        }
        let Some(id) = self.active_tab_id() else {
            return false;
        };
        let (relative, revision, text) = {
            let Some(tab) = self.tab(id) else {
                return false;
            };
            let Some(path) = tab.path() else {
                return false;
            };
            let Some(relative) = self.workspace_relative(path) else {
                return false;
            };
            let revision = tab.editor().document().revision();
            let text = tab.editor().text();
            (relative, revision, text)
        };
        let first = self.liveshare.active.as_ref() != Some(&(id, relative.clone()));
        let dirty = self.liveshare.sent.get(&relative).copied() != Some(revision);
        let session = match self.liveshare.session.as_ref() {
            Some(session) => session,
            None => return false,
        };
        if first {
            let _ = session.open_file(&relative);
            let _ = session.cursor(&relative, 0);
        }
        let sent = if dirty {
            session.local_edit(&relative, &text).is_ok()
        } else {
            false
        };
        if first {
            self.liveshare.active = Some((id, relative.clone()));
        }
        if sent {
            self.liveshare.sent.insert(relative, revision);
        }
        first || sent
    }

    /// Show a relative path in the workspace, or stage it when it is new.
    fn liveshare_apply(&mut self, relative: &str, text: &str) -> bool {
        let Some(local) = self.liveshare_local(relative) else {
            return false;
        };
        if self.tab_id_for_path(&local).is_none() && self.open_any(&local).is_err() {
            return false;
        }
        let Some(id) = self.tab_id_for_path(&local) else {
            return false;
        };
        let revision = {
            let Some(tab) = self.tab_mut(id) else {
                return false;
            };
            let document = tab.editor_mut().document_mut();
            let same = document.text() == text;
            if !same {
                let len = document.len_chars();
                if document.replace(0, len, text).is_err() {
                    return false;
                }
            }
            document.revision()
        };
        self.liveshare.sent.insert(relative.to_string(), revision);
        true
    }

    fn liveshare_local(&mut self, relative: &str) -> Option<PathBuf> {
        if let Some(path) = self.liveshare.shared.get(relative) {
            return Some(path.clone());
        }
        if let Some(root) = self
            .workspace()
            .map(|workspace| workspace.root().to_path_buf())
        {
            let candidate = root.join(relative);
            if candidate.is_file() {
                let path = std::fs::canonicalize(&candidate).unwrap_or(candidate);
                self.liveshare
                    .shared
                    .insert(relative.to_string(), path.clone());
                return Some(path);
            }
        }
        let staged = crate::remote::staging_dir()
            .join("liveshare")
            .join(crate::remote::clean_relative(relative));
        if let Some(parent) = staged.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&staged, "");
        let path = std::fs::canonicalize(&staged).unwrap_or(staged);
        self.liveshare
            .shared
            .insert(relative.to_string(), path.clone());
        Some(path)
    }

    /// The workspace-relative, slash-separated path for a tab.
    fn workspace_relative(&self, path: &Path) -> Option<String> {
        let root = self.workspace().map(|workspace| workspace.root())?;
        let canonical_root = std::fs::canonicalize(root).ok()?;
        let canonical = std::fs::canonicalize(path).ok()?;
        let relative = canonical.strip_prefix(&canonical_root).ok()?;
        Some(relative.to_string_lossy().replace('\\', "/"))
    }

    /// Shared file list length for a badge.
    pub fn liveshare_file_count(&self) -> usize {
        self.liveshare
            .status
            .as_ref()
            .map(|status| status.files.len())
            .unwrap_or(0)
    }

    /// Resolve one path against the shared folder for display.
    pub fn liveshare_folder(&self) -> Option<&Path> {
        self.workspace().map(|workspace| workspace.root())
    }

    /// How long to wait before polling again when a session is active.
    pub fn liveshare_interval(&self) -> Option<Duration> {
        self.liveshare
            .is_active()
            .then_some(Duration::from_millis(80))
    }
}
