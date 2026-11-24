use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tavryne_buffer::{EditKind, TextEdit};
use tavryne_coderun::{QuoteStyle, RunMode, RunPlan, language_for_path};
use tavryne_commands::{
    Command, CommandDef, CommandRegistry, KeyChord, KeyLookup, KeyName, Keymap,
};
use tavryne_config::{Config, Settings};
use tavryne_editor::{Editor, FindOptions, Motion};
use tavryne_filesystem::SearchMatch;
use tavryne_filesystem::{
    CommitAfter, ConflictResolution, GitAction, GitBranch, GitCommit, GitStatus, GitStatuses,
    GitTask,
};
use tavryne_formatter::{FormatEdit, FormatEngine};
use tavryne_terminal::{
    KeyModifiers, PythonInfo, ScrollDirection, TerminalKey, TerminalManager, TerminalModes,
    TerminalSize, TerminalSnapshot, default_shell, detect_python, ran_python, shell_integration,
};
use tavryne_theme::ThemeManager;

use crate::clone::{CloneState, CloneStatus, repository_name, target_directory};
use crate::copilot::{
    CopilotSnapshot, InlineCompletion, PendingCompletion, completions_allowed, server_folder,
};
use crate::error::{AppError, Result};
use crate::events::{AppRequest, BackgroundEvent, BackgroundTasks};
use crate::state::{
    CloseResult, CodeRunAvailability, CodeRunState, Focus, FormatPreview, GitBlameView,
    GitDiffView, Notification, NotificationLevel, Overlay, Pane, QuickOpenEntry, SearchState,
    SidebarView, Status, TabId, UpdateState, UpdateStatus,
};
use crate::storage::{Recent, Session, Storage};
use crate::tab::{ClosedTab, Tab};
use crate::update::{self, PackageKind, ReleaseInfo};
use crate::walkthrough::{WalkthroughId, WalkthroughState};
use crate::workspace::Workspace;

/// Maximum number of closed tabs kept for "reopen closed tab".
const CLOSED_TAB_LIMIT: usize = 20;
/// Maximum number of quick-open entries returned to the UI at once.
pub const QUICK_OPEN_RESULT_LIMIT: usize = 200;

/// Autosave skips documents above this size.
///
/// Autosave writes on the UI thread. Capping it keeps a huge buffer from
/// freezing typing every time the idle timer fires; explicit save still works.
const MAX_AUTOSAVE_CHARS: usize = 1_500_000;
/// External file changes above this size are not reloaded automatically.
const MAX_SYNC_RELOAD_BYTES: u64 = 2 * 1024 * 1024;

/// The shell family used by the integrated terminal.
///
/// Quoting and exit-status reporting differ between POSIX shells, fish,
/// PowerShell and `cmd.exe`, so the Run command adapts to the configured
/// shell instead of assuming a platform default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellStyle {
    Posix,
    Fish,
    PowerShell,
    Cmd,
}

/// Classify a configured shell path (or the platform default) by family.
fn shell_style_for(shell: Option<&str>) -> ShellStyle {
    let shell = shell
        .map(str::trim)
        .filter(|shell| !shell.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_shell);
    let name = shell
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    if name.contains("fish") {
        ShellStyle::Fish
    } else if name == "pwsh" || name == "powershell" {
        ShellStyle::PowerShell
    } else if name == "cmd" {
        ShellStyle::Cmd
    } else {
        ShellStyle::Posix
    }
}

/// The quoting rules CodeRun should use for this shell family.
fn quote_style(style: ShellStyle) -> QuoteStyle {
    match style {
        ShellStyle::Posix | ShellStyle::Fish => QuoteStyle::Posix,
        ShellStyle::PowerShell => QuoteStyle::PowerShell,
        ShellStyle::Cmd => QuoteStyle::Cmd,
    }
}

/// A command prefix that returns to the run directory in a reused terminal.
fn directory_command(style: ShellStyle, directory: &Path) -> String {
    let directory = directory.to_string_lossy();
    match style {
        ShellStyle::Posix | ShellStyle::Fish => {
            format!("cd {} &&", QuoteStyle::Posix.quote(&directory))
        }
        ShellStyle::PowerShell => format!(
            "Set-Location -LiteralPath {};",
            QuoteStyle::PowerShell.quote(&directory)
        ),
        ShellStyle::Cmd => format!("cd /d {} &&", QuoteStyle::Cmd.quote(&directory)),
    }
}

/// Append a same-line exit-status report.
///
/// The report stays on the same shell line so it is not buffered as input for
/// an interactive program: the shell only parses it after the program exits.
fn with_exit_status(style: ShellStyle, command: String) -> String {
    match style {
        ShellStyle::Posix => format!(
            "{command}; __tavryne_status=$?; printf '\\n[exit %s]\\n' \"$__tavryne_status\""
        ),
        ShellStyle::Fish => format!(
            "{command}; set __tavryne_status $status; printf '\\n[exit %s]\\n' $__tavryne_status"
        ),
        ShellStyle::PowerShell => {
            format!("{command}; Write-Host \"[exit $LASTEXITCODE]\"")
        }
        ShellStyle::Cmd => format!(
            "setlocal EnableDelayedExpansion & {command} & echo [exit !ERRORLEVEL!] & endlocal"
        ),
    }
}

/// Canonicalize a path whose final component may already have been renamed.
///
/// The parent is canonicalized when the file itself no longer exists, which
/// matters on macOS where `/var` is a symlink to `/private/var`.
fn canonicalize_allow_missing(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
        if let Ok(parent) = fs::canonicalize(parent) {
            return parent.join(name);
        }
    }
    path.to_path_buf()
}

/// Expand a leading `~` in a path using `$HOME` or `%USERPROFILE%`.
fn expand_home(path: &Path) -> PathBuf {
    let Ok(rest) = path.strip_prefix("~") else {
        return path.to_path_buf();
    };
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    match home {
        Some(home) => PathBuf::from(home).join(rest),
        None => path.to_path_buf(),
    }
}

/// What the keymap decided for a key chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyHandling {
    /// A command ran.
    Command(Command),
    /// The chord starts a longer sequence.
    Pending,
    /// The chord is not bound.
    None,
}

/// The application core.
///
/// This type owns every piece of editor state and performs every file
/// operation. The UI reads snapshots and routes input here; it never edits
/// text or touches the filesystem directly. Desktop side effects (dialogs,
/// clipboard, opening URLs) are queued as [`AppRequest`] values for the shell
/// to perform.
pub struct Application {
    pub(crate) config: Config,
    themes: ThemeManager,
    keymap: Keymap,
    registry: CommandRegistry,
    workspace: Option<Workspace>,
    tabs: Vec<Tab>,
    /// The single Welcome tab. It is a virtual tab: it participates in the
    /// strip, pane selection and close operations without owning a document.
    welcome_tab: Option<TabId>,
    /// The single Walkthroughs tab, another virtual tab.
    walkthrough_tab: Option<TabId>,
    walkthrough: WalkthroughState,
    /// The clone currently running or the last failed attempt.
    clone_state: Option<CloneState>,
    primary: Option<TabId>,
    secondary: Option<TabId>,
    focused_pane: Pane,
    focus: Focus,
    sidebar: SidebarView,
    sidebar_visible: bool,
    /// Whether the compact agent chat is docked on the right edge.
    agent_docked: bool,
    terminal_visible: bool,
    pub(crate) panel: crate::panel::PanelState,
    pub(crate) problems: crate::problems::ProblemsState,
    pub(crate) copilot: crate::copilot::CopilotState,
    overlay: Overlay,
    viewer: Option<crate::state::ViewerDocument>,
    pub(crate) agent: crate::agent::AgentState,
    pub(crate) extensions: crate::extensions::ExtensionsState,
    pub(crate) liveshare: crate::liveshare::LiveShareState,
    pub(crate) github: crate::github::GithubState,
    pub(crate) worktrees: crate::worktrees::WorktreeState,
    /// Version the What's New modal should start after, when it opened itself.
    pub(crate) whats_new_since: Option<String>,
    pub(crate) remote: crate::remote::RemoteState,
    pub(crate) preview: Option<crate::preview::PreviewServer>,
    /// URL of the running preview, shown in the modal.
    pub(crate) preview_url: Option<String>,
    search: SearchState,
    coderun: CodeRunState,
    update: UpdateState,
    /// The release the user can install, kept out of the UI projection.
    available_update: Option<ReleaseInfo>,
    update_package: PackageKind,
    /// Whether the running check was started by the user.
    update_announce: bool,
    update_auto_checked: bool,
    /// The dedicated terminal tab used by the Run button, when one exists.
    coderun_terminal: Option<u64>,
    /// The directory the dedicated Run terminal was started in.
    coderun_terminal_directory: Option<PathBuf>,
    terminals: TerminalManager,
    pub(crate) tasks: BackgroundTasks,
    storage: Storage,
    recent: Recent,
    /// Recent workspaces that the background existence check found missing.
    recent_missing: HashMap<PathBuf, bool>,
    recent_check_generation: u64,
    recent_check_pending: bool,
    last_recent_check: Instant,
    /// Last bell count observed per terminal session.
    terminal_bell_counts: HashMap<u64, u64>,
    /// Python detected for the active terminal directory.
    ///
    /// The pair is the directory the probe ran in and its result, so a failed
    /// probe is remembered too instead of spawning Python every frame.
    python_status: Option<(PathBuf, Option<PythonInfo>)>,
    notifications: Vec<Notification>,
    requests: Vec<AppRequest>,
    closed: Vec<ClosedTab>,
    format_preview: Option<FormatPreview>,
    git: GitStatuses,
    git_refresh_pending: bool,
    last_git_refresh: Instant,
    /// Whether a status refresh is already queued on a worker.
    git_status_in_flight: bool,
    /// Why the last status refresh failed, if it did.
    git_status_error: Option<String>,
    /// The Git command currently running.
    git_task: Option<GitTask>,
    /// Why the last Git operation failed.
    git_error: Option<String>,
    git_commit_message: String,
    git_amend: bool,
    git_branches: Vec<GitBranch>,
    git_branches_loading: bool,
    git_branches_error: Option<String>,
    git_history: Vec<GitCommit>,
    git_history_loading: bool,
    git_history_error: Option<String>,
    git_incoming: Vec<GitCommit>,
    git_incoming_loading: bool,
    git_incoming_error: Option<String>,
    /// Whether the history modal lists upstream commits.
    git_history_incoming: bool,
    /// Whether the source control graph has loaded history for this branch.
    git_history_loaded: bool,
    /// Whether the graph shows every branch instead of following `HEAD`.
    git_history_all: bool,
    /// Invalidates in-flight history requests after a branch or root change.
    git_history_generation: u64,
    git_blame: Option<GitBlameView>,
    git_diff: Option<GitDiffView>,
    pending_chords: Vec<KeyChord>,
    next_tab_id: u64,
    next_untitled: u32,
    last_tick: Instant,
    last_edit_at: Instant,
    last_revision_signature: u64,
    /// Session restore work that has not been applied yet.
    ///
    /// The UI restores the workspace and one file per frame so a large
    /// session can never hold the event loop long enough for the desktop to
    /// mark the window as "not responding".
    session_restore: Option<SessionRestore>,
}

/// Incremental session restore state.
#[derive(Debug, Clone, Default)]
struct SessionRestore {
    workspace: Option<PathBuf>,
    expanded: Vec<PathBuf>,
    files: Vec<PathBuf>,
    primary: Option<PathBuf>,
    secondary: Option<PathBuf>,
    workspace_done: bool,
    next_file: usize,
}

/// Theme directories shipped beside an installed executable.
///
/// Portable archives keep `themes/` next to the binary, macOS bundles keep it
/// in `Contents/Resources`, and Linux packages install it under
/// `share/tavryne-code`. All three layouts are checked; the user configuration
/// directory remains the first search path.
fn bundled_theme_dirs(executable: &Path) -> Vec<PathBuf> {
    let Some(bin_dir) = executable.parent() else {
        return Vec::new();
    };
    vec![
        bin_dir.join("themes"),
        bin_dir.join("../Resources/themes"),
        bin_dir.join("../share/tavryne-code/themes"),
    ]
}

/// Every directory that may contain a theme, in priority order.
fn theme_search_dirs(config_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    push_theme_dir(&mut dirs, config_dir.to_path_buf());
    if let Ok(executable) = std::env::current_exe() {
        for directory in bundled_theme_dirs(&executable) {
            push_theme_dir(&mut dirs, directory);
        }
    }
    push_theme_dir(&mut dirs, PathBuf::from("/usr/share/tavryne-code/themes"));
    dirs
}

fn push_theme_dir(dirs: &mut Vec<PathBuf>, directory: PathBuf) {
    if !directory.is_dir() {
        return;
    }
    let directory = directory.canonicalize().unwrap_or(directory);
    if !dirs.contains(&directory) {
        dirs.push(directory);
    }
}

impl Application {
    /// Build the core from loaded configuration.
    ///
    /// Startup never blocks on the network or on external tools: CodeRun
    /// discovery runs on a background thread and a missing `coderun` only
    /// affects the run commands.
    ///
    /// This restores the previous session synchronously. The window shell uses
    /// [`Application::new_deferred`] instead so the first frame can be painted
    /// before any session files are opened.
    pub fn new(config: Config) -> Self {
        Self::new_inner(config, true)
    }

    /// Build the core without touching the previous session.
    ///
    /// The session is queued and applied by [`Application::restore_session_step`]
    /// one file at a time. This keeps the window responsive during startup.
    pub fn new_deferred(config: Config) -> Self {
        Self::new_inner(config, false)
    }

    fn new_inner(config: Config, restore_now: bool) -> Self {
        let mut themes = ThemeManager::new();
        for directory in theme_search_dirs(config.paths.themes_dir()) {
            for error in themes.load_dir(directory) {
                log::warn!("theme not loaded: {error}");
            }
        }
        if let Some(name) = resolve_theme_name(&themes, &config.settings.appearance.theme) {
            if let Err(error) = themes.set_active(&name) {
                log::warn!("could not activate theme {name}: {error}");
            }
        }

        let mut keymap = Keymap::defaults();
        let keybindings = config.paths.keybindings_file();
        if keybindings.is_file() {
            match fs::read_to_string(&keybindings) {
                Ok(text) => {
                    if let Err(error) = keymap.apply_toml(&text) {
                        log::warn!("could not load {}: {error}", keybindings.display());
                    }
                }
                Err(error) => log::warn!("could not read {}: {error}", keybindings.display()),
            }
        }
        for conflict in keymap.conflicts() {
            log::warn!(
                "keybinding conflict on {}: {} and {}",
                conflict.keys_display(),
                conflict.first.id(),
                conflict.second.id()
            );
        }

        let search = SearchState::from_settings(&config.settings);
        let coderun = CodeRunState::from_settings(&config.settings);
        let terminal_options = config.settings.terminal.terminal_options(None);
        let storage = Storage::new(config.paths.clone());
        let recent = storage.load_recent();
        let sidebar_visible = config.settings.appearance.show_sidebar;
        let agent_docked = config.settings.workbench.agent_docked;
        let copilot_enabled = config.settings.editor.copilot;

        let mut app = Self {
            config,
            themes,
            keymap,
            registry: CommandRegistry::new(),
            workspace: None,
            tabs: Vec::new(),
            welcome_tab: None,
            walkthrough_tab: None,
            walkthrough: WalkthroughState::default(),
            clone_state: None,
            primary: None,
            secondary: None,
            focused_pane: Pane::Primary,
            focus: Focus::Editor,
            sidebar: SidebarView::Explorer,
            sidebar_visible,
            agent_docked,
            terminal_visible: false,
            panel: crate::panel::PanelState::default(),
            problems: crate::problems::ProblemsState::default(),
            copilot: crate::copilot::CopilotState::new(copilot_enabled),
            overlay: Overlay::None,
            viewer: None,
            agent: crate::agent::AgentState::default(),
            extensions: crate::extensions::ExtensionsState::default(),
            liveshare: crate::liveshare::LiveShareState::default(),
            github: crate::github::GithubState::default(),
            worktrees: crate::worktrees::WorktreeState::default(),
            whats_new_since: None,
            remote: crate::remote::RemoteState::default(),
            preview: None,
            preview_url: None,
            search,
            coderun,
            update: UpdateState::default(),
            available_update: None,
            update_package: update::detect_package(),
            update_announce: false,
            update_auto_checked: false,
            coderun_terminal: None,
            coderun_terminal_directory: None,
            terminals: TerminalManager::new(terminal_options),
            tasks: BackgroundTasks::new(),
            storage,
            recent,
            recent_missing: HashMap::new(),
            recent_check_generation: 0,
            recent_check_pending: false,
            last_recent_check: Instant::now(),
            terminal_bell_counts: HashMap::new(),
            python_status: None,
            notifications: Vec::new(),
            requests: Vec::new(),
            closed: Vec::new(),
            format_preview: None,
            git: GitStatuses::default(),
            git_refresh_pending: false,
            last_git_refresh: Instant::now(),
            git_status_in_flight: false,
            git_status_error: None,
            git_task: None,
            git_error: None,
            git_commit_message: String::new(),
            git_amend: false,
            git_branches: Vec::new(),
            git_branches_loading: false,
            git_branches_error: None,
            git_history: Vec::new(),
            git_history_loading: false,
            git_history_error: None,
            git_incoming: Vec::new(),
            git_incoming_loading: false,
            git_incoming_error: None,
            git_history_incoming: false,
            git_history_loaded: false,
            git_history_all: false,
            git_history_generation: 0,
            git_blame: None,
            git_diff: None,
            pending_chords: Vec::new(),
            next_tab_id: 1,
            next_untitled: 1,
            last_tick: Instant::now(),
            last_edit_at: Instant::now(),
            last_revision_signature: 0,
            session_restore: None,
        };

        app.schedule_recent_check();
        if app.coderun.availability != CodeRunAvailability::Disabled {
            app.discover_coderun();
        }
        if restore_now {
            app.restore_session();
        } else {
            app.queue_session_restore();
        }
        app.last_revision_signature = app.revision_signature();
        app
    }

    // Configuration -------------------------------------------------------

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Directory for settings, state and per-account agent credentials.
    pub fn data_directory(&self) -> &Path {
        self.storage.paths().data_dir()
    }

    pub fn settings(&self) -> &Settings {
        &self.config.settings
    }

    pub fn themes(&self) -> &ThemeManager {
        &self.themes
    }

    pub fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    pub fn registry(&self) -> &CommandRegistry {
        &self.registry
    }

    pub fn recent(&self) -> &Recent {
        &self.recent
    }

    /// Recently opened workspaces, newest first.
    pub fn recent_workspaces(&self) -> &[PathBuf] {
        &self.recent.workspaces
    }

    /// Whether the background check found a recent workspace missing.
    ///
    /// Unknown paths return `false` so the Welcome page shows a neutral row
    /// until the worker reports back.
    pub fn recent_workspace_missing(&self, path: &Path) -> bool {
        self.recent_missing.contains_key(path)
    }

    /// Remove one workspace from the recent list and persist the change.
    pub fn remove_recent_workspace(&mut self, path: impl AsRef<Path>) {
        let path = path.as_ref();
        let before = self.recent.workspaces.len();
        self.recent
            .workspaces
            .retain(|candidate| candidate.as_path() != path);
        if self.recent.workspaces.len() == before {
            return;
        }
        self.recent_missing.remove(path);
        if let Err(error) = self.storage.save_recent(&self.recent) {
            log::warn!("could not save recent list: {error}");
        }
        self.schedule_recent_check();
    }

    fn schedule_recent_check(&mut self) {
        if self.recent.workspaces.is_empty() {
            self.recent_missing.clear();
            self.recent_check_pending = false;
            return;
        }
        self.recent_check_generation = self.recent_check_generation.wrapping_add(1);
        self.recent_check_pending = true;
        self.last_recent_check = Instant::now();
        self.tasks
            .check_recent_paths(self.recent.workspaces.clone(), self.recent_check_generation);
    }

    /// Ask the shell to open a workspace in a separate window.
    pub fn open_workspace_in_new_window(&mut self, path: impl AsRef<Path>) {
        self.requests.push(AppRequest::OpenWorkspaceInNewWindow {
            path: path.as_ref().to_path_buf(),
        });
    }

    /// Replace settings, apply them to every open tab and persist them.
    pub fn apply_settings(&mut self, mut settings: Settings) {
        settings.normalize();
        let query = self.search.query.clone();
        let replacement = self.search.replacement.clone();
        self.config.settings = settings;
        self.copilot
            .client
            .set_enabled(self.config.settings.editor.copilot);
        if !self.config.settings.editor.copilot {
            self.copilot.inline = None;
            self.copilot.pending = None;
        }
        for tab in &mut self.tabs {
            tab.apply_settings(&self.config.settings);
        }
        let working_directory = self.workspace.as_ref().map(|w| w.root().to_path_buf());
        self.terminals.set_options(
            self.config
                .settings
                .terminal
                .terminal_options(working_directory),
        );
        self.search = SearchState::from_settings(&self.config.settings);
        self.search.query = query;
        self.search.replacement = replacement;
        if let Some(workspace) = self.workspace.as_mut() {
            workspace.set_options(self.config.settings.files.tree_options());
        }
        if let Some(name) = resolve_theme_name(&self.themes, &self.config.settings.appearance.theme)
        {
            let _ = self.themes.set_active(&name);
        }
        self.agent_docked = self.config.settings.workbench.agent_docked;
        self.coderun.availability = if self.config.settings.tools.coderun.enabled {
            if self.coderun.install.is_some() {
                CodeRunAvailability::Available
            } else {
                CodeRunAvailability::Unknown
            }
        } else {
            CodeRunAvailability::Disabled
        };
        if let Err(error) = self.config.save() {
            log::warn!("could not save settings: {error}");
        }
    }

    /// Reload `settings.toml` from disk and apply it.
    pub fn reload_settings(&mut self) -> Result<()> {
        self.config.reload()?;
        let settings = self.config.settings.clone();
        self.apply_settings(settings);
        Ok(())
    }

    /// Persist settings without changing the running configuration.
    pub fn save_settings(&self) -> Result<()> {
        self.config.save()?;
        Ok(())
    }

