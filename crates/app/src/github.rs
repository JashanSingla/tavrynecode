//! GitHub account storage and sign-in.
//!
//! A personal access token is verified against `/user`, stored under the
//! config directory and handed to Git through environment variables. The CLI
//! path reuses an existing `gh auth login` token instead of asking for one.

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// One signed-in GitHub account.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct GithubAccount {
    pub login: String,
    pub name: String,
    /// `token` or `gh`.
    pub source: String,
    #[serde(default)]
    pub token: String,
}

/// One workflow definition reported by `gh workflow list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubWorkflow {
    pub id: String,
    pub name: String,
    pub state: String,
}

/// One workflow run reported by `gh run list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRun {
    pub title: String,
    pub workflow: String,
    pub status: String,
    pub conclusion: String,
    pub branch: String,
    pub url: String,
}

impl GithubRun {
    /// Whether the run ended badly.
    pub fn failed(&self) -> bool {
        matches!(
            self.conclusion.as_str(),
            "failure" | "cancelled" | "timed_out" | "action_required"
        )
    }

    /// Whether the run is still going.
    pub fn active(&self) -> bool {
        matches!(
            self.status.as_str(),
            "queued" | "in_progress" | "requested" | "waiting" | "pending"
        )
    }
}

/// Account state rendered by the GitHub modal.
#[derive(Default)]
pub struct GithubState {
    pub account: Option<GithubAccount>,
    pub token_input: String,
    pub busy: bool,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub workflows: Vec<GithubWorkflow>,
    pub runs: Vec<GithubRun>,
    pub actions_busy: bool,
    pub actions_error: Option<String>,
    pub actions_loaded: bool,
    /// Invalidates results from an older refresh.
    pub actions_generation: u64,
    /// Repository the running refresh belongs to.
    pub actions_root: Option<std::path::PathBuf>,
    /// A pull-request command is running on a worker.
    pub pr_busy: bool,
    loaded: bool,
}

/// `.../tavryne/github.json`.
pub fn account_path() -> PathBuf {
    tavryne_agent::settings::config_dir().join("github.json")
}

pub fn load() -> Option<GithubAccount> {
    let text = std::fs::read_to_string(account_path()).ok()?;
    serde_json::from_str::<GithubAccount>(&text)
        .ok()
        .filter(|account| !account.token.trim().is_empty())
}

fn save(account: &GithubAccount) -> io::Result<()> {
    let path = account_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(account).map_err(io::Error::other)?;
    let partial = path.with_extension("json.tmp");
    std::fs::write(&partial, text)?;
    std::fs::rename(partial, path)
}

/// Whether the GitHub CLI is on PATH.
pub fn gh_on_path() -> bool {
    let exe = if cfg!(windows) { "gh.exe" } else { "gh" };
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|directory| directory.join(exe).is_file())
    })
}

fn verify(token: &str) -> Result<(String, String), String> {
    let token = token.trim();
    if token.is_empty() || token.contains(char::is_whitespace) {
        return Err("That does not look like a token.".to_string());
    }
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(15))
        .build();
    let response = agent
        .get("https://api.github.com/user")
        .set("Authorization", &format!("Bearer {token}"))
        .set("User-Agent", "Tavryne-Code")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| format!("Could not reach GitHub: {error}"))?;
    let text = response
        .into_string()
        .map_err(|error| format!("GitHub sent an unexpected answer: {error}"))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("GitHub sent an unexpected answer: {error}"))?;
    match value.get("login").and_then(|login| login.as_str()) {
        Some(login) => Ok((
            login.to_string(),
            value
                .get("name")
                .and_then(|name| name.as_str())
                .unwrap_or("")
                .to_string(),
        )),
        None => Err(value
            .get("message")
            .and_then(|message| message.as_str())
            .unwrap_or("The token was rejected.")
            .to_string()),
    }
}

impl crate::Application {
    /// Load the saved account once and pass its token to Git.
    pub fn init_github(&mut self) {
        if self.github.loaded {
            return;
        }
        self.github.loaded = true;
        self.github.account = load();
        self.github_apply();
    }

