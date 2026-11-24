//! GitHub Copilot inline completions.
//!
//! Copilot ships a language server that speaks the Language Server Protocol
//! over stdio. This crate owns that child process and turns the protocol into
//! the two things an editor needs: a status for the settings page and ghost
//! text for the caret. It is deliberately independent of egui so completion
//! requests can run on a worker thread.
//!
//! The server is optional. When it is missing, every entry point becomes a
//! cheap no-op and [`Status::NotInstalled`] explains how to install it.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// Shown next to a missing Copilot server.
pub const INSTALL_HINT: &str =
    "npm install -g @github/copilot-language-server (Node.js 20.8 or later)";

/// Environment variable pointing at a server binary or JavaScript entry file.
pub const SERVER_ENV: &str = "TAVRYNE_COPILOT_SERVER";

const INITIALIZE_TIMEOUT: Duration = Duration::from_secs(30);
const COMPLETION_TIMEOUT: Duration = Duration::from_secs(15);
const SIGNIN_TIMEOUT: Duration = Duration::from_secs(60);
const START_THROTTLE: Duration = Duration::from_secs(2);

/// What the Copilot server is doing, in terms the settings page can show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// The feature is switched off in settings.
    Off,
    /// The process has not answered `initialize` yet.
    Starting,
    /// The language server executable could not be found.
    NotInstalled,
    /// Signed in and ready to suggest code.
    Ready,
    /// The server runs but the user needs to sign in.
    NotSignedIn(String),
    /// A recoverable server warning.
    Warning(String),
    /// The server reports it is inactive.
    Inactive,
    /// The process failed to start or exited.
    Error(String),
}

