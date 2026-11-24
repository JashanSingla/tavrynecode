use std::path::PathBuf;
use std::time::Instant;

use tavryne_coderun::{CodeRunInstall, RunPlan};
use tavryne_config::Settings;
use tavryne_editor::FindOptions;
use tavryne_filesystem::{GitBlameLine, GitStatus, SearchOptions, SearchResults};
use tavryne_formatter::FormatEdit;

/// Stable identifier for an editor tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabId(u64);

impl TabId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Which of the two editor panes owns keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pane {
    #[default]
    Primary,
    Secondary,
}

/// Which surface receives keyboard input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    Explorer,
    #[default]
    Editor,
    Terminal,
}

/// The sidebar's current view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarView {
    #[default]
    Explorer,
    Search,
    Git,
    Run,
    Agent,
    Extensions,
}

impl SidebarView {
    /// Every sidebar surface, in activity-rail order.
    pub const ALL: [SidebarView; 6] = [
        SidebarView::Explorer,
        SidebarView::Search,
        SidebarView::Git,
        SidebarView::Run,
        SidebarView::Agent,
        SidebarView::Extensions,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SidebarView::Explorer => "Explorer",
            SidebarView::Search => "Search",
            SidebarView::Git => "Source Control",
            SidebarView::Run => "Run and Debug",
            SidebarView::Agent => "Agent",
            SidebarView::Extensions => "Extensions",
        }
    }
}

/// A floating surface shown over the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Overlay {
    #[default]
    None,
    CommandPalette,
    QuickOpen,
    GoToLine,
    Find,
    Replace,
    FindInFiles,
    Settings,
    Shortcuts,
    About,
    FormatPreview,
    GitBranches,
    GitHistory,
    GitBlame,
    GitDiff,
    Worktrees,
    WhatsNew,
    LiveShare,
    AgentSettings,
    Remote,
    Preview,
    Github,
    DocumentPreview,
    Viewer,
}

impl Overlay {
    pub fn is_modal(self) -> bool {
        matches!(
            self,
            Self::CommandPalette
                | Self::QuickOpen
                | Self::GoToLine
                | Self::Settings
                | Self::Shortcuts
                | Self::About
                | Self::FormatPreview
                | Self::GitBranches
                | Self::GitHistory
                | Self::GitBlame
                | Self::GitDiff
                | Self::Worktrees
                | Self::WhatsNew
                | Self::LiveShare
                | Self::AgentSettings
                | Self::Remote
                | Self::Preview
                | Self::Github
        )
    }

    pub fn is_find(self) -> bool {
        matches!(self, Self::Find | Self::Replace)
    }
}

/// A read-only projection of a binary file.
#[derive(Debug, Clone)]
pub struct ViewerDocument {
    pub path: PathBuf,
    pub text: String,
    pub lang: &'static str,
    pub label: String,
    pub banner: String,
}

/// A formatted result waiting for the user to accept or discard it.
#[derive(Debug, Clone)]
pub struct FormatPreview {
    pub tab: TabId,
    pub revision: u64,
    pub language: String,
    pub path: Option<PathBuf>,
    pub original: String,
    pub formatted: String,
    pub edit: FormatEdit,
}

/// Severity of a status notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationLevel {
    Info,
    Success,
    Warning,
    Error,
}

/// One transient message shown by the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub level: NotificationLevel,
    pub message: String,
    pub created: Instant,
}

impl Notification {
    pub fn new(level: NotificationLevel, message: impl Into<String>) -> Self {
        Self {
            level,
            message: message.into(),
            created: Instant::now(),
        }
    }
}

/// Lifecycle of a workspace search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchStatus {
    #[default]
    Idle,
    Running,
    Done,
    Error,
}

/// Everything the search sidebar needs, owned by the application core.
#[derive(Debug, Clone, Default)]
pub struct SearchState {
    pub query: String,
    pub replacement: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    /// Adapt replacement text to the casing of each match.
    pub preserve_case: bool,
    pub include_hidden: bool,
    pub respect_gitignore: bool,
    pub results: Option<SearchResults>,
    pub status: SearchStatus,
    pub error: Option<String>,
    pub generation: u64,
    pub replacing: bool,
}

