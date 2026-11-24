//! Agent Client Protocol client.
//!
//! One child process speaks newline-delimited JSON-RPC over stdin/stdout. A
//! reader thread turns agent messages into [`AcpEvent`]s for the UI, answers
//! the file-system requests the protocol defines, and leaves permission
//! requests to the caller. There is no async runtime: the channel is the
//! boundary.

use std::collections::{HashMap, VecDeque};
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use crossbeam_channel::{Receiver, Sender, unbounded};
use serde_json::{Value, json};

use crate::chat::Item;
use crate::usage::{LiveUsage, UsageReport};

/// Lifecycle of the agent process.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Off,
    Starting,
    Ready,
    Busy,
    Error(String),
}

/// Something the agent did, in the order it arrived.
#[derive(Clone, Debug, PartialEq)]
pub enum AcpEvent {
    Status(Status),
    /// The agent opened a session; its id is used by later requests.
    Session(String),
    /// A transcript item (message, thought, tool call, plan…).
    Item(Item),
    /// The agent asks permission; answer with [`AcpClient::respond_permission`].
    Permission(PermissionRequest),
    /// Usage numbers, from a live `usage_update`.
    Usage(UsageReport),
    /// The current prompt finished.
    Done {
        cancelled: bool,
    },
    /// A protocol or process error worth showing.
    Error(String),
}

/// One button in a permission prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionOption {
    /// Id sent back in the response.
    pub id: String,
    /// Label shown to the user.
    pub name: String,
    /// `allow_once`, `allow_always`, `reject_once`, `reject_always`…
    pub kind: String,
}

/// A pending `session/request_permission`.
#[derive(Clone, Debug, PartialEq)]
pub struct PermissionRequest {
    /// The JSON-RPC id to answer.
    pub rpc_id: Value,
    pub title: String,
    pub options: Vec<PermissionOption>,
    /// Tool kind, e.g. `read`, `edit`, `execute`.
    pub kind: String,
    /// A command or path worth showing under the title.
    pub detail: Option<String>,
}

impl PermissionRequest {
    /// The option that matches `allow`/`reject`, preferring a one-shot button.
    pub fn option(&self, allow: bool) -> Option<&PermissionOption> {
        let prefix = if allow { "allow" } else { "reject" };
        self.options
            .iter()
            .find(|option| option.kind.starts_with(prefix) && option.kind.contains("once"))
            .or_else(|| {
                self.options
                    .iter()
                    .find(|option| option.kind.starts_with(prefix))
            })
    }
}