impl Status {
    /// A short label for the settings page.
    pub fn label(&self) -> &'static str {
        match self {
            Status::Off => "Off",
            Status::Starting => "Starting…",
            Status::NotInstalled => "Not installed",
            Status::Ready => "Ready",
            Status::NotSignedIn(_) => "Not signed in",
            Status::Warning(_) => "Warning",
            Status::Inactive => "Inactive",
            Status::Error(_) => "Error",
        }
    }

    /// The explanatory sentence, when the status has one.
    pub fn detail(&self) -> Option<&str> {
        match self {
            Status::NotSignedIn(message) | Status::Warning(message) | Status::Error(message)
                if !message.is_empty() =>
            {
                Some(message)
            }
            Status::NotInstalled => Some(INSTALL_HINT),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct ServerStatus {
    kind: String,
    message: String,
}

#[derive(Clone, Debug)]
struct DocState {
    version: i64,
    text: String,
}

struct State {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    next_id: u64,
    pending: HashMap<u64, mpsc::Sender<Result<serde_json::Value, String>>>,
    docs: HashMap<String, DocState>,
    folders: Vec<PathBuf>,
    status: ServerStatus,
    notice: Option<String>,
    user_code: Option<String>,
    user: Option<String>,
    started: bool,
    not_installed: bool,
    start_error: Option<String>,
    last_attempt: Option<Instant>,
    generation: u64,
}

struct Shared {
    state: Mutex<State>,
    /// Serialises writes so two threads cannot interleave LSP frames.
    io: Mutex<()>,
    start_lock: Mutex<()>,
    enabled: AtomicBool,
}

/// A cloneable handle to the Copilot language server.
#[derive(Clone)]
pub struct Copilot {
    shared: Arc<Shared>,
}

impl Copilot {
    /// Create a client without starting the server.
    pub fn new(enabled: bool) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    child: None,
                    stdin: None,
                    next_id: 0,
                    pending: HashMap::new(),
                    docs: HashMap::new(),
                    folders: Vec::new(),
                    status: ServerStatus::default(),
                    notice: None,
                    user_code: None,
                    user: None,
                    started: false,
                    not_installed: false,
                    start_error: None,
                    last_attempt: None,
                    generation: 0,
                }),
                io: Mutex::new(()),
                start_lock: Mutex::new(()),
                enabled: AtomicBool::new(enabled),
            }),
        }
    }

    pub fn enabled(&self) -> bool {
        self.shared.enabled.load(Ordering::SeqCst)
    }

    /// Switch Copilot on or off. Turning it off stops the child process.
    pub fn set_enabled(&self, enabled: bool) {
        self.shared.enabled.store(enabled, Ordering::SeqCst);
        if !enabled {
            self.stop();
        }
    }

    pub fn status(&self) -> Status {
        if !self.enabled() {
            return Status::Off;
        }
        let state = lock(&self.shared.state);
        if state.not_installed {
            return Status::NotInstalled;
        }
        if let Some(error) = &state.start_error {
            return Status::Error(error.clone());
        }
        if !state.started {
            return Status::Starting;
        }
        match state.status.kind.as_str() {
            "Normal" => Status::Ready,
            "Error" => Status::NotSignedIn(state.status.message.clone()),
            "Warning" => Status::Warning(state.status.message.clone()),
            "Inactive" => Status::Inactive,
            _ => Status::Starting,
        }
    }

    pub fn user(&self) -> Option<String> {
        lock(&self.shared.state).user.clone()
    }

    /// The device code shown while a sign-in is waiting in the browser.
    pub fn user_code(&self) -> Option<String> {
        lock(&self.shared.state).user_code.clone()
    }

    pub fn notice(&self) -> Option<String> {
        lock(&self.shared.state).notice.clone()
    }

    /// Clear the failed-start latch so the next request tries again.
    pub fn retry(&self) {
        let mut state = lock(&self.shared.state);
        state.not_installed = false;
        state.start_error = None;
        state.last_attempt = None;
    }

    /// Ensure the language server is running for `folder`.
    pub fn ensure_started(&self, folder: Option<PathBuf>) -> Result<(), String> {
        if !self.enabled() {
            return Err("GitHub Copilot is off".to_string());
        }
        let _start = lock(&self.shared.start_lock);
        {
            let mut state = lock(&self.shared.state);
            if state.started {
                return Ok(());
            }
            if state.not_installed {
                return Err(state
                    .start_error
                    .clone()
                    .unwrap_or_else(|| format!("Copilot is not installed: {INSTALL_HINT}")));
            }
            if state
                .last_attempt
                .is_some_and(|attempt| attempt.elapsed() < START_THROTTLE)
                && state.start_error.is_some()
            {
                return Err(state
                    .start_error
                    .clone()
                    .unwrap_or_else(|| "Copilot did not start".to_string()));
            }
            state.last_attempt = Some(Instant::now());
        }

        let result = self.start_inner(folder);
        {
            let mut state = lock(&self.shared.state);
            match &result {
                Ok(()) => {
                    state.started = true;
                    state.start_error = None;
                    state.not_installed = false;
                }
                Err(error) => {
                    state.start_error = Some(error.clone());
                    state.not_installed = error.starts_with("not installed");
                    state.started = false;
                }
            }
        }
        if result.is_ok() {
            self.check_status();
        }
        result
    }

    fn start_inner(&self, folder: Option<PathBuf>) -> Result<(), String> {
        let mut command = find_server()?;
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = command.spawn().map_err(|error| {
            format!("could not start the Copilot server ({error}). {INSTALL_HINT}")
        })?;
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            return Err("the Copilot server has no stdout".to_string());
        };
        let Some(stdin) = child.stdin.take() else {
            let _ = child.kill();
            return Err("the Copilot server has no stdin".to_string());
        };
        let generation = {
            let mut state = lock(&self.shared.state);
            state.child = Some(child);
            state.stdin = Some(stdin);
            state.generation += 1;
            state.generation
        };
        spawn_reader(self.shared.clone(), stdout, generation);

        let folders: Vec<serde_json::Value> = folder
            .as_ref()
            .map(|folder| {
                vec![serde_json::json!({
                    "uri": file_uri(folder),
                    "name": folder_name(folder),
                })]
            })
            .unwrap_or_default();
        let root_uri = folder.as_ref().map(|folder| file_uri(folder));
        let params = serde_json::json!({
            "processId": std::process::id(),
            "rootUri": root_uri,
            "workspaceFolders": folders,
            "capabilities": {
                "workspace": {"workspaceFolders": true, "configuration": true},
                "textDocument": {
                    "synchronization": {"didSave": true},
                    "completion": {"completionItem": {}},
                    "inlineCompletion": {}
                },
                "window": {"showMessage": {}, "showDocument": {"support": true}}
            },
            "initializationOptions": {
                "editorInfo": {"name": "Tavryne Code", "version": env!("CARGO_PKG_VERSION")},
                "editorPluginInfo": {
                    "name": "GitHub Copilot for Tavryne Code",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        });
        if let Err(error) = self.request("initialize", Some(params), INITIALIZE_TIMEOUT) {
            self.stop();
            return Err(format!(
                "the Copilot server did not answer initialize ({error})"
            ));
        }
        self.notify("initialized", serde_json::json!({}));
        self.notify(
            "workspace/didChangeConfiguration",
            serde_json::json!({"settings": {"telemetry": {"telemetryLevel": "off"}}}),
        );
        if let Some(folder) = folder {
            let mut state = lock(&self.shared.state);
            if !state.folders.contains(&folder) {
                state.folders.push(folder);
            }
        }
        Ok(())
    }

    /// Ask the server for the current account state.
    pub fn check_status(&self) {
        let Ok(value) = self.request(
            "checkStatus",
            Some(serde_json::json!({})),
            Duration::from_secs(15),
        ) else {
            return;
        };
        let status = value.get("status").and_then(|v| v.as_str()).unwrap_or("");
        let user = value
            .get("user")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let (kind, message) = match status {
            "OK" | "MaybeOK" | "AlreadySignedIn" => ("Normal".to_string(), String::new()),
            "NotSignedIn" => ("Error".to_string(), String::new()),
            "NotAuthorized" => (
                "Error".to_string(),
                format!(
                    "{} has no Copilot plan yet. A free plan exists at github.com/features/copilot.",
                    if user.is_empty() {
                        "This account"
                    } else {
                        &user
                    }
                ),
            ),
            "" => return,
            other => ("Warning".to_string(), other.to_string()),
        };
        let mut state = lock(&self.shared.state);
        if state.status.kind.is_empty() || kind == "Normal" || status == "NotSignedIn" {
            state.status = ServerStatus { kind, message };
        }
        state.user = (!user.is_empty()).then_some(user);
    }

    fn request(
        &self,
        method: &str,
        params: Option<serde_json::Value>,
        timeout: Duration,
    ) -> Result<serde_json::Value, String> {
        let mut message = serde_json::json!({"jsonrpc": "2.0", "method": method});
        if let Some(params) = params {
            message["params"] = params;
        }
        let (id, receiver) = {
            let _io = lock(&self.shared.io);
            let (id, receiver) = {
                let mut state = lock(&self.shared.state);
                if state.stdin.is_none() {
                    return Err("the Copilot server is not running".to_string());
                }
                state.next_id += 1;
                let id = state.next_id;
                let (sender, receiver) = mpsc::channel();
                state.pending.insert(id, sender);
                (id, receiver)
            };
            message["id"] = serde_json::json!(id);
            let wrote = {
                let mut state = lock(&self.shared.state);
                match state.stdin.as_mut() {
                    Some(stdin) => write_message(stdin, &message).is_ok(),
                    None => false,
                }
            };
            if !wrote {
                lock(&self.shared.state).pending.remove(&id);
                return Err("could not write to the Copilot server".to_string());
            }
            (id, receiver)
        };
        match receiver.recv_timeout(timeout) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                lock(&self.shared.state).pending.remove(&id);
                Err(format!(
                    "the Copilot server did not answer {method} in time"
                ))
            }
            Err(_) => Err("the Copilot server exited".to_string()),
        }
    }

    fn notify(&self, method: &str, params: serde_json::Value) {
        let _io = lock(&self.shared.io);
        let mut state = lock(&self.shared.state);
        if let Some(stdin) = state.stdin.as_mut() {
            let message = serde_json::json!({"jsonrpc": "2.0", "method": method, "params": params});
            let _ = write_message(stdin, &message);
        }
    }

    /// Tell the server a document was closed, so it can forget the buffer.
    pub fn did_close(&self, path: &Path) {
        let uri = file_uri(path);
        let was_open = lock(&self.shared.state).docs.remove(&uri).is_some();
        if was_open {
            self.notify(
                "textDocument/didClose",
                serde_json::json!({"textDocument": {"uri": uri}}),
            );
        }
    }

    /// Run the interactive sign-in flow and return the device code, if any.
    pub fn sign_in(&self) -> Result<String, String> {
        self.ensure_started(None)?;
        let result = self.request("signIn", Some(serde_json::json!({})), SIGNIN_TIMEOUT)?;
        if result.get("status").and_then(|v| v.as_str()) == Some("AlreadySignedIn") {
            self.check_status();
            return Ok(String::new());
        }
        let code = result
            .get("userCode")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Copilot sign-in gave no user code".to_string())?
            .to_string();
        lock(&self.shared.state).user_code = Some(code.clone());
        if let Some(command) = result.get("command") {
            let name = command
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let arguments = command
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| serde_json::Value::Array(Vec::new()));
            if !name.is_empty() {
                let _ = self.request(
                    "workspace/executeCommand",
                    Some(serde_json::json!({"command": name, "arguments": arguments})),
                    SIGNIN_TIMEOUT,
                );
            }
        }
        Ok(code)
    }

    pub fn sign_out(&self) {
        {
            let mut state = lock(&self.shared.state);
            state.user_code = None;
            state.user = None;
        }
        if lock(&self.shared.state).started {
            let _ = self.request("signOut", Some(serde_json::json!({})), SIGNIN_TIMEOUT);
            self.check_status();
        }
    }

    /// Request an inline completion and return only the ghost suffix.
    ///
    /// This blocks while the server thinks, so call it on a worker thread.
    /// Anything that cannot become ghost text at `offset` returns `None`.
    pub fn complete(
        &self,
        path: &Path,
        language_id: &str,
        text: &str,
        offset: usize,
        tab_size: usize,
        trigger_kind: u8,
    ) -> Option<String> {
        if !self.enabled() || offset > text.len() || !text.is_char_boundary(offset) {
            return None;
        }
        self.ensure_started(path.parent().map(Path::to_path_buf))
            .ok()?;
        let uri = file_uri(path);
        let (line, character) = lsp_position(text, offset);
        let (id, receiver) = {
            let _io = lock(&self.shared.io);
            let mut queued = Vec::new();
            let version = {
                let mut state = lock(&self.shared.state);
                state.stdin.as_ref()?;
                match state.docs.get_mut(&uri) {
                    None => {
                        queued.push(serde_json::json!({
                            "jsonrpc": "2.0",
                            "method": "textDocument/didOpen",
                            "params": {"textDocument": {
                                "uri": uri,
                                "languageId": language_id,
                                "version": 0,
                                "text": text
                            }}
                        }));
                        state.docs.insert(
                            uri.clone(),
                            DocState {
                                version: 0,
                                text: text.to_string(),
                            },
                        );
                        0
                    }
                    Some(document) => {
                        if document.text != text {
                            document.version += 1;
                            document.text = text.to_string();
                            queued.push(serde_json::json!({
                                "jsonrpc": "2.0",
                                "method": "textDocument/didChange",
                                "params": {
                                    "textDocument": {"uri": uri, "version": document.version},
                                    "contentChanges": [{"text": text}]
                                }
                            }));
                        }
                        document.version
                    }
                }
            };
            let (id, receiver) = {
                let mut state = lock(&self.shared.state);
                state.stdin.as_ref()?;
                state.next_id += 1;
                let id = state.next_id;
                let (sender, receiver) = mpsc::channel();
                state.pending.insert(id, sender);
                (id, receiver)
            };
            let request = serde_json::json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "textDocument/inlineCompletion",
                "params": {
                    "textDocument": {"uri": uri, "version": version},
                    "position": {"line": line, "character": character},
                    "context": {"triggerKind": trigger_kind},
                    "formattingOptions": {"tabSize": tab_size, "insertSpaces": true}
                }
            });
            let wrote = {
                let mut state = lock(&self.shared.state);
                match state.stdin.as_mut() {
                    Some(stdin) => {
                        let mut ok = true;
                        for message in &queued {
                            if write_message(stdin, message).is_err() {
                                ok = false;
                                break;
                            }
                        }
                        if ok && write_message(stdin, &request).is_err() {
                            ok = false;
                        }
                        ok
                    }
                    None => false,
                }
            };
            if !wrote {
                lock(&self.shared.state).pending.remove(&id);
                return None;
            }
            (id, receiver)
        };
        let result = match receiver.recv_timeout(COMPLETION_TIMEOUT) {
            Ok(Ok(value)) => value,
            Ok(Err(_)) => return None,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                lock(&self.shared.state).pending.remove(&id);
                return None;
            }
            Err(_) => return None,
        };
        let (insert, range) = parse_inline_item(&result)?;
        ghost_text(&insert, range, text, offset)
    }

    /// Stop the child process. The next request starts a fresh one.
    pub fn stop(&self) {
        let child = {
            let mut state = lock(&self.shared.state);
            state.started = false;
            state.stdin = None;
            state.docs.clear();
            state.folders.clear();
            state.generation += 1;
            state.child.take()
        };
        if let Some(mut child) = child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

fn spawn_reader(shared: Arc<Shared>, stdout: ChildStdout, generation: u64) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        while let Some(message) = read_message(&mut reader) {
            handle_server_message(&shared, message);
        }
        let mut failed = Vec::new();
        let child = {
            let mut state = lock(&shared.state);
            if state.generation != generation || state.child.is_none() {
                return;
            }
            state.started = false;
            state.stdin = None;
            if state.start_error.is_none() {
                state.start_error = Some("the Copilot server exited".to_string());
            }
            for (_, sender) in state.pending.drain() {
                failed.push(sender);
            }
            state.child.take()
        };
        for sender in failed {
            let _ = sender.send(Err("the Copilot server exited".to_string()));
        }
        if let Some(mut child) = child {
            let _ = child.wait();
        }
    });
}