    /// Whether the current user can open files from the desktop's file manager.
    pub fn shell_registered(&self) -> bool {
        crate::shell::is_registered()
    }

    /// Add or remove the current user's file-manager entries.
    pub fn set_shell_integration(&mut self, enabled: bool) -> std::io::Result<()> {
        crate::shell::set_registered(enabled)
    }

    /// Open one of the agent instruction files, creating it first when asked.
    pub fn open_instruction_file(&mut self, path: PathBuf, create: bool) {
        if create && !path.is_file() {
            if let Some(parent) = path.parent() {
                if let Err(error) = fs::create_dir_all(parent) {
                    self.notify_error(format!("Could not create {}: {error}", parent.display()));
                    return;
                }
            }
            if let Err(error) = fs::write(&path, "") {
                self.notify_error(format!("Could not create {}: {error}", path.display()));
                return;
            }
        }
        match self.open_file(&path) {
            Ok(_) => self.close_overlay(),
            Err(error) => self.notify_error(error.to_string()),
        }
    }

    /// Reload `keybindings.toml`, falling back to defaults for a missing file.
    pub fn reload_keybindings(&mut self) -> Result<()> {
        let mut keymap = Keymap::defaults();
        let path = self.config.paths.keybindings_file();
        if path.is_file() {
            let text = fs::read_to_string(&path).map_err(|error| AppError::io(&path, error))?;
            keymap.apply_toml(&text)?;
        }
        self.keymap = keymap;
        Ok(())
    }

    // Workspace -----------------------------------------------------------

    pub fn workspace(&self) -> Option<&Workspace> {
        self.workspace.as_ref()
    }

    pub fn workspace_mut(&mut self) -> Option<&mut Workspace> {
        self.workspace.as_mut()
    }

    /// Open a folder as the workspace.
    pub fn open_workspace(&mut self, root: impl AsRef<Path>) -> Result<()> {
        let root = root.as_ref().to_path_buf();
        self.open_workspace_inner(&root, Vec::new(), true)
    }

    fn open_workspace_inner(
        &mut self,
        root: &Path,
        expanded: Vec<PathBuf>,
        announce: bool,
    ) -> Result<()> {
        let options = self.config.settings.files.tree_options();
        let watch = self.config.settings.files.watch_files;
        let mut workspace = Workspace::open(root, options, watch)?;
        if !expanded.is_empty() {
            workspace.restore_expanded(expanded);
        }
        let canonical = workspace.root().to_path_buf();
        self.workspace = Some(workspace);
        self.agent.reset_workspace_context();
        self.reset_git_state();
        let working_directory = self.workspace.as_ref().map(|w| w.root().to_path_buf());
        self.terminals.set_options(
            self.config
                .settings
                .terminal
                .terminal_options(working_directory),
        );
        self.search.clear();
        self.record_workspace(&canonical);
        if announce {
            self.notify_success(format!("Opened {}", canonical.display()));
        }
        self.refresh_git_status();
        Ok(())
    }

    pub fn close_workspace(&mut self) {
        self.workspace = None;
        self.agent.reset_workspace_context();
        self.search.clear();
        self.reset_git_state();
        self.terminals
            .set_options(self.config.settings.terminal.terminal_options(None));
    }

    // Git status ----------------------------------------------------------

    /// Status of every changed path in the workspace repository.
    pub fn git_statuses(&self) -> &GitStatuses {
        &self.git
    }

    /// Status of one path, if the repository reports it as changed.
    pub fn git_status_for(&self, path: &Path) -> Option<GitStatus> {
        self.git.status_for(path)
    }

    /// Whether the workspace folder is inside a Git repository.
    pub fn git_is_repository(&self) -> bool {
        self.git.is_repository()
    }

    /// The repository root reported by Git.
    pub fn git_root(&self) -> Option<&Path> {
        self.git.root.as_deref()
    }

    /// Why the last status refresh failed.
    pub fn git_status_error(&self) -> Option<&str> {
        self.git_status_error.as_deref()
    }

    /// The Git command currently running, if any.
    pub fn git_task(&self) -> Option<GitTask> {
        self.git_task
    }

    /// Whether a Git command is currently running.
    pub fn git_busy(&self) -> bool {
        self.git_task.is_some()
    }

    /// Why the last Git operation failed.
    pub fn git_error(&self) -> Option<&str> {
        self.git_error.as_deref()
    }

    pub fn clear_git_error(&mut self) {
        self.git_error = None;
    }

    pub fn git_commit_message(&self) -> &str {
        &self.git_commit_message
    }

    pub fn set_git_commit_message(&mut self, message: String) {
        self.git_commit_message = message;
    }

    pub fn git_amend(&self) -> bool {
        self.git_amend
    }

    pub fn set_git_amend(&mut self, amend: bool) {
        self.git_amend = amend;
    }

    pub fn git_branches(&self) -> &[GitBranch] {
        &self.git_branches
    }

    pub fn git_branches_loading(&self) -> bool {
        self.git_branches_loading
    }

    pub fn git_branches_error(&self) -> Option<&str> {
        self.git_branches_error.as_deref()
    }

    pub fn git_history(&self) -> &[GitCommit] {
        &self.git_history
    }

    pub fn git_history_loading(&self) -> bool {
        self.git_history_loading
    }

    pub fn git_history_error(&self) -> Option<&str> {
        self.git_history_error.as_deref()
    }

    pub fn git_incoming(&self) -> &[GitCommit] {
        &self.git_incoming
    }

    pub fn git_incoming_loading(&self) -> bool {
        self.git_incoming_loading
    }

    pub fn git_incoming_error(&self) -> Option<&str> {
        self.git_incoming_error.as_deref()
    }

    pub fn git_history_incoming(&self) -> bool {
        self.git_history_incoming
    }

    /// Switch the history modal between local and upstream commits.
    pub fn set_git_history_incoming(&mut self, incoming: bool) {
        if self.git_history_incoming == incoming {
            return;
        }
        self.git_history_incoming = incoming;
        if incoming {
            self.refresh_git_incoming();
        } else {
            self.refresh_git_history();
        }
    }

    /// Read upstream commits not in the local branch.
    pub fn refresh_git_incoming(&mut self) {
        let Some(root) = self.git.root.clone() else {
            self.git_incoming.clear();
            self.git_incoming_loading = false;
            self.git_incoming_error = Some("This folder is not a Git repository".to_string());
            return;
        };
        self.git_history_generation = self.git_history_generation.wrapping_add(1);
        self.git_incoming_loading = true;
        self.git_incoming_error = None;
        self.tasks.git_incoming(root, self.git_history_generation);
    }

    /// Whether the source control graph has already loaded history.
    pub fn git_history_loaded(&self) -> bool {
        self.git_history_loaded
    }

    /// Whether the graph follows all branches instead of `HEAD`.
    pub fn git_history_all(&self) -> bool {
        self.git_history_all
    }

    /// Switch the graph between the current branch and every branch.
    pub fn set_git_history_all(&mut self, all: bool) {
        if self.git_history_all == all {
            return;
        }
        self.git_history_all = all;
        if self.git_is_repository() {
            self.refresh_git_history();
        }
    }

    pub fn git_blame(&self) -> Option<&GitBlameView> {
        self.git_blame.as_ref()
    }

    pub fn git_diff(&self) -> Option<&GitDiffView> {
        self.git_diff.as_ref()
    }

    /// Queue a debounced git refresh after the UI changed files on disk.
    pub fn files_changed(&mut self) {
        self.git_refresh_pending = true;
    }

    /// Refresh git status immediately, for an explicit user request.
    pub fn refresh_git_status_now(&mut self) {
        self.refresh_git_status();
    }

    fn refresh_git_status(&mut self) {
        let Some(root) = self
            .workspace
            .as_ref()
            .map(|workspace| workspace.root().to_path_buf())
        else {
            self.git = GitStatuses::default();
            self.git_refresh_pending = false;
            return;
        };
        if self.git_status_in_flight {
            self.git_refresh_pending = true;
            return;
        }
        self.git_status_in_flight = true;
        self.tasks.git_status(root);
        self.git_refresh_pending = false;
        self.last_git_refresh = Instant::now();
    }

    fn workspace_root(&self) -> Option<PathBuf> {
        self.workspace
            .as_ref()
            .map(|workspace| workspace.root().to_path_buf())
    }

    /// Run one Git action on a worker, guarding against overlapping commands.
    fn run_git(&mut self, action: GitAction) {
        let Some(root) = self.git.root.clone() else {
            self.notify_error("This folder is not a Git repository");
            return;
        };
        if self.git_task.is_some() {
            self.notify_info("A Git operation is already running");
            return;
        }
        self.git_task = Some(action.task());
        self.git_error = None;
        self.tasks.git_action(root, action);
    }