/// Failure to start or talk to an agent.
#[derive(Debug, thiserror::Error)]
pub enum AcpError {
    #[error("could not start {program}: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("the agent is not running")]
    Closed,
    #[error("could not write to the agent: {0}")]
    Write(#[source] std::io::Error),
    #[error("no agent session yet: call new_session first")]
    NoSession,
    #[error("{0}")]
    Protocol(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Req {
    Initialize,
    NewSession,
    LoadSession,
    Prompt,
    SetOption,
}

struct Shared {
    stdin: Mutex<Option<ChildStdin>>,
    child: Mutex<Option<Child>>,
    pending: Mutex<HashMap<u64, Req>>,
    session: Mutex<Option<String>>,
    /// id -> (title, kind) for partial `tool_call_update` messages.
    tools: Mutex<HashMap<String, (String, String)>>,
    live: Mutex<LiveUsage>,
    next_id: AtomicU64,
    write_allowed: AtomicBool,
    alive: AtomicBool,
    tx: Sender<AcpEvent>,
    stderr: Mutex<VecDeque<String>>,
}

/// A running agent process.
pub struct AcpClient {
    shared: Arc<Shared>,
    rx: Receiver<AcpEvent>,
    cwd: PathBuf,
    program: String,
}

impl AcpClient {
    /// Start `program` with `args` in `cwd` and begin reading its output.
    pub fn spawn(
        program: impl AsRef<OsStr>,
        args: &[String],
        cwd: impl AsRef<Path>,
        env: &[(&str, PathBuf)],
    ) -> Result<Self, AcpError> {
        let program = program.as_ref();
        let label = program.to_string_lossy().into_owned();
        let cwd = cwd.as_ref().to_path_buf();
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(&cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("NO_COLOR", "1")
            .env("FORCE_COLOR", "0");
        for (key, value) in env {
            command.env(key, value);
        }
        let mut child = command.spawn().map_err(|source| AcpError::Spawn {
            program: label.clone(),
            source,
        })?;
        let Some(stdin) = child.stdin.take() else {
            let _ = child.kill();
            return Err(AcpError::Protocol("the agent has no stdin pipe".into()));
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            return Err(AcpError::Protocol("the agent has no stdout pipe".into()));
        };
        let stderr = child.stderr.take();
        let (tx, rx) = unbounded();
        let shared = Arc::new(Shared {
            stdin: Mutex::new(Some(stdin)),
            child: Mutex::new(Some(child)),
            pending: Mutex::new(HashMap::new()),
            session: Mutex::new(None),
            tools: Mutex::new(HashMap::new()),
            live: Mutex::new(LiveUsage::default()),
            next_id: AtomicU64::new(1),
            write_allowed: AtomicBool::new(true),
            alive: AtomicBool::new(true),
            tx: tx.clone(),
            stderr: Mutex::new(VecDeque::new()),
        });
        let _ = tx.send(AcpEvent::Status(Status::Starting));

        if let Some(stderr) = stderr {
            let shared = shared.clone();
            let _ = thread::Builder::new()
                .name("acp-stderr".into())
                .spawn(move || {
                    for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                        if line.trim().is_empty() {
                            continue;
                        }
                        if let Ok(mut tail) = shared.stderr.lock() {
                            tail.push_back(line);
                            while tail.len() > 40 {
                                tail.pop_front();
                            }
                        }
                    }
                });
        }

        let reader_shared = shared.clone();
        if let Err(error) = thread::Builder::new()
            .name("acp-reader".into())
            .spawn(move || read_loop(reader_shared, stdout))
        {
            shared.alive.store(false, Ordering::Relaxed);
            if let Ok(mut guard) = shared.child.lock() {
                if let Some(mut child) = guard.take() {
                    let _ = child.kill();
                }
            }
            return Err(AcpError::Spawn {
                program: label,
                source: error,
            });
        }

        Ok(Self {
            shared,
            rx,
            cwd,
            program: label,
        })
    }

    pub fn program(&self) -> &str {
        &self.program
    }

    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    /// Receive events for this client.
    pub fn events(&self) -> &Receiver<AcpEvent> {
        &self.rx
    }

    /// Non-blocking event read.
    pub fn try_recv(&self) -> Option<AcpEvent> {
        self.rx.try_recv().ok()
    }

    pub fn session_id(&self) -> Option<String> {
        self.shared
            .session
            .lock()
            .ok()
            .and_then(|session| session.clone())
    }

    pub fn is_alive(&self) -> bool {
        self.shared.alive.load(Ordering::Relaxed)
    }

    /// Refuse `fs/write_text_file` requests.
    pub fn set_write_allowed(&self, allowed: bool) {
        self.shared.write_allowed.store(allowed, Ordering::Relaxed);
    }

    /// Apply the user's access level to file-system requests.
    pub fn set_access(&self, access: crate::settings::Access) {
        self.set_write_allowed(access.allows_write());
    }

    /// Send the ACP handshake.
    pub fn initialize(&self) -> Result<(), AcpError> {
        self.request(
            Req::Initialize,
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": {
                    "fs": { "readTextFile": true, "writeTextFile": true },
                    "terminal": false,
                    "elicitation": { "form": {}, "url": {} }
                },
                "clientInfo": {
                    "name": "Tavryne Code",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        )
    }

    /// Open a session in the spawn directory.
    pub fn new_session(&self) -> Result<(), AcpError> {
        self.new_session_in(&self.cwd)
    }

    /// Open a session in `cwd`.
    pub fn new_session_in(&self, cwd: &Path) -> Result<(), AcpError> {
        self.request(
            Req::NewSession,
            "session/new",
            json!({
                "cwd": cwd.to_string_lossy(),
                "mcpServers": []
            }),
        )
    }

    /// Re-open an earlier session so its transcript and context come back.
    pub fn load_session(&self, session_id: &str) -> Result<(), AcpError> {
        self.request(
            Req::LoadSession,
            "session/load",
            json!({
                "sessionId": session_id,
                "cwd": self.cwd.to_string_lossy(),
                "mcpServers": []
            }),
        )
    }

    /// Send a user turn, with optional file attachments.
    pub fn prompt(&self, text: &str, attachments: &[PathBuf]) -> Result<(), AcpError> {
        let session = self.session_id().ok_or(AcpError::NoSession)?;
        let mut prompt = vec![json!({ "type": "text", "text": text })];
        prompt.extend(attachments.iter().map(|path| attachment_block(path)));
        self.request(
            Req::Prompt,
            "session/prompt",
            json!({ "sessionId": session, "prompt": prompt }),
        )
    }

    /// Change a session option (`"__mode"` means the agent's mode).
    pub fn set_option(&self, id: &str, value: &str) -> Result<(), AcpError> {
        let session = self.session_id().ok_or(AcpError::NoSession)?;
        if id == "__mode" {
            self.request(
                Req::SetOption,
                "session/set_mode",
                json!({ "sessionId": session, "modeId": value }),
            )
        } else {
            self.request(
                Req::SetOption,
                "session/set_config_option",
                json!({ "sessionId": session, "configId": id, "value": value }),
            )
        }
    }

    /// Stop the current turn, if there is one.
    pub fn cancel(&self) -> Result<(), AcpError> {
        let Some(session) = self.session_id() else {
            return Ok(());
        };
        self.notify("session/cancel", json!({ "sessionId": session }))
    }

    /// Answer a permission request; `None` cancels it.
    pub fn respond_permission(
        &self,
        rpc_id: Value,
        option_id: Option<&str>,
    ) -> Result<(), AcpError> {
        let result = match option_id {
            Some(id) => json!({
                "outcome": { "outcome": "selected", "optionId": id }
            }),
            None => json!({ "outcome": { "outcome": "cancelled" } }),
        };
        self.write(json!({ "jsonrpc": "2.0", "id": rpc_id, "result": result }))
    }

    /// Stop the process and close the pipes. Safe to call more than once.
    pub fn shutdown(&self) {
        self.shared.alive.store(false, Ordering::Relaxed);
        if let Ok(mut guard) = self.shared.stdin.lock() {
            if let Some(mut stdin) = guard.take() {
                let _ = stdin.flush();
            }
        }
        if let Ok(mut guard) = self.shared.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        let _ = self.shared.tx.send(AcpEvent::Status(Status::Off));
    }

    fn request(&self, kind: Req, method: &str, params: Value) -> Result<(), AcpError> {
        if !self.is_alive() {
            return Err(AcpError::Closed);
        }
        let id = self.shared.next_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut pending) = self.shared.pending.lock() {
            pending.insert(id, kind);
        }
        self.write(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        }))
    }