fn handle_server_message(shared: &Arc<Shared>, message: serde_json::Value) {
    let id = message.get("id").and_then(|value| value.as_u64());
    let method = message
        .get("method")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    match (id, method) {
        (Some(id), Some(method)) => {
            let result = match method.as_str() {
                "workspace/configuration" => {
                    let count = message
                        .get("params")
                        .and_then(|params| params.get("items"))
                        .and_then(|items| items.as_array())
                        .map_or(1, Vec::len);
                    serde_json::Value::Array(vec![
                        serde_json::Value::Object(Default::default());
                        count
                    ])
                }
                "window/showMessageRequest" => {
                    if let Some(text) = message
                        .get("params")
                        .and_then(|params| params.get("message"))
                        .and_then(|text| text.as_str())
                    {
                        lock(&shared.state).notice = Some(text.to_string());
                    }
                    serde_json::Value::Null
                }
                "window/showDocument" => {
                    let uri = message
                        .get("params")
                        .and_then(|params| params.get("uri"))
                        .and_then(|uri| uri.as_str())
                        .unwrap_or_default();
                    serde_json::json!({"success": !uri.is_empty() && open_url(uri)})
                }
                "client/registerCapability" | "client/unregisterCapability" => {
                    serde_json::Value::Null
                }
                _ => {
                    send_raw(
                        shared,
                        &serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "error": {"code": -32601, "message": "Method not found"}
                        }),
                    );
                    return;
                }
            };
            send_raw(
                shared,
                &serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result}),
            );
        }
        (Some(id), None) => {
            let sender = lock(&shared.state).pending.remove(&id);
            let Some(sender) = sender else {
                return;
            };
            let answer = if let Some(result) = message.get("result") {
                Ok(result.clone())
            } else if let Some(error) = message.get("error") {
                Err(error
                    .get("message")
                    .and_then(|text| text.as_str())
                    .unwrap_or("Copilot server error")
                    .to_string())
            } else {
                Err("Copilot sent a malformed response".to_string())
            };
            let _ = sender.send(answer);
        }
        (None, Some(method)) => {
            if method == "didChangeStatus" {
                let kind = message
                    .get("params")
                    .and_then(|params| params.get("kind"))
                    .and_then(|kind| kind.as_str())
                    .unwrap_or_default()
                    .to_string();
                let text = message
                    .get("params")
                    .and_then(|params| params.get("message"))
                    .and_then(|text| text.as_str())
                    .unwrap_or_default()
                    .to_string();
                let mut state = lock(&shared.state);
                if state.status.kind.is_empty() || kind == "Normal" {
                    state.user_code = None;
                    state.status = ServerStatus {
                        kind,
                        message: text,
                    };
                }
            } else if method == "window/showMessage" {
                if let Some(text) = message
                    .get("params")
                    .and_then(|params| params.get("message"))
                    .and_then(|text| text.as_str())
                {
                    lock(&shared.state).notice = Some(text.to_string());
                }
            }
        }
        _ => {}
    }
}

