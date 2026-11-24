//! Agent workspace state owned by the application core.
//!
//! This wrapper keeps every side effect out of `crates/ui`: the chat history
//! lives on disk, the ACP process is spawned here, permission answers are
//! forwarded here and the UI only reads the projection.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tavryne_agent::{
    AcpClient, AcpEvent, AgentSettings, Chat, ChatStore, ChatView, Item, PermissionRequest, Status,
    UsageReport,
    worktree::{self, Account},
};

use crate::workspace_context::{self, Inputs};

/// Runtime state for the AI agent panel.
pub struct AgentState {
    pub settings: AgentSettings,
    store: Option<ChatStore>,
    /// The chat shown in the transcript.
    pub active: Option<u64>,
    /// Sidebar grouping.
    pub view: ChatView,
    /// Lifecycle of the child process.
    pub status: Status,
    /// The child process, when one was started.
    client: Option<AcpClient>,
    /// A permission prompt waiting for an answer.
    pub permission: Option<PermissionRequest>,
    /// The latest usage report shown above the composer.
    pub usage: Option<UsageReport>,
    /// A prompt waiting for the session handshake to finish.
    pending: Option<String>,
    /// Workspace signature belonging to `pending`, committed when it is sent.
    pending_signature: Option<u64>,
    /// Session to re-open instead of creating a new one.
    load_after_ready: Option<String>,
    /// Whether the handshake has finished and a session is still needed.
    need_session: bool,
    /// An account whose sign-in terminal is being watched.
    pub account_wait: Option<tavryne_agent::worktree::Account>,
    /// Whether a turn is in flight.
    pub busy: bool,
    /// Set when the last turn ended with a usage-limit notice.
    pub limit_hit: bool,
    /// Whether the next message may include a workspace overview.
    pub workspace_context: bool,
    /// Signature of the workspace overview last sent to this chat.
    workspace_signature: u64,
    /// Where settings are written; `None` means the platform default.
    settings_path: Option<PathBuf>,
    /// Last time the agent was working or was sent a message.
    last_activity: Instant,
}

impl Default for AgentState {
    fn default() -> Self {
        Self {
            settings: AgentSettings::default(),
            store: None,
            active: None,
            view: ChatView::Date,
            status: Status::Off,
            client: None,
            permission: None,
            usage: None,
            pending: None,
            pending_signature: None,
            load_after_ready: None,
            need_session: false,
            account_wait: None,
            busy: false,
            limit_hit: false,
            workspace_context: true,
            workspace_signature: 0,
            settings_path: None,
            last_activity: Instant::now(),
        }
    }
}

impl AgentState {
    /// Force the next message to carry a fresh workspace overview.
    pub(crate) fn reset_workspace_context(&mut self) {
        self.workspace_signature = 0;
    }

    /// Load settings and saved chats once.
    pub fn load(&mut self, chats: &Path) {
        if self.store.is_some() {
            return;
        }
        self.settings = AgentSettings::load();
        self.settings_path = None;
        self.open_store(chats);
    }

    /// Load from explicit paths. Tests use this to stay off the real profile.
    pub fn load_at(&mut self, settings: &Path, chats: &Path) {
        if self.store.is_some() {
            return;
        }
        self.settings = AgentSettings::load_from(settings);
        self.settings_path = Some(settings.to_path_buf());
        self.open_store(chats);
    }

    /// Write settings back to wherever they were loaded from.
    pub fn save_settings(&self) -> std::io::Result<()> {
        match &self.settings_path {
            Some(path) => self.settings.save_to(path),
            None => self.settings.save(),
        }
    }

    fn open_store(&mut self, chats: &Path) {
        self.view = ChatView::from_id(&self.settings.chat_view);
        self.store = Some(ChatStore::new(chats));
        self.active = self.store.as_ref().and_then(|store| {
            store
                .chats()
                .iter()
                .filter(|chat| !chat.archived)
                .max_by_key(|chat| chat.updated)
                .map(|chat| chat.id)
        });
    }

    pub fn loaded(&self) -> bool {
        self.store.is_some()
    }

    fn chats_mut(&mut self) -> Option<&mut ChatStore> {
        self.store.as_mut()
    }

    pub fn chats(&self) -> &[Chat] {
        self.store
            .as_ref()
            .map(|store| store.chats())
            .unwrap_or(&[])
    }

