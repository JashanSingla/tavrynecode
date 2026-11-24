use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crossbeam_channel::{Receiver, Sender, unbounded};

use tavryne_agent::worktree::{Account, signed_in};
use tavryne_coderun::CodeRunInstall;
use tavryne_config::CodeRunSettings;
use tavryne_copilot::Copilot;
use tavryne_filesystem::{
    GitAction, GitBlameLine, GitBranch, GitCommit, GitDiff, GitStatuses, SearchMatch,
    SearchOptions, SearchResults, replace_in_file, search_workspace,
};
use tavryne_formatter::{FormatEngine, FormatOptions, FormatOutput};

use crate::github::{GithubRun, GithubWorkflow};
use crate::state::TabId;
use crate::update::{InstallOutcome, PackageKind, ReleaseInfo};

/// A side effect the UI must perform because the core cannot touch the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppRequest {
    OpenFileDialog,
    OpenFolderDialog,
    OpenWorkspaceInNewWindow {
        path: PathBuf,
    },
    SaveAsDialog {
        tab: TabId,
    },
    CopyToClipboard(String),
    PasteFromClipboard,
    ConfirmClose {
        tab: TabId,
        title: String,
    },
    ConfirmExit,
    RunWithArgs {
        source: PathBuf,
    },
    OpenUrl(String),
    CloneRepository,
    /// Start a new copy of the application after an in-app update.
    Restart {
        program: PathBuf,
        args: Vec<String>,
    },
    Quit,
}

/// Work finished on a background thread.
///
/// The application core is the only consumer. Results carry a generation or
/// revision so stale work can never overwrite newer text.
#[derive(Debug, Clone)]
pub enum BackgroundEvent {
    SearchCompleted {
        generation: u64,
        results: SearchResults,
    },
    SearchFailed {
        generation: u64,
        message: String,
    },
    ReplaceCompleted {
        replaced: usize,
        files: usize,
        paths: Vec<PathBuf>,
    },
    ReplaceFailed {
        message: String,
        replaced: usize,
        files: usize,
        paths: Vec<PathBuf>,
    },
    FormatCompleted {
        tab: TabId,
        revision: u64,
        preview: bool,
        output: FormatOutput,
    },
    FormatFailed {
        tab: TabId,
        message: String,
    },
    CodeRunDiscovered {
        install: Option<CodeRunInstall>,
        version: Option<String>,
        error: Option<String>,
    },
    CodeRunInstalled {
        success: bool,
        message: String,
    },
    GitStatusReady {
        root: PathBuf,
        statuses: GitStatuses,
        error: Option<String>,
    },
    GitOperationFinished {
        action: GitAction,
        success: bool,
        message: String,
    },
    GitBranchesReady {
        root: PathBuf,
        branches: Vec<GitBranch>,
        error: Option<String>,
    },
    GitHistoryReady {
        root: PathBuf,
        generation: u64,
        commits: Vec<GitCommit>,
        error: Option<String>,
    },
    GitIncomingReady {
        root: PathBuf,
        generation: u64,
        commits: Vec<GitCommit>,
        error: Option<String>,
    },
    GithubActionsReady {
        root: PathBuf,
        generation: u64,
        workflows: Vec<GithubWorkflow>,
        runs: Vec<GithubRun>,
        error: Option<String>,
    },
    GithubPullRequestReady {
        create: bool,
        url: Option<String>,
        error: Option<String>,
    },
    GithubWorkflowStarted {
        id: String,
        branch: String,
        error: Option<String>,
    },
    GitBlameReady {
        root: PathBuf,
        path: PathBuf,
        lines: Vec<GitBlameLine>,
        error: Option<String>,
    },
    GitDiffReady {
        root: PathBuf,
        path: PathBuf,
        staged: bool,
        diff: Option<GitDiff>,
        error: Option<String>,
    },
    RecentPathsChecked {
        generation: u64,
        entries: Vec<(PathBuf, bool)>,
    },
    CloneFinished {
        url: String,
        target: PathBuf,
        success: bool,
        message: String,
    },
    UpdateCheckFinished {
        result: Result<ReleaseInfo, String>,
    },
    UpdateDownloadProgress {
        downloaded: u64,
        total: u64,
    },
    UpdateInstalling,
    UpdateInstallFinished {
        result: Result<InstallOutcome, String>,
    },
    CopilotStartFinished {
        result: Result<(), String>,
    },
    CopilotCompletion {
        generation: u64,
        tab: TabId,
        revision: u64,
        offset: usize,
        text: Option<String>,
    },
    CopilotSignInFinished {
        result: Result<String, String>,
    },
    CopilotSignedOut,
    CopilotInstallFinished {
        result: Result<String, String>,
    },
    AgentAccountSignedIn {
        account: Account,
    },
    AgentAccountTimedOut {
        name: String,
    },
}