    pub fn git_stage(&mut self, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            self.run_git(GitAction::Stage(paths));
        }
    }

    pub fn git_unstage(&mut self, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            self.run_git(GitAction::Unstage(paths));
        }
    }

    pub fn git_stage_all(&mut self) {
        self.run_git(GitAction::StageAll);
    }

    pub fn git_unstage_all(&mut self) {
        self.run_git(GitAction::UnstageAll);
    }

    /// Discard working-tree changes. The UI must confirm this first.
    pub fn git_discard(&mut self, paths: Vec<PathBuf>) {
        if !paths.is_empty() {
            self.run_git(GitAction::Discard(paths));
        }
    }

    pub fn git_commit(&mut self) {
        self.git_commit_after(CommitAfter::Nothing);
    }

    /// Commit, then optionally push or pull-and-push.
    pub fn git_commit_after(&mut self, after: CommitAfter) {
        let message = self.git_commit_message.trim().to_string();
        if message.is_empty() && !self.git_amend {
            self.notify_error("Enter a commit message before committing");
            return;
        }
        self.run_git(GitAction::Commit {
            message,
            amend: self.git_amend,
            after,
        });
    }

    pub fn git_commit_push(&mut self) {
        self.git_commit_after(CommitAfter::Push);
    }

    pub fn git_commit_sync(&mut self) {
        self.git_commit_after(CommitAfter::Sync);
    }

    /// Amend the last commit without requiring the amend checkbox.
    pub fn git_commit_amend(&mut self) {
        self.git_amend = true;
        self.git_commit();
    }

    pub fn git_init(&mut self) {
        let Some(root) = self.workspace_root() else {
            self.notify_error("Open a folder before initializing a repository");
            return;
        };
        if self.git_task.is_some() {
            self.notify_info("A Git operation is already running");
            return;
        }
        self.git_task = Some(GitTask::Init);
        self.git_error = None;
        self.tasks.git_action(root, GitAction::Init);
    }

    pub fn git_fetch(&mut self) {
        self.run_git(GitAction::Fetch);
    }

    pub fn git_pull(&mut self) {
        self.run_git(GitAction::Pull);
    }

    pub fn git_push(&mut self) {
        self.run_git(GitAction::Push);
    }

    pub fn git_sync(&mut self) {
        self.run_git(GitAction::Sync);
    }

    /// Delete the repository's `.git` directory. The UI confirms first.
    pub fn git_remove_repository(&mut self) {
        self.run_git(GitAction::RemoveRepository);
    }

    /// Append an already-formatted pattern to `.gitignore`.
    pub fn git_ignore(&mut self, pattern: impl Into<String>) {
        let pattern = pattern.into().trim().to_string();
        if pattern.is_empty() {
            return;
        }
        self.run_git(GitAction::Ignore(pattern));
    }

    /// Append a workspace path to `.gitignore`, using forward slashes.
    pub fn git_ignore_path(&mut self, path: PathBuf) {
        let Some(root) = self.git.root.clone() else {
            self.notify_error("This folder is not a Git repository");
            return;
        };
        let relative = path.strip_prefix(&root).unwrap_or(&path);
        let pattern = relative.to_string_lossy().replace('\\', "/");
        self.git_ignore(pattern);
    }

    pub fn git_checkout_branch(&mut self, name: impl Into<String>) {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            self.notify_error("Enter a branch name");
            return;
        }
        self.run_git(GitAction::Checkout(name));
    }

    pub fn git_create_branch(&mut self, name: impl Into<String>, checkout: bool) {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            self.notify_error("Enter a branch name");
            return;
        }
        self.run_git(GitAction::CreateBranch { name, checkout });
    }

    pub fn git_delete_branch(&mut self, name: impl Into<String>) {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            return;
        }
        self.run_git(GitAction::DeleteBranch(name));
    }

    pub fn git_merge_branch(&mut self, name: impl Into<String>) {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            return;
        }
        self.run_git(GitAction::Merge(name));
    }

    /// Settle conflict markers in the given paths and stage the result.
    pub fn git_resolve_conflicts(&mut self, paths: Vec<PathBuf>, resolution: ConflictResolution) {
        if !paths.is_empty() {
            self.run_git(GitAction::Resolve { paths, resolution });
        }
    }

    /// Open the branch picker and load the local branch list.
    pub fn open_git_branches(&mut self) {
        self.overlay = Overlay::GitBranches;
        self.refresh_git_branches();
    }

    pub fn refresh_git_branches(&mut self) {
        let Some(root) = self.git.root.clone() else {
            self.git_branches.clear();
            self.git_branches_loading = false;
            self.git_branches_error = Some("This folder is not a Git repository".to_string());
            return;
        };
        self.git_branches_loading = true;
        self.git_branches_error = None;
        self.tasks.git_branches(root);
    }

    /// Open the repository history and load recent commits.
    pub fn open_git_history(&mut self) {
        self.overlay = Overlay::GitHistory;
        self.refresh_git_history();
    }

    pub fn refresh_git_history(&mut self) {
        let Some(root) = self.git.root.clone() else {
            self.git_history.clear();
            self.git_history_loading = false;
            self.git_history_error = Some("This folder is not a Git repository".to_string());
            return;
        };
        self.git_history_generation = self.git_history_generation.wrapping_add(1);
        self.git_history_loading = true;
        self.git_history_error = None;
        self.tasks
            .git_history(root, self.git_history_all, self.git_history_generation);
    }

    /// Load the graph once when the Source Control view first becomes visible.
    ///
    /// The loaded flag prevents an empty repository from being re-queried on
    /// every frame; explicit refreshes still go through
    /// [`Self::refresh_git_history`].
    pub fn ensure_git_graph_loaded(&mut self) {
        if !self.git_is_repository() || self.git_history_loaded || self.git_history_loading {
            return;
        }
        self.refresh_git_history();
    }

    /// Show blame for one file in a modal.
    pub fn git_view_blame(&mut self, path: PathBuf) {
        let Some(root) = self.git.root.clone() else {
            self.notify_error("This folder is not a Git repository");
            return;
        };
        self.git_blame = Some(GitBlameView {
            path: path.clone(),
            lines: Vec::new(),
            loading: true,
            error: None,
        });
        self.overlay = Overlay::GitBlame;
        self.tasks.git_blame(root, path);
    }

    /// Show a side-by-side diff for one file in a modal.
    pub fn git_view_diff(&mut self, path: PathBuf, staged: bool) {
        let Some(root) = self.git.root.clone() else {
            self.notify_error("This folder is not a Git repository");
            return;
        };
        self.git_diff = Some(GitDiffView {
            path: path.clone(),
            staged,
            original: String::new(),
            modified: String::new(),
            binary: false,
            loading: true,
            error: None,
        });
        self.overlay = Overlay::GitDiff;
        self.tasks.git_diff(root, path, staged);
    }

    /// Clear every projection of Git state, for example on workspace close.
    fn reset_git_state(&mut self) {
        self.git = GitStatuses::default();
        self.git_refresh_pending = false;
        self.git_status_in_flight = false;
        self.git_status_error = None;
        self.git_error = None;
        self.git_commit_message.clear();
        self.git_amend = false;
        self.git_branches.clear();
        self.git_branches_loading = false;
        self.git_branches_error = None;
        self.git_history.clear();
        self.git_history_loading = false;
        self.git_history_error = None;
        self.git_incoming.clear();
        self.git_incoming_loading = false;
        self.git_incoming_error = None;
        self.git_history_incoming = false;
        self.git_history_loaded = false;
        self.git_history_all = false;
        self.git_history_generation = self.git_history_generation.wrapping_add(1);
        self.git_blame = None;
        self.git_diff = None;
    }

    fn record_workspace(&mut self, path: &Path) {
        self.recent.record_workspace(
            path.to_path_buf(),
            self.config.settings.session.recent_limit,
        );
        if let Err(error) = self.storage.save_recent(&self.recent) {
            log::warn!("could not save recent list: {error}");
        }
        self.schedule_recent_check();
    }

    // Tabs ----------------------------------------------------------------

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// Identifier of the Welcome tab, when it is open.
    pub fn welcome_tab_id(&self) -> Option<TabId> {
        self.welcome_tab
    }

    /// Identifier of the Walkthroughs tab, when it is open.
    pub fn walkthrough_tab_id(&self) -> Option<TabId> {
        self.walkthrough_tab
    }

    /// Whether an identifier belongs to one of the virtual tabs.
    fn is_virtual_tab(&self, id: TabId) -> bool {
        self.welcome_tab == Some(id) || self.walkthrough_tab == Some(id)
    }

    /// Whether a tab identifier belongs to an open document or virtual tab.
    fn tab_exists(&self, id: TabId) -> bool {
        self.is_virtual_tab(id) || self.tab(id).is_some()
    }

    /// The first tab to reveal when the active tab disappears.
    ///
    /// Documents come first, then the virtual tabs in strip order.
    fn first_tab_id(&self) -> Option<TabId> {
        self.tabs
            .first()
            .map(Tab::id)
            .or(self.welcome_tab)
            .or(self.walkthrough_tab)
    }

    /// Open the Welcome tab, or focus it when it is already open.
    ///
    /// Welcome is a singleton: repeated calls never create duplicate tabs.
    pub fn open_welcome(&mut self) -> TabId {
        if let Some(id) = self.welcome_tab {
            self.reveal_tab(id);
            self.overlay = Overlay::None;
            return id;
        }
        let id = self.allocate_tab_id();
        self.welcome_tab = Some(id);
        self.assign_active(id);
        self.overlay = Overlay::None;
        id
    }

    /// Open the Walkthroughs tab at a guide, or focus it when it is open.
    ///
    /// Walkthroughs are a singleton virtual tab. Opening a different guide
    /// reuses the tab and starts at that guide's first unfinished step.
    pub fn open_walkthrough(&mut self, guide: WalkthroughId) -> TabId {
        self.walkthrough.select_guide(guide);
        if let Some(id) = self.walkthrough_tab {
            self.reveal_tab(id);
            self.overlay = Overlay::None;
            return id;
        }
        let id = self.allocate_tab_id();
        self.walkthrough_tab = Some(id);
        self.assign_active(id);
        self.overlay = Overlay::None;
        id
    }

    /// Progress state for the Walkthroughs tab.
    pub fn walkthrough_state(&self) -> &WalkthroughState {
        &self.walkthrough
    }

    /// Switch the walkthrough guide without changing the tab.
    pub fn select_walkthrough(&mut self, guide: WalkthroughId) {
        self.walkthrough.select_guide(guide);
    }

    /// Advance to the next walkthrough step.
    pub fn walkthrough_next(&mut self) -> bool {
        self.walkthrough.advance()
    }

    /// Return to the previous walkthrough step.
    pub fn walkthrough_previous(&mut self) -> bool {
        self.walkthrough.retreat()
    }

    /// Mark the current walkthrough step complete or incomplete.
    pub fn toggle_walkthrough_step(&mut self) {
        self.walkthrough.toggle_current_step();
    }

    /// Clear completion marks for the current guide.
    pub fn reset_walkthrough(&mut self) {
        self.walkthrough.reset_current_guide();
    }

    /// Open Welcome when a window finishes starting.
    ///
    /// The preference is the only gate. A restored workspace, restored files
    /// and command-line paths (including "Open with" folders) no longer
    /// suppress the tab, so every normal launch starts on Welcome.
    pub fn finish_startup(&mut self) {
        if self.welcome_tab.is_some() || !self.config.settings.workbench.show_welcome_on_startup {
            return;
        }
        self.open_welcome();
    }

    /// Persist the startup Welcome preference immediately.
    pub fn set_show_welcome_on_startup(&mut self, enabled: bool) {
        if self.config.settings.workbench.show_welcome_on_startup == enabled {
            return;
        }
        self.config.settings.workbench.show_welcome_on_startup = enabled;
        if let Err(error) = self.config.save() {
            self.notify_error(format!("Could not save settings: {error}"));
        }
    }

    // Clone ---------------------------------------------------------------

    /// The clone currently running, or the last failed attempt.
    pub fn clone_state(&self) -> Option<&CloneState> {
        self.clone_state.as_ref()
    }

    /// Hide a failed clone card. A running clone cannot be dismissed.
    pub fn dismiss_clone_state(&mut self) {
        if self
            .clone_state
            .as_ref()
            .is_some_and(|state| !state.is_running())
        {
            self.clone_state = None;
        }
    }

    /// Start cloning a repository into a collision-free folder.
    ///
    /// The folder picker chooses the parent; this method derives the repository
    /// name, avoids existing paths and starts `git clone` on a worker thread.
    /// The cloned folder becomes the workspace when the worker reports success.
    pub fn start_clone(&mut self, url: &str, destination: &Path) -> Result<PathBuf> {
        let url = url.trim();
        if url.is_empty() {
            return Err(AppError::EmptyCloneUrl);
        }
        if url.starts_with('-') {
            return Err(AppError::InvalidCloneUrl(
                "the URL cannot start with '-'".to_string(),
            ));
        }
        if self
            .clone_state
            .as_ref()
            .is_some_and(CloneState::is_running)
        {
            return Err(AppError::CloneInProgress);
        }
        if !destination.is_dir() {
            return Err(AppError::CloneDestination(destination.to_path_buf()));
        }

        let name = repository_name(url);
        let target = target_directory(destination, &name);
        self.clone_state = Some(CloneState {
            url: url.to_string(),
            target: target.clone(),
            status: CloneStatus::Running,
        });
        self.tasks.clone_repository(url.to_string(), target.clone());
        self.notify_info(format!("Cloning {url} into {}", target.display()));
        Ok(target)
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id() == id)
    }

    pub fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|tab| tab.id() == id)
    }

    pub fn active_tab_id(&self) -> Option<TabId> {
        match self.focused_pane {
            Pane::Secondary if self.secondary.is_some() => self.secondary,
            _ => self.primary,
        }
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.active_tab_id().and_then(|id| self.tab(id))
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        match self.active_tab_id() {
            Some(id) => self.tab_mut(id),
            None => None,
        }
    }

    pub fn primary_tab_id(&self) -> Option<TabId> {
        self.primary
    }

    pub fn secondary_tab_id(&self) -> Option<TabId> {
        self.secondary
    }

    pub fn primary_tab(&self) -> Option<&Tab> {
        self.primary.and_then(|id| self.tab(id))
    }

    pub fn secondary_tab(&self) -> Option<&Tab> {
        self.secondary.and_then(|id| self.tab(id))
    }

    pub fn pane_tab(&self, pane: Pane) -> Option<&Tab> {
        match pane {
            Pane::Primary => self.primary_tab(),
            Pane::Secondary => self.secondary_tab(),
        }
    }

    pub fn is_split(&self) -> bool {
        self.secondary.is_some()
    }

    /// Make a tab visible, focusing the pane that already contains it.
    pub fn reveal_tab(&mut self, id: TabId) {
        if !self.tab_exists(id) {
            return;
        }
        if self.is_virtual_tab(id) && matches!(self.overlay, Overlay::Find | Overlay::Replace) {
            self.overlay = Overlay::None;
        }
        if self.secondary == Some(id) {
            self.focused_pane = Pane::Secondary;
        } else {
            if self.primary != Some(id) {
                if self.secondary == Some(id) {
                    self.secondary = None;
                }
                self.primary = Some(id);
            }
            self.focused_pane = Pane::Primary;
        }
        self.focus = Focus::Editor;
    }

    /// Select a tab in the focused pane.
    pub fn assign_active(&mut self, id: TabId) {
        if !self.tab_exists(id) {
            return;
        }
        if self.is_virtual_tab(id) && matches!(self.overlay, Overlay::Find | Overlay::Replace) {
            self.overlay = Overlay::None;
        }
        if self.focused_pane == Pane::Secondary && self.secondary.is_some() {
            if self.primary == Some(id) {
                self.focused_pane = Pane::Primary;
            } else {
                self.secondary = Some(id);
            }
        } else {
            if self.secondary == Some(id) {
                self.secondary = None;
            }
            self.primary = Some(id);
            self.focused_pane = Pane::Primary;
        }
        self.focus = Focus::Editor;
    }

    pub fn set_primary_tab(&mut self, id: TabId) {
        if !self.tab_exists(id) {
            return;
        }
        if self.secondary == Some(id) {
            self.secondary = None;
        }
        self.primary = Some(id);
    }

    /// Put a tab in the secondary pane. A tab cannot appear in both panes.
    pub fn set_secondary_tab(&mut self, id: TabId) {
        if !self.tab_exists(id) || self.primary == Some(id) {
            return;
        }
        self.secondary = Some(id);
        self.focused_pane = Pane::Secondary;
    }

    pub fn split_editor(&mut self) {
        if self.secondary.is_some() {
            self.focused_pane = Pane::Secondary;
            return;
        }
        let Some(active) = self.active_tab_id() else {
            return;
        };
        let Some(other) = self.tabs.iter().map(Tab::id).find(|id| *id != active) else {
            self.notify_info("Open another file to split the editor");
            return;
        };
        if self.focused_pane == Pane::Primary {
            self.secondary = Some(other);
            self.focused_pane = Pane::Secondary;
        } else {
            self.primary = Some(other);
            self.focused_pane = Pane::Primary;
        }
        self.focus = Focus::Editor;
    }

    pub fn close_split(&mut self) {
        self.secondary = None;
        self.focused_pane = Pane::Primary;
    }

    pub fn focused_pane(&self) -> Pane {
        self.focused_pane
    }

    pub fn set_focused_pane(&mut self, pane: Pane) {
        if pane == Pane::Secondary && self.secondary.is_none() {
            return;
        }
        self.focused_pane = pane;
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub fn set_focus(&mut self, focus: Focus) {
        self.focus = focus;
    }

    /// Create an empty untitled document.
    pub fn new_file(&mut self) -> TabId {
        let id = self.allocate_tab_id();
        let number = self.next_untitled;
        self.next_untitled = self.next_untitled.wrapping_add(1).max(1);
        let tab = Tab::untitled(id, number, &self.config.settings);
        self.tabs.push(tab);
        self.assign_active(id);
        self.overlay = Overlay::None;
        id
    }

    /// Open a file, or focus it when it is already open.
    pub fn open_file(&mut self, path: impl AsRef<Path>) -> Result<TabId> {
        let path = path.as_ref();
        let canonical = fs::canonicalize(path).map_err(|error| AppError::io(path, error))?;
        if let Some(id) = self.tab_id_for_path(&canonical) {
            self.reveal_tab(id);
            return Ok(id);
        }
        let metadata = fs::metadata(&canonical).map_err(|error| AppError::io(&canonical, error))?;
        let limit = self.config.settings.files.max_file_size;
        if metadata.len() > limit {
            return Err(AppError::FileTooLarge {
                path: canonical,
                size: metadata.len(),
                limit,
            });
        }

        let id = self.allocate_tab_id();
        let tab = Tab::open(id, &canonical, &self.config.settings)?;
        self.tabs.push(tab);
        self.assign_active(id);
        self.record_file(&canonical);
        self.refresh_quick_open_if_inside(&canonical);
        Ok(id)
    }

    /// Open a file or a folder, depending on what the path is.
    ///
    /// Files that are not valid UTF-8 fall back to the read-only viewer.
    pub fn open_path(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if path.is_dir() {
            self.open_workspace(path)
        } else {
            self.open_any(path)
        }
    }

    /// Open a file position produced by terminal output or a diagnostic.
    ///
    /// Relative paths resolve against the active terminal's working directory,
    /// then the workspace root. A leading `~` expands to the home directory.
    pub fn open_location(&mut self, path: impl AsRef<Path>, line: u32, column: Option<u32>) {
        let path = expand_home(path.as_ref());
        let resolved = if path.is_absolute() {
            path
        } else {
            let base = self
                .terminal_cwd()
                .or_else(|| {
                    self.workspace()
                        .map(|workspace| workspace.root().to_path_buf())
                })
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_default();
            base.join(path)
        };
        match self.open_file(&resolved) {
            Ok(id) => {
                self.reveal_tab(id);
                if let Some(tab) = self.active_tab_mut() {
                    tab.set_cursor_line_col(
                        line.saturating_sub(1) as usize,
                        column.unwrap_or(1).saturating_sub(1) as usize,
                    );
                }
                self.overlay = Overlay::None;
                self.focus = Focus::Editor;
            }
            Err(error) => {
                self.notify_error(format!("Could not open {}: {error}", resolved.display()))
            }
        }
    }

    /// Open a file as text, or show it in the read-only viewer when it is not
    /// valid UTF-8.
    pub fn open_any(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        match self.open_file(path) {
            Ok(_) => Ok(()),
            Err(AppError::Document(tavryne_buffer::DocumentError::InvalidUtf8 { .. })) => {
                self.open_viewer(path)
            }
            Err(error) => Err(error),
        }
    }

    /// Build a read-only projection for a binary file and show the viewer.
    pub fn open_viewer(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let canonical = fs::canonicalize(path).map_err(|error| AppError::io(path, error))?;
        let metadata = fs::metadata(&canonical).map_err(|error| AppError::io(&canonical, error))?;
        let limit = self.config.settings.files.max_file_size;
        if metadata.len() > limit {
            return Err(AppError::FileTooLarge {
                path: canonical,
                size: metadata.len(),
                limit,
            });
        }
        let bytes = fs::read(&canonical).map_err(|error| AppError::io(&canonical, error))?;
        let Some(view) = tavryne_viewer::view(&canonical, &bytes) else {
            return Err(AppError::Document(
                tavryne_buffer::DocumentError::InvalidUtf8 { path: canonical },
            ));
        };
        self.viewer = Some(crate::state::ViewerDocument {
            path: canonical.clone(),
            text: view.text,
            lang: view.lang,
            label: view.label.to_string(),
            banner: view.banner,
        });
        self.overlay = Overlay::Viewer;
        self.record_file(&canonical);
        Ok(())
    }

    /// The read-only binary file currently shown, if any.
    pub fn viewer(&self) -> Option<&crate::state::ViewerDocument> {
        self.viewer.as_ref()
    }

    pub fn open_files<I, P>(&mut self, paths: I)
    where
        I: IntoIterator<Item = P>,
        P: AsRef<Path>,
    {
        for path in paths {
            if let Err(error) = self.open_any(path) {
                self.notify_error(error.to_string());
            }
        }
    }

    fn allocate_tab_id(&mut self) -> TabId {
        let id = TabId::new(self.next_tab_id);
        self.next_tab_id = self.next_tab_id.wrapping_add(1).max(1);
        id
    }

    pub fn tab_id_for_path(&self, path: &Path) -> Option<TabId> {
        if let Some(tab) = self.tabs.iter().find(|tab| tab.path() == Some(path)) {
            return Some(tab.id());
        }
        let canonical = fs::canonicalize(path).ok()?;
        self.tabs
            .iter()
            .find(|tab| tab.path() == Some(canonical.as_path()))
            .map(Tab::id)
    }

    /// Keep an open tab pointed at a file that was renamed on disk.
    pub fn update_tab_path(&mut self, from: &Path, to: &Path) {
        let from = canonicalize_allow_missing(from);
        let to = canonicalize_allow_missing(to);
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.path() == Some(from.as_path()))
        {
            tab.editor_mut().document_mut().set_path(to);
        }
    }

    fn record_file(&mut self, path: &Path) {
        self.recent.record_file(
            path.to_path_buf(),
            self.config.settings.session.recent_limit,
        );
        if let Err(error) = self.storage.save_recent(&self.recent) {
            log::warn!("could not save recent list: {error}");
        }
    }

    fn refresh_quick_open_if_inside(&mut self, path: &Path) {
        let Some(workspace) = self.workspace.as_mut() else {
            return;
        };
        if path.starts_with(workspace.root()) {
            workspace.refresh_quick_open();
        }
    }

    // Saving and closing --------------------------------------------------

    pub fn any_dirty(&self) -> bool {
        self.tabs.iter().any(Tab::is_dirty)
    }

    pub fn save_active(&mut self) -> Result<()> {
        let id = self.active_tab_id().ok_or(AppError::NoActiveTab)?;
        self.save_tab(id)
    }

    pub fn save_tab(&mut self, id: TabId) -> Result<()> {
        self.save_tab_with(id, true)
    }

    /// Save without user-facing notifications or recent-file updates.
    ///
    /// Autosave uses this path so a background save does not reorder the
    /// recent list or flash a notification while the user is typing.
    fn save_tab_quietly(&mut self, id: TabId) -> Result<()> {
        self.save_tab_with(id, false)
    }

    fn save_tab_with(&mut self, id: TabId, notify: bool) -> Result<()> {
        if self.tab(id).and_then(Tab::path).is_none() {
            self.requests.push(AppRequest::SaveAsDialog { tab: id });
            return Ok(());
        }

        if self.config.settings.editor.format_on_save {
            if let Some(warning) = self.format_tab_sync(id) {
                self.notify_warning(format!("Format on save failed: {warning}"));
            }
        }

        let settings = self.config.settings.clone();
        let saved = match self.tab_mut(id) {
            Some(tab) => tab.save(&settings)?,
            None => return Err(AppError::TabNotFound(id)),
        };
        self.remote_sync_saved(&saved);
        if let Some(server) = self.preview.as_ref() {
            server.reload();
        }
        if notify {
            self.record_file(&saved);
            self.notify_success(format!(
                "Saved {}",
                saved
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| saved.display().to_string())
            ));
        }
        self.refresh_quick_open_if_inside(&saved);
        self.reload_after_saving_config(&saved);
        self.git_refresh_pending = true;
        Ok(())
    }

    pub fn save_as_tab(&mut self, id: TabId, path: impl AsRef<Path>) -> Result<()> {
        let target = canonical_target(path.as_ref());
        let settings = self.config.settings.clone();
        match self.tab_mut(id) {
            Some(tab) => tab.save_as(&target, &settings)?,
            None => return Err(AppError::TabNotFound(id)),
        }
        self.record_file(&target);
        self.refresh_quick_open_if_inside(&target);
        self.notify_success(format!("Saved {}", target.display()));
        self.reload_after_saving_config(&target);
        Ok(())
    }

    pub fn save_all(&mut self) -> Result<usize> {
        let ids: Vec<TabId> = self.tabs.iter().map(Tab::id).collect();
        let mut saved = 0usize;
        for id in ids {
            let has_path = self.tab(id).and_then(Tab::path).is_some();
            if has_path {
                self.save_tab(id)?;
                saved += 1;
            } else if self.tab(id).is_some_and(Tab::is_dirty) {
                self.requests.push(AppRequest::SaveAsDialog { tab: id });
            }
        }
        Ok(saved)
    }

    fn reload_after_saving_config(&mut self, path: &Path) {
        if path == self.config.paths.keybindings_file() {
            if let Err(error) = self.reload_keybindings() {
                self.notify_warning(format!("Keybindings were not reloaded: {error}"));
            }
        } else if path == self.config.paths.settings_file() {
            if let Err(error) = self.reload_settings() {
                self.notify_warning(format!("Settings were not reloaded: {error}"));
            }
        }
    }

    /// Close a tab. Dirty tabs queue a confirmation request instead.
    ///
    /// Virtual tabs are never dirty, so closing one only detaches the tab and
    /// leaves every open document untouched.
    pub fn close_tab(&mut self, id: TabId) -> CloseResult {
        if self.welcome_tab == Some(id) {
            self.close_welcome();
            return CloseResult::Closed;
        }
        if self.walkthrough_tab == Some(id) {
            self.close_walkthrough();
            return CloseResult::Closed;
        }
        let Some(index) = self.tabs.iter().position(|tab| tab.id() == id) else {
            return CloseResult::NotFound;
        };
        if self.tabs[index].is_dirty() {
            let title = self.tabs[index].title();
            self.requests
                .push(AppRequest::ConfirmClose { tab: id, title });
            return CloseResult::Pending;
        }
        self.remove_tab(index);
        CloseResult::Closed
    }

    /// Close every tab except `keep`, including the virtual tabs when they are
    /// not kept.
    pub fn close_others(&mut self, keep: TabId) {
        let mut ids: Vec<TabId> = self.tabs.iter().map(Tab::id).collect();
        if let Some(id) = self.welcome_tab {
            ids.push(id);
        }
        if let Some(id) = self.walkthrough_tab {
            ids.push(id);
        }
        for id in ids {
            if id != keep {
                self.close_tab(id);
            }
        }
    }

    fn close_welcome(&mut self) {
        let Some(id) = self.welcome_tab.take() else {
            return;
        };
        self.release_virtual_tab(id);
    }

    fn close_walkthrough(&mut self) {
        let Some(id) = self.walkthrough_tab.take() else {
            return;
        };
        self.release_virtual_tab(id);
    }

    /// Detach a closed virtual tab from the panes and reveal a replacement.
    fn release_virtual_tab(&mut self, id: TabId) {
        if self.secondary == Some(id) {
            self.secondary = None;
            if self.focused_pane == Pane::Secondary {
                self.focused_pane = Pane::Primary;
            }
        }
        if self.primary == Some(id) || self.primary.is_none() {
            self.primary = self.first_tab_id();
        }
        if self
            .primary
            .zip(self.secondary)
            .is_some_and(|(primary, secondary)| primary == secondary)
        {
            self.secondary = None;
        }
    }

    pub fn close_active(&mut self) -> CloseResult {
        match self.active_tab_id() {
            Some(id) => self.close_tab(id),
            None => CloseResult::NotFound,
        }
    }

    /// Close a tab after the user confirmed discarding its changes.
    pub fn confirm_close(&mut self, id: TabId) -> CloseResult {
        let Some(index) = self.tabs.iter().position(|tab| tab.id() == id) else {
            return CloseResult::NotFound;
        };
        self.remove_tab(index);
        CloseResult::Closed
    }

    fn remove_tab(&mut self, index: usize) {
        let id = self.tabs[index].id();
        let path = self.tabs[index].path().map(Path::to_path_buf);
        self.closed.push(self.tabs[index].close_snapshot());
        if self.closed.len() > CLOSED_TAB_LIMIT {
            self.closed.remove(0);
        }
        self.tabs.remove(index);
        if self
            .copilot
            .inline
            .as_ref()
            .is_some_and(|inline| inline.tab == id)
        {
            self.copilot.inline = None;
        }
        if self
            .copilot
            .pending
            .as_ref()
            .is_some_and(|pending| pending.tab == id)
        {
            self.copilot.pending = None;
        }
        if let Some(path) = path
            && !self
                .tabs
                .iter()
                .any(|tab| tab.path() == Some(path.as_path()))
        {
            self.copilot.client.did_close(&path);
        }

        if self.secondary == Some(id) {
            self.secondary = None;
            if self.focused_pane == Pane::Secondary {
                self.focused_pane = Pane::Primary;
            }
        }
        if self.primary == Some(id) {
            self.primary = if self.tabs.is_empty() {
                None
            } else if index < self.tabs.len() {
                Some(self.tabs[index].id())
            } else {
                Some(self.tabs[self.tabs.len() - 1].id())
            };
        }
        if self.primary.is_none() {
            self.primary = self.first_tab_id();
        }
        if self
            .primary
            .zip(self.secondary)
            .is_some_and(|(primary, secondary)| primary == secondary)
        {
            self.secondary = None;
        }
    }

    pub fn reopen_closed(&mut self) -> Result<Option<TabId>> {
        let Some(snapshot) = self.closed.pop() else {
            return Ok(None);
        };
        let id = self.allocate_tab_id();
        let settings = self.config.settings.clone();
        let tab = snapshot.reopen(id, &settings)?;
        self.tabs.push(tab);
        self.assign_active(id);
        Ok(Some(id))
    }

    pub fn closed_tab_count(&self) -> usize {
        self.closed.len()
    }

    // Editing -------------------------------------------------------------

    fn edit_active(&mut self, action: impl FnOnce(&mut Editor) -> bool) -> bool {
        let Some(id) = self.active_tab_id() else {
            return false;
        };
        match self.tab_mut(id) {
            Some(tab) => {
                let changed = action(tab.editor_mut());
                if changed {
                    tab.refresh_highlighting();
                }
                changed
            }
            None => false,
        }
    }

    pub fn type_char(&mut self, ch: char) -> bool {
        self.edit_active(|editor| editor.type_char(ch))
    }

    pub fn insert_text(&mut self, text: &str) -> bool {
        self.edit_active(|editor| editor.insert_text(text))
    }

    pub fn paste_text(&mut self, text: &str) -> bool {
        self.insert_text(text)
    }

    pub fn insert_newline(&mut self) -> bool {
        self.edit_active(Editor::insert_newline)
    }

    pub fn insert_tab(&mut self) -> bool {
        self.edit_active(Editor::insert_tab)
    }

    pub fn backspace(&mut self) -> bool {
        self.edit_active(Editor::backspace)
    }

    pub fn delete_forward(&mut self) -> bool {
        self.edit_active(Editor::delete)
    }

    pub fn undo(&mut self) -> bool {
        self.edit_active(Editor::undo)
    }

    pub fn redo(&mut self) -> bool {
        self.edit_active(Editor::redo)
    }

    pub fn copy(&mut self) -> bool {
        let text = self.active_tab().and_then(|tab| tab.editor().copy());
        match text {
            Some(text) => {
                self.requests.push(AppRequest::CopyToClipboard(text));
                true
            }
            None => false,
        }
    }

    pub fn cut(&mut self) -> bool {
        let Some(id) = self.active_tab_id() else {
            return false;
        };
        let text = match self.tab_mut(id) {
            Some(tab) => {
                let text = tab.editor_mut().cut();
                if text.is_some() {
                    tab.refresh_highlighting();
                }
                text
            }
            None => None,
        };
        match text {
            Some(text) => {
                self.requests.push(AppRequest::CopyToClipboard(text));
                true
            }
            None => false,
        }
    }

    pub fn select_all(&mut self) -> bool {
        self.edit_active(|editor| {
            editor.select_all();
            true
        })
    }

    pub fn select_line(&mut self) -> bool {
        self.edit_active(|editor| {
            editor.select_line();
            true
        })
    }

    pub fn select_word(&mut self) -> bool {
        self.edit_active(|editor| {
            editor.select_word();
            true
        })
    }

    pub fn add_cursor_above(&mut self) -> bool {
        self.edit_active(Editor::add_cursor_above)
    }

    pub fn add_cursor_below(&mut self) -> bool {
        self.edit_active(Editor::add_cursor_below)
    }

    pub fn add_cursor_at(&mut self, position: usize) -> bool {
        self.edit_active(|editor| {
            editor.add_cursor(position);
            true
        })
    }

    pub fn collapse_cursors(&mut self) -> bool {
        self.edit_active(|editor| {
            editor.collapse_cursors();
            true
        })
    }

    pub fn move_cursor(&mut self, motion: Motion, extend: bool) -> bool {
        self.edit_active(|editor| {
            if extend {
                editor.extend_selection(motion);
            } else {
                editor.move_cursor(motion);
            }
            true
        })
    }

    pub fn set_cursor(&mut self, position: usize, extend: bool) -> bool {
        self.edit_active(|editor| {
            if extend {
                let anchor = editor.primary_cursor().anchor();
                editor.set_selection(anchor, position);
            } else {
                editor.set_cursor(position);
            }
            true
        })
    }

    pub fn set_selection(&mut self, anchor: usize, head: usize) -> bool {
        self.edit_active(|editor| {
            editor.set_selection(anchor, head);
            true
        })
    }

    pub fn toggle_comment(&mut self) -> bool {
        self.edit_active(Editor::toggle_comment)
    }

    pub fn duplicate_line(&mut self) -> bool {
        self.edit_active(Editor::duplicate_line)
    }

    pub fn delete_line(&mut self) -> bool {
        self.edit_active(Editor::delete_line)
    }

    pub fn move_line_up(&mut self) -> bool {
        self.edit_active(Editor::move_line_up)
    }

    pub fn move_line_down(&mut self) -> bool {
        self.edit_active(Editor::move_line_down)
    }

    pub fn indent_lines(&mut self) -> bool {
        self.edit_active(Editor::indent_lines)
    }

    pub fn outdent_lines(&mut self) -> bool {
        self.edit_active(Editor::outdent_lines)
    }

    pub fn go_to_line(&mut self, line: usize) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        tab.set_cursor_line_col(line.saturating_sub(1), 0);
        self.overlay = Overlay::None;
        self.focus = Focus::Editor;
    }

    // Find and replace ----------------------------------------------------

    pub fn open_find(&mut self, replace: bool) {
        // Welcome and the empty editor have no document to search.
        if self.active_tab().is_none() {
            return;
        }
        self.overlay = if replace {
            Overlay::Replace
        } else {
            Overlay::Find
        };
        self.focus = Focus::Editor;
        self.sync_find_options();
    }

    pub fn sync_find_options(&mut self) {
        let options = self.search.find_options();
        if let Some(tab) = self.active_tab_mut() {
            tab.editor_mut().set_find_options(options);
        }
    }

    pub fn set_find_query(&mut self, query: &str) {
        let options = self.search.find_options();
        if let Some(tab) = self.active_tab_mut() {
            tab.editor_mut().set_find_options(options);
            tab.editor_mut().set_find_query(query);
        }
    }

    pub fn find_next(&mut self) -> bool {
        self.sync_find_options();
        self.edit_active(|editor| editor.find_next().is_some())
    }

    pub fn find_previous(&mut self) -> bool {
        self.sync_find_options();
        self.edit_active(|editor| editor.find_previous().is_some())
    }

    pub fn replace_current(&mut self, replacement: &str) -> bool {
        self.sync_find_options();
        self.edit_active(|editor| editor.replace_current(replacement))
    }

    pub fn replace_all(&mut self, replacement: &str) -> usize {
        self.sync_find_options();
        let mut count = 0usize;
        self.edit_active(|editor| {
            count = editor.replace_all(replacement);
            count > 0
        });
        count
    }

    pub fn find_options(&self) -> FindOptions {
        self.search.find_options()
    }

    // Workspace search ----------------------------------------------------

    pub fn search_state(&self) -> &SearchState {
        &self.search
    }

    pub fn search_state_mut(&mut self) -> &mut SearchState {
        &mut self.search
    }

    /// Start a background workspace search.
    pub fn start_search(&mut self) -> Result<()> {
        if self.search.query.trim().is_empty() {
            self.search.generation = self.search.generation.wrapping_add(1);
            self.search.clear();
            return Ok(());
        }
        if self.search.is_running() {
            return Err(AppError::SearchInProgress);
        }
        let root = self
            .workspace
            .as_ref()
            .map(|workspace| workspace.root().to_path_buf())
            .ok_or(AppError::NoWorkspace)?;
        self.search.generation = self.search.generation.wrapping_add(1);
        self.search.status = crate::state::SearchStatus::Running;
        self.search.error = None;
        self.search.results = None;
        let options = self.search.options(&self.config.settings);
        self.tasks.search(root, options, self.search.generation);
        Ok(())
    }

    pub fn cancel_search(&mut self) {
        // Bumping the generation makes any in-flight worker result stale, so
        // clearing results cannot be undone by a search that was already
        // running.
        self.search.generation = self.search.generation.wrapping_add(1);
        self.search.clear();
    }

    /// Cancel any in-flight search and run the current query again.
    pub fn restart_search(&mut self) -> Result<()> {
        self.cancel_search();
        self.start_search()
    }

    pub fn open_search_match(&mut self, found: &SearchMatch) {
        match self.open_file(&found.path) {
            Ok(_) => {
                if let Some(tab) = self.active_tab_mut() {
                    tab.set_cursor_line_col(found.line, found.column);
                }
                self.focus = Focus::Editor;
                self.overlay = Overlay::None;
            }
            Err(error) => self.notify_error(error.to_string()),
        }
    }

    /// Replace every current search match in the workspace on a worker thread.
    pub fn replace_in_workspace(&mut self, replacement: &str) -> Result<()> {
        let Some(results) = self.search.results.as_ref() else {
            return Ok(());
        };
        if results.matches.is_empty() {
            return Ok(());
        }
        let matches = results.matches.clone();
        self.search.replacing = true;
        self.tasks
            .replace(matches, replacement.to_string(), self.search.preserve_case);
        Ok(())
    }

    // Formatting ----------------------------------------------------------

    pub fn format_document(&mut self) -> Result<()> {
        self.format_active(None, false)
    }

    pub fn format_selection(&mut self) -> Result<()> {
        let range = self
            .active_tab()
            .map(|tab| tab.editor().selection())
            .filter(|selection| !selection.is_empty())
            .map(|selection| (selection.start, selection.end));
        self.format_active(range, false)
    }

    /// Format the active document in the background and show the result in a
    /// diff modal instead of applying it immediately.
    pub fn preview_format_document(&mut self) -> Result<()> {
        self.format_active(None, true)
    }

    pub fn format_preview(&self) -> Option<&FormatPreview> {
        self.format_preview.as_ref()
    }

    /// Apply the pending preview if the document has not changed since the
    /// formatter produced it.
    pub fn accept_format_preview(&mut self) -> bool {
        let Some(preview) = self.format_preview.take() else {
            self.close_overlay();
            return false;
        };
        if self.overlay == Overlay::FormatPreview {
            self.overlay = Overlay::None;
        }
        if self.tab(preview.tab).map(Tab::revision) != Some(preview.revision) {
            self.notify_warning("Formatting was discarded because the document changed");
            return false;
        }
        if self.apply_format_edit(preview.tab, preview.edit) {
            self.notify_success("Formatted document");
            true
        } else {
            false
        }
    }

    pub fn cancel_format_preview(&mut self) {
        self.format_preview = None;
        if self.overlay == Overlay::FormatPreview {
            self.overlay = Overlay::None;
        }
    }

    fn format_active(&mut self, range: Option<(usize, usize)>, preview: bool) -> Result<()> {
        let id = self.active_tab_id().ok_or(AppError::NoActiveTab)?;
        let (language, source, revision) = {
            let tab = self.tab(id).ok_or(AppError::TabNotFound(id))?;
            if tab.language().is_plain_text() {
                return Err(AppError::UnsupportedFormatter("plain text".to_string()));
            }
            (
                tab.language().id().to_string(),
                tab.editor().text(),
                tab.revision(),
            )
        };
        let options = self.config.settings.editor.format_options();
        let external = self.config.settings.tools.formatter.external;
        self.tasks.format(
            id, revision, language, source, options, range, external, preview,
        );
        Ok(())
    }

    /// Format a tab synchronously. Used by format-on-save, where the file must
    /// be written with formatted content in the same operation.
    fn format_tab_sync(&mut self, id: TabId) -> Option<String> {
        let (language, source) = {
            let tab = self.tab(id)?;
            if tab.language().is_plain_text() {
                return None;
            }
            (tab.language().id().to_string(), tab.editor().text())
        };
        let engine = if self.config.settings.tools.formatter.external {
            FormatEngine::with_default_adapters()
        } else {
            FormatEngine::new()
        };
        match engine.format(
            &language,
            &source,
            &self.config.settings.editor.format_options(),
        ) {
            Ok(output) => {
                if let Some(edit) = output.edit {
                    self.apply_format_edit(id, edit);
                }
                None
            }
            Err(error) => Some(error.to_string()),
        }
    }

    fn apply_format_edit(&mut self, id: TabId, edit: FormatEdit) -> bool {
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        let applied = tab.editor_mut().apply_text_edit(
            TextEdit::replace(edit.start, edit.end, edit.text),
            EditKind::Other,
        );
        if applied {
            tab.refresh_highlighting();
        }
        applied
    }

    // Terminal ------------------------------------------------------------

    pub fn terminal_visible(&self) -> bool {
        self.terminal_visible
    }

    /// Which surface the bottom panel currently shows.
    pub fn panel_tab(&self) -> crate::panel::PanelTab {
        self.panel.tab
    }

    /// Switch the bottom panel to a tab and make sure it is open.
    pub fn set_panel_tab(&mut self, tab: crate::panel::PanelTab) {
        self.panel.tab = tab;
        self.terminal_visible = true;
        if tab == crate::panel::PanelTab::Terminal {
            self.ensure_terminal();
            self.focus = Focus::Terminal;
        } else if self.focus == Focus::Terminal {
            self.focus = Focus::Editor;
        }
    }

    /// Show the output tab.
    pub fn show_output(&mut self) {
        self.set_panel_tab(crate::panel::PanelTab::Output);
    }

    /// Open or close the bottom panel without changing its tab.
    pub fn toggle_panel(&mut self) {
        if self.terminal_visible {
            self.terminal_visible = false;
            if self.focus == Focus::Terminal {
                self.focus = Focus::Editor;
            }
        } else {
            self.terminal_visible = true;
            match self.panel.tab {
                crate::panel::PanelTab::Terminal => {
                    self.ensure_terminal();
                    self.focus = Focus::Terminal;
                }
                crate::panel::PanelTab::Output => {}
            }
        }
    }

    /// Lines retained by the output tab.
    pub fn output_lines(&self) -> &std::collections::VecDeque<crate::panel::OutputLine> {
        self.panel.output.lines()
    }

    /// Forget every line in the output tab.
    pub fn clear_output(&mut self) {
        self.panel.output.clear();
    }

    /// Diagnostics collected from terminal output.
    pub fn problems(&self) -> &[crate::problems::Problem] {
        self.problems.items()
    }

    /// Error and warning totals shown by the status bar.
    pub fn problem_counts(&self) -> (usize, usize) {
        self.problems.counts()
    }

    /// Forget every diagnostic.
    pub fn clear_problems(&mut self) {
        self.problems.clear();
    }

    /// Open the file behind a diagnostic and place the caret on its line.
    pub fn open_problem(&mut self, index: usize) -> Result<()> {
        let Some(problem) = self.problems.items().get(index).cloned() else {
            return Ok(());
        };
        let id = match self.open_file(&problem.path) {
            Ok(id) => id,
            Err(AppError::Document(tavryne_buffer::DocumentError::InvalidUtf8 { .. })) => {
                self.open_viewer(&problem.path)?;
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        self.reveal_tab(id);
        if let Some(tab) = self.tab_mut(id) {
            tab.set_cursor_line_col(
                problem.line.saturating_sub(1) as usize,
                problem.column.unwrap_or(1).saturating_sub(1) as usize,
            );
        }
        self.overlay = Overlay::None;
        self.focus = Focus::Editor;
        Ok(())
    }

    // Copilot -------------------------------------------------------------

    /// Everything the settings page needs to describe Copilot.
    pub fn copilot_snapshot(&self) -> CopilotSnapshot {
        let client = &self.copilot.client;
        CopilotSnapshot {
            enabled: self.config.settings.editor.copilot,
            status: client.status(),
            user: client.user(),
            user_code: client.user_code(),
            notice: client.notice(),
            installing: self.copilot.installing,
            signing_in: self.copilot.signing_in,
            npm: tavryne_copilot::npm_present(),
        }
    }

    /// Begin the browser sign-in flow on a worker thread.
    pub fn copilot_sign_in(&mut self) {
        if self.copilot.signing_in {
            return;
        }
        self.copilot.signing_in = true;
        self.copilot.client.retry();
        self.tasks.copilot_sign_in(self.copilot.client.clone());
    }

    pub fn copilot_sign_out(&mut self) {
        if self.copilot.signing_in {
            return;
        }
        self.copilot.signing_in = true;
        self.copilot.inline = None;
        self.tasks.copilot_sign_out(self.copilot.client.clone());
    }

    /// Install the language server with npm on a worker thread.
    pub fn copilot_install(&mut self) {
        if self.copilot.installing {
            return;
        }
        self.copilot.installing = true;
        self.tasks.copilot_install();
    }

    /// Forget a failed start so the next attempt runs again.
    pub fn copilot_retry(&mut self) {
        self.copilot.client.retry();
        self.copilot.start_pending = false;
        self.copilot.last_status_notice_reset();
    }

    /// Whether a frame should be scheduled soon to watch a Copilot process.
    pub fn copilot_needs_repaint(&self) -> bool {
        self.copilot.pending.is_some()
            || self.copilot.start_pending
            || self.copilot.installing
            || self.copilot.signing_in
            || self.copilot.client.status() == tavryne_copilot::Status::Starting
    }

    /// Ghost text that belongs to `tab` at the current caret, if any.
    pub fn inline_completion(&self, tab: TabId) -> Option<&str> {
        let inline = self.copilot.inline.as_ref()?;
        if inline.tab != tab || self.active_tab_id() != Some(tab) {
            return None;
        }
        let current = self.tab(tab)?;
        if current.revision() != inline.revision
            || current.editor().primary_cursor().position() != inline.offset
        {
            return None;
        }
        Some(inline.text.as_str())
    }

    /// Insert the visible ghost text. Used by Tab before indentation.
    pub fn accept_inline_completion(&mut self) -> bool {
        let Some(id) = self.active_tab_id() else {
            return false;
        };
        let Some(text) = self.inline_completion(id).map(str::to_string) else {
            return false;
        };
        self.copilot.inline = None;
        self.insert_text(&text)
    }

    /// Hide ghost text without inserting it.
    pub fn dismiss_inline_completion(&mut self) -> bool {
        let had = self.copilot.inline.take().is_some();
        if had {
            self.copilot.pending = None;
        }
        had
    }

    fn inline_is_valid(&self, inline: &InlineCompletion) -> bool {
        if self.active_tab_id() != Some(inline.tab) {
            return false;
        }
        self.tab(inline.tab).is_some_and(|tab| {
            tab.revision() == inline.revision
                && tab.editor().primary_cursor().position() == inline.offset
        })
    }

    /// Start the server and request ghost text after the configured debounce.
    fn poll_copilot(&mut self) {
        if !self.config.settings.editor.copilot {
            self.copilot.inline = None;
            self.copilot.pending = None;
            return;
        }
        if let Some((error, message)) = self.copilot.status_notice() {
            if error {
                self.notify_error(message);
            } else {
                self.notify_info(message);
            }
        }
        if let Some(inline) = self.copilot.inline.clone()
            && !self.inline_is_valid(&inline)
        {
            self.copilot.inline = None;
        }
        if let Some(pending) = self.copilot.pending.as_ref() {
            if pending.started.elapsed() > Duration::from_secs(20) {
                self.copilot.pending = None;
            } else {
                return;
            }
        }
        if self.focus != Focus::Editor || self.overlay.is_modal() {
            return;
        }

        let status = self.copilot.client.status();
        if status == tavryne_copilot::Status::Starting {
            if !self.copilot.start_pending {
                self.copilot.start_pending = true;
                let path = self
                    .active_tab()
                    .and_then(|tab| tab.path())
                    .map(Path::to_path_buf);
                let workspace = self.workspace.as_ref().map(|workspace| workspace.root());
                let folder = path
                    .as_deref()
                    .and_then(|path| server_folder(path, workspace));
                self.tasks
                    .copilot_start(self.copilot.client.clone(), folder);
            }
            return;
        }
        if status != tavryne_copilot::Status::Ready {
            return;
        }

        let Some(id) = self.active_tab_id() else {
            return;
        };
        let Some((path, language, offset, revision, text)) = ({
            let Some(tab) = self.tab(id) else {
                return;
            };
            let path = tab.path().map(Path::to_path_buf);
            let language = tab.language().id().to_string();
            let bytes = tab.editor().document().rope().len_bytes();
            if !completions_allowed(path.as_deref(), &language, bytes) {
                return;
            }
            let cursor = tab.editor().primary_cursor();
            if !cursor.selection().is_empty() || tab.editor().cursors().len() != 1 {
                return;
            }
            let text = tab.editor().document().text();
            if text.is_empty() {
                return;
            }
            path.map(|path| (path, language, cursor.position(), tab.revision(), text))
        }) else {
            return;
        };
        if self.copilot.observe((id, revision, offset)) {
            return;
        }
        if self.copilot.observed_elapsed() < Duration::from_millis(300)
            || self.copilot.inline.is_some()
        {
            return;
        }
        self.copilot.generation = self.copilot.generation.wrapping_add(1);
        let generation = self.copilot.generation;
        self.copilot.pending = Some(PendingCompletion {
            generation,
            tab: id,
            started: Instant::now(),
        });
        self.tasks.copilot_complete(
            self.copilot.client.clone(),
            generation,
            id,
            revision,
            path,
            tavryne_copilot::language_id(&language),
            text,
            offset,
            self.config.settings.editor.tab_size,
        );
    }

    pub fn terminal_tabs(&self) -> Vec<(u64, String)> {
        self.terminals
            .sessions()
            .iter()
            .enumerate()
            .map(|(index, session)| {
                let mut title = session.title();
                if title == "Terminal" {
                    title = format!("Terminal {}", index + 1);
                }
                if !session.is_running() {
                    title.push_str(" (exited)");
                }
                (session.id(), title)
            })
            .collect()
    }

    pub fn active_terminal_id(&self) -> Option<u64> {
        self.terminals.active_id()
    }

    pub fn set_active_terminal(&mut self, id: u64) -> bool {
        let changed = self.terminals.set_active(id);
        if changed {
            self.terminal_visible = true;
            self.focus = Focus::Terminal;
        }
        changed
    }

    /// Create the first terminal session if needed.
    pub fn ensure_terminal(&mut self) -> Option<u64> {
        if let Some(id) = self.terminals.active_id() {
            return Some(id);
        }
        self.spawn_terminal_session()
    }

    /// Spawn a fresh terminal session and make it active.
    fn spawn_terminal_session(&mut self) -> Option<u64> {
        // A new tab starts where the previous one is, so `cd` in one tab is
        // not undone by opening another.
        let working_directory = self
            .terminal_cwd()
            .filter(|path| path.is_dir())
            .or_else(|| self.workspace.as_ref().map(|w| w.root().to_path_buf()))
            .or_else(|| std::env::current_dir().ok());
        let options = self
            .config
            .settings
            .terminal
            .terminal_options(working_directory);
        match self.terminals.new_session_with(options) {
            Ok(id) => Some(id),
            Err(error) => {
                self.notify_error(format!("Terminal failed to start: {error}"));
                None
            }
        }
    }

    /// Always create a new terminal tab. `ensure_terminal` is for toggling the
    /// panel open, where reusing the active session is the expected behaviour.
    pub fn new_terminal(&mut self) -> Option<u64> {
        self.terminal_visible = true;
        self.focus = Focus::Terminal;
        self.spawn_terminal_session()
    }

    /// Open a terminal with one extra environment variable and type a command.
    ///
    /// Used by the agent account flow, where the agent's login command must see
    /// the account's credential directory.
    pub(crate) fn open_login_terminal(&mut self, key: &str, value: &str, command: &str) -> bool {
        let working_directory = self
            .workspace
            .as_ref()
            .map(|workspace| workspace.root().to_path_buf())
            .or_else(|| std::env::current_dir().ok());
        let options = self
            .config
            .settings
            .terminal
            .terminal_options(working_directory)
            .with_env(key, value);
        let Ok(id) = self.terminals.new_session_with(options) else {
            return false;
        };
        if let Some(session) = self.terminals.session_mut(id) {
            let _ = session.write(command.as_bytes());
            let _ = session.write(b"\r");
        }
        self.terminal_visible = true;
        self.panel.tab = crate::panel::PanelTab::Terminal;
        self.focus = Focus::Terminal;
        true
    }

    pub fn toggle_terminal(&mut self) {
        if self.terminal_visible && self.panel.tab == crate::panel::PanelTab::Terminal {
            self.terminal_visible = false;
            if self.focus == Focus::Terminal {
                self.focus = Focus::Editor;
            }
            return;
        }
        self.terminal_visible = true;
        self.panel.tab = crate::panel::PanelTab::Terminal;
        self.ensure_terminal();
        self.focus = Focus::Terminal;
    }

    /// Open the terminal panel and focus it, starting a session if needed.
    pub fn show_terminal(&mut self) {
        self.terminal_visible = true;
        self.panel.tab = crate::panel::PanelTab::Terminal;
        self.ensure_terminal();
        self.focus = Focus::Terminal;
    }

    pub fn kill_terminal(&mut self) -> Option<u64> {
        let id = self.terminals.close_active();
        if self.coderun_terminal == id {
            self.coderun_terminal = None;
            self.coderun_terminal_directory = None;
            self.coderun.running = false;
        }
        if self.terminals.is_empty() {
            self.terminal_visible = false;
            if self.focus == Focus::Terminal {
                self.focus = Focus::Editor;
            }
            self.coderun.running = false;
        }
        id
    }

    pub fn next_terminal(&mut self) -> Option<u64> {
        self.terminals.next_session()
    }

    pub fn previous_terminal(&mut self) -> Option<u64> {
        self.terminals.previous_session()
    }

    pub fn terminal_key(&mut self, key: TerminalKey, modifiers: KeyModifiers) -> bool {
        if self.terminals.active().is_none() {
            return self.ensure_terminal().is_some();
        }
        let exited = self
            .terminals
            .active()
            .is_some_and(|session| !session.is_running());
        if exited {
            // The tab keeps its final output so it can be read. Enter starts
            // a fresh shell in the same tab.
            if key == TerminalKey::Enter && !modifiers.any() {
                return self.restart_terminal().is_some();
            }
            return false;
        }
        self.terminals
            .active()
            .map(|session| session.write_key(key, modifiers).is_ok())
            .unwrap_or(false)
    }

    /// Replace an exited active session with a fresh shell in the same tab.
    fn restart_terminal(&mut self) -> Option<u64> {
        let working_directory = self.workspace.as_ref().map(|w| w.root().to_path_buf());
        let options = self
            .config
            .settings
            .terminal
            .terminal_options(working_directory);
        match self.terminals.restart_active_with(options) {
            Ok(id) => {
                self.terminal_visible = true;
                self.focus = Focus::Terminal;
                Some(id)
            }
            Err(error) => {
                self.notify_error(format!("Terminal failed to restart: {error}"));
                None
            }
        }
    }

    pub fn terminal_paste(&mut self, text: &str) -> bool {
        let Some(_) = self.ensure_terminal() else {
            return false;
        };
        self.terminals
            .active()
            .map(|session| session.paste(text).is_ok())
            .unwrap_or(false)
    }

    pub fn terminal_write(&mut self, text: &str) -> bool {
        let Some(_) = self.ensure_terminal() else {
            return false;
        };
        self.terminals
            .active()
            .map(|session| session.write(text.as_bytes()).is_ok())
            .unwrap_or(false)
    }

    /// The working directory of the active terminal shell.
    pub fn terminal_cwd(&self) -> Option<PathBuf> {
        self.terminals.active().and_then(|session| session.cwd())
    }

    /// Type a command into the active terminal and press Enter.
    ///
    /// Used by the failure card's fix button. The bytes go to the PTY like
    /// typed input, so shell aliases, quoting and the current directory all
    /// behave exactly as if the user had run it.
    pub fn run_terminal_command(&mut self, command: &str) -> bool {
        let command = command.trim();
        if command.is_empty() {
            return false;
        }
        self.show_terminal();
        let mut text = String::with_capacity(command.len() + 1);
        text.push_str(command);
        text.push('\r');
        self.terminal_write(&text)
    }

    pub fn terminal_resize(&mut self, size: TerminalSize) -> bool {
        let Some(_) = self.ensure_terminal() else {
            return false;
        };
        self.terminals
            .active()
            .map(|session| session.resize(size).is_ok())
            .unwrap_or(false)
    }

    pub fn terminal_scroll(&mut self, direction: ScrollDirection) {
        if let Some(session) = self.terminals.active() {
            session.scroll(direction);
        }
    }

    /// A startup snippet that makes the shell report its directory with OSC 7.
    ///
    /// Linux already falls back to `/proc`, but macOS and remote shells benefit
    /// from adding this to their rc file.
    pub fn terminal_shell_integration(&self) -> Option<&'static str> {
        let configured = self
            .config
            .settings
            .terminal
            .shell
            .as_deref()
            .map(PathBuf::from);
        let shell = configured.unwrap_or_else(default_shell);
        shell_integration(&shell)
    }

    /// The Python version the active terminal's directory uses.
    ///
    /// The probe runs once per directory and only when the visible output looks
    /// Python-shaped, so a session that never touches Python starts no process.
    pub fn terminal_python(&mut self) -> Option<String> {
        let (text, cwd) = {
            let session = self.terminals.active()?;
            (session.screen_text(), session.cwd()?)
        };
        if !ran_python(&text) {
            return None;
        }
        if self
            .python_status
            .as_ref()
            .is_none_or(|(directory, _)| directory != &cwd)
        {
            self.python_status = Some((cwd.clone(), detect_python(&cwd)));
        }
        self.python_status
            .as_ref()
            .and_then(|(_, info)| info.as_ref())
            .map(|info| info.label.clone())
    }

    pub fn terminal_snapshot(&mut self) -> Option<TerminalSnapshot> {
        let id = self.terminals.active_id()?;
        let snapshot = self.terminals.active()?.snapshot();
        if !snapshot.alternate_screen {
            let root = self
                .workspace
                .as_ref()
                .map(|workspace| workspace.root().to_path_buf());
            self.problems
                .scan_terminal(id, &snapshot.text(), root.as_deref());
        }
        Some(snapshot)
    }

    pub fn terminal_size(&self) -> Option<TerminalSize> {
        self.terminals.active().map(|session| session.size())
    }

    pub fn terminal_modes(&self) -> TerminalModes {
        self.terminals
            .active()
            .map(|session| session.modes())
            .unwrap_or_default()
    }

    /// Whether any terminal produced output since the last poll. The UI uses
    /// this to request a repaint without polling continuously.
    pub fn terminal_wakeup(&self) -> bool {
        self.terminals.take_wakeup()
    }

    /// Drain OSC 52 clipboard requests from every session into app requests.
    fn drain_terminal_clipboard(&mut self) {
        let mut texts = Vec::new();
        for session in self.terminals.sessions() {
            if let Some(text) = session.take_clipboard() {
                texts.push(text);
            }
        }
        for text in texts {
            self.requests.push(AppRequest::CopyToClipboard(text));
        }
    }

    /// Return how many terminal bells are new since the last call.
    ///
    /// Bells are counted per session so a background tab can still flash the
    /// window once, without re-flashing on every frame.
    pub fn take_terminal_bells(&mut self) -> u64 {
        let mut total = 0;
        let mut seen = Vec::new();
        for session in self.terminals.sessions() {
            let id = session.id();
            seen.push(id);
            let bells = session.bells();
            let previous = self.terminal_bell_counts.insert(id, bells).unwrap_or(0);
            if bells > previous {
                total += bells - previous;
            }
        }
        self.terminal_bell_counts.retain(|id, _| seen.contains(id));
        total
    }

    // CodeRun -------------------------------------------------------------

    pub fn coderun_state(&self) -> &CodeRunState {
        &self.coderun
    }

    pub fn discover_coderun(&mut self) {
        if self.coderun.installing {
            return;
        }
        if !self.config.settings.tools.coderun.enabled {
            self.coderun.availability = CodeRunAvailability::Disabled;
            return;
        }
        self.coderun.availability = CodeRunAvailability::Checking;
        self.coderun.last_error = None;
        self.tasks
            .discover_coderun(self.config.settings.tools.coderun.clone());
    }

    /// Download and install the latest CodeRun release with the bundled
    /// installer. Used for first-run setup and for explicit retries/updates.
    pub fn install_coderun(&mut self) {
        if self.coderun.installing {
            return;
        }
        if !self.config.settings.tools.coderun.enabled {
            self.notify_warning("Enable CodeRun integration in Settings first");
            return;
        }
        let Some(script) = crate::coderun_install::installer_path() else {
            let message = "the bundled CodeRun installer is missing from this build";
            self.coderun.availability = CodeRunAvailability::Unavailable(message.to_string());
            self.coderun.last_error = Some(message.to_string());
            self.notify_warning(message);
            return;
        };

        self.coderun.installing = true;
        self.coderun.auto_install_attempted = true;
        self.coderun.availability = CodeRunAvailability::Installing;
        self.tasks.install_coderun(script);
        self.notify_info("Installing CodeRun from the latest GitHub release…");
    }

    // Updates -------------------------------------------------------------

    pub fn update_state(&self) -> &UpdateState {
        &self.update
    }

    /// Start the silent startup check once per session.
    pub fn auto_check_for_updates(&mut self) {
        if self.update_auto_checked {
            return;
        }
        self.update_auto_checked = true;
        if !self.config.settings.updates.check_on_startup {
            return;
        }
        self.start_update_check(false);
    }

    /// Check GitHub Releases now and report the result in the UI.
    pub fn check_for_updates(&mut self) {
        self.start_update_check(true);
    }

    fn start_update_check(&mut self, announce: bool) {
        if self.update.is_busy() {
            return;
        }
        self.update.status = UpdateStatus::Checking;
        self.update.latest_version = None;
        self.update.release_url = None;
        self.update.error = None;
        self.update.progress = None;
        self.available_update = None;
        self.update_announce = announce;
        self.tasks.check_for_updates();
    }

    /// Download, verify and install the release found by the last check.
    pub fn install_update(&mut self) {
        let Some(release) = self.available_update.clone() else {
            return;
        };
        // A failed download or install can be retried from the same release.
        if !matches!(
            self.update.status,
            UpdateStatus::Available | UpdateStatus::Failed
        ) {
            return;
        }
        self.update.status = UpdateStatus::Downloading;
        self.update.error = None;
        self.update.progress = Some((0, 0));
        let directory = self.config.paths.data_dir().join("updates");
        self.tasks
            .install_update(release, self.update_package, directory);
    }

    /// Whether the active file can be run with CodeRun right now.
    pub fn can_run_active(&self) -> bool {
        self.config.settings.tools.coderun.enabled
            && self.coderun.install.is_some()
            && self
                .active_tab()
                .and_then(Tab::path)
                .is_some_and(|path| language_for_path(path).is_some())
    }

    /// Run the active file with CodeRun. Used by the editor's Run button.
    pub fn run_active_file(&mut self) -> Result<()> {
        self.run_active(RunMode::Run)
    }

    pub fn run_active(&mut self, mode: RunMode) -> Result<()> {
        let Some(source) = self
            .active_tab()
            .and_then(|tab| tab.path().map(Path::to_path_buf))
        else {
            self.notify_warning("Save the file before running it");
            return Err(AppError::UnsavedDocument);
        };
        self.run_source(source, mode, Vec::new())
    }

    pub fn compile_active(&mut self) -> Result<()> {
        self.run_active(RunMode::Compile)
    }

    /// Run a source file with explicit arguments.
    pub fn run_with_arguments(
        &mut self,
        source: impl AsRef<Path>,
        arguments: Vec<String>,
    ) -> Result<()> {
        self.run_source(source, RunMode::Run, arguments)
    }

    pub fn clean_active(&mut self) -> Result<()> {
        self.run_active(RunMode::Clean)
    }

    pub fn run_source(
        &mut self,
        source: impl AsRef<Path>,
        mode: RunMode,
        arguments: Vec<String>,
    ) -> Result<()> {
        let source = source.as_ref();
        self.save_before_run(source)?;
        self.problems.clear_terminal();

        let settings = self.config.settings.tools.coderun.clone();
        if !settings.enabled {
            self.notify_warning("CodeRun is disabled in settings");
            return Ok(());
        }

        // Background discovery is started at launch, but a Run click can
        // arrive before it finishes. Resolving here is a cheap PATH lookup and
        // keeps the button responsive.
        let install = if let Some(install) = self.coderun.install.clone() {
            install
        } else {
            match settings.install() {
                Ok(install) => {
                    self.coderun.install = Some(install.clone());
                    self.coderun.availability = CodeRunAvailability::Available;
                    install
                }
                Err(error) => {
                    let message = error.to_string();
                    self.coderun.last_error = Some(message.clone());
                    self.notify_warning(format!(
                        "CodeRun is unavailable: {message}. Install it or set tools.coderun.executable."
                    ));
                    if self.coderun.availability != CodeRunAvailability::Checking {
                        self.discover_coderun();
                    }
                    return Ok(());
                }
            }
        };

        let workspace = self.workspace.as_ref().map(|w| w.root().to_path_buf());
        let mut request = settings.run_request(source, workspace);
        request.mode = mode;
        request.arguments.extend(arguments);
        let plan = request.build(&install)?;

        self.terminal_visible = true;
        self.focus = Focus::Terminal;

        let directory = plan.working_directory().to_path_buf();
        let reuse = self
            .coderun_terminal
            .filter(|id| self.terminals.session(*id).is_some())
            .filter(|_| self.coderun_terminal_directory.as_deref() == Some(directory.as_path()));

        let reused = reuse.is_some();
        let id = if let Some(id) = reuse {
            self.terminals.set_active(id);
            id
        } else {
            if let Some(previous) = self.coderun_terminal.take() {
                self.terminals.close(previous);
            }
            let options = self
                .config
                .settings
                .terminal
                .terminal_options(Some(directory.clone()));
            match self.terminals.new_session_with(options) {
                Ok(id) => id,
                Err(error) => {
                    self.notify_error(format!("Terminal failed to start: {error}"));
                    return Ok(());
                }
            }
        };

        self.coderun_terminal = Some(id);
        self.coderun_terminal_directory = Some(directory.clone());

        let style = self.shell_style();
        let mut command = plan.command_line_with(quote_style(style));
        if reused {
            command = format!("{} {}", directory_command(style, &directory), command);
        }
        let command = with_exit_status(style, command);

        let Some(session) = self.terminals.session(id) else {
            return Ok(());
        };
        if self.coderun.running {
            session.write(b"\x03")?;
        }
        // CodeRun owns this terminal tab. Clearing the screen keeps the
        // diagnostic parser focused on the run that is starting rather than
        // errors from an earlier one.
        session.write(b"\x1b[2J\x1b[H")?;
        session.write(command.as_bytes())?;
        session.write(b"\r")?;

        self.coderun.running = mode == RunMode::Run;
        self.coderun.last_error = None;
        self.coderun.last_plan = Some(plan.clone());
        self.notify_info(plan.command_line());
        Ok(())
    }

    /// Save the active document when it is the file being run.
    fn save_before_run(&mut self, source: &Path) -> Result<()> {
        let Some(id) = self.active_tab_id() else {
            return Ok(());
        };
        if self.tab(id).and_then(Tab::path) != Some(source) {
            return Ok(());
        }
        if self.tab(id).is_some_and(Tab::is_dirty) {
            self.save_tab(id)?;
        }
        Ok(())
    }

    fn shell_style(&self) -> ShellStyle {
        shell_style_for(self.config.settings.terminal.shell.as_deref())
    }

    pub fn stop_run(&mut self) -> Result<()> {
        let id = self
            .coderun_terminal
            .filter(|id| self.terminals.session(*id).is_some())
            .or_else(|| self.terminals.active_id());
        if let Some(session) = id.and_then(|id| self.terminals.session(id)) {
            session.write(b"\x03")?;
        }
        self.coderun.running = false;
        self.notify_info("Sent an interrupt to the terminal");
        Ok(())
    }

    pub fn run_plan(&self) -> Option<&RunPlan> {
        self.coderun.last_plan.as_ref()
    }

    // Background work -----------------------------------------------------

    /// Drain background results and poll the workspace watcher.
    ///
    /// The UI calls this once per frame. It never waits for a worker.
    pub fn tick(&mut self) {
        self.poll_background();
        self.poll_watcher();
        self.agent_idle_tick();
        self.expire_notifications();
        // Exited sessions stay visible with their final output. The user
        // closes the tab explicitly; the CodeRun badge just stops running.
        if let Some(id) = self.coderun_terminal {
            if self
                .terminals
                .session(id)
                .is_some_and(|session| !session.is_running())
            {
                self.coderun.running = false;
            }
        }
        self.drain_terminal_clipboard();
        if !self.recent_check_pending && self.last_recent_check.elapsed() >= Duration::from_secs(30)
        {
            self.schedule_recent_check();
        }
        self.maybe_autosave();
        self.poll_copilot();
        // `git init` inside the workspace is invisible to the filesystem
        // watcher because `.git` is deliberately ignored. Notice the new
        // metadata directory on the next frame instead of waiting for the
        // slower polling interval.
        let debounce_elapsed = self.last_git_refresh.elapsed() >= Duration::from_millis(400);
        let repository_created = self.workspace.is_some()
            && self.git.root.is_none()
            && !self.git_status_in_flight
            && self
                .workspace_root()
                .is_some_and(|root| root.join(".git").exists());
        if debounce_elapsed && (repository_created || self.git_refresh_pending) {
            self.refresh_git_status();
        } else if self.workspace.is_some()
            && !self.git_status_in_flight
            && self.last_git_refresh.elapsed()
                >= Duration::from_secs(if self.git.root.is_some() { 3 } else { 1 })
        {
            // Polling catches changes made in an external terminal or another
            // editor, where no filesystem watcher event may reach this process.
            self.refresh_git_status();
        }
        self.last_tick = Instant::now();
    }

    /// Cheap fingerprint of every document revision.
    ///
    /// Comparing it each tick is enough to know whether the user has edited
    /// anything since the last poll, without instrumenting every edit path.
    fn revision_signature(&self) -> u64 {
        self.tabs.iter().fold(0u64, |signature, tab| {
            signature
                .wrapping_mul(31)
                .wrapping_add(tab.editor().document().revision())
                .wrapping_add(tab.id().get())
        })
    }

    fn maybe_autosave(&mut self) {
        let signature = self.revision_signature();
        if signature != self.last_revision_signature {
            self.last_revision_signature = signature;
            self.last_edit_at = Instant::now();
            return;
        }
        if !self.config.settings.files.auto_save {
            return;
        }

        let delay = Duration::from_millis(self.config.settings.files.auto_save_delay_ms);
        if self.last_edit_at.elapsed() < delay {
            return;
        }

        let dirty: Vec<TabId> = self
            .tabs
            .iter()
            .filter(|tab| {
                tab.is_dirty()
                    && tab.path().is_some()
                    && tab.editor().document().len_chars() <= MAX_AUTOSAVE_CHARS
            })
            .map(Tab::id)
            .collect();
        for id in dirty {
            if let Err(error) = self.save_tab_quietly(id) {
                log::warn!("autosave failed: {error}");
            }
        }
        self.last_edit_at = Instant::now();
        self.last_revision_signature = self.revision_signature();
    }

    fn poll_background(&mut self) {
        while let Some(event) = self.tasks.try_recv() {
            match event {
                BackgroundEvent::SearchCompleted {
                    generation,
                    results,
                } => {
                    if generation != self.search.generation {
                        continue;
                    }
                    let count = results.len();
                    self.search.results = Some(results);
                    self.search.status = crate::state::SearchStatus::Done;
                    self.search.error = None;
                    if count == 0 {
                        self.notify_info("No matches found");
                    } else if count == 1 {
                        self.notify_info("1 match found");
                    } else {
                        self.notify_info(format!("{count} matches found"));
                    }
                }
                BackgroundEvent::SearchFailed {
                    generation,
                    message,
                } => {
                    if generation != self.search.generation {
                        continue;
                    }
                    self.search.status = crate::state::SearchStatus::Error;
                    self.search.error = Some(message.clone());
                    self.notify_error(format!("Search failed: {message}"));
                }
                BackgroundEvent::ReplaceCompleted {
                    replaced,
                    files,
                    paths,
                } => {
                    self.search.replacing = false;
                    self.search.clear();
                    self.notify_success(format!(
                        "Replaced {replaced} occurrences in {files} files"
                    ));
                    self.after_external_file_change(&paths);
                }
                BackgroundEvent::ReplaceFailed {
                    message,
                    replaced,
                    files,
                    paths,
                } => {
                    self.search.replacing = false;
                    self.notify_error(format!(
                        "Replace stopped after {replaced} occurrences in {files} files: {message}"
                    ));
                    self.after_external_file_change(&paths);
                }
                BackgroundEvent::FormatCompleted {
                    tab,
                    revision,
                    preview,
                    output,
                } => {
                    let current = self.tab(tab).map(Tab::revision);
                    if current != Some(revision) {
                        self.notify_warning(
                            "Formatting was discarded because the document changed",
                        );
                        continue;
                    }
                    if preview {
                        match output.edit {
                            Some(edit) => {
                                let Some(current) = self.tab(tab) else {
                                    continue;
                                };
                                let language = current.language().label().to_string();
                                let original = current.editor().text();
                                let path = current.path().map(Path::to_path_buf);
                                self.format_preview = Some(FormatPreview {
                                    tab,
                                    revision,
                                    language,
                                    path,
                                    original,
                                    formatted: output.text,
                                    edit,
                                });
                                self.overlay = Overlay::FormatPreview;
                            }
                            None => self.notify_info("Document is already formatted"),
                        }
                        continue;
                    }
                    match output.edit {
                        Some(edit) => {
                            if self.apply_format_edit(tab, edit) {
                                self.notify_success("Formatted document");
                            }
                        }
                        None => self.notify_info("Document is already formatted"),
                    }
                }
                BackgroundEvent::FormatFailed { tab, message } => {
                    if self.tab(tab).is_some() {
                        self.notify_error(format!("Formatting failed: {message}"));
                    }
                }
                BackgroundEvent::CodeRunDiscovered {
                    install,
                    version,
                    error,
                } => {
                    if let Some(error) = &error {
                        log::warn!("CodeRun discovery failed: {error}");
                    }
                    self.coderun.availability = if install.is_some() {
                        CodeRunAvailability::Available
                    } else if self.config.settings.tools.coderun.enabled {
                        CodeRunAvailability::Unavailable(
                            error.clone().unwrap_or_else(|| "not found".to_string()),
                        )
                    } else {
                        CodeRunAvailability::Disabled
                    };
                    let should_install = install.is_none()
                        && self.config.settings.tools.coderun.enabled
                        && self.config.settings.tools.coderun.auto_install
                        && !self.coderun.auto_install_attempted
                        && !self.coderun.installing;
                    self.coderun.version = version;
                    self.coderun.last_error = error;
                    self.coderun.install = install;
                    if should_install {
                        self.install_coderun();
                    }
                }
                BackgroundEvent::CodeRunInstalled { success, message } => {
                    self.coderun.installing = false;
                    if success {
                        self.notify_success(message);
                        self.discover_coderun();
                    } else {
                        self.coderun.availability =
                            CodeRunAvailability::Unavailable(message.clone());
                        self.coderun.last_error = Some(message.clone());
                        self.notify_warning(format!("{message} Retry from the Run menu."));
                    }
                }
                BackgroundEvent::UpdateCheckFinished { result } => {
                    self.update.last_checked = Some(Instant::now());
                    match result {
                        Ok(release) => {
                            let latest = release.version;
                            self.update.latest_version = Some(latest.to_string());
                            self.update.release_url = Some(release.url.clone());
                            if latest > update::current_version() {
                                match update::select_asset(&release, self.update_package) {
                                    Ok(_) => {
                                        self.available_update = Some(release);
                                        self.update.status = UpdateStatus::Available;
                                        self.update.error = None;
                                        self.notify_info(format!(
                                            "Tavryne Code {latest} is available in Settings"
                                        ));
                                    }
                                    Err(error) => {
                                        self.update.status = UpdateStatus::Failed;
                                        self.update.error = Some(error.to_string());
                                        if self.update_announce {
                                            self.notify_error(error.to_string());
                                        }
                                    }
                                }
                            } else {
                                self.update.status = UpdateStatus::UpToDate;
                                self.update.error = None;
                                if self.update_announce {
                                    self.notify_success("Tavryne Code is up to date");
                                }
                            }
                        }
                        Err(error) => {
                            self.update.status = UpdateStatus::Failed;
                            self.update.error = Some(error.clone());
                            if self.update_announce {
                                self.notify_error(error);
                            }
                        }
                    }
                    self.update_announce = false;
                }
                BackgroundEvent::UpdateDownloadProgress { downloaded, total } => {
                    if self.update.status == UpdateStatus::Downloading {
                        self.update.progress = Some((downloaded, total));
                    }
                }
                BackgroundEvent::UpdateInstalling => {
                    self.update.status = UpdateStatus::Installing;
                    self.update.progress = None;
                }
                BackgroundEvent::UpdateInstallFinished { result } => match result {
                    Ok(outcome) => {
                        self.update.status = UpdateStatus::Installed;
                        self.update.progress = None;
                        self.update.error = None;
                        self.notify_success(outcome.message);
                        if let Some(restart) = outcome.restart {
                            self.requests.push(AppRequest::Restart {
                                program: restart.program,
                                args: restart.args,
                            });
                        } else if outcome.quit {
                            self.requests.push(AppRequest::Quit);
                        }
                    }
                    Err(error) => {
                        self.update.status = UpdateStatus::Failed;
                        self.update.progress = None;
                        self.update.error = Some(error.clone());
                        self.notify_error(format!("Update failed: {error}"));
                    }
                },
                BackgroundEvent::CopilotStartFinished { result } => {
                    self.copilot.start_pending = false;
                    if let Err(error) = result {
                        log::debug!("copilot did not start: {error}");
                    }
                }
                BackgroundEvent::CopilotCompletion {
                    generation,
                    tab,
                    revision,
                    offset,
                    text,
                } => {
                    let belongs = self
                        .copilot
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.generation == generation);
                    if !belongs {
                        continue;
                    }
                    self.copilot.pending = None;
                    let Some(text) = text else {
                        continue;
                    };
                    if self.active_tab_id() != Some(tab) {
                        continue;
                    }
                    let Some(current) = self.tab(tab) else {
                        continue;
                    };
                    if current.revision() != revision
                        || current.editor().primary_cursor().position() != offset
                    {
                        continue;
                    }
                    self.copilot.inline = Some(InlineCompletion {
                        tab,
                        revision,
                        offset,
                        text,
                    });
                }
                BackgroundEvent::CopilotSignInFinished { result } => {
                    self.copilot.signing_in = false;
                    match result {
                        Ok(code) if code.is_empty() => {
                            self.notify_success("Signed in to GitHub Copilot");
                        }
                        Ok(code) => {
                            self.notify_info(format!(
                                "Enter code {code} in the browser to finish signing in"
                            ));
                        }
                        Err(error) => self.notify_error(format!("Copilot sign-in failed: {error}")),
                    }
                }
                BackgroundEvent::CopilotSignedOut => {
                    self.copilot.signing_in = false;
                    self.notify_info("Signed out of GitHub Copilot");
                }
                BackgroundEvent::CopilotInstallFinished { result } => {
                    self.copilot.installing = false;
                    match result {
                        Ok(message) => {
                            self.copilot.client.retry();
                            self.notify_success(message);
                        }
                        Err(error) => {
                            self.notify_error(format!("Copilot install failed: {error}"));
                        }
                    }
                }
                BackgroundEvent::AgentAccountSignedIn { account } => {
                    self.agent_account_signed_in(account);
                }
                BackgroundEvent::AgentAccountTimedOut { name } => {
                    self.agent_account_timed_out(&name);
                }
                BackgroundEvent::GitStatusReady {
                    root,
                    statuses,
                    error,
                } => {
                    self.git_status_in_flight = false;
                    let current = self.workspace_root();
                    if current.as_deref() != Some(root.as_path()) {
                        continue;
                    }
                    if let Some(error) = &error {
                        log::debug!("git status unavailable: {error}");
                    }
                    let root_changed = self.git.root != statuses.root;
                    let branch_changed = self.git.branch != statuses.branch;
                    self.git_status_error = error;
                    self.git = statuses;
                    if root_changed || branch_changed {
                        // Invalidate a graph loaded for the previous checkout.
                        // In-flight requests are tagged with a generation and
                        // their results will be ignored.
                        self.git_history_loaded = false;
                        self.git_history_loading = false;
                        self.git_history_generation = self.git_history_generation.wrapping_add(1);
                    }
                }
                BackgroundEvent::GitOperationFinished {
                    action,
                    success,
                    message,
                } => {
                    self.git_task = None;
                    if success {
                        self.git_error = None;
                        if matches!(&action, GitAction::Commit { .. }) {
                            self.git_commit_message.clear();
                            self.git_amend = false;
                        }
                        self.notify_success(message);
                        if matches!(
                            &action,
                            GitAction::Checkout(_)
                                | GitAction::CreateBranch { .. }
                                | GitAction::DeleteBranch(_)
                                | GitAction::Merge(_)
                        ) && self.overlay == Overlay::GitBranches
                        {
                            self.overlay = Overlay::None;
                        }
                        // Checkout, merge, pull and discard rewrite files on
                        // disk. Refresh clean editors so they show the new
                        // content instead of waiting for a watcher event.
                        let open_paths: Vec<PathBuf> = self
                            .tabs
                            .iter()
                            .filter_map(|tab| tab.path().map(Path::to_path_buf))
                            .collect();
                        self.reload_clean_tabs(&open_paths);
                    } else {
                        self.git_error = Some(message.clone());
                        self.notify_error(message);
                    }
                    self.refresh_git_status();
                    if self.overlay == Overlay::GitBranches {
                        self.refresh_git_branches();
                    } else if self.overlay == Overlay::GitHistory {
                        self.refresh_git_history();
                    } else if self.sidebar() == SidebarView::Git {
                        // Keep the bottom graph current after commits,
                        // checkouts and sync operations.
                        self.refresh_git_history();
                    } else if self.overlay == Overlay::GitDiff {
                        let request = self
                            .git_diff
                            .as_ref()
                            .map(|view| (view.path.clone(), view.staged));
                        if let Some((path, staged)) = request {
                            self.git_view_diff(path, staged);
                        }
                    }
                }
                BackgroundEvent::GitBranchesReady {
                    root,
                    branches,
                    error,
                } => {
                    if self.git.root.as_deref() != Some(root.as_path()) {
                        continue;
                    }
                    self.git_branches_loading = false;
                    self.git_branches_error = error;
                    self.git_branches = branches;
                }
                BackgroundEvent::GitHistoryReady {
                    root,
                    generation,
                    commits,
                    error,
                } => {
                    if self.git.root.as_deref() != Some(root.as_path())
                        || generation != self.git_history_generation
                    {
                        continue;
                    }
                    self.git_history_loading = false;
                    self.git_history_loaded = true;
                    self.git_history_error = error;
                    self.git_history = commits;
                }
                BackgroundEvent::GitIncomingReady {
                    root,
                    generation,
                    commits,
                    error,
                } => {
                    if self.git.root.as_deref() != Some(root.as_path())
                        || generation != self.git_history_generation
                    {
                        continue;
                    }
                    self.git_incoming_loading = false;
                    self.git_incoming_error = error;
                    self.git_incoming = commits;
                }
                BackgroundEvent::GithubPullRequestReady { create, url, error } => {
                    self.github.pr_busy = false;
                    self.github.error = error;
                    if self.github.error.is_none() {
                        match url {
                            Some(url) => {
                                self.github.notice = Some(format!("Pull request: {url}"));
                                self.push_request(AppRequest::OpenUrl(url));
                            }
                            None => {
                                self.github.notice = Some(if create {
                                    "Pull request created".to_string()
                                } else {
                                    "Opened the pull request".to_string()
                                });
                            }
                        }
                    }
                }
                BackgroundEvent::GithubWorkflowStarted { id, branch, error } => {
                    if let Some(error) = error {
                        self.github.actions_error = Some(error);
                    } else {
                        self.github.notice = Some(format!("Started {id} on {branch}"));
                        self.github_refresh_actions();
                    }
                }
                BackgroundEvent::GithubActionsReady {
                    root,
                    generation,
                    workflows,
                    runs,
                    error,
                } => {
                    if generation != self.github.actions_generation
                        || self.github.actions_root.as_deref() != Some(root.as_path())
                    {
                        continue;
                    }
                    self.github.actions_busy = false;
                    self.github.actions_loaded = true;
                    self.github.actions_error = error;
                    self.github.workflows = workflows;
                    self.github.runs = runs;
                }
                BackgroundEvent::GitBlameReady {
                    root,
                    path,
                    lines,
                    error,
                } => {
                    if self.git.root.as_deref() != Some(root.as_path()) {
                        continue;
                    }
                    let Some(view) = self.git_blame.as_mut() else {
                        continue;
                    };
                    if view.path != path {
                        continue;
                    }
                    view.lines = lines;
                    view.loading = false;
                    view.error = error;
                }
                BackgroundEvent::GitDiffReady {
                    root,
                    path,
                    staged,
                    diff,
                    error,
                } => {
                    if self.git.root.as_deref() != Some(root.as_path()) {
                        continue;
                    }
                    let Some(view) = self.git_diff.as_mut() else {
                        continue;
                    };
                    if view.path != path || view.staged != staged {
                        continue;
                    }
                    match diff {
                        Some(diff) => {
                            view.original = diff.original;
                            view.modified = diff.modified;
                            view.binary = diff.binary;
                            view.error = None;
                        }
                        None => view.error = error,
                    }
                    view.loading = false;
                }
                BackgroundEvent::RecentPathsChecked {
                    generation,
                    entries,
                } => {
                    if generation != self.recent_check_generation {
                        continue;
                    }
                    self.recent_check_pending = false;
                    self.recent_missing.clear();
                    for (path, exists) in entries {
                        if !exists {
                            self.recent_missing.insert(path, true);
                        }
                    }
                }
                BackgroundEvent::CloneFinished {
                    url,
                    target,
                    success,
                    message,
                } => {
                    if success {
                        self.clone_state = None;
                        match self.open_workspace(&target) {
                            Ok(()) => {
                                self.notify_success(format!(
                                    "Cloned {url} into {}",
                                    target.display()
                                ));
                            }
                            Err(error) => {
                                let detail = format!(
                                    "The repository was cloned to {} but the folder could not be opened: {error}",
                                    target.display()
                                );
                                self.clone_state = Some(CloneState {
                                    url,
                                    target,
                                    status: CloneStatus::Failed(detail.clone()),
                                });
                                self.notify_error(detail);
                            }
                        }
                    } else {
                        self.clone_state = Some(CloneState {
                            url,
                            target,
                            status: CloneStatus::Failed(message.clone()),
                        });
                        self.notify_error(format!("Clone failed: {message}"));
                    }
                }
            }
        }
    }

    fn poll_watcher(&mut self) {
        let events = self
            .workspace
            .as_mut()
            .map(Workspace::poll_watch)
            .unwrap_or_default();
        if events.is_empty() {
            return;
        }

        let mut refresh: Vec<PathBuf> = Vec::new();
        let mut changed_files: Vec<PathBuf> = Vec::new();
        for event in events {
            for path in event.paths {
                if let Some(parent) = path.parent() {
                    refresh.push(parent.to_path_buf());
                }
                if matches!(event.kind, tavryne_filesystem::WatchKind::Modified) {
                    changed_files.push(path);
                }
            }
        }

        if let Some(workspace) = self.workspace.as_mut() {
            for directory in refresh {
                workspace.refresh_dir(directory);
            }
            workspace.refresh_quick_open();
        }
        self.reload_clean_tabs(&changed_files);
        self.git_refresh_pending = true;
    }

    fn after_external_file_change(&mut self, paths: &[PathBuf]) {
        if let Some(workspace) = self.workspace.as_mut() {
            for path in paths {
                if let Some(parent) = path.parent() {
                    workspace.refresh_dir(parent);
                }
            }
            workspace.refresh_quick_open();
        }
        self.reload_clean_tabs(paths);
    }

    fn reload_clean_tabs(&mut self, paths: &[PathBuf]) {
        for path in paths {
            let Some(id) = self.tab_id_for_path(path) else {
                continue;
            };
            if self.tab(id).map(Tab::is_dirty).unwrap_or(true) {
                continue;
            }
            let too_large = fs::metadata(path)
                .map(|metadata| metadata.len() > MAX_SYNC_RELOAD_BYTES)
                .unwrap_or(false);
            if too_large {
                log::debug!("skipping automatic reload of large file {}", path.display());
                continue;
            }
            let Ok(text) = fs::read_to_string(path) else {
                continue;
            };
            let current = match self.tab(id) {
                Some(tab) => tab.editor().text(),
                None => continue,
            };
            if current == text {
                continue;
            }
            let Some(edit) = tavryne_buffer::diff_text(&current, &text) else {
                continue;
            };
            if let Some(tab) = self.tab_mut(id) {
                let applied = tab.editor_mut().apply_text_edit(edit, EditKind::Other);
                if applied {
                    tab.refresh_highlighting();
                }
            }
        }
    }

    fn expire_notifications(&mut self) {
        self.notifications.retain(|notification| {
            let lifetime = match notification.level {
                NotificationLevel::Info | NotificationLevel::Success => Duration::from_secs(5),
                NotificationLevel::Warning | NotificationLevel::Error => Duration::from_secs(12),
            };
            notification.created.elapsed() < lifetime
        });
    }

    // Notifications and requests -----------------------------------------

    pub fn notifications(&self) -> &[Notification] {
        &self.notifications
    }

    pub fn dismiss_notification(&mut self, index: usize) {
        if index < self.notifications.len() {
            self.notifications.remove(index);
        }
    }

    pub fn clear_notifications(&mut self) {
        self.notifications.clear();
    }

    pub fn notify(&mut self, level: NotificationLevel, message: impl Into<String>) {
        let message = message.into();
        log::info!("{message}");
        self.panel.output.push(level, message.clone());
        self.notifications.push(Notification::new(level, message));
    }

    pub fn notify_info(&mut self, message: impl Into<String>) {
        self.notify(NotificationLevel::Info, message);
    }

    pub fn notify_success(&mut self, message: impl Into<String>) {
        self.notify(NotificationLevel::Success, message);
    }

    pub fn notify_warning(&mut self, message: impl Into<String>) {
        self.notify(NotificationLevel::Warning, message);
    }

    pub fn notify_error(&mut self, message: impl Into<String>) {
        self.notify(NotificationLevel::Error, message);
    }

    pub fn take_requests(&mut self) -> Vec<AppRequest> {
        std::mem::take(&mut self.requests)
    }

    pub fn push_request(&mut self, request: AppRequest) {
        self.requests.push(request);
    }

    // Panels and overlays ------------------------------------------------

    pub fn sidebar_visible(&self) -> bool {
        self.sidebar_visible
    }

    pub fn set_sidebar_visible(&mut self, visible: bool) {
        self.sidebar_visible = visible;
    }

    pub fn toggle_sidebar(&mut self) {
        self.sidebar_visible = !self.sidebar_visible;
        if !self.sidebar_visible && self.focus == Focus::Explorer {
            self.focus = Focus::Editor;
        }
    }

    pub fn sidebar(&self) -> SidebarView {
        self.sidebar
    }

    pub fn set_sidebar(&mut self, sidebar: SidebarView) {
        self.sidebar = sidebar;
        self.sidebar_visible = true;
    }

    /// Whether the compact agent chat is docked on the right edge.
    pub fn agent_docked(&self) -> bool {
        self.agent_docked
    }

    pub fn set_agent_docked(&mut self, docked: bool) {
        self.agent_docked = docked;
    }

    pub fn toggle_agent_dock(&mut self) {
        self.agent_docked = !self.agent_docked;
    }

    pub fn overlay(&self) -> Overlay {
        self.overlay
    }

    pub fn set_overlay(&mut self, overlay: Overlay) {
        self.overlay = overlay;
    }

    pub fn close_overlay(&mut self) {
        if self.overlay == Overlay::FormatPreview {
            self.format_preview = None;
        }
        if self.overlay == Overlay::Viewer {
            self.viewer = None;
        }
        self.overlay = Overlay::None;
    }

    // Themes --------------------------------------------------------------

    pub fn set_theme(&mut self, name: &str) -> Result<()> {
        self.themes.set_active(name)?;
        self.config.settings.appearance.theme = self.themes.active_name().to_string();
        if let Err(error) = self.config.save() {
            log::warn!("could not persist theme choice: {error}");
        }
        Ok(())
    }

    pub fn next_theme(&mut self) {
        let name = self.themes.next_theme().meta.name.clone();
        self.config.settings.appearance.theme = name.clone();
        let _ = self.config.save();
        self.notify_info(format!("Theme: {name}"));
    }

    pub fn previous_theme(&mut self) {
        let name = self.themes.previous_theme().meta.name.clone();
        self.config.settings.appearance.theme = name.clone();
        let _ = self.config.save();
        self.notify_info(format!("Theme: {name}"));
    }

    pub fn set_ui_scale(&mut self, scale: f32) {
        self.config.settings.appearance.ui_scale = scale.clamp(0.5, 3.0);
    }

    pub fn zoom_in(&mut self) {
        let scale = (self.config.settings.appearance.ui_scale + 0.1).min(3.0);
        self.set_ui_scale(scale);
    }

    pub fn zoom_out(&mut self) {
        let scale = (self.config.settings.appearance.ui_scale - 0.1).max(0.5);
        self.set_ui_scale(scale);
    }

    pub fn zoom_reset(&mut self) {
        self.set_ui_scale(1.0);
    }

    // Quick open and command palette -------------------------------------

    pub fn quick_open_matches(&mut self, query: &str, limit: usize) -> Vec<QuickOpenEntry> {
        let entries = match self.workspace.as_mut() {
            Some(workspace) => match workspace.quick_open() {
                Ok(entries) => entries.to_vec(),
                Err(error) => {
                    log::warn!("quick open failed: {error}");
                    return Vec::new();
                }
            },
            None => return Vec::new(),
        };
        let needle = query.trim().to_ascii_lowercase();
        let rank = |entry: &QuickOpenEntry| -> u8 {
            if needle.is_empty() {
                return 0;
            }
            let name = entry.name.to_ascii_lowercase();
            if name.starts_with(&needle) {
                0
            } else if name.contains(&needle) {
                1
            } else {
                2
            }
        };
        let mut matches: Vec<QuickOpenEntry> = entries
            .into_iter()
            .filter(|entry| entry.matches(query))
            .collect();
        matches.sort_by(|left, right| {
            rank(left)
                .cmp(&rank(right))
                .then_with(|| left.relative.cmp(&right.relative))
        });
        matches.truncate(limit.min(QUICK_OPEN_RESULT_LIMIT));
        matches
    }

    pub fn command_matches(&self, query: &str) -> Vec<CommandDef> {
        self.registry.search(query).into_iter().copied().collect()
    }

    pub fn keybinding_display(&self, command: Command) -> Option<String> {
        self.keymap.display_for(command)
    }

    // Key handling --------------------------------------------------------

    pub fn pending_chords(&self) -> &[KeyChord] {
        &self.pending_chords
    }

    pub fn cancel_pending_chords(&mut self) {
        self.pending_chords.clear();
    }

    /// Resolve a chord through the keymap and run the command it selects.
    ///
    /// The UI only calls this for chords with modifiers, or while a multi-step
    /// sequence is pending; plain text keys go straight to the editor.
    pub fn handle_key(&mut self, chord: KeyChord) -> KeyHandling {
        if chord.key == KeyName::Escape {
            if !self.pending_chords.is_empty() {
                self.pending_chords.clear();
                return KeyHandling::None;
            }
            if self.overlay != Overlay::None {
                self.overlay = Overlay::None;
                return KeyHandling::None;
            }
        }

        self.pending_chords.push(chord);
        match self.keymap.lookup(&self.pending_chords) {
            KeyLookup::Command(command) => {
                self.pending_chords.clear();
                self.execute(command);
                KeyHandling::Command(command)
            }
            KeyLookup::Prefix => KeyHandling::Pending,
            KeyLookup::None => {
                self.pending_chords.clear();
                KeyHandling::None
            }
        }
    }

    /// Run a command, converting failures into error notifications.
    pub fn execute(&mut self, command: Command) {
        if let Err(error) = self.try_execute(command) {
            log::warn!("command {} failed: {error}", command.id());
            self.notify_error(error.to_string());
        }
    }

    fn try_execute(&mut self, command: Command) -> Result<()> {
        match command {
            Command::NewFile => {
                self.new_file();
            }
            Command::OpenFile => self.requests.push(AppRequest::OpenFileDialog),
            Command::OpenFolder => self.requests.push(AppRequest::OpenFolderDialog),
            Command::CloneRepository => self.requests.push(AppRequest::CloneRepository),
            Command::GitStageAll => self.git_stage_all(),
            Command::GitUnstageAll => self.git_unstage_all(),
            Command::GitCommit => self.git_commit(),
            Command::GitCommitAmend => self.git_commit_amend(),
            Command::GitCommitPush => self.git_commit_push(),
            Command::GitCommitSync => self.git_commit_sync(),
            Command::GitFetch => self.git_fetch(),
            Command::GitPull => self.git_pull(),
            Command::GitPush => self.git_push(),
            Command::GitSync => self.git_sync(),
            Command::Save => self.save_active()?,
            Command::SaveAs => {
                let id = self.active_tab_id().ok_or(AppError::NoActiveTab)?;
                self.requests.push(AppRequest::SaveAsDialog { tab: id });
            }
            Command::SaveAll => {
                self.save_all()?;
            }
            Command::CloseTab => {
                self.close_active();
            }
            Command::ReopenClosedTab => {
                self.reopen_closed()?;
            }
            Command::Exit => {
                self.request_exit()?;
            }
            Command::Undo => {
                self.undo();
            }
            Command::Redo => {
                self.redo();
            }
            Command::Cut => {
                self.cut();
            }
            Command::Copy => {
                self.copy();
            }
            Command::Paste => self.requests.push(AppRequest::PasteFromClipboard),
            Command::Find => self.open_find(false),
            Command::Replace => self.open_find(true),
            Command::FindInFiles => {
                self.set_sidebar(SidebarView::Search);
                self.overlay = Overlay::None;
            }
            Command::SelectAll => {
                self.select_all();
            }
            Command::SelectLine => {
                self.select_line();
            }
            Command::SelectWord => {
                self.select_word();
            }
            Command::AddCursorAbove => {
                self.add_cursor_above();
            }
            Command::AddCursorBelow => {
                self.add_cursor_below();
            }
            Command::GoToLine => self.overlay = Overlay::GoToLine,
            Command::ToggleComment => {
                self.toggle_comment();
            }
            Command::FormatDocument => self.format_document()?,
            Command::FormatSelection => self.format_selection()?,
            Command::PreviewFormat => self.preview_format_document()?,
            Command::DuplicateLine => {
                self.duplicate_line();
            }
            Command::CopyLineUp => {
                self.edit_active(tavryne_editor::Editor::copy_line_up);
            }
            Command::InsertLineAbove => {
                self.edit_active(tavryne_editor::Editor::insert_line_above);
            }
            Command::InsertLineBelow => {
                self.edit_active(tavryne_editor::Editor::insert_line_below);
            }
            Command::DeleteLine => {
                self.delete_line();
            }
            Command::MoveLineUp => {
                self.move_line_up();
            }
            Command::MoveLineDown => {
                self.move_line_down();
            }
            Command::Indent => {
                self.indent_lines();
            }
            Command::Outdent => {
                self.outdent_lines();
            }
            Command::ToggleWordWrap => {
                let enabled = !self.config.settings.editor.word_wrap;
                self.config.settings.editor.word_wrap = enabled;
                self.notify_info(if enabled {
                    "Word wrap enabled"
                } else {
                    "Word wrap disabled"
                });
            }
            Command::PreviewDocument => {
                self.overlay = Overlay::DocumentPreview;
            }
            Command::ToggleLineNumbers => {
                let enabled = !self.config.settings.editor.line_numbers;
                self.config.settings.editor.line_numbers = enabled;
                self.notify_info(if enabled {
                    "Line numbers enabled"
                } else {
                    "Line numbers disabled"
                });
            }
            Command::NextTab => self.cycle_tab(true),
            Command::PreviousTab => self.cycle_tab(false),
            Command::CommandPalette => self.overlay = Overlay::CommandPalette,
            Command::QuickOpen => self.overlay = Overlay::QuickOpen,
            Command::ToggleSidebar => self.toggle_sidebar(),
            Command::TogglePanel => self.toggle_panel(),
            Command::ToggleTerminal => self.toggle_terminal(),
            Command::ShowOutput => self.show_output(),
            Command::SplitEditor => self.split_editor(),
            Command::FocusExplorer => {
                self.set_sidebar(SidebarView::Explorer);
                self.sidebar_visible = true;
                self.focus = Focus::Explorer;
            }
            Command::ShowExplorer => {
                self.set_sidebar(SidebarView::Explorer);
            }
            Command::ShowSearch => {
                self.set_sidebar(SidebarView::Search);
            }
            Command::ShowSourceControl => {
                self.set_sidebar(SidebarView::Git);
            }
            Command::ShowRunPanel => {
                self.set_sidebar(SidebarView::Run);
            }
            Command::ShowAgent => {
                self.set_sidebar(SidebarView::Agent);
            }
            Command::ShowExtensions => {
                self.set_sidebar(SidebarView::Extensions);
            }
            Command::ToggleAgentDock => self.toggle_agent_dock(),
            Command::AgentSettings => self.overlay = Overlay::AgentSettings,
            Command::RemoteWorkspace => self.overlay = Overlay::Remote,
            Command::TogglePreview => self.toggle_preview(),
            Command::ReloadPreview => self.reload_preview(),
            Command::GithubAccount => self.overlay = Overlay::Github,
            Command::GitWorktrees => self.open_worktrees(),
            Command::WhatsNew => self.open_whats_new(),
            Command::CheckForUpdates => {
                self.overlay = Overlay::Settings;
                self.check_for_updates();
            }
            Command::LiveShare => self.overlay = Overlay::LiveShare,
            Command::FocusSourceControl => {
                self.set_sidebar(SidebarView::Git);
                self.focus = Focus::Explorer;
            }
            Command::FocusEditor => self.focus = Focus::Editor,
            Command::FocusTerminal => {
                self.terminal_visible = true;
                self.ensure_terminal();
                self.focus = Focus::Terminal;
            }
            Command::RefreshExplorer => {
                if let Some(workspace) = self.workspace.as_mut() {
                    workspace.refresh();
                }
            }
            Command::ZoomIn => self.zoom_in(),
            Command::ZoomOut => self.zoom_out(),
            Command::ZoomReset => self.zoom_reset(),
            Command::RunFile | Command::RunWithoutDebugging => {
                self.run_active(RunMode::Run)?;
            }
            Command::RunWithArgs => {
                let source = self
                    .active_tab()
                    .and_then(|tab| tab.path().map(Path::to_path_buf))
                    .ok_or(AppError::UnsavedDocument)?;
                self.requests.push(AppRequest::RunWithArgs { source });
            }
            Command::StopRun => self.stop_run()?,
            Command::NewTerminal => {
                self.new_terminal();
            }
            Command::KillTerminal => {
                self.kill_terminal();
            }
            Command::ClearTerminal => {
                self.terminal_write("\u{000c}");
            }
            Command::NextTerminal => {
                self.next_terminal();
            }
            Command::PreviousTerminal => {
                self.previous_terminal();
            }
            Command::NextTheme => self.next_theme(),
            Command::PreviousTheme => self.previous_theme(),
            Command::OpenSettings => {
                self.overlay = Overlay::Settings;
            }
            Command::OpenKeybindings => self.open_keybindings_file()?,
            Command::KeyboardShortcuts => self.overlay = Overlay::Shortcuts,
            Command::Welcome => {
                self.open_welcome();
            }
            Command::Walkthroughs => {
                self.open_walkthrough(self.walkthrough.guide());
            }
            Command::About => self.overlay = Overlay::About,
            Command::Documentation => self
                .requests
                .push(AppRequest::OpenUrl(DOCUMENTATION_URL.to_string())),
        }
        Ok(())
    }

    fn cycle_tab(&mut self, forward: bool) {
        let other = match self.focused_pane {
            Pane::Primary => self.secondary,
            Pane::Secondary => self.primary,
        };
        let mut ids: Vec<TabId> = self.welcome_tab.into_iter().collect();
        if let Some(id) = self.walkthrough_tab {
            ids.push(id);
        }
        ids.extend(self.tabs.iter().map(Tab::id));
        ids.retain(|id| Some(*id) != other);
        if ids.is_empty() {
            return;
        }
        let current = self.active_tab_id();
        let index = current.and_then(|id| ids.iter().position(|candidate| *candidate == id));
        let next = match index {
            Some(index) if forward => (index + 1) % ids.len(),
            Some(index) => (index + ids.len() - 1) % ids.len(),
            None => 0,
        };
        self.assign_active(ids[next]);
    }

    pub fn open_settings_file(&mut self) -> Result<()> {
        self.config.save()?;
        self.open_file(self.config.paths.settings_file())?;
        Ok(())
    }

    fn open_keybindings_file(&mut self) -> Result<()> {
        self.config.paths.ensure_dirs()?;
        let path = self.config.paths.keybindings_file();
        if !path.is_file() {
            tavryne_filesystem::write_atomic(&path, KEYBINDINGS_TEMPLATE)?;
        }
        self.open_file(path)?;
        Ok(())
    }

    // Status --------------------------------------------------------------

    pub fn status(&self) -> Status {
        let tab = self.active_tab();
        let (line, column, selected, cursors) = tab.map(Tab::cursor_status).unwrap_or((1, 1, 0, 0));
        let code_run_ready = self.coderun.availability == CodeRunAvailability::Available;
        let code_run_detail = match &self.coderun.availability {
            CodeRunAvailability::Available => {
                let mut lines = Vec::new();
                match &self.coderun.version {
                    Some(version) => lines.push(version.clone()),
                    None => lines.push("CodeRun ready".to_string()),
                }
                if let Some(install) = &self.coderun.install {
                    lines.push(install.executable().display().to_string());
                }
                lines.push("Click to check again".to_string());
                lines.join("\n")
            }
            CodeRunAvailability::Unavailable(error) => {
                format!("{error}\nClick to check again")
            }
            CodeRunAvailability::Checking => "Finding CodeRun…".to_string(),
            CodeRunAvailability::Installing => {
                "Downloading the latest CodeRun release…".to_string()
            }
            CodeRunAvailability::Disabled => "CodeRun is disabled in settings".to_string(),
            CodeRunAvailability::Unknown => "Click to check for CodeRun".to_string(),
        };
        Status {
            line,
            column,
            selected,
            cursors,
            language: tab
                .map(|tab| tab.language().label().to_string())
                .unwrap_or_default(),
            line_ending: tab
                .map(|tab| tab.editor().document().line_ending().label().to_string())
                .unwrap_or_default(),
            dirty: tab.map(Tab::is_dirty).unwrap_or(false),
            path: tab.and_then(|tab| tab.path().map(Path::to_path_buf)),
            git: tab
                .and_then(Tab::path)
                .and_then(|path| self.git.status_for(path)),
            branch: self.git.branch.clone(),
            git_upstream: self.git.upstream.clone(),
            git_ahead: self.git.ahead,
            git_behind: self.git.behind,
            git_detached: self.git.detached,
            git_operation: self
                .git
                .operation
                .map(|operation| operation.label().to_string()),
            git_task: self.git_task.map(|task| task.label().to_string()),
            git_staged: self.git.staged_count(),
            git_changed: self.git.unstaged_count(),
            workspace: self.workspace.as_ref().map(|w| w.root().to_path_buf()),
            theme: self.themes.active_name().to_string(),
            terminal_sessions: self.terminals.len(),
            code_run: self.coderun.label(),
            code_run_ready,
            code_run_detail,
        }
    }

    // Session -------------------------------------------------------------

    pub fn session(&self) -> Session {
        let workspace = self.workspace.as_ref().map(|w| w.root().to_path_buf());
        let open_files = self
            .tabs
            .iter()
            .filter_map(|tab| tab.path().map(Path::to_path_buf))
            .collect();
        let primary_file = self
            .primary_tab()
            .and_then(|tab| tab.path().map(Path::to_path_buf));
        let secondary_file = self
            .secondary_tab()
            .and_then(|tab| tab.path().map(Path::to_path_buf));
        let expanded_dirs = self
            .workspace
            .as_ref()
            .map(Workspace::expanded_dirs)
            .unwrap_or_default();
        Session {
            workspace,
            open_files,
            primary_file,
            secondary_file,
            expanded_dirs,
        }
    }

    pub fn save_session(&self) -> Result<()> {
        self.storage.save_session(&self.session())?;
        Ok(())
    }

    /// Load the session file and queue its work without opening anything.
    fn queue_session_restore(&mut self) {
        let session = self.storage.load_session();
        let restore_workspace = self.config.settings.session.restore_workspace;
        let restore_files = self.config.settings.session.restore_open_files;
        self.session_restore = Some(SessionRestore {
            workspace: if restore_workspace {
                session.workspace
            } else {
                None
            },
            expanded: if restore_workspace {
                session.expanded_dirs
            } else {
                Vec::new()
            },
            files: if restore_files {
                session.open_files
            } else {
                Vec::new()
            },
            primary: if restore_files {
                session.primary_file
            } else {
                None
            },
            secondary: if restore_files {
                session.secondary_file
            } else {
                None
            },
            workspace_done: false,
            next_file: 0,
        });
    }

    /// Restore the previous session synchronously.
    fn restore_session(&mut self) {
        self.queue_session_restore();
        while self.restore_session_step() {}
    }

    /// Apply one small piece of the queued session.
    ///
    /// Returns `true` while more work remains. The window shell calls this
    /// once per frame, so restoring dozens of files cannot stall the UI.
    pub fn restore_session_step(&mut self) -> bool {
        let Some(mut state) = self.session_restore.take() else {
            return false;
        };

        if !state.workspace_done {
            state.workspace_done = true;
            if let Some(root) = state.workspace.clone() {
                if root.is_dir() {
                    if let Err(error) =
                        self.open_workspace_inner(&root, state.expanded.clone(), false)
                    {
                        log::warn!("could not restore workspace {}: {error}", root.display());
                    }
                }
            }
            self.session_restore = Some(state);
            return true;
        }

        if state.next_file < state.files.len() {
            let path = state.files[state.next_file].clone();
            state.next_file += 1;
            if path.is_file() {
                if let Err(error) = self.open_any(&path) {
                    log::warn!("could not restore {}: {error}", path.display());
                }
            }
            self.session_restore = Some(state);
            return true;
        }

        if let Some(path) = state.primary {
            if let Some(id) = self.tab_id_for_path(&path) {
                self.set_primary_tab(id);
            }
        }
        if let Some(path) = state.secondary {
            if let Some(id) = self.tab_id_for_path(&path) {
                self.set_secondary_tab(id);
            }
        }
        false
    }

    /// Whether the queued session still has work to apply.
    pub fn session_restore_pending(&self) -> bool {
        self.session_restore.is_some()
    }

    fn request_exit(&mut self) -> Result<()> {
        if self.any_dirty() {
            self.requests.push(AppRequest::ConfirmExit);
        } else {
            self.shutdown()?;
            self.requests.push(AppRequest::Quit);
        }
        Ok(())
    }

    /// Close after the user confirmed discarding unsaved changes.
    pub fn confirm_exit(&mut self) {
        if let Err(error) = self.shutdown() {
            log::warn!("shutdown was incomplete: {error}");
        }
        self.requests.push(AppRequest::Quit);
    }

    /// Persist session and recent lists, then stop every terminal.
    pub fn shutdown(&mut self) -> Result<()> {
        let mut first_error = None;
        if let Err(error) = self.save_session() {
            first_error = Some(error);
        }
        if let Err(error) = self.storage.save_recent(&self.recent) {
            log::warn!("could not save recent list: {error}");
        }
        if let Err(error) = self.config.save() {
            log::warn!("could not save settings: {error}");
        }
        self.terminals.close_all();
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Seconds since the last [`Application::tick`].
    pub fn since_last_tick(&self) -> Duration {
        self.last_tick.elapsed()
    }

    /// Whether a background worker is still running.
    ///
    /// The UI uses this to poll at a higher rate while work is in flight
    /// without repainting continuously when the editor is idle.
    pub fn is_busy(&self) -> bool {
        self.tasks.is_busy()
    }
}