    pub fn chat(&self, id: u64) -> Option<&Chat> {
        self.store.as_ref().and_then(|store| store.get(id))
    }

    pub fn active_chat(&self) -> Option<&Chat> {
        self.active.and_then(|id| self.chat(id))
    }

    pub fn create_chat(&mut self) -> u64 {
        let Some(store) = self.store.as_mut() else {
            return 0;
        };
        let id = store.create("New chat");
        self.active = Some(id);
        // A new conversation should receive the current project shape even
        // when the previous chat already sent the same workspace overview.
        self.workspace_signature = 0;
        id
    }

    pub fn set_view(&mut self, view: ChatView) {
        self.view = view;
        self.settings.chat_view = view.id().to_string();
        let _ = self.settings.save();
    }

    /// Append an event item, folding streamed chunks into the previous one.
    pub fn push_item(&mut self, item: Item) {
        let Some(store) = self.store.as_mut() else {
            return;
        };
        let Some(id) = self.active else {
            return;
        };
        let Some(chat) = store.get_mut(id) else {
            return;
        };
        if let Some(last) = chat.messages.last_mut() {
            match (last, &item) {
                (Item::Text(previous), Item::Text(fragment))
                | (Item::Thought(previous), Item::Thought(fragment)) => {
                    previous.push_str(fragment);
                    return;
                }
                (
                    Item::Tool {
                        id: previous_id,
                        title,
                        status,
                        kind,
                    },
                    Item::Tool {
                        id,
                        title: new_title,
                        status: new_status,
                        kind: new_kind,
                    },
                ) if previous_id == id => {
                    if !new_title.is_empty() {
                        *title = new_title.clone();
                    }
                    if !new_status.is_empty() {
                        *status = new_status.clone();
                    }
                    if !new_kind.is_empty() {
                        *kind = new_kind.clone();
                    }
                    return;
                }
                _ => {}
            }
        }
        chat.messages.push(item);
        chat.updated = tavryne_agent::util::now_ms();
    }

    fn save_active(&mut self) {
        if let Some(store) = self.store.as_ref() {
            // `ChatStore` already holds the latest messages; saving is enough.
            let _ = store.save();
        }
    }
}

/// One application-level agent request.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentCommand {
    NewChat,
    Select(u64),
    Send(String),
    Cancel,
    Permission(bool),
    Archive(u64, bool),
    Pin(u64, bool),
    Delete(u64),
    Rename(u64, String),
    SetView(ChatView),
    SetWorkspaceContext(bool),
}

/// Path of the persisted chat history.
pub fn chats_path() -> PathBuf {
    tavryne_agent::settings::config_dir().join("chats.json")
}

/// One open tab as the workspace overview should name it.
///
/// Tabs inside the workspace are relative; tabs elsewhere keep their absolute
/// path so the agent can still find them. The active tab carries its cursor
/// line because that is often the reason the user is asking about it.
fn agent_tab_label(tab: &crate::Tab, root: &Path, active: bool) -> Option<String> {
    let path = tab.path()?;
    let label = tavryne_filesystem::display_relative(root, path);
    if active {
        let (line, _, _, _) = tab.cursor_status();
        Some(format!("{label} (active, line {line})"))
    } else {
        Some(label)
    }
}

impl crate::Application {
    /// Load agent settings and chats. Safe to call more than once.
    pub fn init_agent(&mut self) {
        self.agent.load(&chats_path());
    }

    /// Load agent settings and chats from explicit paths, for tests.
    pub fn init_agent_at(&mut self, settings: &Path, chats: &Path) {
        self.agent.load_at(settings, chats);
    }

    pub fn agent(&self) -> &AgentState {
        &self.agent
    }

    /// Mutable access for the settings modal.
    pub fn agent_settings_mut(&mut self) -> &mut AgentSettings {
        &mut self.agent.settings
    }

    /// Persist the settings after a control changed.
    pub fn save_agent_settings(&mut self) {
        if let Err(error) = self.agent.save_settings() {
            log::warn!("could not save agent settings: {error}");
        }
        if let Some(client) = self.agent.client.as_ref() {
            client.set_access(self.agent.settings.access());
        }
    }

    /// Change the permission level and persist it.
    pub fn set_agent_access(&mut self, access: tavryne_agent::settings::Access) {
        self.agent.settings.access = access;
        self.agent.settings.access_off = access;
        self.save_agent_settings();
    }