    pub fn github(&self) -> &GithubState {
        &self.github
    }

    fn github_apply(&self) {
        let credentials = self
            .github
            .account
            .as_ref()
            .map(|account| {
                vec![
                    ("GH_TOKEN".to_string(), account.token.clone()),
                    ("GITHUB_TOKEN".to_string(), account.token.clone()),
                ]
            })
            .unwrap_or_default();
        tavryne_filesystem::git_set_credentials(credentials);
    }

    /// Verify and store a personal access token.
    pub fn github_login_token(&mut self, token: &str) {
        self.github.error = None;
        self.github.notice = None;
        match verify(token) {
            Ok((login, name)) => {
                let account = GithubAccount {
                    login,
                    name,
                    source: "token".to_string(),
                    token: token.trim().to_string(),
                };
                if let Err(error) = save(&account) {
                    self.github.error = Some(format!("Could not save the account: {error}"));
                    return;
                }
                self.github.notice = Some(format!("Signed in as {}", account.login));
                self.github.account = Some(account);
                self.github.token_input.clear();
                self.github_apply();
            }
            Err(error) => self.github.error = Some(error),
        }
    }

    /// Reuse the token from `gh auth login`.
    pub fn github_login_cli(&mut self) {
        self.github.error = None;
        self.github.notice = None;
        if !gh_on_path() {
            self.github.error = Some(
                "The GitHub CLI (gh) was not found. Install it, run `gh auth login`, then try again."
                    .to_string(),
            );
            return;
        }
        let output = std::process::Command::new("gh")
            .args(["auth", "token"])
            .output();
        let token = match output {
            Ok(output) if output.status.success() => {
                String::from_utf8_lossy(&output.stdout).trim().to_string()
            }
            Ok(output) => {
                self.github.error = Some(format!(
                    "gh is not signed in: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
                return;
            }
            Err(error) => {
                self.github.error = Some(format!("Could not run gh: {error}"));
                return;
            }
        };
        match verify(&token) {
            Ok((login, name)) => {
                let account = GithubAccount {
                    login,
                    name,
                    source: "gh".to_string(),
                    token,
                };
                if let Err(error) = save(&account) {
                    self.github.error = Some(format!("Could not save the account: {error}"));
                    return;
                }
                self.github.notice = Some(format!("Signed in as {}", account.login));
                self.github.account = Some(account);
                self.github_apply();
            }
            Err(error) => self.github.error = Some(error),
        }
    }

    /// Forget the token on disk and in memory.
    pub fn github_logout(&mut self) {
        let path = account_path();
        if path.exists() {
            if let Err(error) = std::fs::remove_file(&path) {
                self.github.error = Some(format!("Could not remove the account: {error}"));
                return;
            }
        }
        self.github.account = None;
        self.github.notice = Some("Signed out of GitHub".to_string());
        self.github.error = None;
        self.github_apply();
    }

    /// Refresh workflows and recent runs on a worker thread.
    pub fn github_refresh_actions(&mut self) {
        self.github.actions_error = None;
        if !gh_on_path() {
            self.github.actions_error =
                Some("GitHub Actions needs the GitHub CLI (gh).".to_string());
            return;
        }
        let Some(root) = self
            .workspace()
            .map(|workspace| workspace.root().to_path_buf())
        else {
            self.github.actions_error = Some("Open a repository first.".to_string());
            return;
        };
        self.github.actions_generation = self.github.actions_generation.wrapping_add(1);
        self.github.actions_busy = true;
        self.github.actions_root = Some(root.clone());
        self.tasks
            .github_actions(root, self.github.actions_generation);
    }

    /// Ask `gh workflow run` to start a workflow on the current branch.
    pub fn github_run_workflow(&mut self, id: &str) {
        self.github.actions_error = None;
        self.github.notice = None;
        if !gh_on_path() {
            self.github.actions_error =
                Some("GitHub Actions needs the GitHub CLI (gh).".to_string());
            return;
        }
        let Some(root) = self
            .workspace()
            .map(|workspace| workspace.root().to_path_buf())
        else {
            self.github.actions_error = Some("Open a repository first.".to_string());
            return;
        };
        let branch = self
            .git_statuses()
            .branch
            .clone()
            .unwrap_or_else(|| "HEAD".to_string());
        let token = self
            .github
            .account
            .as_ref()
            .map(|account| account.token.clone());
        self.github.actions_error = None;
        self.tasks
            .github_run_workflow(root, token, id.to_string(), branch);
    }

    /// Hand a run URL to the desktop.
    pub fn github_open_run(&mut self, url: String) {
        if !url.is_empty() {
            self.push_request(crate::AppRequest::OpenUrl(url));
        }
    }

    /// Ask `gh` to open or create a pull request.
    pub fn github_pull_request(&mut self, create: bool) {
        self.github.error = None;
        self.github.notice = None;
        if !gh_on_path() {
            self.github.error = Some(
                "Pull requests need the GitHub CLI (gh). Install it, sign in, then try again."
                    .to_string(),
            );
            return;
        }
        let Some(root) = self
            .workspace()
            .map(|workspace| workspace.root().to_path_buf())
        else {
            self.github.error = Some("Open a repository first.".to_string());
            return;
        };
        let token = self
            .github
            .account
            .as_ref()
            .map(|account| account.token.clone());
        self.github.pr_busy = true;
        self.tasks.github_pull_request(root, token, create);
    }
}

/// Parse `gh run list --json` output.
pub fn parse_runs(text: &str) -> Result<Vec<GithubRun>, String> {
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|error| format!("GitHub sent an unexpected answer: {error}"))?;
    let array = value
        .as_array()
        .ok_or_else(|| "GitHub sent an unexpected answer".to_string())?;
    let field = |entry: &serde_json::Value, key: &str| {
        entry
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let mut runs = Vec::with_capacity(array.len());
    for entry in array {
        runs.push(GithubRun {
            title: {
                let title = field(entry, "displayTitle");
                if title.is_empty() {
                    field(entry, "name")
                } else {
                    title
                }
            },
            workflow: field(entry, "workflowName"),
            status: field(entry, "status"),
            conclusion: field(entry, "conclusion"),
            branch: field(entry, "headBranch"),
            url: field(entry, "url"),
        });
    }
    Ok(runs)
}

/// Parse `gh workflow list --json id,name,state` output.
pub fn parse_workflows(text: &str) -> Result<Vec<GithubWorkflow>, String> {
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|error| format!("GitHub sent an unexpected answer: {error}"))?;
    let array = value
        .as_array()
        .ok_or_else(|| "GitHub sent an unexpected answer".to_string())?;
    let mut workflows = Vec::with_capacity(array.len());
    for entry in array {
        push_workflow(&mut workflows, entry);
    }
    Ok(workflows)
}

fn push_workflow(workflows: &mut Vec<GithubWorkflow>, entry: &serde_json::Value) {
    let text = |key: &str| {
        entry
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let id = text("id");
    if id.is_empty() {
        return;
    }
    workflows.push(GithubWorkflow {
        id,
        name: text("name"),
        state: text("state"),
    });
}

/// Create or locate a pull request with `gh`.
pub fn pull_request(
    root: &std::path::Path,
    token: Option<&str>,
    create: bool,
) -> Result<Option<String>, String> {
    let mut command = std::process::Command::new("gh");
    command.current_dir(root);
    if create {
        command.args(["pr", "create", "--fill"]);
    } else {
        command.args(["pr", "view", "--json", "url", "-q", ".url"]);
    }
    if let Some(token) = token {
        command.env("GH_TOKEN", token).env("GITHUB_TOKEN", token);
    }
    let output = command
        .output()
        .map_err(|error| format!("Could not run gh: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "gh failed without a message.".to_string()
        } else {
            stderr
        });
    }
    let text = String::from_utf8_lossy(&output.stdout);
    if let Some(url) = find_url(&text) {
        return Ok(Some(url));
    }
    if !create {
        let url = text.trim();
        if url.starts_with("https://github.com/") {
            return Ok(Some(url.to_string()));
        }
    }
    Ok(None)
}

/// Start a workflow on a branch with `gh`.
pub fn start_workflow(
    root: &std::path::Path,
    token: Option<&str>,
    id: &str,
    branch: &str,
) -> Result<(), String> {
    let mut command = std::process::Command::new("gh");
    command
        .current_dir(root)
        .args(["workflow", "run", id, "--ref", branch]);
    if let Some(token) = token {
        command.env("GH_TOKEN", token).env("GITHUB_TOKEN", token);
    }
    let output = command
        .output()
        .map_err(|error| format!("Could not run gh: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(if stderr.is_empty() {
        "gh failed without a message.".to_string()
    } else {
        stderr
    })
}

/// Run the two `gh` queries behind the Actions section.
pub fn load_actions(
    root: &std::path::Path,
) -> Result<(Vec<GithubWorkflow>, Vec<GithubRun>), String> {
    let credentials = crate::github::load();
    let mut workflow = std::process::Command::new("gh");
    workflow
        .current_dir(root)
        .args(["workflow", "list", "--json", "id,name,state"]);
    let mut run = std::process::Command::new("gh");
    run.current_dir(root).args([
        "run",
        "list",
        "-L",
        "8",
        "--json",
        "displayTitle,workflowName,status,conclusion,headBranch,url",
    ]);
    if let Some(account) = &credentials {
        for command in [&mut workflow, &mut run] {
            command
                .env("GH_TOKEN", &account.token)
                .env("GITHUB_TOKEN", &account.token);
        }
    }
    let workflow_output = workflow.output().map_err(|error| error.to_string())?;
    if !workflow_output.status.success() {
        return Err(String::from_utf8_lossy(&workflow_output.stderr)
            .trim()
            .to_string());
    }
    let run_output = run.output().map_err(|error| error.to_string())?;
    if !run_output.status.success() {
        return Err(String::from_utf8_lossy(&run_output.stderr)
            .trim()
            .to_string());
    }
    Ok((
        parse_workflows(&String::from_utf8_lossy(&workflow_output.stdout))?,
        parse_runs(&String::from_utf8_lossy(&run_output.stdout))?,
    ))
}

/// Find the first GitHub pull-request URL in command output.
pub fn find_url(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|word| word.trim_matches(|ch: char| ch == '"' || ch == ',' || ch == '\''))
        .find(|word| word.starts_with("https://github.com/") && word.contains("/pull/"))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::{find_url, parse_runs, parse_workflows};

    #[test]
    fn parses_actions_output() {
        let runs = parse_runs(r#"[
            {"displayTitle":"Deploy docs","workflowName":"Deploy","status":"completed",
             "conclusion":"success","headBranch":"main","url":"https://github.com/o/r/actions/runs/1"},
            {"displayTitle":"","name":"Nightly","workflowName":"Nightly","status":"in_progress",
             "conclusion":"","headBranch":"dev","url":""}
        ]"#)
        .unwrap();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].title, "Deploy docs");
        assert!(!runs[0].failed() && !runs[0].active());
        assert_eq!(runs[1].title, "Nightly");
        assert!(runs[1].active());
        let workflows =
            parse_workflows(r#"[{"id":"42","name":"Deploy","state":"active"}]"#).unwrap();
        assert_eq!(workflows[0].id, "42");
        assert_eq!(workflows[0].state, "active");
        assert!(parse_runs("{}").is_err());
    }

    #[test]
    fn finds_pull_request_urls() {
        assert_eq!(
            find_url("Creating pull request\nhttps://github.com/o/r/pull/7\n").as_deref(),
            Some("https://github.com/o/r/pull/7")
        );
        assert_eq!(find_url("https://github.com/o/r/issues/2"), None);
    }
}