impl Drop for Application {
    fn drop(&mut self) {
        self.terminals.close_all();
    }
}

/// Project documentation shown by the About dialog and the Documentation command.
pub const DOCUMENTATION_URL: &str = "https://github.com/pjprogrammers/tavrynecode";

const KEYBINDINGS_TEMPLATE: &str = "\
# Tavryne Code keybindings
#
# Each key maps a shortcut sequence to a command id. Defaults come from the
# built-in keymap; entries here add or override them.
#
# Example:
# \"ctrl+shift+p\" = \"view.command_palette\"
# \"ctrl+k\" = \"file.open\"
";

fn resolve_theme_name(themes: &ThemeManager, configured: &str) -> Option<String> {
    if let Some(theme) = themes.get(configured) {
        return Some(theme.meta.name.clone());
    }
    let prefixed = format!("Tavryne {configured}");
    themes.get(&prefixed).map(|theme| theme.meta.name.clone())
}

fn canonical_target(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    let Some(parent) = path.parent() else {
        return path.to_path_buf();
    };
    let Some(name) = path.file_name() else {
        return path.to_path_buf();
    };
    match fs::canonicalize(parent) {
        Ok(parent) => parent.join(name),
        Err(_) => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use tavryne_config::{ConfigPaths, PortableMode};

    use super::*;
    use crate::state::{NotificationLevel, SearchStatus};

    fn config_paths(directory: &Path) -> ConfigPaths {
        let paths = ConfigPaths::portable(directory.join("portable"));
        paths.ensure_dirs().unwrap();
        paths
    }

    fn application(directory: &Path) -> Application {
        let config = Config::with_paths(config_paths(directory)).unwrap();
        Application::new(config)
    }

    fn project() -> tempfile::TempDir {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir(directory.path().join("src")).unwrap();
        fs::write(directory.path().join("README.md"), "hello world\n").unwrap();
        fs::write(
            directory.path().join("src").join("main.rs"),
            "fn main() {}\n",
        )
        .unwrap();
        directory
    }

    fn wait_for(app: &mut Application, mut predicate: impl FnMut(&Application) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            app.tick();
            if predicate(app) {
                return;
            }
            assert!(Instant::now() < deadline, "background work timed out");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn git_available() -> bool {
        std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    }

    fn git(directory: &Path, arguments: &[&str]) {
        let output = std::process::Command::new("git")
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

    #[cfg(unix)]
    #[test]
    fn canonicalizes_missing_paths_through_their_parent() {
        let directory = tempfile::tempdir().unwrap();
        let real = directory.path().join("real");
        fs::create_dir(&real).unwrap();
        let link = directory.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let missing = link.join("renamed.rs");
        assert_eq!(
            canonicalize_allow_missing(&missing),
            fs::canonicalize(&real).unwrap().join("renamed.rs")
        );
    }

    #[test]
    fn starts_with_defaults_and_a_working_keymap() {
        let directory = tempfile::tempdir().unwrap();
        let app = application(directory.path());
        assert_eq!(app.themes().active_name(), "Tavryne Obsidian");
        assert!(!app.keymap().is_empty());
        assert!(app.tabs().is_empty());
        assert!(app.workspace().is_none());
        assert_eq!(app.status().line, 1);
        assert_eq!(app.status().column, 1);
    }

    #[test]
    fn opens_edits_and_saves_a_file() {
        let project = project();
        let config_directory = tempfile::tempdir().unwrap();
        let mut app = application(config_directory.path());
        app.open_workspace(project.path()).unwrap();
        let path = project.path().join("src").join("main.rs");
        let id = app.open_file(&path).unwrap();

        app.set_cursor(0, false);
        app.insert_text("// header\n");
        assert!(app.tab(id).unwrap().is_dirty());
        app.save_tab(id).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "// header\nfn main() {}\n"
        );
        assert!(!app.tab(id).unwrap().is_dirty());
    }

    #[test]
    fn autosave_writes_dirty_files_without_a_notification() {
        let project = project();
        let config_directory = tempfile::tempdir().unwrap();
        let mut config = Config::with_paths(config_paths(config_directory.path())).unwrap();
        config.settings.files.auto_save = true;
        config.settings.files.auto_save_delay_ms = 100;
        let mut app = Application::new(config);

        app.open_workspace(project.path()).unwrap();
        let path = project.path().join("src").join("main.rs");
        let id = app.open_file(&path).unwrap();
        app.select_all();
        assert!(app.insert_text("fn main() { println!(\"saved\"); }\n"));
        assert!(app.tab(id).unwrap().is_dirty());

        let deadline = Instant::now() + Duration::from_secs(5);
        while app.tab(id).unwrap().is_dirty() && Instant::now() < deadline {
            app.tick();
            thread::sleep(Duration::from_millis(10));
        }

        assert!(!app.tab(id).unwrap().is_dirty(), "autosave did not run");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "fn main() { println!(\"saved\"); }\n"
        );
        assert!(
            !app.notifications()
                .iter()
                .any(|note| note.message.starts_with("Saved")),
            "autosave should stay quiet"
        );
    }

    #[test]
    fn autosave_off_leaves_dirty_files_unsaved() {
        let project = project();
        let config_directory = tempfile::tempdir().unwrap();
        let mut config = Config::with_paths(config_paths(config_directory.path())).unwrap();
        config.settings.files.auto_save = false;
        config.settings.files.auto_save_delay_ms = 100;
        let mut app = Application::new(config);

        app.open_workspace(project.path()).unwrap();
        let path = project.path().join("src").join("main.rs");
        let id = app.open_file(&path).unwrap();
        app.select_all();
        assert!(app.insert_text("fn main() { println!(\"draft\"); }\n"));

        let deadline = Instant::now() + Duration::from_millis(400);
        while Instant::now() < deadline {
            app.tick();
            thread::sleep(Duration::from_millis(10));
        }

        assert!(app.tab(id).unwrap().is_dirty());
        assert_eq!(fs::read_to_string(&path).unwrap(), "fn main() {}\n");
    }

    #[test]
    fn format_preview_is_applied_only_when_accepted() {
        let project = project();
        let config_directory = tempfile::tempdir().unwrap();
        let mut app = application(config_directory.path());
        app.open_workspace(project.path()).unwrap();
        let path = project.path().join("data.json");
        fs::write(&path, "{\"a\":1,\"b\":[2,3]}").unwrap();
        let id = app.open_file(&path).unwrap();

        app.preview_format_document().unwrap();
        wait_for(&mut app, |app| app.format_preview().is_some());
        assert_eq!(app.overlay(), Overlay::FormatPreview);
        {
            let preview = app.format_preview().unwrap();
            assert_eq!(preview.tab, id);
            assert_eq!(
                preview.formatted,
                "{\n    \"a\": 1,\n    \"b\": [2, 3]\n}\n"
            );
        }

        app.cancel_format_preview();
        assert!(app.format_preview().is_none());
        assert_eq!(app.overlay(), Overlay::None);
        assert_eq!(
            app.tab(id).unwrap().editor().text(),
            "{\"a\":1,\"b\":[2,3]}"
        );

        app.preview_format_document().unwrap();
        wait_for(&mut app, |app| app.format_preview().is_some());
        assert!(app.accept_format_preview());
        assert!(app.format_preview().is_none());
        assert_eq!(app.overlay(), Overlay::None);
        assert_eq!(
            app.tab(id).unwrap().editor().text(),
            "{\n    \"a\": 1,\n    \"b\": [2, 3]\n}\n"
        );
        assert!(app.tab(id).unwrap().is_dirty());
    }

    #[test]
    fn close_dirty_tab_requests_confirmation_then_closes() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = application(directory.path());
        let id = app.new_file();
        app.insert_text("draft");
        assert_eq!(app.close_tab(id), CloseResult::Pending);
        let requests = app.take_requests();
        assert!(matches!(
            requests.as_slice(),
            [AppRequest::ConfirmClose { tab, .. }] if *tab == id
        ));
        assert_eq!(app.confirm_close(id), CloseResult::Closed);
        assert!(app.tab(id).is_none());
    }

    #[test]
    fn split_editor_keeps_tabs_unique() {
        let project = project();
        let config_directory = tempfile::tempdir().unwrap();
        let mut app = application(config_directory.path());
        app.open_workspace(project.path()).unwrap();
        app.open_file(project.path().join("README.md")).unwrap();
        app.open_file(project.path().join("src").join("main.rs"))
            .unwrap();
        app.split_editor();

        let primary = app.primary_tab_id().unwrap();
        let secondary = app.secondary_tab_id().unwrap();
        assert_ne!(primary, secondary);

        app.set_secondary_tab(primary);
        assert_eq!(app.secondary_tab_id(), Some(secondary));
    }

    #[test]
    fn workspace_search_reports_results() {
        let project = project();
        let config_directory = tempfile::tempdir().unwrap();
        let mut app = application(config_directory.path());
        app.open_workspace(project.path()).unwrap();
        app.search_state_mut().query = "main".to_string();
        app.start_search().unwrap();
        wait_for(&mut app, |app| {
            app.search_state().status == SearchStatus::Done
        });
        assert_eq!(app.search_state().results.as_ref().unwrap().len(), 1);
    }

    #[test]
    fn git_status_is_loaded_for_the_open_workspace() {
        if !git_available() {
            return;
        }
        let project = project();
        git(project.path(), &["init", "--quiet"]);
        git(
            project.path(),
            &["config", "user.email", "test@example.com"],
        );
        git(project.path(), &["config", "user.name", "Tavryne Test"]);
        git(project.path(), &["add", "."]);
        git(project.path(), &["commit", "--quiet", "-m", "initial"]);

        let tracked = project.path().join("README.md");
        let untracked = project.path().join("src").join("new.rs");
        fs::write(&tracked, "changed\n").unwrap();
        fs::write(&untracked, "fn added() {}\n").unwrap();

        let config_directory = tempfile::tempdir().unwrap();
        let mut app = application(config_directory.path());
        app.open_workspace(project.path()).unwrap();
        app.open_file(&tracked).unwrap();
        wait_for(&mut app, |app| {
            app.git_status_for(&tracked) == Some(GitStatus::Modified)
                && app.git_status_for(&untracked) == Some(GitStatus::Untracked)
        });
        assert_eq!(app.status().git, Some(GitStatus::Modified));
    }

    #[test]
    fn git_commits_everything_when_nothing_is_staged() {
        if !git_available() {
            return;
        }
        let project = project();
        git(project.path(), &["init", "--quiet"]);
        git(
            project.path(),
            &["config", "user.email", "test@example.com"],
        );
        git(project.path(), &["config", "user.name", "Tavryne Test"]);
        git(project.path(), &["add", "."]);
        git(project.path(), &["commit", "--quiet", "-m", "initial"]);

        let tracked = project.path().join("README.md");
        fs::write(&tracked, "changed\n").unwrap();
        fs::write(project.path().join("new.rs"), "fn added() {}\n").unwrap();

        let config_directory = tempfile::tempdir().unwrap();
        let mut app = application(config_directory.path());
        app.open_workspace(project.path()).unwrap();
        wait_for(&mut app, |app| {
            app.git_status_for(&tracked) == Some(GitStatus::Modified)
                && app.git_status_for(&project.path().join("new.rs")) == Some(GitStatus::Untracked)
        });

        app.set_git_commit_message("commit all".to_string());
        app.git_commit();
        wait_for(&mut app, |app| {
            !app.git_busy() && app.git_statuses().is_empty()
        });

        let output = std::process::Command::new("git")
            .current_dir(project.path())
            .args(["log", "-1", "--pretty=%s"])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "commit all");
        assert!(app.git_commit_message().is_empty());
    }

    #[test]
    fn git_stages_and_commits_a_change() {
        if !git_available() {
            return;
        }
        let project = project();
        git(project.path(), &["init", "--quiet"]);
        git(
            project.path(),
            &["config", "user.email", "test@example.com"],
        );
        git(project.path(), &["config", "user.name", "Tavryne Test"]);
        git(project.path(), &["add", "."]);
        git(project.path(), &["commit", "--quiet", "-m", "initial"]);

        let tracked = project.path().join("README.md");
        fs::write(&tracked, "changed\n").unwrap();

        let config_directory = tempfile::tempdir().unwrap();
        let mut app = application(config_directory.path());
        app.open_workspace(project.path()).unwrap();
        wait_for(&mut app, |app| {
            app.git_status_for(&tracked) == Some(GitStatus::Modified)
        });

        app.git_stage(vec![tracked.clone()]);
        wait_for(&mut app, |app| {
            !app.git_busy() && app.git_statuses().staged_count() == 1
        });
        assert_eq!(
            app.git_statuses()
                .file_status_for(&tracked)
                .and_then(|status| status.index),
            Some(GitStatus::Modified)
        );

        app.set_git_commit_message("update readme".to_string());
        app.git_commit();
        wait_for(&mut app, |app| {
            !app.git_busy() && app.git_statuses().is_empty()
        });
        assert!(app.git_commit_message().is_empty());
        assert!(app.git_error().is_none());

        let output = std::process::Command::new("git")
            .current_dir(project.path())
            .args(["log", "-1", "--pretty=%s"])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "update readme"
        );
    }

    #[test]
    fn detects_a_repository_created_outside_the_editor() {
        if !git_available() {
            return;
        }
        let project = project();
        let config_directory = tempfile::tempdir().unwrap();
        let mut app = application(config_directory.path());
        app.open_workspace(project.path()).unwrap();
        wait_for(&mut app, |app| {
            app.git_status_error().is_some() || app.git_is_repository()
        });
        assert!(!app.git_is_repository());

        git(project.path(), &["init", "--quiet"]);
        wait_for(&mut app, Application::git_is_repository);
        assert_eq!(
            app.git_root().map(Path::to_path_buf),
            Some(fs::canonicalize(project.path()).unwrap())
        );
    }

    #[test]
    fn quick_open_filters_and_ranks_files() {
        let project = project();
        let config_directory = tempfile::tempdir().unwrap();
        let mut app = application(config_directory.path());
        app.open_workspace(project.path()).unwrap();
        let matches = app.quick_open_matches("main", 10);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].name, "main.rs");

        let all = app.quick_open_matches("", 10);
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn formatting_runs_in_the_background_and_applies_an_edit() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("data.json");
        fs::write(&path, r#"{"a":1}"#).unwrap();
        let config_directory = tempfile::tempdir().unwrap();
        let mut app = application(config_directory.path());
        app.open_file(&path).unwrap();
        app.format_document().unwrap();
        wait_for(&mut app, |app| {
            app.active_tab()
                .map(|tab| tab.editor().text().contains('\n'))
                .unwrap_or(false)
        });
        assert_eq!(
            app.active_tab().unwrap().editor().text(),
            "{\n    \"a\": 1\n}\n"
        );
    }

    #[test]
    fn theme_cycle_updates_settings() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = application(directory.path());
        let before = app.themes().active_name().to_string();
        app.next_theme();
        let after = app.themes().active_name().to_string();
        assert_ne!(before, after);
        assert_eq!(app.settings().appearance.theme, after);
    }

    #[test]
    fn sessions_restore_workspace_and_open_files() {
        let project = project();
        let config_directory = tempfile::tempdir().unwrap();
        let paths = config_paths(config_directory.path());
        let mut app = Application::new(Config::with_paths(paths.clone()).unwrap());
        app.open_workspace(project.path()).unwrap();
        let file = project.path().join("src").join("main.rs");
        app.open_file(&file).unwrap();
        app.save_session().unwrap();
        drop(app);

        let restored = Application::new(Config::with_paths(paths).unwrap());
        assert_eq!(
            restored.workspace().map(|w| w.root().to_path_buf()),
            Some(fs::canonicalize(project.path()).unwrap())
        );
        assert!(
            restored
                .tabs()
                .iter()
                .any(|tab| tab.path() == Some(fs::canonicalize(&file).unwrap().as_path()))
        );
    }

    #[test]
    fn escape_closes_overlays_and_cancels_pending_chords() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = application(directory.path());
        app.set_overlay(Overlay::CommandPalette);
        app.handle_key(KeyChord::new(KeyName::Escape));
        assert_eq!(app.overlay(), Overlay::None);
    }

    #[test]
    fn notifications_expire_and_can_be_dismissed() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = application(directory.path());
        app.notify_info("one");
        app.notify_error("two");
        assert_eq!(app.notifications().len(), 2);
        assert_eq!(app.notifications()[0].level, NotificationLevel::Info);
        app.dismiss_notification(0);
        assert_eq!(app.notifications().len(), 1);
        app.clear_notifications();
        assert!(app.notifications().is_empty());
    }

    #[test]
    fn portable_configuration_is_reported() {
        let directory = tempfile::tempdir().unwrap();
        let app = application(directory.path());
        assert!(app.config().paths.is_portable());
        let _ = PortableMode::Auto;
    }

    #[test]
    fn welcome_is_a_singleton_tab() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = application(directory.path());
        let first = app.open_welcome();
        let second = app.open_welcome();
        assert_eq!(first, second);
        assert_eq!(app.welcome_tab_id(), Some(first));
        assert_eq!(app.active_tab_id(), Some(first));
        assert!(app.tabs().is_empty());

        let project = project();
        let file = app
            .open_file(project.path().join("README.md"))
            .expect("open a document");
        assert_eq!(app.active_tab_id(), Some(file));
        assert_eq!(app.welcome_tab_id(), Some(first));

        assert_eq!(app.close_tab(first), CloseResult::Closed);
        assert_eq!(app.welcome_tab_id(), None);
        assert!(app.tab(file).is_some());
        assert_eq!(app.active_tab_id(), Some(file));

        let reopened = app.open_welcome();
        app.close_tab(file);
        app.close_tab(reopened);
        assert!(app.tabs().is_empty());
        assert_eq!(app.welcome_tab_id(), None);
        assert_eq!(app.active_tab_id(), None);
    }

    #[test]
    fn welcome_opens_at_startup_even_with_workspaces_or_documents() {
        let project = project();
        let directory = tempfile::tempdir().unwrap();

        let mut empty = application(directory.path());
        empty.finish_startup();
        assert!(empty.welcome_tab_id().is_some());

        let mut workspace = application(directory.path());
        workspace.open_workspace(project.path()).unwrap();
        workspace.finish_startup();
        let welcome = workspace.welcome_tab_id();
        assert!(welcome.is_some());
        assert_eq!(workspace.active_tab_id(), welcome);

        let mut document = application(directory.path());
        document
            .open_file(project.path().join("README.md"))
            .unwrap();
        document.finish_startup();
        let welcome = document.welcome_tab_id();
        assert!(welcome.is_some());
        assert_eq!(document.active_tab_id(), welcome);
    }

    #[test]
    fn welcome_startup_preference_persists() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = application(directory.path());
        app.set_show_welcome_on_startup(false);
        assert!(!app.settings().workbench.show_welcome_on_startup);

        let config = Config::with_paths(config_paths(directory.path())).unwrap();
        assert!(!config.settings.workbench.show_welcome_on_startup);

        let mut restarted = Application::new(config);
        restarted.finish_startup();
        assert!(restarted.welcome_tab_id().is_none());

        restarted.set_show_welcome_on_startup(true);
        restarted.open_welcome();
        assert!(restarted.welcome_tab_id().is_some());
    }

    #[test]
    fn walkthroughs_are_a_singleton_tab_with_real_progress() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = application(directory.path());
        let first = app.open_walkthrough(WalkthroughId::GetStarted);
        let second = app.open_walkthrough(WalkthroughId::RustDevelopment);

        assert_eq!(first, second);
        assert_eq!(app.walkthrough_tab_id(), Some(first));
        assert_eq!(app.active_tab_id(), Some(first));
        assert_eq!(
            app.walkthrough_state().guide(),
            WalkthroughId::RustDevelopment
        );
        assert!(app.tabs().is_empty());

        let total = app.walkthrough_state().step_count();
        app.toggle_walkthrough_step();
        assert!(app.walkthrough_state().current_step_complete());
        assert_eq!(
            app.walkthrough_state()
                .progress(WalkthroughId::RustDevelopment),
            (1, total)
        );

        assert!(app.walkthrough_next());
        assert_eq!(app.walkthrough_state().step(), 1);
        assert!(app.walkthrough_previous());
        assert_eq!(app.walkthrough_state().step(), 0);

        app.reset_walkthrough();
        assert_eq!(app.walkthrough_state().step(), 0);
        assert_eq!(
            app.walkthrough_state()
                .progress(WalkthroughId::RustDevelopment),
            (0, total)
        );

        assert_eq!(app.close_tab(first), CloseResult::Closed);
        assert_eq!(app.walkthrough_tab_id(), None);
        assert_eq!(app.active_tab_id(), None);
    }

    #[test]
    fn closing_a_virtual_tab_reveals_a_document() {
        let directory = tempfile::tempdir().unwrap();
        let project = project();
        let mut app = application(directory.path());
        let welcome = app.open_welcome();
        let walkthrough = app.open_walkthrough(WalkthroughId::GetStarted);
        let file = app.open_file(project.path().join("README.md")).unwrap();

        app.reveal_tab(walkthrough);
        assert_eq!(app.active_tab_id(), Some(walkthrough));
        assert_eq!(app.close_tab(walkthrough), CloseResult::Closed);
        assert_eq!(app.active_tab_id(), Some(file));

        app.close_others(file);
        assert_eq!(app.welcome_tab_id(), None);
        assert_eq!(app.active_tab_id(), Some(file));
        assert_eq!(app.tabs().len(), 1);
        assert_ne!(app.primary_tab_id(), Some(welcome));
    }

    #[test]
    fn clone_runs_in_the_background_and_opens_the_workspace() {
        if !git_available() {
            return;
        }
        let source = project();
        git(source.path(), &["init", "--quiet"]);
        git(source.path(), &["config", "user.email", "test@example.com"]);
        git(source.path(), &["config", "user.name", "Tavryne Test"]);
        git(source.path(), &["add", "."]);
        git(source.path(), &["commit", "--quiet", "-m", "initial"]);

        let destination = tempfile::tempdir().unwrap();
        let config_directory = tempfile::tempdir().unwrap();
        let mut app = application(config_directory.path());
        let target = app
            .start_clone(&source.path().to_string_lossy(), destination.path())
            .expect("start clone");

        assert!(app.clone_state().is_some_and(CloneState::is_running));
        app.dismiss_clone_state();
        assert!(
            app.clone_state().is_some(),
            "a running clone cannot be dismissed"
        );

        wait_for(&mut app, |app| app.clone_state().is_none());
        assert!(target.join("README.md").is_file());
        assert_eq!(
            app.workspace()
                .map(|workspace| workspace.root().to_path_buf()),
            Some(fs::canonicalize(&target).unwrap())
        );
    }

    #[test]
    fn failed_clone_keeps_a_retryable_state() {
        if !git_available() {
            return;
        }
        let destination = tempfile::tempdir().unwrap();
        let config_directory = tempfile::tempdir().unwrap();
        let mut app = application(config_directory.path());
        app.start_clone("/definitely/not/a/repository", destination.path())
            .expect("start clone");

        wait_for(&mut app, |app| {
            app.clone_state()
                .is_some_and(|state| matches!(state.status, CloneStatus::Failed(_)))
        });
        assert!(app.clone_state().is_some());
        app.dismiss_clone_state();
        assert!(app.clone_state().is_none());
    }

    #[test]
    fn clone_rejects_an_empty_url_and_a_missing_destination() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = application(directory.path());
        assert!(matches!(
            app.start_clone("   ", directory.path()),
            Err(AppError::EmptyCloneUrl)
        ));
        assert!(matches!(
            app.start_clone(
                "https://example.com/repo.git",
                &directory.path().join("missing")
            ),
            Err(AppError::CloneDestination(_))
        ));
        assert!(app.clone_state().is_none());
    }

    #[test]
    fn new_window_request_carries_the_workspace() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = application(directory.path());
        app.take_requests();
        let target = directory.path().join("project");
        app.open_workspace_in_new_window(&target);
        assert_eq!(
            app.take_requests(),
            vec![AppRequest::OpenWorkspaceInNewWindow { path: target }]
        );
    }

    #[test]
    fn recent_workspaces_can_be_removed() {
        let directory = tempfile::tempdir().unwrap();
        let project = project();
        let mut app = application(directory.path());
        app.open_workspace(project.path()).unwrap();
        let stored = app.recent_workspaces()[0].clone();

        app.remove_recent_workspace(&stored);
        assert!(app.recent_workspaces().is_empty());

        let config = Config::with_paths(config_paths(directory.path())).unwrap();
        let storage = Storage::new(config.paths.clone());
        assert!(storage.load_recent().workspaces.is_empty());
    }

    #[test]
    fn tab_cycling_includes_welcome() {
        let directory = tempfile::tempdir().unwrap();
        let project = project();
        let mut app = application(directory.path());
        let welcome = app.open_welcome();
        let file = app.open_file(project.path().join("README.md")).unwrap();

        app.cycle_tab(true);
        assert_eq!(app.active_tab_id(), Some(welcome));
        app.cycle_tab(true);
        assert_eq!(app.active_tab_id(), Some(file));
    }

    #[test]
    fn find_stays_closed_without_a_document() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = application(directory.path());
        app.open_welcome();
        app.open_find(false);
        assert_eq!(app.overlay(), Overlay::None);
    }

    #[test]
    fn switching_to_welcome_closes_find() {
        let directory = tempfile::tempdir().unwrap();
        let project = project();
        let mut app = application(directory.path());
        let welcome = app.open_welcome();
        let file = app.open_file(project.path().join("README.md")).unwrap();

        app.open_find(false);
        assert_eq!(app.overlay(), Overlay::Find);
        app.reveal_tab(welcome);
        assert_eq!(app.overlay(), Overlay::None);

        app.reveal_tab(file);
        app.open_find(false);
        assert_eq!(app.overlay(), Overlay::Find);
        app.assign_active(welcome);
        assert_eq!(app.overlay(), Overlay::None);
    }

    #[test]
    fn close_others_includes_the_welcome_tab() {
        let directory = tempfile::tempdir().unwrap();
        let project = project();
        let mut app = application(directory.path());
        app.open_welcome();
        let first = app.open_file(project.path().join("README.md")).unwrap();
        let second = app
            .open_file(project.path().join("src").join("main.rs"))
            .unwrap();

        app.close_others(first);
        assert_eq!(app.welcome_tab_id(), None);
        assert!(app.tab(first).is_some());
        assert!(app.tab(second).is_none());
        assert_eq!(app.active_tab_id(), Some(first));

        let welcome = app.open_welcome();
        app.close_others(welcome);
        assert_eq!(app.welcome_tab_id(), Some(welcome));
        assert!(app.tabs().is_empty());
        assert_eq!(app.active_tab_id(), Some(welcome));
    }

    #[test]
    fn opens_a_location_at_the_requested_line_and_column() {
        let project = project();
        let mut app = application(project.path());
        let file = project.path().join("src").join("main.rs");
        fs::write(&file, "fn main() {\n    let value = 1;\n}\n").unwrap();

        app.open_location(&file, 2, Some(5));
        assert_eq!(app.focus, Focus::Editor);
        let (line, column, _, _) = app.active_tab().unwrap().cursor_status();
        assert_eq!((line, column), (2, 5));
    }

    #[test]
    fn expands_home_in_opened_locations() {
        let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
        else {
            return;
        };
        let expanded = expand_home(Path::new("~/projects/app.rs"));
        assert_eq!(expanded, PathBuf::from(home).join("projects/app.rs"));
    }

    #[test]
    fn agent_account_selection_restarts_and_persists() {
        use tavryne_agent::AgentSettings;
        use tavryne_agent::worktree::Account;

        let directory = tempfile::tempdir().unwrap();
        let mut app = application(directory.path());
        let settings_path = directory.path().join("agent-settings.json");
        let chats_path = directory.path().join("chats.json");
        app.init_agent_at(&settings_path, &chats_path);
        app.agent_settings_mut().cli = "claude-acp".into();

        let account_dir = app.data_directory().join("accounts").join("claude-2");
        fs::create_dir_all(&account_dir).unwrap();
        fs::write(account_dir.join(".credentials.json"), "{}").unwrap();
        app.agent_settings_mut().accounts.push(Account {
            name: "Work".into(),
            family: "claude".into(),
            dir: account_dir.clone(),
        });

        assert_eq!(app.agent_account_family(), Some("claude"));
        assert_eq!(app.agent_accounts().len(), 1);
        assert_eq!(app.agent_account_name(), None);

        app.agent_use_account(Some("Work".into()));
        assert_eq!(app.agent_account_name().as_deref(), Some("Work"));
        let saved = AgentSettings::load_from(&settings_path);
        assert_eq!(saved.account_for("claude"), Some("Work"));
        assert_eq!(saved.accounts.len(), 1);

        app.agent_remove_account("Work");
        assert_eq!(app.agent_account_name(), None);
        assert!(app.agent_accounts().is_empty());
        assert!(!account_dir.exists(), "the removed account folder is gone");
        let saved = AgentSettings::load_from(&settings_path);
        assert_eq!(saved.account_for("claude"), None);
        assert!(saved.accounts.is_empty());
    }

    #[test]
    fn bundled_theme_dirs_cover_installed_layouts() {
        let linux = bundled_theme_dirs(Path::new("/usr/bin/tavryne"));
        assert_eq!(linux[0], PathBuf::from("/usr/bin/themes"));
        assert_eq!(linux[1], PathBuf::from("/usr/bin/../Resources/themes"));
        assert_eq!(
            linux[2],
            PathBuf::from("/usr/bin/../share/tavryne-code/themes")
        );

        let macos = bundled_theme_dirs(Path::new(
            "/Applications/Tavryne Code.app/Contents/MacOS/tavryne",
        ));
        assert_eq!(
            macos[1],
            PathBuf::from("/Applications/Tavryne Code.app/Contents/MacOS/../Resources/themes")
        );
    }
}
