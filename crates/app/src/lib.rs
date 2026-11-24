//! Application core for Tavryne Code.
//!
//! The core owns editor tabs, the workspace, background work, terminal
//! sessions and CodeRun state. It has no dependency on egui, eframe or any
//! other windowing system, and it never performs desktop side effects such as
//! opening a file dialog or touching the clipboard directly. Those are queued
//! as [`AppRequest`] values for the UI shell to execute.
//!
//! This separation is what keeps editing behaviour testable headlessly and
//! makes the UI a rendering layer rather than a second source of truth.

mod agent;
mod application;
mod changelog;
mod clone;
mod coderun_install;
mod copilot;
mod error;
mod events;
mod extensions;
mod github;
mod liveshare;
mod panel;
mod preview;
mod problems;
mod remote;
mod shell;
mod state;
mod storage;
mod tab;
mod update;
mod walkthrough;
mod workspace;
mod workspace_context;
mod worktrees;

pub use agent::{AgentCommand, AgentState, chats_path};
pub use application::{Application, DOCUMENTATION_URL, KeyHandling, QUICK_OPEN_RESULT_LIMIT};
pub use changelog::{Release as ChangeRelease, all as change_releases};
pub use clone::{CloneState, CloneStatus};
pub use coderun_install::{InstallMode, InstallOutcome, installer_path, installer_path_for};
pub use copilot::{CopilotSnapshot, CopilotState, InlineCompletion};
pub use error::{AppError, Result};
pub use events::{AppRequest, BackgroundEvent, BackgroundTasks};
pub use extensions::{ExtensionDetail, ExtensionsState, extensions_dir, is_vsix};
pub use github::{GithubAccount, GithubState, account_path};
pub use liveshare::LiveShareState;
pub use panel::{OutputLine, OutputLog, PanelState, PanelTab};
pub use preview::PreviewServer;
pub use problems::{Problem, ProblemSeverity, ProblemsState, parse as parse_problems};
pub use remote::{RemoteState, staging_dir};
pub use state::{
    CloseResult, CodeRunAvailability, CodeRunState, Focus, FormatPreview, GitBlameView,
    GitDiffView, Notification, NotificationLevel, Overlay, Pane, QuickOpenEntry, SearchState,
    SearchStatus, SidebarView, Status, TabId, UpdateState, UpdateStatus, ViewerDocument,
};
pub use storage::{Recent, Session, Storage, StorageError};
pub use tab::{ClosedTab, Tab};
pub use tavryne_copilot::Status as CopilotStatus;
pub use update::CURRENT_VERSION;
pub use walkthrough::{WalkthroughAction, WalkthroughId, WalkthroughState, WalkthroughStep};
pub use workspace::{QUICK_OPEN_LIMIT, Workspace};
pub use worktrees::{WorktreeState, slug as worktree_slug};