/// Background workers and their result channel.
///
/// Workers never touch application state. They send a [`BackgroundEvent`] and
/// finish; the UI thread drains the channel once per frame. A slow workspace
/// search, formatter process or CodeRun probe therefore cannot block typing.
pub struct BackgroundTasks {
    sender: Sender<BackgroundEvent>,
    receiver: Receiver<BackgroundEvent>,
    active: Arc<AtomicUsize>,
}

impl Default for BackgroundTasks {
    fn default() -> Self {
        Self::new()
    }
}

impl BackgroundTasks {
    pub fn new() -> Self {
        let (sender, receiver) = unbounded();
        Self {
            sender,
            receiver,
            active: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn spawn(&self, task: impl FnOnce(Sender<BackgroundEvent>) + Send + 'static) {
        let sender = self.sender.clone();
        let active = Arc::clone(&self.active);
        active.fetch_add(1, Ordering::SeqCst);
        thread::spawn(move || {
            let _guard = ActiveGuard(active);
            task(sender);
        });
    }

    /// Search a workspace on a worker thread.
    pub fn search(&self, root: PathBuf, options: SearchOptions, generation: u64) {
        self.spawn(move |sender| {
            let event = match search_workspace(&root, &options) {
                Ok(results) => BackgroundEvent::SearchCompleted {
                    generation,
                    results,
                },
                Err(error) => BackgroundEvent::SearchFailed {
                    generation,
                    message: error.to_string(),
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Check recent workspace directories without blocking the UI thread.
    pub fn check_recent_paths(&self, paths: Vec<PathBuf>, generation: u64) {
        self.spawn(move |sender| {
            let entries = paths
                .into_iter()
                .map(|path| {
                    let exists = path.is_dir();
                    (path, exists)
                })
                .collect();
            let _ = sender.send(BackgroundEvent::RecentPathsChecked {
                generation,
                entries,
            });
        });
    }

    /// Replace every match in a set of files on a worker thread.
    pub fn replace(&self, matches: Vec<SearchMatch>, replacement: String, preserve_case: bool) {
        self.spawn(move |sender| {
            let mut grouped: BTreeMap<PathBuf, Vec<SearchMatch>> = BTreeMap::new();
            for found in matches {
                grouped.entry(found.path.clone()).or_default().push(found);
            }

            let mut replaced = 0usize;
            let mut files = 0usize;
            let mut failure = None;
            let mut paths = Vec::new();
            for (path, found) in grouped {
                paths.push(path.clone());
                match replace_in_file(&path, &found, &replacement, preserve_case) {
                    Ok(count) => {
                        replaced += count;
                        if count > 0 {
                            files += 1;
                        }
                    }
                    Err(error) => {
                        failure = Some(error.to_string());
                        break;
                    }
                }
            }

            let event = match failure {
                Some(message) => BackgroundEvent::ReplaceFailed {
                    message,
                    replaced,
                    files,
                    paths,
                },
                None => BackgroundEvent::ReplaceCompleted {
                    replaced,
                    files,
                    paths,
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Format a document or range on a worker thread.
    ///
    /// `external` decides whether optional adapters such as `rustfmt` are
    /// registered. Registering them is cheap; the executable is only launched
    /// when a matching document is formatted.
    #[allow(clippy::too_many_arguments)]
    pub fn format(
        &self,
        tab: TabId,
        revision: u64,
        language: String,
        source: String,
        options: FormatOptions,
        range: Option<(usize, usize)>,
        external: bool,
        preview: bool,
    ) {
        self.spawn(move |sender| {
            let engine = if external {
                FormatEngine::with_default_adapters()
            } else {
                FormatEngine::new()
            };
            let result = match range {
                Some((start, end)) => engine.format_range(&language, &source, start, end, &options),
                None => engine.format(&language, &source, &options),
            };
            let event = match result {
                Ok(output) => BackgroundEvent::FormatCompleted {
                    tab,
                    revision,
                    preview,
                    output,
                },
                Err(error) => BackgroundEvent::FormatFailed {
                    tab,
                    message: error.to_string(),
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Locate CodeRun and probe its version without blocking startup.
    pub fn discover_coderun(&self, settings: CodeRunSettings) {
        self.spawn(move |sender| {
            let event = match settings.install() {
                Ok(install) => {
                    let version = install.version().ok();
                    BackgroundEvent::CodeRunDiscovered {
                        install: Some(install),
                        version,
                        error: None,
                    }
                }
                Err(error) => BackgroundEvent::CodeRunDiscovered {
                    install: None,
                    version: None,
                    error: Some(error.to_string()),
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Download and install CodeRun with the bundled installer.
    pub fn install_coderun(&self, script: PathBuf) {
        self.spawn(move |sender| {
            let event = match crate::coderun_install::install(
                &script,
                crate::coderun_install::InstallMode::User,
            ) {
                Ok(outcome) => BackgroundEvent::CodeRunInstalled {
                    success: true,
                    message: outcome.summary(),
                },
                Err(error) => BackgroundEvent::CodeRunInstalled {
                    success: false,
                    message: error.to_string(),
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Fetch the latest Tavryne Code release without blocking the UI.
    pub fn check_for_updates(&self) {
        self.spawn(move |sender| {
            let result = crate::update::fetch_latest_release().map_err(|error| error.to_string());
            let _ = sender.send(BackgroundEvent::UpdateCheckFinished { result });
        });
    }

    /// Download, verify and install a release on a worker thread.
    pub fn install_update(&self, release: ReleaseInfo, package: PackageKind, directory: PathBuf) {
        self.spawn(move |sender| {
            let prepared = match crate::update::download_release(
                &release,
                package,
                &directory,
                |downloaded, total| {
                    let _ =
                        sender.send(BackgroundEvent::UpdateDownloadProgress { downloaded, total });
                },
            ) {
                Ok(prepared) => prepared,
                Err(error) => {
                    let _ = sender.send(BackgroundEvent::UpdateInstallFinished {
                        result: Err(error.to_string()),
                    });
                    return;
                }
            };
            let _ = sender.send(BackgroundEvent::UpdateInstalling);
            let result = crate::update::install(&prepared).map_err(|error| error.to_string());
            let _ = sender.send(BackgroundEvent::UpdateInstallFinished { result });
        });
    }

    /// Start the Copilot language server without blocking the UI.
    pub fn copilot_start(&self, client: Copilot, folder: Option<PathBuf>) {
        self.spawn(move |sender| {
            let result = client.ensure_started(folder);
            if result.is_ok() {
                client.check_status();
            }
            let _ = sender.send(BackgroundEvent::CopilotStartFinished { result });
        });
    }

    /// Ask Copilot for an inline completion on a worker thread.
    #[allow(clippy::too_many_arguments)]
    pub fn copilot_complete(
        &self,
        client: Copilot,
        generation: u64,
        tab: TabId,
        revision: u64,
        path: PathBuf,
        language: String,
        text: String,
        offset: usize,
        tab_size: usize,
    ) {
        self.spawn(move |sender| {
            let text = client.complete(&path, &language, &text, offset, tab_size, 0);
            let _ = sender.send(BackgroundEvent::CopilotCompletion {
                generation,
                tab,
                revision,
                offset,
                text,
            });
        });
    }

    /// Run the Copilot sign-in flow, which waits for the browser.
    pub fn copilot_sign_in(&self, client: Copilot) {
        self.spawn(move |sender| {
            let result = client.sign_in();
            client.check_status();
            let _ = sender.send(BackgroundEvent::CopilotSignInFinished { result });
        });
    }

    pub fn copilot_sign_out(&self, client: Copilot) {
        self.spawn(move |sender| {
            client.sign_out();
            let _ = sender.send(BackgroundEvent::CopilotSignedOut);
        });
    }

    /// Install the Copilot language server globally with npm.
    pub fn copilot_install(&self) {
        self.spawn(move |sender| {
            let result = tavryne_copilot::install_server();
            let _ = sender.send(BackgroundEvent::CopilotInstallFinished { result });
        });
    }

    /// Poll a new account's credentials until the login terminal finishes.
    pub fn agent_account_wait(&self, account: Account) {
        self.spawn(move |sender| {
            for _ in 0..450 {
                thread::sleep(std::time::Duration::from_secs(2));
                if signed_in(&account) {
                    let _ = sender.send(BackgroundEvent::AgentAccountSignedIn {
                        account: account.clone(),
                    });
                    return;
                }
            }
            let _ = sender.send(BackgroundEvent::AgentAccountTimedOut {
                name: account.name.clone(),
            });
        });
    }

    /// Read git porcelain status for a workspace without blocking the UI.
    ///
    /// A missing `git` or a folder that is not a repository is reported as a
    /// normal event with an empty status map; callers log it at debug level.
    pub fn git_status(&self, root: PathBuf) {
        self.spawn(move |sender| {
            let event = match tavryne_filesystem::git_status(&root) {
                Ok(statuses) => BackgroundEvent::GitStatusReady {
                    root,
                    statuses,
                    error: None,
                },
                Err(error) => BackgroundEvent::GitStatusReady {
                    root,
                    statuses: GitStatuses::default(),
                    error: Some(error.to_string()),
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Run a state-changing Git command on a worker thread.
    pub fn git_action(&self, root: PathBuf, action: GitAction) {
        self.spawn(move |sender| {
            let (success, message) = match action.run(&root) {
                Ok(message) => (true, message),
                Err(error) => (false, error.to_string()),
            };
            let _ = sender.send(BackgroundEvent::GitOperationFinished {
                action,
                success,
                message,
            });
        });
    }

    /// List local branches without blocking the UI.
    pub fn git_branches(&self, root: PathBuf) {
        self.spawn(move |sender| {
            let event = match tavryne_filesystem::git_branches(&root) {
                Ok(branches) => BackgroundEvent::GitBranchesReady {
                    root,
                    branches,
                    error: None,
                },
                Err(error) => BackgroundEvent::GitBranchesReady {
                    root,
                    branches: Vec::new(),
                    error: Some(error.to_string()),
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Create or locate a pull request without blocking the editor.
    pub fn github_pull_request(&self, root: PathBuf, token: Option<String>, create: bool) {
        self.spawn(move |sender| {
            let result = crate::github::pull_request(&root, token.as_deref(), create);
            let event = match result {
                Ok(url) => BackgroundEvent::GithubPullRequestReady {
                    create,
                    url,
                    error: None,
                },
                Err(error) => BackgroundEvent::GithubPullRequestReady {
                    create,
                    url: None,
                    error: Some(error),
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Start a GitHub workflow without blocking the editor.
    pub fn github_run_workflow(
        &self,
        root: PathBuf,
        token: Option<String>,
        id: String,
        branch: String,
    ) {
        self.spawn(move |sender| {
            let error = crate::github::start_workflow(&root, token.as_deref(), &id, &branch).err();
            let _ = sender.send(BackgroundEvent::GithubWorkflowStarted { id, branch, error });
        });
    }

    /// Read GitHub workflows and recent runs.
    pub fn github_actions(&self, root: PathBuf, generation: u64) {
        self.spawn(move |sender| {
            let event = match crate::github::load_actions(&root) {
                Ok((workflows, runs)) => BackgroundEvent::GithubActionsReady {
                    root,
                    generation,
                    workflows,
                    runs,
                    error: None,
                },
                Err(error) => BackgroundEvent::GithubActionsReady {
                    root,
                    generation,
                    workflows: Vec::new(),
                    runs: Vec::new(),
                    error: Some(error),
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Read commits that exist upstream but not locally.
    pub fn git_incoming(&self, root: PathBuf, generation: u64) {
        self.spawn(move |sender| {
            let event = match tavryne_filesystem::git_incoming(&root, 100) {
                Ok(commits) => BackgroundEvent::GitIncomingReady {
                    root,
                    generation,
                    commits,
                    error: None,
                },
                Err(error) => BackgroundEvent::GitIncomingReady {
                    root,
                    generation,
                    commits: Vec::new(),
                    error: Some(error.to_string()),
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Read recent commit history.
    pub fn git_history(&self, root: PathBuf, all_branches: bool, generation: u64) {
        self.spawn(move |sender| {
            let event = match tavryne_filesystem::git_history(&root, 100, all_branches) {
                Ok(commits) => BackgroundEvent::GitHistoryReady {
                    root,
                    generation,
                    commits,
                    error: None,
                },
                Err(error) => BackgroundEvent::GitHistoryReady {
                    root,
                    generation,
                    commits: Vec::new(),
                    error: Some(error.to_string()),
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Annotate one file with blame information.
    pub fn git_blame(&self, root: PathBuf, path: PathBuf) {
        self.spawn(move |sender| {
            let event = match tavryne_filesystem::git_blame(&root, &path) {
                Ok(lines) => BackgroundEvent::GitBlameReady {
                    root,
                    path,
                    lines,
                    error: None,
                },
                Err(error) => BackgroundEvent::GitBlameReady {
                    root,
                    path,
                    lines: Vec::new(),
                    error: Some(error.to_string()),
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Read both sides of a file diff for the side-by-side editor.
    pub fn git_diff(&self, root: PathBuf, path: PathBuf, staged: bool) {
        self.spawn(move |sender| {
            let event = match tavryne_filesystem::git_diff(&root, &path, staged) {
                Ok(diff) => BackgroundEvent::GitDiffReady {
                    root,
                    path,
                    staged,
                    diff: Some(diff),
                    error: None,
                },
                Err(error) => BackgroundEvent::GitDiffReady {
                    root,
                    path,
                    staged,
                    diff: None,
                    error: Some(error.to_string()),
                },
            };
            let _ = sender.send(event);
        });
    }

    /// Clone a repository on a worker thread.
    ///
    /// The target directory is chosen by the caller and never overwritten.
    /// Credential prompts are disabled so a GUI clone fails with a useful
    /// message instead of waiting for input that can never arrive.
    pub fn clone_repository(&self, url: String, target: PathBuf) {
        self.spawn(move |sender| {
            let (success, message) = match tavryne_filesystem::clone_repository(&url, &target) {
                Ok(()) => (true, String::new()),
                Err(error) => (false, error.to_string()),
            };
            let _ = sender.send(BackgroundEvent::CloneFinished {
                url,
                target,
                success,
                message,
            });
        });
    }

    /// Non-blocking receive of one finished task.
    pub fn try_recv(&self) -> Option<BackgroundEvent> {
        self.receiver.try_recv().ok()
    }

    /// Number of results waiting to be drained. Used by tests and diagnostics.
    pub fn pending(&self) -> usize {
        self.receiver.len()
    }

    /// Whether a worker is still running.
    pub fn is_busy(&self) -> bool {
        self.active.load(Ordering::SeqCst) > 0
    }
}

/// Decrements the active-worker count even if a worker panics.
struct ActiveGuard(Arc<AtomicUsize>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{Duration, Instant};

    use super::*;

    fn wait_for(tasks: &BackgroundTasks) -> BackgroundEvent {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(event) = tasks.try_recv() {
                return event;
            }
            assert!(Instant::now() < deadline, "background task timed out");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn background_search_reports_results() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("main.rs"), "fn main() {}\n").unwrap();
        let tasks = BackgroundTasks::new();
        tasks.search(
            directory.path().to_path_buf(),
            SearchOptions::new("main"),
            7,
        );
        match wait_for(&tasks) {
            BackgroundEvent::SearchCompleted {
                generation,
                results,
            } => {
                assert_eq!(generation, 7);
                assert_eq!(results.len(), 1);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn background_replace_writes_files() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("notes.txt");
        fs::write(&path, "one two one\n").unwrap();
        let results = search_workspace(directory.path(), &SearchOptions::new("one")).unwrap();
        let tasks = BackgroundTasks::new();
        tasks.replace(results.matches, "three".to_string(), false);
        match wait_for(&tasks) {
            BackgroundEvent::ReplaceCompleted {
                replaced,
                files,
                paths,
            } => {
                assert_eq!(replaced, 2);
                assert_eq!(files, 1);
                assert_eq!(paths, vec![fs::canonicalize(&path).unwrap()]);
            }
            other => panic!("unexpected event: {other:?}"),
        }
        assert_eq!(fs::read_to_string(path).unwrap(), "three two three\n");
    }

    #[test]
    fn background_format_produces_an_edit() {
        let tasks = BackgroundTasks::new();
        tasks.format(
            TabId::new(1),
            0,
            "json".to_string(),
            "{\"a\":1}".to_string(),
            FormatOptions::default(),
            None,
            false,
            false,
        );
        match wait_for(&tasks) {
            BackgroundEvent::FormatCompleted {
                tab,
                preview,
                output,
                ..
            } => {
                assert_eq!(tab, TabId::new(1));
                assert!(!preview);
                assert!(output.edit.is_some());
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn background_coderun_failure_is_reported() {
        let tasks = BackgroundTasks::new();
        let settings = CodeRunSettings {
            auto_detect: false,
            executable: "/definitely/missing/coderun".to_string(),
            ..CodeRunSettings::default()
        };
        tasks.discover_coderun(settings);
        match wait_for(&tasks) {
            BackgroundEvent::CodeRunDiscovered { install, error, .. } => {
                assert!(install.is_none());
                assert!(error.is_some());
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }
}