impl SearchState {
    /// Seed the toggles from the user's persisted search settings.
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            case_sensitive: settings.search.case_sensitive,
            whole_word: settings.search.whole_word,
            regex: settings.search.regex,
            include_hidden: settings.search.include_hidden,
            respect_gitignore: settings.search.respect_gitignore,
            ..Self::default()
        }
    }

    /// In-document search options matching the sidebar toggles.
    pub fn find_options(&self) -> FindOptions {
        FindOptions {
            case_sensitive: self.case_sensitive,
            whole_word: self.whole_word,
            regex: self.regex,
        }
    }

    /// Workspace search options matching the sidebar toggles.
    pub fn options(&self, settings: &Settings) -> SearchOptions {
        let mut options = settings.search.search_options(self.query.trim());
        options.case_sensitive = self.case_sensitive;
        options.whole_word = self.whole_word;
        options.regex = self.regex;
        options.include_hidden = self.include_hidden;
        options.respect_gitignore = self.respect_gitignore;
        options
    }

    pub fn is_running(&self) -> bool {
        self.status == SearchStatus::Running
    }

    pub fn clear(&mut self) {
        self.results = None;
        self.status = SearchStatus::Idle;
        self.error = None;
        self.replacing = false;
    }
}

/// One entry in the quick-open list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickOpenEntry {
    pub path: PathBuf,
    pub relative: String,
    pub name: String,
}

impl QuickOpenEntry {
    /// Case-insensitive subsequence match over the relative path.
    ///
    /// This deliberately favours predictability over ranking; the UI can sort
    /// exact prefix matches first and leave the rest in path order.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_ascii_lowercase();
        if query.is_empty() {
            return true;
        }
        let haystack = self.relative.to_ascii_lowercase();
        let mut chars = haystack.chars();
        query
            .chars()
            .all(|needle| chars.any(|candidate| candidate == needle))
    }
}

/// Availability of the external CodeRun executable.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CodeRunAvailability {
    #[default]
    Unknown,
    Checking,
    Installing,
    Available,
    Disabled,
    Unavailable(String),
}

impl CodeRunAvailability {
    pub fn label(&self) -> String {
        match self {
            Self::Unknown => "CodeRun not checked".to_string(),
            Self::Checking => "Finding CodeRun…".to_string(),
            Self::Installing => "Installing CodeRun…".to_string(),
            Self::Available => "CodeRun ready".to_string(),
            Self::Disabled => "CodeRun disabled".to_string(),
            Self::Unavailable(_) => "CodeRun unavailable".to_string(),
        }
    }
}

/// CodeRun discovery and last-run state.
#[derive(Debug, Clone, Default)]
pub struct CodeRunState {
    pub availability: CodeRunAvailability,
    pub install: Option<CodeRunInstall>,
    pub version: Option<String>,
    pub last_plan: Option<RunPlan>,
    pub last_error: Option<String>,
    pub running: bool,
    /// A background installation is in progress.
    pub installing: bool,
    /// The automatic first-run installation was already attempted.
    pub auto_install_attempted: bool,
}

impl CodeRunState {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            availability: if settings.tools.coderun.enabled {
                CodeRunAvailability::Unknown
            } else {
                CodeRunAvailability::Disabled
            },
            ..Self::default()
        }
    }

    /// A compact label for the status bar.
    pub fn label(&self) -> String {
        match &self.availability {
            CodeRunAvailability::Available => match &self.version {
                Some(version) => format!("CodeRun {version}"),
                None => "CodeRun ready".to_string(),
            },
            other => other.label(),
        }
    }
}

/// Progress of the in-app updater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Installing,
    Installed,
    Failed,
}

impl UpdateStatus {
    pub fn is_busy(self) -> bool {
        matches!(self, Self::Checking | Self::Downloading | Self::Installing)
    }
}

/// The latest update check and download state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateState {
    pub status: UpdateStatus,
    pub latest_version: Option<String>,
    pub release_url: Option<String>,
    pub error: Option<String>,
    /// Downloaded and total bytes while an update is being fetched.
    pub progress: Option<(u64, u64)>,
    pub last_checked: Option<Instant>,
}

impl UpdateState {
    pub fn is_busy(&self) -> bool {
        self.status.is_busy()
    }

    /// A one-line status for Settings.
    pub fn label(&self) -> String {
        match self.status {
            UpdateStatus::Idle => "Not checked yet".to_string(),
            UpdateStatus::Checking => "Checking for updates…".to_string(),
            UpdateStatus::UpToDate => "You're up to date".to_string(),
            UpdateStatus::Available => match &self.latest_version {
                Some(version) => format!("Version {version} is available"),
                None => "An update is available".to_string(),
            },
            UpdateStatus::Downloading => match &self.latest_version {
                Some(version) => format!("Downloading version {version}…"),
                None => "Downloading…".to_string(),
            },
            UpdateStatus::Installing => match &self.latest_version {
                Some(version) => format!("Installing version {version}…"),
                None => "Installing…".to_string(),
            },
            UpdateStatus::Installed => "Update installed".to_string(),
            UpdateStatus::Failed => "Update check failed".to_string(),
        }
    }
}