    /// The agent that will actually run, resolving "auto".
    fn agent_current_id(&self) -> Option<String> {
        if self.agent.settings.cli != "auto" {
            return Some(self.agent.settings.cli.clone());
        }
        tavryne_agent::catalog::installed().first().cloned()
    }

    /// Which credential family the selected agent belongs to.
    pub fn agent_account_family(&self) -> Option<&'static str> {
        let id = self.agent_current_id()?;
        worktree::family(&id)
    }

    /// Accounts the selected agent family can use.
    pub fn agent_accounts(&self) -> Vec<Account> {
        let Some(family) = self.agent_account_family() else {
            return Vec::new();
        };
        self.agent
            .settings
            .accounts
            .iter()
            .filter(|account| account.family == family)
            .cloned()
            .collect()
    }

    /// The account selected for the active chat, if it is not the default.
    pub fn agent_account_name(&self) -> Option<String> {
        let family = self.agent_account_family()?;
        self.agent
            .active_chat()
            .and_then(|chat| chat.account.clone())
            .filter(|name| !name.is_empty())
            .or_else(|| self.agent.settings.account.get(family).cloned())
            .filter(|name| !name.is_empty())
    }

    /// The account whose credentials should be handed to the agent process.
    fn agent_account(&self) -> Option<Account> {
        let family = self.agent_account_family()?;
        let name = self.agent_account_name()?;
        self.agent
            .settings
            .accounts
            .iter()
            .find(|account| account.family == family && account.name == name)
            .cloned()
    }

    /// Watch a freshly created account's directory for a completed sign-in.
    pub fn agent_account_waiting(&self) -> Option<&Account> {
        self.agent.account_wait.as_ref()
    }

    /// Use `name`, or the default account when it is `None`.
    pub fn agent_use_account(&mut self, name: Option<String>) {
        let Some(family) = self.agent_account_family() else {
            self.notify_error("This agent does not support separate accounts");
            return;
        };
        let name = name.filter(|name| !name.is_empty());
        match &name {
            Some(name) => {
                self.agent
                    .settings
                    .account
                    .insert(family.to_string(), name.clone());
            }
            None => {
                self.agent.settings.account.remove(family);
            }
        }
        if let Some(store) = &mut self.agent.store {
            if let Some(id) = self.agent.active {
                if let Some(chat) = store.get_mut(id) {
                    chat.account = name.clone();
                }
            }
        }
        self.save_agent_settings();
        self.agent_restart_client();
        match name {
            Some(name) => self.notify_success(format!("Now using the account {name}")),
            None => self.notify_info("Now using the default account"),
        }
    }

    /// Create an account directory and open a terminal for the agent's login.
    pub fn agent_add_account(&mut self) {
        let Some(family) = self.agent_account_family() else {
            self.notify_error("This agent does not support separate accounts");
            return;
        };
        if self.agent.account_wait.is_some() {
            self.notify_info("Finish or cancel the current sign-in first");
            return;
        }
        let count = self
            .agent
            .settings
            .accounts
            .iter()
            .filter(|account| account.family == family)
            .count();
        let name = format!("Account {}", count + 2);
        let directory = self
            .data_directory()
            .join("accounts")
            .join(format!("{family}-{}", count + 2));
        if let Err(error) = std::fs::create_dir_all(&directory) {
            self.notify_error(format!("Could not create the account folder: {error}"));
            return;
        }
        let account = Account {
            name: name.clone(),
            family: family.to_string(),
            dir: directory,
        };
        self.agent_open_login(&account);
        self.agent.account_wait = Some(account.clone());
        self.tasks.agent_account_wait(account);
        self.notify_info(format!(
            "Finish signing in to {family} in the terminal; {name} is added automatically"
        ));
    }

    fn agent_open_login(&mut self, account: &Account) {
        let (key, directory) = worktree::account_env(account);
        let command = if account.family == "claude" {
            "claude /login"
        } else {
            "opencode auth login"
        };
        if !self.open_login_terminal(key, &directory.to_string_lossy(), command) {
            self.notify_error("Could not open a terminal for the sign-in");
        }
    }

    /// Stop watching the sign-in terminal and remove an unused folder.
    pub fn agent_cancel_account(&mut self) {
        let Some(account) = self.agent.account_wait.take() else {
            return;
        };
        if worktree::signed_in(&account) {
            self.agent_account_signed_in(account);
            return;
        }
        self.agent_forget_account_dir(&account);
        self.notify_info("Account sign-in cancelled");
    }

    /// Handle a completed sign-in from the background watcher.
    pub(crate) fn agent_account_signed_in(&mut self, account: Account) {
        if self
            .agent
            .account_wait
            .as_ref()
            .is_some_and(|waiting| waiting.name == account.name && waiting.family == account.family)
        {
            self.agent.account_wait = None;
        }
        if !self
            .agent
            .settings
            .accounts
            .iter()
            .any(|existing| existing.name == account.name && existing.family == account.family)
        {
            self.agent.settings.accounts.push(account.clone());
        }
        self.save_agent_settings();
        self.agent_use_account(Some(account.name.clone()));
        self.notify_success(format!("Signed in: {} added and in use", account.name));
    }

    /// A sign-in watcher gave up.
    pub(crate) fn agent_account_timed_out(&mut self, name: &str) {
        if self
            .agent
            .account_wait
            .as_ref()
            .is_some_and(|waiting| waiting.name == name)
        {
            if let Some(account) = self.agent.account_wait.take() {
                self.agent_forget_account_dir(&account);
            }
        }
        self.notify_warning(format!("{name} was not signed in, so it was not added"));
    }

    /// Remove an account and fall back to the default when it was selected.
    pub fn agent_remove_account(&mut self, name: &str) {
        let Some(family) = self.agent_account_family() else {
            return;
        };
        let selected = self.agent_account_name().as_deref() == Some(name);
        let removed = self
            .agent
            .settings
            .accounts
            .iter()
            .position(|account| account.family == family && account.name == name);
        let Some(index) = removed else {
            return;
        };
        let account = self.agent.settings.accounts.remove(index);
        if selected {
            self.agent.settings.account.remove(family);
            if let Some(store) = &mut self.agent.store {
                if let Some(id) = self.agent.active {
                    if let Some(chat) = store.get_mut(id) {
                        chat.account = None;
                    }
                }
            }
        }
        self.agent_forget_account_dir(&account);
        self.save_agent_settings();
        if selected {
            self.agent_restart_client();
        }
        self.notify_success(format!("Removed the account {name}"));
    }

    fn agent_forget_account_dir(&self, account: &Account) {
        let root = self.data_directory().join("accounts");
        if account.dir.starts_with(&root) {
            let _ = std::fs::remove_dir_all(&account.dir);
        }
    }

    /// Stop an idle agent process so it does not keep several hundred MB
    /// resident. The next message restarts it and resumes the same chat.
    pub(crate) fn agent_idle_tick(&mut self) {
        if self.agent.busy {
            self.agent.last_activity = Instant::now();
            return;
        }
        let minutes = self.agent.settings.idle_min;
        if minutes == 0 || self.agent.client.is_none() {
            return;
        }
        if self.agent.last_activity.elapsed() >= Duration::from_secs(u64::from(minutes) * 60) {
            self.agent_restart_client();
            self.agent.last_activity = Instant::now();
        }
    }

    /// Drop the ACP child so the next turn starts with the new environment.
    fn agent_restart_client(&mut self) {
        self.agent.client = None;
        self.agent.status = Status::Off;
        self.agent.need_session = true;
        self.agent.busy = false;
        self.agent.pending = None;
        self.agent.pending_signature = None;
        self.agent.permission = None;
        // A fresh ACP process starts without the workspace overview, so the
        // next message must carry it again.
        self.agent.workspace_signature = 0;
        self.agent.load_after_ready = self
            .agent
            .active_chat()
            .and_then(|chat| chat.session.clone());
    }

    /// Run one agent command from the UI.
    pub fn agent_command(&mut self, command: AgentCommand) {
        self.init_agent();
        match command {
            AgentCommand::NewChat => {
                self.agent.create_chat();
            }
            AgentCommand::Select(id) => {
                if self.agent.chat(id).is_some() {
                    self.agent.active = Some(id);
                    self.agent.limit_hit = false;
                    // The signature belongs to one conversation. Another chat
                    // may never have received the current overview.
                    self.agent.workspace_signature = 0;
                }
            }
            AgentCommand::Send(text) => self.agent_send(text),
            AgentCommand::Cancel => {
                if let Some(client) = self.agent.client.as_ref() {
                    if let Err(error) = client.cancel() {
                        self.agent.push_item(Item::note(error.to_string(), true));
                    }
                }
                self.agent.busy = false;
                self.agent.pending = None;
                self.agent.pending_signature = None;
            }
            AgentCommand::Permission(allow) => {
                let Some(request) = self.agent.permission.take() else {
                    return;
                };
                if let Some(client) = self.agent.client.as_ref() {
                    let option = request.option(allow).map(|option| option.id.clone());
                    if let Err(error) =
                        client.respond_permission(request.rpc_id.clone(), option.as_deref())
                    {
                        self.agent.push_item(Item::note(error.to_string(), true));
                    }
                }
            }
            AgentCommand::Archive(id, archived) => {
                if let Some(store) = self.agent.chats_mut() {
                    store.archive(id, archived);
                }
                if self.agent.active == Some(id) && archived {
                    self.agent.active = None;
                }
            }
            AgentCommand::Pin(id, pinned) => {
                if let Some(store) = self.agent.chats_mut() {
                    store.pin(id, pinned);
                }
            }
            AgentCommand::Delete(id) => {
                if let Some(store) = self.agent.chats_mut() {
                    store.delete(id);
                }
                if self.agent.active == Some(id) {
                    self.agent.active = None;
                }
            }
            AgentCommand::Rename(id, title) => {
                if let Some(store) = self.agent.chats_mut() {
                    store.rename(id, &title);
                }
            }
            AgentCommand::SetView(view) => self.agent.set_view(view),
            AgentCommand::SetWorkspaceContext(enabled) => {
                // Re-enabling should include the overview on the next message,
                // even when the workspace itself has not changed since the
                // previous one was sent.
                if enabled && !self.agent.workspace_context {
                    self.agent.reset_workspace_context();
                }
                self.agent.workspace_context = enabled;
            }
        }
    }

    /// Build the workspace overview that should travel with the next message.
    ///
    /// The file list comes from the existing quick-open index, so a large
    /// repository is walked at most once. `None` means the workspace has not
    /// changed since the overview was last sent.
    fn agent_workspace_context(&mut self) -> Option<(String, u64)> {
        let root = self.workspace()?.root().to_path_buf();
        let file_count = match self.workspace_mut() {
            Some(workspace) => match workspace.quick_open() {
                Ok(entries) => entries.len(),
                Err(error) => {
                    log::debug!("could not index the workspace for the agent: {error}");
                    0
                }
            },
            None => 0,
        };
        let signature = {
            let git = self.git_is_repository().then(|| self.git_statuses());
            workspace_context::signature(&root, file_count, git)
        };
        if signature == self.agent.workspace_signature {
            return None;
        }
        let files = match self.workspace_mut() {
            Some(workspace) => match workspace.quick_open() {
                Ok(entries) => entries.iter().map(|entry| entry.path.clone()).collect(),
                Err(_) => Vec::new(),
            },
            None => Vec::new(),
        };
        let tabs = self.agent_workspace_tabs(&root);
        let git = self.git_is_repository().then(|| self.git_statuses());
        let overview = workspace_context::overview(&Inputs {
            root: &root,
            files: &files,
            git,
            tabs: &tabs,
        });
        Some((overview, signature))
    }

    /// Standing instruction files, assembled into one prompt prefix.
    fn agent_instructions(&self) -> Option<String> {
        let mut candidates: Vec<(&str, PathBuf)> = Vec::new();
        if let Some(root) = self.workspace() {
            candidates.push(("Workspace", root.root().join("AGENTS.md")));
            candidates.push(("Project", root.root().join(".tavryne").join("agent.md")));
        }
        candidates.push((
            "User",
            tavryne_agent::settings::config_dir().join("AGENTS.md"),
        ));

        let mut blocks = Vec::new();
        for (label, path) in candidates {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let mut cut = text.len().min(16_384);
            while cut > 0 && !text.is_char_boundary(cut) {
                cut -= 1;
            }
            blocks.push(format!("## {label}: {}\n{}", path.display(), &text[..cut]));
        }
        if blocks.is_empty() {
            return None;
        }
        Some(format!(
            "Standing instructions from the user. Follow them for this task.\n\n{}",
            blocks.join("\n\n")
        ))
    }

    /// Paths of open documents, active tab first.
    fn agent_workspace_tabs(&self, root: &Path) -> Vec<String> {
        let active = self.active_tab_id();
        let mut tabs = Vec::new();
        if let Some(tab) = self.active_tab() {
            if let Some(label) = agent_tab_label(tab, root, true) {
                tabs.push(label);
            }
        }
        for tab in self.tabs() {
            if Some(tab.id()) == active {
                continue;
            }
            if let Some(label) = agent_tab_label(tab, root, false) {
                if !tabs.contains(&label) {
                    tabs.push(label);
                }
            }
        }
        tabs
    }

    fn agent_send(&mut self, text: String) {
        let text = text.trim().to_string();
        if text.is_empty() || self.agent.busy {
            return;
        }
        let id = match self.agent.active {
            Some(id) if self.agent.chat(id).is_some() => id,
            _ => self.agent.create_chat(),
        };
        if id == 0 {
            return;
        }
        let mut prompt = text.clone();
        self.agent.last_activity = Instant::now();
        if let Some(instructions) = self.agent_instructions() {
            prompt = format!("{instructions}\n\n---\n\n{prompt}");
        }
        let mut pending_signature = None;
        if self.agent.workspace_context {
            if let Some((overview, signature)) = self.agent_workspace_context() {
                prompt = format!("{overview}\n\n---\n\n{prompt}");
                pending_signature = Some(signature);
            }
        }
        self.agent.push_item(Item::user(&text));
        if let Some(store) = self.agent.chats_mut() {
            if let Some(chat) = store.get_mut(id) {
                if !chat.renamed {
                    chat.title = Chat::title_from(&chat.messages);
                }
            }
        }
        self.agent.pending = Some(prompt);
        self.agent.pending_signature = pending_signature;
        self.agent.busy = true;
        self.agent.limit_hit = false;
        if let Err(error) = self.agent_start() {
            self.agent.busy = false;
            self.agent.pending = None;
            self.agent.pending_signature = None;
            self.agent.push_item(Item::note(error, true));
        }
    }

    fn agent_start(&mut self) -> Result<(), String> {
        if self.agent.client.is_some() {
            return self.agent_maybe_send();
        }
        let installed = tavryne_agent::catalog::installed();
        let agent_id = if self.agent.settings.cli != "auto" {
            self.agent.settings.cli.clone()
        } else {
            installed
                .first()
                .cloned()
                .ok_or_else(|| "No ACP agent is installed. Install one to chat.".to_string())?
        };
        let launch = tavryne_agent::catalog::locate(&agent_id).ok_or_else(|| {
            format!(
                "{} is not installed",
                tavryne_agent::catalog::display_name(&agent_id)
            )
        })?;
        let cwd = self
            .workspace()
            .map(|workspace| workspace.root().to_path_buf())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();
        let account = self.agent_account();
        let account_env: Vec<(&str, PathBuf)> = account
            .as_ref()
            .map(|account| {
                let (key, directory) = tavryne_agent::worktree::account_env(account);
                (key, directory)
            })
            .into_iter()
            .collect();
        let client = AcpClient::spawn(&launch.program, &launch.args, &cwd, &account_env)
            .map_err(|error| error.to_string())?;
        client.set_access(self.agent.settings.access());
        self.agent.status = Status::Starting;
        self.agent.need_session = true;
        self.agent.load_after_ready = self
            .agent
            .active_chat()
            .and_then(|chat| chat.session.clone());
        self.agent.client = Some(client);
        if let Some(client) = self.agent.client.as_ref() {
            client.initialize().map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn agent_maybe_send(&mut self) -> Result<(), String> {
        let Some(client) = self.agent.client.as_ref() else {
            return Err("the agent is not running".to_string());
        };
        if client.session_id().is_none() {
            return Ok(());
        }
        let Some(prompt) = self.agent.pending.take() else {
            return Ok(());
        };
        let sent = client
            .prompt(&prompt, &[])
            .map_err(|error| error.to_string());
        match sent {
            Ok(()) => {
                if let Some(signature) = self.agent.pending_signature.take() {
                    self.agent.workspace_signature = signature;
                }
                Ok(())
            }
            Err(error) => {
                self.agent.pending_signature = None;
                Err(error)
            }
        }
    }

    /// Drain agent events. Returns true when state changed.
    pub fn pump_agent(&mut self) -> bool {
        let Some(client) = self.agent.client.as_ref() else {
            return false;
        };
        let mut events = Vec::new();
        for _ in 0..256 {
            match client.try_recv() {
                Some(event) => events.push(event),
                None => break,
            }
        }
        let mut changed = !events.is_empty();
        for event in events {
            self.apply_agent_event(event);
        }
        if let Some(client) = self.agent.client.as_ref() {
            if !client.is_alive() && !matches!(self.agent.status, Status::Off) {
                self.agent.status = Status::Off;
                self.agent.reset_workspace_context();
                if self.agent.busy {
                    self.agent.busy = false;
                    self.agent
                        .push_item(Item::note("The agent process exited.", true));
                }
                changed = true;
            }
        }
        changed
    }

    fn apply_agent_event(&mut self, event: AcpEvent) {
        match event {
            AcpEvent::Status(status) => {
                self.agent.status = status.clone();
                if status == Status::Ready {
                    if self.agent.need_session {
                        self.agent.need_session = false;
                        let load = self.agent.load_after_ready.take();
                        let result = match (load, self.agent.client.as_ref()) {
                            (Some(session), Some(client)) => client.load_session(&session),
                            (None, Some(client)) => client.new_session(),
                            _ => Ok(()),
                        };
                        if let Err(error) = result {
                            self.agent.push_item(Item::note(error.to_string(), true));
                            self.agent.busy = false;
                        }
                    } else if let Err(error) = self.agent_maybe_send() {
                        self.agent.push_item(Item::note(error, true));
                        self.agent.busy = false;
                    }
                }
            }
            AcpEvent::Session(session) => {
                if let Some(id) = self.agent.active {
                    if let Some(store) = self.agent.chats_mut() {
                        store.set_session(id, Some(session));
                    }
                }
                if let Err(error) = self.agent_maybe_send() {
                    self.agent.push_item(Item::note(error, true));
                    self.agent.busy = false;
                }
            }
            AcpEvent::Item(item) => {
                if !matches!(item, Item::User(_)) {
                    self.agent.push_item(item);
                }
            }
            AcpEvent::Permission(request) => {
                self.agent.permission = Some(request);
            }
            AcpEvent::Usage(report) => {
                self.agent.usage = Some(report);
            }
            AcpEvent::Done { cancelled } => {
                self.agent.busy = false;
                self.agent.pending = None;
                self.agent.pending_signature = None;
                if !cancelled {
                    let hit = self
                        .agent
                        .active_chat()
                        .and_then(|chat| chat.messages.iter().rev().find_map(Item::prose))
                        .is_some_and(tavryne_agent::is_limit_text);
                    self.agent.limit_hit = hit;
                }
                self.agent.save_active();
            }
            AcpEvent::Error(error) => {
                self.agent.push_item(Item::note(error, true));
                self.agent.busy = false;
            }
        }
    }

    /// Whether a turn or permission prompt is keeping the agent busy.
    pub fn agent_is_busy(&self) -> bool {
        self.agent.busy || self.agent.permission.is_some()
    }

    /// Answer a pending permission request the way the settings suggest.
    pub fn agent_auto_permission(&mut self) {
        let Some(request) = self.agent.permission.as_ref() else {
            return;
        };
        let Some(allow) = self.agent.settings.access().auto_allow(&request.kind) else {
            return;
        };
        self.agent_command(AgentCommand::Permission(allow));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::TabId;

    #[test]
    fn tab_labels_are_relative_and_mark_the_active_tab() {
        let directory = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(directory.path()).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        let inside = root.join("src/main.rs");
        std::fs::write(&inside, "fn main() {}\n").unwrap();
        let tab =
            crate::Tab::open(TabId::new(1), &inside, &tavryne_config::Settings::default()).unwrap();
        assert_eq!(
            agent_tab_label(&tab, &root, false).as_deref(),
            Some("src/main.rs")
        );
        assert_eq!(
            agent_tab_label(&tab, &root, true).as_deref(),
            Some("src/main.rs (active, line 1)")
        );

        let outside_dir = tempfile::tempdir().unwrap();
        let outside = std::fs::canonicalize(outside_dir.path())
            .unwrap()
            .join("elsewhere.rs");
        std::fs::write(&outside, "fn other() {}\n").unwrap();
        let other = crate::Tab::open(
            TabId::new(2),
            &outside,
            &tavryne_config::Settings::default(),
        )
        .unwrap();
        assert_eq!(
            agent_tab_label(&other, &root, false).as_deref(),
            Some(outside.to_string_lossy().replace('\\', "/").as_str())
        );
    }
}