fn send_raw(shared: &Arc<Shared>, message: &serde_json::Value) {
    let _io = lock(&shared.io);
    let mut state = lock(&shared.state);
    if let Some(stdin) = state.stdin.as_mut() {
        let _ = write_message(stdin, message);
    }
}

fn write_message(stdin: &mut ChildStdin, message: &serde_json::Value) -> Result<(), String> {
    let body = serde_json::to_string(message).map_err(|error| error.to_string())?;
    write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len())
        .map_err(|error| error.to_string())?;
    stdin.flush().map_err(|error| error.to_string())
}

fn read_message(reader: &mut impl BufRead) -> Option<serde_json::Value> {
    let mut length: Option<usize> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok();
        }
    }
    let mut body = vec![0u8; length?];
    reader.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

type InlineRange = ((u32, u32), (u32, u32));

fn parse_inline_item(result: &serde_json::Value) -> Option<(String, Option<InlineRange>)> {
    let items = result
        .as_array()
        .cloned()
        .or_else(|| result.get("items")?.as_array().cloned())?;
    let first = items.first()?;
    let insert = first
        .get("insertText")
        .and_then(|text| text.as_str())
        .or_else(|| {
            first
                .get("textEdit")
                .and_then(|edit| edit.get("newText"))
                .and_then(|text| text.as_str())
        })?
        .to_string();
    let range = first
        .get("range")
        .or_else(|| first.get("textEdit").and_then(|edit| edit.get("range")))
        .and_then(|range| {
            let position = |value: &serde_json::Value| {
                Some((
                    value.get("line")?.as_u64()? as u32,
                    value.get("character")?.as_u64()? as u32,
                ))
            };
            Some((position(range.get("start")?)?, position(range.get("end")?)?))
        });
    Some((insert, range))
}