/// A side-by-side Git diff shown over the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitDiffView {
    pub path: PathBuf,
    pub staged: bool,
    pub original: String,
    pub modified: String,
    pub binary: bool,
    /// Whether the diff is still being read from Git.
    pub loading: bool,
    /// Why the diff could not be produced.
    pub error: Option<String>,
}

/// Blame for one file, shown over the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitBlameView {
    pub path: PathBuf,
    pub lines: Vec<GitBlameLine>,
    /// Whether blame is still being read from Git.
    pub loading: bool,
    /// Why blame could not be produced.
    pub error: Option<String>,
}

/// A snapshot of the status bar, assembled without borrowing the application.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    /// One-based cursor line.
    pub line: usize,
    /// One-based cursor column.
    pub column: usize,
    /// Selected characters in the primary selection.
    pub selected: usize,
    /// Number of active cursors.
    pub cursors: usize,
    pub language: String,
    pub line_ending: String,
    pub dirty: bool,
    pub path: Option<PathBuf>,
    pub workspace: Option<PathBuf>,
    pub theme: String,
    pub terminal_sessions: usize,
    pub code_run: String,
    /// Whether CodeRun is installed and ready to run.
    pub code_run_ready: bool,
    /// Version, executable path or error shown in the status-bar tooltip.
    pub code_run_detail: String,
    /// Git state of the active file, when the workspace is a repository.
    pub git: Option<GitStatus>,
    /// Current git branch for the workspace, when known.
    pub branch: Option<String>,
    /// Upstream branch, for example `origin/main`.
    pub git_upstream: Option<String>,
    /// Commits ahead of the upstream.
    pub git_ahead: usize,
    /// Commits behind the upstream.
    pub git_behind: usize,
    /// Whether `HEAD` is detached.
    pub git_detached: bool,
    /// A merge/rebase/cherry-pick in progress.
    pub git_operation: Option<String>,
    /// The Git command currently running, if any.
    pub git_task: Option<String>,
    /// Number of staged and unstaged paths.
    pub git_staged: usize,
    pub git_changed: usize,
}

/// Outcome of asking the application to close a tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseResult {
    Closed,
    /// The tab is dirty; a confirmation request was queued.
    Pending,
    NotFound,
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn quick_open_matches_path_subsequences_case_insensitively() {
        let entry = QuickOpenEntry {
            path: PathBuf::from("/work/src/main.rs"),
            relative: "src/main.rs".to_string(),
            name: "main.rs".to_string(),
        };
        assert!(entry.matches(""));
        assert!(entry.matches("main"));
        assert!(entry.matches("s/m"));
        assert!(entry.matches("SRC"));
        assert!(!entry.matches("lib"));
    }

    #[test]
    fn search_state_maps_toggles_to_engine_options() {
        let settings = Settings::default();
        let mut state = SearchState::from_settings(&settings);
        state.query = "needle".to_string();
        state.case_sensitive = true;
        state.regex = true;
        state.include_hidden = true;

        let options = state.options(&settings);
        assert_eq!(options.query, "needle");
        assert!(options.case_sensitive);
        assert!(options.regex);
        assert!(options.include_hidden);
        assert!(state.find_options().regex);
        assert!(state.find_options().case_sensitive);
    }

    #[test]
    fn coderun_state_starts_disabled_or_unknown() {
        let enabled = Settings::default();
        assert_eq!(
            CodeRunState::from_settings(&enabled).availability,
            CodeRunAvailability::Unknown
        );

        let mut disabled = Settings::default();
        disabled.tools.coderun.enabled = false;
        let state = CodeRunState::from_settings(&disabled);
        assert_eq!(state.availability, CodeRunAvailability::Disabled);
        assert_eq!(state.label(), "CodeRun disabled");
    }

    #[test]
    fn overlays_classify_modal_and_find_surfaces() {
        assert!(Overlay::CommandPalette.is_modal());
        assert!(!Overlay::Find.is_modal());
        assert!(Overlay::Replace.is_find());
        assert!(!Overlay::QuickOpen.is_find());
    }
}