    fn notify(&self, method: &str, params: Value) -> Result<(), AcpError> {
        self.write(json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params
        }))
    }

    fn write(&self, message: Value) -> Result<(), AcpError> {
        let mut text =
            serde_json::to_string(&message).map_err(|e| AcpError::Protocol(e.to_string()))?;
        text.push('\n');
        let mut guard = self
            .shared
            .stdin
            .lock()
            .map_err(|_| AcpError::Protocol("the agent writer is poisoned".into()))?;
        let Some(stdin) = guard.as_mut() else {
            return Err(AcpError::Closed);
        };
        stdin.write_all(text.as_bytes()).map_err(AcpError::Write)?;
        stdin.flush().map_err(AcpError::Write)
    }
}

impl Drop for AcpClient {
    fn drop(&mut self) {
        if self.is_alive() {
            self.shutdown();
        }
    }
}

fn read_loop(shared: Arc<Shared>, stdout: std::process::ChildStdout) {
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Framing: one JSON value per line. Log noise on stdout is ignored;
        // diagnostics normally arrive on stderr.
        if let Ok(message) = serde_json::from_str::<Value>(trimmed) {
            handle_message(&shared, message);
        }
    }
    shared.alive.store(false, Ordering::Relaxed);
    let status = shared
        .child
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
        .and_then(|mut child| child.wait().ok());
    if let Ok(mut guard) = shared.stdin.lock() {
        let _ = guard.take();
    }
    let tail: Vec<String> = shared
        .stderr
        .lock()
        .map(|stderr| stderr.iter().cloned().collect())
        .unwrap_or_default();
    match status {
        Some(status) if !status.success() => {
            let detail = if tail.is_empty() {
                format!("the agent exited with {status}")
            } else {
                tail.iter()
                    .rev()
                    .take(3)
                    .rev()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let _ = shared.tx.send(AcpEvent::Error(detail));
            let _ = shared.tx.send(AcpEvent::Status(Status::Off));
        }
        _ => {
            let _ = shared.tx.send(AcpEvent::Status(Status::Off));
        }
    }
}