/// Keep just the part of `insert` that follows the caret and is not already
/// in the document. A completion that repeats typed text must not duplicate it.
fn ghost_text(
    insert: &str,
    range: Option<InlineRange>,
    text: &str,
    offset: usize,
) -> Option<String> {
    let insert = insert.replace("\r\n", "\n").replace('\r', "\n");
    if insert.is_empty() {
        return None;
    }
    let typed = match range {
        Some(((line, character), _)) => {
            let start = byte_offset(text, line, character)?;
            if start > offset {
                return None;
            }
            &text[start..offset]
        }
        None => "",
    };
    let ghost = insert.strip_prefix(typed)?;
    if ghost.is_empty() {
        return None;
    }
    if text[offset..].starts_with(ghost) {
        return None;
    }
    Some(ghost.to_string())
}

/// LSP positions count UTF-16 code units, not bytes or chars.
fn lsp_position(text: &str, offset: usize) -> (u32, u32) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() as u32;
    let line_start = before.rfind('\n').map_or(0, |index| index + 1);
    let line_text = before[line_start..]
        .strip_suffix('\r')
        .unwrap_or(&before[line_start..]);
    (
        line,
        line_text.chars().map(|ch| ch.len_utf16() as u32).sum(),
    )
}

fn byte_offset(text: &str, line: u32, character: u32) -> Option<usize> {
    let mut start = 0usize;
    for (index, raw) in text.split('\n').enumerate() {
        let content = raw.strip_suffix('\r').unwrap_or(raw);
        if index as u32 == line {
            let mut units = 0u32;
            for (byte, ch) in content.char_indices() {
                if units == character {
                    return Some(start + byte);
                }
                units += ch.len_utf16() as u32;
            }
            if units == character {
                return Some(start + content.len());
            }
            return None;
        }
        start += raw.len() + 1;
    }
    None
}

/// The `file://` URI for a path, with characters the spec reserves escaped.
pub fn file_uri(path: &Path) -> String {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|directory| directory.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut text = absolute.to_string_lossy().replace('\\', "/");
    if !text.starts_with('/') {
        text.insert(0, '/');
    }
    let mut uri = String::from("file://");
    for byte in text.bytes() {
        let keep =
            byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b':' | b'-' | b'_' | b'.' | b'~');
        if keep {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

/// Map editor language ids onto the ids Copilot expects.
pub fn language_id(language: &str) -> String {
    match language {
        "plain" | "plaintext" => "plaintext".to_string(),
        "shellscript" | "sh" => "shellscript".to_string(),
        other => other.to_string(),
    }
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|directory| directory.join(name))
        .find(|candidate| candidate.is_file())
}

/// Whether `npm` is available for installing the server.
pub fn npm_present() -> bool {
    find_on_path(if cfg!(windows) { "npm.cmd" } else { "npm" }).is_some()
}

/// The human-readable part of a failed `npm install`.
pub fn npm_install_error(stderr: &str, exit: &str) -> String {
    let first = stderr.lines().map(str::trim).find(|line| !line.is_empty());
    let message = first.map_or_else(|| format!("npm exited with {exit}"), str::to_string);
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("eacces") || lower.contains("permission denied") {
        return format!(
            "npm's global folder is not writable; see the npm docs on EACCES, or install the server by hand. {message}"
        );
    }
    message
}

/// Install the language server globally with npm.
pub fn install_server() -> Result<String, String> {
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    if find_on_path(npm).is_none() {
        return Err(format!(
            "npm was not found on PATH. Install Node.js 20.8 or later, then run: {INSTALL_HINT}"
        ));
    }
    let output = Command::new(npm)
        .args(["install", "-g", "@github/copilot-language-server"])
        .output()
        .map_err(|error| format!("could not run npm ({error})"))?;
    if output.status.success() {
        Ok("GitHub Copilot language server installed".to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(npm_install_error(&stderr, &output.status.to_string()))
    }
}

fn find_server() -> Result<Command, String> {
    if let Ok(value) = std::env::var(SERVER_ENV) {
        let path = PathBuf::from(value);
        let mut command = if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("js"))
        {
            let mut command = Command::new(if cfg!(windows) { "node.exe" } else { "node" });
            command.arg(&path);
            command
        } else {
            Command::new(path)
        };
        command.arg("--stdio");
        return Ok(command);
    }
    let binary = if cfg!(windows) {
        "copilot-language-server.exe"
    } else {
        "copilot-language-server"
    };
    if find_on_path(binary).is_some() {
        let mut command = Command::new("copilot-language-server");
        command.arg("--stdio");
        return Ok(command);
    }
    if cfg!(windows) && find_on_path("copilot-language-server.cmd").is_some() {
        let mut command = Command::new("cmd");
        command.args(["/C", "copilot-language-server", "--stdio"]);
        return Ok(command);
    }
    let node = if cfg!(windows) { "node.exe" } else { "node" };
    if find_on_path(node).is_some()
        && let Some(script) = npm_server_script()
    {
        let mut command = Command::new("node");
        command.arg(script).arg("--stdio");
        return Ok(command);
    }
    Err(format!("not installed: {INSTALL_HINT}"))
}

fn npm_server_script() -> Option<PathBuf> {
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let output = Command::new(npm).args(["root", "-g"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let root = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    let script = root.join("@github/copilot-language-server/dist/language-server.js");
    script.is_file().then_some(script)
}

fn open_url(uri: &str) -> bool {
    #[cfg(windows)]
    let result = Command::new("cmd").args(["/C", "start", "", uri]).spawn();
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(uri).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let result = Command::new("xdg-open").arg(uri).spawn();
    result.is_ok()
}

#[cfg(test)]
mod tests {
    use super::{
        Copilot, InlineRange, Status, byte_offset, file_uri, ghost_text, lsp_position,
        npm_install_error, parse_inline_item,
    };
    use std::path::Path;

    #[test]
    fn new_client_is_off_until_enabled() {
        let copilot = Copilot::new(false);
        assert_eq!(copilot.status(), Status::Off);
    }

    #[test]
    fn retry_clears_a_failed_start_latch() {
        let copilot = Copilot::new(true);
        {
            let mut state = copilot.shared.state.lock().unwrap();
            state.not_installed = true;
            state.start_error = Some("not installed".to_string());
            state.last_attempt = Some(std::time::Instant::now());
        }
        assert_eq!(copilot.status(), Status::NotInstalled);
        copilot.retry();
        let state = copilot.shared.state.lock().unwrap();
        assert!(!state.not_installed);
        assert!(state.start_error.is_none());
        assert!(state.last_attempt.is_none());
    }

    #[test]
    fn lsp_positions_count_utf16_units() {
        assert_eq!(lsp_position("a\u{1F600}b", 6), (0, 4));
        assert_eq!(lsp_position("a\u{1F600}b", 1), (0, 1));
        assert_eq!(lsp_position("one\ntwo", 7), (1, 3));
        assert_eq!(lsp_position("one\ntwo", 4), (1, 0));
    }

    #[test]
    fn byte_offsets_round_trip_utf16_positions() {
        let text = "a\u{1F600}b\nxy";
        for (line, character, offset) in [(0, 0, 0), (0, 1, 1), (0, 3, 5), (1, 0, 7), (1, 2, 9)] {
            assert_eq!(byte_offset(text, line, character), Some(offset));
        }
        assert_eq!(byte_offset(text, 0, 99), None);
    }

    #[test]
    fn ghost_text_strips_the_typed_prefix() {
        let text = "fn main() {\n    pri";
        let offset = text.len();
        let range: InlineRange = ((1, 4), (1, 7));
        assert_eq!(
            ghost_text("println!(\"hi\");", Some(range), text, offset).as_deref(),
            Some("ntln!(\"hi\");")
        );
    }

    #[test]
    fn ghost_text_rejects_text_that_is_already_present() {
        let text = "let x = 1;";
        assert_eq!(ghost_text("1;", None, text, 8), None);
        assert_eq!(ghost_text("2;", None, text, 8).as_deref(), Some("2;"));
        assert_eq!(
            ghost_text("1;", None, text, text.len()).as_deref(),
            Some("1;")
        );
    }

    #[test]
    fn parses_both_inline_completion_shapes() {
        let wrapped = serde_json::json!({"items": [{
            "insertText": "log()",
            "range": {
                "start": {"line": 0, "character": 8},
                "end": {"line": 0, "character": 9}
            }
        }]});
        let (insert, range) = parse_inline_item(&wrapped).unwrap();
        assert_eq!(insert, "log()");
        assert_eq!(range, Some(((0, 8), (0, 9))));

        let text_edit = serde_json::json!([{"textEdit": {
            "newText": "value",
            "range": {
                "start": {"line": 2, "character": 1},
                "end": {"line": 2, "character": 1}
            }
        }}]);
        let (insert, _) = parse_inline_item(&text_edit).unwrap();
        assert_eq!(insert, "value");
        assert!(parse_inline_item(&serde_json::json!({"items": []})).is_none());
    }

    #[test]
    fn file_uris_escape_spaces() {
        let uri = file_uri(Path::new("/tmp/a b/c#.rs"));
        assert_eq!(uri, "file:///tmp/a%20b/c%23.rs");
    }

    #[test]
    fn npm_errors_put_the_permission_hint_first() {
        let stderr = "\nnpm error code EACCES\nnpm error path /usr/lib/node_modules\n";
        let message = npm_install_error(stderr, "exit status: 243");
        assert!(message.starts_with("npm's global folder is not writable"));
        assert!(message.ends_with("npm error code EACCES"));
        assert!(!message.contains('\n'));
    }

    #[test]
    fn npm_errors_fall_back_to_the_exit_status() {
        assert_eq!(
            npm_install_error("  \n", "exit status: 1"),
            "npm exited with exit status: 1"
        );
    }
}