fn handle_message(shared: &Arc<Shared>, message: Value) {
    if let Some(method) = message.get("method").and_then(Value::as_str) {
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        match message.get("id") {
            Some(id) if !id.is_null() => handle_request(shared, id.clone(), method, &params),
            _ => handle_notification(shared, method, &params),
        }
        return;
    }
    let Some(id) = message.get("id").and_then(Value::as_u64) else {
        return;
    };
    let Some(kind) = shared
        .pending
        .lock()
        .ok()
        .and_then(|mut pending| pending.remove(&id))
    else {
        return;
    };
    if let Some(error) = message.get("error") {
        let text = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("the agent reported an error")
            .to_string();
        let _ = shared.tx.send(AcpEvent::Error(text.clone()));
        let status = match kind {
            Req::Initialize => Status::Error(text),
            _ => Status::Ready,
        };
        let _ = shared.tx.send(AcpEvent::Status(status));
        return;
    }
    let result = message.get("result").cloned().unwrap_or(Value::Null);
    match kind {
        Req::Initialize => {
            let _ = shared.tx.send(AcpEvent::Status(Status::Ready));
        }
        Req::NewSession | Req::LoadSession => {
            let session = result
                .get("sessionId")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    shared
                        .session
                        .lock()
                        .ok()
                        .and_then(|session| session.clone())
                });
            if let Some(session) = session {
                if let Ok(mut guard) = shared.session.lock() {
                    *guard = Some(session.clone());
                }
                let _ = shared.tx.send(AcpEvent::Session(session));
            }
            let _ = shared.tx.send(AcpEvent::Status(Status::Ready));
        }
        Req::Prompt => {
            let reason = result
                .get("stopReason")
                .and_then(Value::as_str)
                .unwrap_or("end_turn");
            let _ = shared.tx.send(AcpEvent::Done {
                cancelled: reason == "cancelled",
            });
            let _ = shared.tx.send(AcpEvent::Status(Status::Ready));
        }
        Req::SetOption => {}
    }
}

fn handle_request(shared: &Arc<Shared>, id: Value, method: &str, params: &Value) {
    match method {
        "session/request_permission" => {
            let request = permission_from_params(params, id);
            let _ = shared.tx.send(AcpEvent::Permission(request));
        }
        "fs/read_text_file" => {
            let result = read_text(params);
            respond(shared, &id, result);
        }
        "fs/write_text_file" => {
            let result = write_text(shared, params);
            respond(shared, &id, result);
        }
        other => respond(shared, &id, Err(format!("method not supported: {other}"))),
    }
}

fn respond(shared: &Arc<Shared>, id: &Value, result: Result<Value, String>) {
    let message = match result {
        Ok(value) => json!({ "jsonrpc": "2.0", "id": id, "result": value }),
        Err(error) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32000, "message": error }
        }),
    };
    if let Ok(mut text) = serde_json::to_string(&message) {
        text.push('\n');
        if let Ok(mut guard) = shared.stdin.lock() {
            if let Some(stdin) = guard.as_mut() {
                let _ = stdin.write_all(text.as_bytes());
                let _ = stdin.flush();
            }
        }
    }
}

fn read_text(params: &Value) -> Result<Value, String> {
    let path = params
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| "fs/read_text_file needs a path".to_string())?;
    let text = std::fs::read_to_string(path).map_err(|e| format!("could not read {path}: {e}"))?;
    let line = params.get("line").and_then(Value::as_u64);
    let limit = params.get("limit").and_then(Value::as_u64);
    let content = if line.is_some() || limit.is_some() {
        let start = line.unwrap_or(1).saturating_sub(1) as usize;
        let lines = text.split('\n').skip(start);
        match limit {
            Some(count) => lines.take(count as usize).collect::<Vec<_>>().join("\n"),
            None => lines.collect::<Vec<_>>().join("\n"),
        }
    } else {
        text
    };
    Ok(json!({ "content": content }))
}

fn write_text(shared: &Arc<Shared>, params: &Value) -> Result<Value, String> {
    if !shared.write_allowed.load(Ordering::Relaxed) {
        return Err(
            "Tavryne Code is in read-only mode: files can't be changed. Describe the change instead."
                .to_string(),
        );
    }
    let path = params
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| "fs/write_text_file needs a path".to_string())?;
    let content = params.get("content").and_then(Value::as_str).unwrap_or("");
    crate::util::atomic_write(Path::new(path), content.as_bytes())
        .map_err(|e| format!("could not write {path}: {e}"))?;
    Ok(json!({}))
}

fn handle_notification(shared: &Arc<Shared>, method: &str, params: &Value) {
    if method != "session/update" {
        return;
    }
    let Some(update) = params.get("update") else {
        return;
    };
    if update.get("sessionUpdate").and_then(Value::as_str) == Some("usage_update") {
        let report = shared.live.lock().ok().map(|mut live| {
            live.take(update);
            UsageReport::from_live(&live, crate::usage::unix_now())
        });
        if let Some(report) = report {
            let _ = shared.tx.send(AcpEvent::Usage(report));
        }
        return;
    }
    let mut item = item_from_update(update);
    if let Some(Item::Tool {
        id, title, kind, ..
    }) = item.as_mut()
    {
        if let Ok(mut tools) = shared.tools.lock() {
            let known = tools.entry(id.clone()).or_default();
            if title.is_empty() {
                *title = known.0.clone();
            } else {
                known.0 = title.clone();
            }
            if kind.is_empty() {
                *kind = known.1.clone();
            } else {
                known.1 = kind.clone();
            }
        }
    }
    if let Some(item) = item {
        let _ = shared.tx.send(AcpEvent::Item(item));
    }
}

/// Parse one `session/update` body into a transcript item.
///
/// Unknown `sessionUpdate` kinds and unknown content shapes are ignored, so a
/// newer agent can add fields without breaking the panel.
pub fn item_from_update(update: &Value) -> Option<Item> {
    let kind = update.get("sessionUpdate").and_then(Value::as_str)?;
    match kind {
        "agent_message_chunk" => {
            let text = content_text(update.get("content"));
            (!text.is_empty()).then_some(Item::Text(text))
        }
        "agent_thought_chunk" => {
            let text = content_text(update.get("content"));
            (!text.is_empty()).then_some(Item::Thought(text))
        }
        "user_message_chunk" => {
            let text = content_text(update.get("content"));
            (!text.is_empty()).then_some(Item::User(text))
        }
        "tool_call" | "tool_call_update" => {
            let fresh = kind == "tool_call";
            Some(Item::Tool {
                id: string_of(update, "toolCallId").unwrap_or_default(),
                title: string_of(update, "title")
                    .unwrap_or_else(|| if fresh { "Tool".into() } else { String::new() }),
                status: string_of(update, "status").unwrap_or_else(|| {
                    if fresh {
                        "pending".into()
                    } else {
                        String::new()
                    }
                }),
                kind: string_of(update, "kind")
                    .unwrap_or_else(|| if fresh { "other".into() } else { String::new() }),
            })
        }
        "plan" => {
            let entries = update
                .get("entries")
                .and_then(Value::as_array)
                .map(|entries| {
                    entries
                        .iter()
                        .map(|entry| {
                            (
                                string_of(entry, "content").unwrap_or_default(),
                                string_of(entry, "status").unwrap_or_default(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(Item::Plan(entries))
        }
        _ => None,
    }
}

/// Text inside an ACP content block: a string, `{"text": …}`, an array of
/// blocks, or a nested `content`.
pub fn content_text(content: Option<&Value>) -> String {
    fn walk(value: &Value, out: &mut String) {
        match value {
            Value::String(text) => out.push_str(text),
            Value::Array(items) => {
                for item in items {
                    walk(item, out);
                }
            }
            Value::Object(object) => {
                if let Some(text) = object.get("text").and_then(Value::as_str) {
                    out.push_str(text);
                } else if let Some(content) = object.get("content") {
                    walk(content, out);
                }
            }
            _ => {}
        }
    }
    let mut out = String::new();
    if let Some(content) = content {
        walk(content, &mut out);
    }
    out
}

fn string_of(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

/// Build a permission request from `session/request_permission` params.
pub fn permission_from_params(params: &Value, rpc_id: Value) -> PermissionRequest {
    let title = params
        .pointer("/toolCall/title")
        .and_then(Value::as_str)
        .unwrap_or("The agent wants to run a tool")
        .to_string();
    let options = params
        .get("options")
        .and_then(Value::as_array)
        .map(|options| {
            options
                .iter()
                .map(|option| PermissionOption {
                    id: string_of(option, "optionId").unwrap_or_default(),
                    name: string_of(option, "name").unwrap_or_default(),
                    kind: string_of(option, "kind").unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    let kind = params
        .pointer("/toolCall/kind")
        .and_then(Value::as_str)
        .unwrap_or("other")
        .to_string();
    let detail = [
        "/toolCall/rawInput/command",
        "/toolCall/rawInput/cmd",
        "/toolCall/rawInput/filePath",
        "/toolCall/rawInput/file_path",
        "/toolCall/rawInput/path",
        "/toolCall/locations/0/path",
    ]
    .iter()
    .find_map(|pointer| params.pointer(pointer).and_then(Value::as_str))
    .filter(|detail| !detail.trim().is_empty() && !title.contains(detail.trim()))
    .map(str::to_string);
    PermissionRequest {
        rpc_id,
        title,
        options,
        kind,
        detail,
    }
}

fn attachment_block(path: &Path) -> Value {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    if path.is_dir() {
        let mut names = Vec::new();
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten().take(300) {
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        return json!({
            "type": "text",
            "text": format!(
                "The user attached the folder {name} ({}). It contains:\n{}",
                path.display(),
                names.join("\n")
            )
        });
    }
    let size = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
    let mime = mime_of(path);
    if is_image(path) && size <= 5 * 1024 * 1024 {
        if let Ok(bytes) = std::fs::read(path) {
            use base64::Engine;
            return json!({
                "type": "image",
                "mimeType": mime,
                "data": base64::engine::general_purpose::STANDARD.encode(bytes)
            });
        }
    }
    if is_text(path) && size <= 400_000 {
        if let Ok(text) = std::fs::read_to_string(path) {
            return json!({
                "type": "resource",
                "resource": { "uri": file_uri(path), "text": text, "mimeType": mime }
            });
        }
    }
    json!({
        "type": "text",
        "text": format!(
            "The user attached {name} ({mime}) at {}. Open it with your tools if you need its content.",
            path.display()
        )
    })
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn is_image(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg"
    )
}

fn is_text(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "txt"
            | "md"
            | "markdown"
            | "rs"
            | "toml"
            | "json"
            | "yaml"
            | "yml"
            | "html"
            | "css"
            | "js"
            | "jsx"
            | "ts"
            | "tsx"
            | "py"
            | "sh"
            | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "go"
            | "java"
            | "kt"
            | "swift"
            | "sql"
            | "xml"
            | "ini"
            | "cfg"
            | "log"
            | "csv"
    )
}

/// A MIME type for common attachments.
pub fn mime_of(path: &Path) -> &'static str {
    match extension(path).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "md" | "markdown" => "text/markdown",
        "rs" => "text/rust",
        "toml" => "text/toml",
        "yaml" | "yml" => "text/yaml",
        "html" => "text/html",
        "css" => "text/css",
        "js" => "text/javascript",
        "ts" => "text/typescript",
        "py" => "text/x-python",
        "sh" => "text/x-shellscript",
        "csv" => "text/csv",
        _ => "text/plain",
    }
}

/// A `file://` URI for an absolute path.
pub fn file_uri(path: &Path) -> String {
    let mut raw = path.to_string_lossy().replace('\\', "/");
    if !raw.starts_with('/') {
        raw.insert(0, '/');
    }
    let encoded: String = raw
        .chars()
        .map(|ch| match ch {
            ' ' => "%20".to_string(),
            '#' => "%23".to_string(),
            '?' => "%3F".to_string(),
            _ => ch.to_string(),
        })
        .collect();
    format!("file://{encoded}")
}

#[cfg(test)]
mod tests {
    use super::{
        AcpClient, AcpEvent, Item, PermissionOption, Status, content_text, item_from_update,
        permission_from_params,
    };
    use std::time::{Duration, Instant};

    #[test]
    fn chunks_become_items() {
        let update = serde_json::json!({
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": "hello" }
        });
        assert_eq!(item_from_update(&update), Some(Item::Text("hello".into())));
        let thought = serde_json::json!({
            "sessionUpdate": "agent_thought_chunk",
            "content": [{ "type": "text", "text": "hm" }, { "text": "m" }]
        });
        assert_eq!(
            item_from_update(&thought),
            Some(Item::Thought("hmm".into()))
        );
        let empty = serde_json::json!({ "sessionUpdate": "agent_message_chunk" });
        assert_eq!(item_from_update(&empty), None);
        let unknown = serde_json::json!({ "sessionUpdate": "future_thing", "x": 1 });
        assert_eq!(item_from_update(&unknown), None);
        assert_eq!(content_text(Some(&serde_json::json!("plain"))), "plain");
        assert_eq!(
            content_text(Some(&serde_json::json!({"content": {"text": "nested"}}))),
            "nested"
        );
        assert_eq!(content_text(None), "");
    }

    #[test]
    fn tool_calls_and_plans_parse() {
        let start = serde_json::json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "t1",
            "title": "Run tests",
            "kind": "execute",
            "status": "pending"
        });
        assert_eq!(
            item_from_update(&start),
            Some(Item::Tool {
                id: "t1".into(),
                title: "Run tests".into(),
                status: "pending".into(),
                kind: "execute".into()
            })
        );
        let update = serde_json::json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "t1",
            "status": "completed"
        });
        assert_eq!(
            item_from_update(&update),
            Some(Item::Tool {
                id: "t1".into(),
                title: String::new(),
                status: "completed".into(),
                kind: String::new()
            })
        );
        let plan = serde_json::json!({
            "sessionUpdate": "plan",
            "entries": [
                { "content": "read", "status": "completed" },
                { "content": "write", "status": "pending" }
            ]
        });
        assert_eq!(
            item_from_update(&plan),
            Some(Item::Plan(vec![
                ("read".into(), "completed".into()),
                ("write".into(), "pending".into())
            ]))
        );
    }

    #[test]
    fn permission_requests_keep_their_buttons() {
        let params = serde_json::json!({
            "toolCall": {
                "title": "Run the tests",
                "kind": "execute",
                "rawInput": { "command": "cargo test" }
            },
            "options": [
                { "optionId": "allow_once", "name": "Allow once", "kind": "allow_once" },
                { "optionId": "reject_once", "name": "Reject", "kind": "reject_once" }
            ]
        });
        let request = permission_from_params(&params, serde_json::json!(7));
        assert_eq!(request.title, "Run the tests");
        assert_eq!(request.kind, "execute");
        assert_eq!(request.detail.as_deref(), Some("cargo test"));
        assert_eq!(
            request.option(true),
            Some(&PermissionOption {
                id: "allow_once".into(),
                name: "Allow once".into(),
                kind: "allow_once".into()
            })
        );
        assert_eq!(
            request.option(false).map(|o| o.id.as_str()),
            Some("reject_once")
        );
        assert_eq!(request.rpc_id, serde_json::json!(7));
    }

    #[test]
    fn missing_programs_are_a_normal_error() {
        let error = AcpClient::spawn(
            "tavryne-no-such-agent-xyz",
            &[],
            std::env::temp_dir(),
            &[],
        )
        .err()
        .expect("a missing program must fail");
        assert!(error.to_string().contains("could not start"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn spawn_hands_the_account_environment_to_the_agent() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("env.txt");
        let account = dir.path().join("account-home");
        let script = format!("printf %s \"$TAVRYNE_TEST_HOME\" > {}", output.display());
        let client = AcpClient::spawn(
            "sh",
            &["-c".into(), script],
            dir.path(),
            &[("TAVRYNE_TEST_HOME", account.clone())],
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && !output.exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let seen = std::fs::read_to_string(&output).expect("the agent must write its environment");
        assert_eq!(seen, account.to_string_lossy());
        drop(client);
    }

    #[cfg(unix)]
    fn wait_for(client: &AcpClient, predicate: impl Fn(&AcpEvent) -> bool) -> Option<AcpEvent> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            match client.events().recv_timeout(Duration::from_millis(100)) {
                Ok(event) => {
                    if predicate(&event) {
                        return Some(event);
                    }
                }
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
            }
        }
        None
    }

    #[cfg(unix)]
    const AGENT: &str = r#"#!/bin/sh
while IFS= read -r line; do
  case "$line" in
    *'"initialize"'*)
      echo '{"jsonrpc":"2.0","id":1,"result":{"agentCapabilities":{"loadSession":true}}}'
      ;;
    *'"session/new"'*)
      echo '{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s1"}}'
      ;;
    *'"session/prompt"'*)
      echo '{"jsonrpc":"2.0","id":77,"method":"session/request_permission","params":{"toolCall":{"title":"Run the tests","kind":"execute","rawInput":{"command":"cargo test"}},"options":[{"optionId":"allow_once","name":"Allow once","kind":"allow_once"}]}}'
      IFS= read -r answer
      echo '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"thinking"}}}}'
      echo '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"hello"}}}}'
      echo '{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}'
      ;;
  esac
done
"#;

    #[cfg(unix)]
    #[test]
    fn a_scripted_agent_round_trips_events() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("agent.sh");
        std::fs::write(&script, AGENT).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let client =
            AcpClient::spawn("sh", &[script.to_string_lossy().into_owned()], dir.path(), &[])
                .unwrap();

        client.initialize().unwrap();
        assert!(
            wait_for(&client, |event| matches!(
                event,
                AcpEvent::Status(Status::Ready)
            ))
            .is_some(),
            "initialize must answer"
        );

        client.new_session().unwrap();
        assert_eq!(
            wait_for(&client, |event| matches!(event, AcpEvent::Session(_))),
            Some(AcpEvent::Session("s1".into()))
        );
        assert_eq!(client.session_id().as_deref(), Some("s1"));

        client.prompt("hi", &[]).unwrap();
        let event = wait_for(&client, |event| matches!(event, AcpEvent::Permission(_)))
            .expect("permission event");
        let AcpEvent::Permission(request) = event else {
            unreachable!()
        };
        assert_eq!(request.title, "Run the tests");
        client
            .respond_permission(request.rpc_id, Some("allow_once"))
            .unwrap();

        assert_eq!(
            wait_for(&client, |event| matches!(
                event,
                AcpEvent::Item(Item::Thought(_))
            )),
            Some(AcpEvent::Item(Item::Thought("thinking".into())))
        );
        assert_eq!(
            wait_for(&client, |event| matches!(
                event,
                AcpEvent::Item(Item::Text(_))
            )),
            Some(AcpEvent::Item(Item::Text("hello".into())))
        );
        assert_eq!(
            wait_for(&client, |event| matches!(event, AcpEvent::Done { .. })),
            Some(AcpEvent::Done { cancelled: false })
        );
        client.shutdown();
        assert!(!client.is_alive());
    }
}
