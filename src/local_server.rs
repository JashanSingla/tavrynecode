use futures::channel::mpsc::UnboundedSender;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_SERVERS: usize = 12;
const MAX_LOG_LINES: usize = 400;
const MAX_REQUEST_BYTES: u64 = 64 * 1024;
const PORT_ENV: &str = "TAVRYNECODE_SERVICE_PORT";
const TOKEN_ENV: &str = "TAVRYNECODE_SERVICE_TOKEN";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SavedServer {
    pub id: String,
    pub name: String,
    pub command: String,
    pub cwd: PathBuf,
    pub pid: u32,
    pub urls: Vec<String>,
    pub started_ms: u64,
}

#[derive(Clone, Debug)]
pub struct ServerSnapshot {
    pub id: String,
    pub name: String,
    pub command: String,
    pub cwd: PathBuf,
    pub pid: u32,
    pub running: bool,
    pub exit_code: Option<i32>,
    pub urls: Vec<String>,
    pub started_ms: u64,
}

struct ManagedServer {
    id: String,
    name: String,
    command: String,
    cwd: PathBuf,
    pid: u32,
    running: bool,
    adopted: bool,
    exit_code: Option<i32>,
    urls: Vec<String>,
    logs: VecDeque<String>,
    started_ms: u64,
    explicit_port: Option<u16>,
}

struct ServerState {
    next_id: u64,
    servers: Vec<Arc<Mutex<ManagedServer>>>,
}

pub struct LocalServerManager {
    state: Mutex<ServerState>,
    read_only: AtomicBool,
    allowed_roots: Mutex<Vec<PathBuf>>,
    port: u16,
    token: String,
    on_change: Mutex<Option<UnboundedSender<()>>>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn generate_token() -> String {
    let mut raw = [0u8; 24];
    let _ = getrandom::getrandom(&mut raw);
    hex::encode(raw)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn path_within_roots(dir: &Path, roots: &[PathBuf]) -> bool {
    let Ok(cand) = std::fs::canonicalize(dir) else {
        return false;
    };
    roots
        .iter()
        .any(|r| std::fs::canonicalize(r).is_ok_and(|cr| cand.starts_with(&cr)))
}

pub(crate) fn extract_local_urls(line: &str) -> Vec<String> {
    let clean = crate::proc::strip_ansi(line);
    let mut out = Vec::new();
    let bytes = clean.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let rest = &clean[i..];
        let scheme_len = if rest.starts_with("http://") {
            Some(7)
        } else if rest.starts_with("https://") {
            Some(8)
        } else {
            None
        };
        if let Some(slen) = scheme_len {
            let mut in_v6 = rest[slen..].starts_with('[');
            let mut token_end = rest.len();
            for (rel_ix, ch) in rest[slen..].char_indices() {
                if in_v6 {
                    if ch == ']' {
                        in_v6 = false;
                        continue;
                    }
                    if ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | ')' | '`') {
                        token_end = slen + rel_ix;
                        break;
                    }
                    continue;
                }
                if ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | ')' | ']' | '`') {
                    token_end = slen + rel_ix;
                    break;
                }
            }
            let raw = rest[..token_end].trim_end_matches(['.', ',', ';', ':']);
            if let Some(norm) = normalize_local_url(raw) {
                if !out.contains(&norm) {
                    out.push(norm);
                }
            }
            i += token_end.max(1);
            continue;
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    out
}

fn normalize_local_url(raw: &str) -> Option<String> {
    let (scheme, after) = raw.split_once("://")?;
    let scheme_low = scheme.to_ascii_lowercase();
    if scheme_low != "http" && scheme_low != "https" {
        return None;
    }
    let (authority, tail) = match after.find(['/', '?', '#']) {
        Some(ix) => (&after[..ix], &after[ix..]),
        None => (after, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let (h, rest) = inner.split_once(']')?;
        let p = rest.strip_prefix(':').and_then(|s| s.parse::<u16>().ok());
        (h.to_ascii_lowercase(), p)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        if let Ok(p) = p_str.parse::<u16>() {
            (h.to_ascii_lowercase(), Some(p))
        } else {
            (authority.to_ascii_lowercase(), None)
        }
    } else {
        (authority.to_ascii_lowercase(), None)
    };
    let is_local = matches!(host.as_str(), "localhost" | "127.0.0.1" | "0.0.0.0" | "::1" | "::")
        || host.ends_with(".local")
        || host.ends_with(".localhost")
        || host.ends_with(".test");
    if !is_local {
        return None;
    }
    let norm_host = match host.as_str() {
        "0.0.0.0" | "::" => "127.0.0.1".to_string(),
        "::1" => "[::1]".to_string(),
        _ => host,
    };
    let mut url = format!("{scheme_low}://{norm_host}");
    if let Some(p) = port {
        url.push(':');
        url.push_str(&p.to_string());
    }
    url.push_str(tail);
    Some(url)
}

fn url_port(url: &str) -> Option<u16> {
    let (scheme, after) = url.split_once("://")?;
    let authority = after.split(['/', '?', '#']).next().unwrap_or("");
    if let Some(inner) = authority.strip_prefix('[') {
        let (_, rest) = inner.split_once(']')?;
        return rest
            .strip_prefix(':')
            .and_then(|s| s.parse::<u16>().ok())
            .or(Some(if scheme.eq_ignore_ascii_case("https") { 443 } else { 80 }));
    }
    if let Some((_, p_str)) = authority.rsplit_once(':') {
        if let Ok(p) = p_str.parse::<u16>() {
            return Some(p);
        }
    }
    Some(if scheme.eq_ignore_ascii_case("https") { 443 } else { 80 })
}

fn port_listening(port: u16) -> bool {
    let v4 = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&v4, Duration::from_millis(120)).is_ok()
}

fn spawn_detached(command: &str, cwd: &Path) -> std::io::Result<Child> {
    let build = |#[allow(unused_variables)] breakaway: bool| {
        let mut cmd = crate::proc::shell_command(command);
        cmd.current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let mut flags = 0x0800_0000 | 0x0000_0200; // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
            if breakaway {
                flags |= 0x0100_0000; // CREATE_BREAKAWAY_FROM_JOB
            }
            cmd.creation_flags(flags);
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        cmd
    };

    match build(true).spawn() {
        Ok(child) => Ok(child),
        Err(e) if cfg!(windows) && e.kind() == std::io::ErrorKind::PermissionDenied => {
            build(false).spawn()
        }
        Err(e) => Err(e),
    }
}

impl LocalServerManager {
    pub fn new() -> Arc<Self> {
        let token = generate_token();
        let (port, listener) = match TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) {
            Ok(l) => {
                let p = l.local_addr().map(|a| a.port()).unwrap_or(0);
                (p, Some(l))
            }
            Err(_) => (0, None),
        };
        let mgr = Arc::new(Self {
            state: Mutex::new(ServerState {
                next_id: 1,
                servers: Vec::new(),
            }),
            read_only: AtomicBool::new(false),
            allowed_roots: Mutex::new(Vec::new()),
            port,
            token,
            on_change: Mutex::new(None),
        });
        if let Some(listener) = listener {
            let weak = Arc::downgrade(&mgr);
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else {
                        break;
                    };
                    let Some(mgr) = weak.upgrade() else {
                        break;
                    };
                    std::thread::spawn(move || mgr.handle_ipc_conn(stream));
                }
            });
        }
        mgr
    }

    pub fn set_on_change(&self, tx: UnboundedSender<()>) {
        if let Ok(mut g) = self.on_change.lock() {
            *g = Some(tx);
        }
    }

    fn emit_change(&self) {
        if let Ok(g) = self.on_change.lock() {
            if let Some(tx) = g.as_ref() {
                let _ = tx.unbounded_send(());
            }
        }
    }

    pub fn sync_policy(&self, read_only: bool, roots: Vec<PathBuf>) {
        self.read_only.store(read_only, Ordering::Release);
        if let Ok(mut g) = self.allowed_roots.lock() {
            *g = roots;
        }
    }

    pub fn mcp_server_entry(&self) -> Option<Value> {
        if self.port == 0 {
            return None;
        }
        let exe = crate::update::launch_exe()?;
        Some(json!({
            "name": "tavrynecode-local",
            "command": exe.to_string_lossy().into_owned(),
            "args": ["--local-server-mcp"],
            "env": [
                { "name": PORT_ENV, "value": self.port.to_string() },
                { "name": TOKEN_ENV, "value": self.token.clone() }
            ]
        }))
    }

    fn refresh_adopted(&self) {
        let mut changed = false;
        let entries: Vec<Arc<Mutex<ManagedServer>>> = self
            .state
            .lock()
            .map(|s| s.servers.clone())
            .unwrap_or_default();
        for entry in entries {
            if let Ok(mut s) = entry.lock() {
                if s.adopted && s.running && !crate::proc::pid_is_alive(s.pid) {
                    s.running = false;
                    changed = true;
                }
            }
        }
        if changed {
            self.emit_change();
        }
    }

    pub fn snapshot_running(&self) -> Vec<ServerSnapshot> {
        self.refresh_adopted();
        self.list_all().into_iter().filter(|s| s.running).collect()
    }

    pub fn list_all(&self) -> Vec<ServerSnapshot> {
        self.refresh_adopted();
        let entries: Vec<Arc<Mutex<ManagedServer>>> = self
            .state
            .lock()
            .map(|s| s.servers.clone())
            .unwrap_or_default();
        entries
            .into_iter()
            .filter_map(|e| {
                e.lock().ok().map(|s| ServerSnapshot {
                    id: s.id.clone(),
                    name: s.name.clone(),
                    command: s.command.clone(),
                    cwd: s.cwd.clone(),
                    pid: s.pid,
                    running: s.running,
                    exit_code: s.exit_code,
                    urls: s.urls.clone(),
                    started_ms: s.started_ms,
                })
            })
            .collect()
    }

    pub fn snapshot_for_restart(&self) -> Vec<SavedServer> {
        self.refresh_adopted();
        self.list_all()
            .into_iter()
            .filter(|s| s.running && crate::proc::pid_is_alive(s.pid))
            .map(|s| SavedServer {
                id: s.id,
                name: s.name,
                command: s.command,
                cwd: s.cwd,
                pid: s.pid,
                urls: s.urls,
                started_ms: s.started_ms,
            })
            .collect()
    }

    pub fn reattach(self: &Arc<Self>, saved: Vec<SavedServer>) {
        if saved.is_empty() {
            return;
        }
        let mut added = false;
        let Ok(mut st) = self.state.lock() else {
            return;
        };
        for item in saved {
            if !crate::proc::pid_is_alive(item.pid) {
                continue;
            }
            if st
                .servers
                .iter()
                .any(|e| e.lock().is_ok_and(|s| s.pid == item.pid && s.running))
            {
                continue;
            }
            let id = format!("srv-{}", st.next_id);
            st.next_id += 1;
            let entry = Arc::new(Mutex::new(ManagedServer {
                id,
                name: item.name,
                command: item.command,
                cwd: item.cwd,
                pid: item.pid,
                running: true,
                adopted: true,
                exit_code: None,
                urls: item.urls,
                logs: VecDeque::new(),
                started_ms: item.started_ms,
                explicit_port: None,
            }));
            st.servers.push(entry);
            added = true;
        }
        drop(st);
        if added {
            self.emit_change();
            let weak = Arc::downgrade(self);
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(5));
                let Some(mgr) = weak.upgrade() else {
                    break;
                };
                mgr.refresh_adopted();
                let any_adopted = mgr
                    .state
                    .lock()
                    .map(|s| {
                        s.servers
                            .iter()
                            .any(|e| e.lock().is_ok_and(|srv| srv.adopted && srv.running))
                    })
                    .unwrap_or(false);
                if !any_adopted {
                    break;
                }
            });
        }
    }

    pub fn stop_all(&self) {
        let _ = self.stop("all");
    }

    pub fn start(
        self: &Arc<Self>,
        command: &str,
        name: Option<&str>,
        cwd: Option<&Path>,
        explicit_port: Option<u16>,
        wait_ms: Option<u64>,
    ) -> Result<Value, String> {
        if self.read_only.load(Ordering::Acquire) {
            return Err("Local server control is disabled in read-only mode.".into());
        }
        let command = command.trim();
        if command.is_empty() {
            return Err("command must not be empty".into());
        }
        let roots = self
            .allowed_roots
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let resolved_cwd = match cwd {
            Some(p) => {
                if !p.is_dir() {
                    return Err(format!("cwd is not an existing directory: {}", p.display()));
                }
                if !roots.is_empty() && !path_within_roots(p, &roots) {
                    return Err(format!("cwd is outside workspace roots: {}", p.display()));
                }
                p.to_path_buf()
            }
            None => roots
                .first()
                .filter(|p| p.is_dir())
                .cloned()
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| PathBuf::from(".")),
        };
        let label = name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| {
                command
                    .split_whitespace()
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" ")
            });

        self.refresh_adopted();
        // Idempotent reuse if an identical server/name is already live.
        {
            let existing = self
                .state
                .lock()
                .map(|s| s.servers.clone())
                .unwrap_or_default();
            for entry in &existing {
                if let Ok(s) = entry.lock() {
                    if s.running
                        && (s.name.eq_ignore_ascii_case(&label)
                            || (s.command == command && s.cwd == resolved_cwd))
                    {
                        return Ok(json!({
                            "status": "already_running",
                            "already_running": true,
                            "id": s.id,
                            "name": s.name,
                            "pid": s.pid,
                            "running": true,
                            "ready": true,
                            "urls": s.urls,
                            "logs_tail": s.logs.iter().rev().take(20).cloned().collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>(),
                        }));
                    }
                }
            }
            let live_count = existing
                .iter()
                .filter(|e| e.lock().is_ok_and(|s| s.running))
                .count();
            if live_count >= MAX_SERVERS {
                return Err(format!(
                    "Maximum live local servers ({MAX_SERVERS}) reached. Stop one first."
                ));
            }
        }

        let mut child: Child = spawn_detached(command, &resolved_cwd)
            .map_err(|e| format!("Failed to start local server: {e}"))?;
        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let mut initial_urls = Vec::new();
        if let Some(p) = explicit_port {
            initial_urls.push(format!("http://127.0.0.1:{p}"));
        }

        let id = {
            let mut st = self.state.lock().map_err(|_| "server lock poisoned")?;
            let id = format!("srv-{}", st.next_id);
            st.next_id += 1;
            id
        };
        let entry = Arc::new(Mutex::new(ManagedServer {
            id: id.clone(),
            name: label,
            command: command.to_string(),
            cwd: resolved_cwd,
            pid,
            running: true,
            adopted: false,
            exit_code: None,
            urls: initial_urls,
            logs: VecDeque::with_capacity(64),
            started_ms: now_ms(),
            explicit_port,
        }));
        {
            let mut st = self.state.lock().map_err(|_| "server lock poisoned")?;
            // Keep inactive history compact.
            st.servers.retain(|e| e.lock().is_ok_and(|s| s.running));
            st.servers.push(entry.clone());
        }
        self.emit_change();

        if let Some(pipe) = stdout {
            self.spawn_pipe_reader(entry.clone(), pipe);
        }
        if let Some(pipe) = stderr {
            self.spawn_pipe_reader(entry.clone(), pipe);
        }
        let weak_exit = Arc::downgrade(self);
        let entry_exit = entry.clone();
        std::thread::spawn(move || {
            let code = child.wait().ok().and_then(|st| st.code());
            if let Ok(mut s) = entry_exit.lock() {
                s.running = false;
                s.exit_code = code;
            }
            if let Some(mgr) = weak_exit.upgrade() {
                mgr.emit_change();
            }
        });

        let wait_limit = Duration::from_millis(wait_ms.unwrap_or(3500).clamp(200, 15_000));
        let deadline = Instant::now() + wait_limit;
        let mut ready = false;
        while Instant::now() < deadline {
            let (is_running, candidate_ports) = match entry.lock() {
                Ok(s) => {
                    let mut ports: Vec<u16> = s.explicit_port.into_iter().collect();
                    for u in &s.urls {
                        if let Some(p) = url_port(u) {
                            if !ports.contains(&p) {
                                ports.push(p);
                            }
                        }
                    }
                    (s.running, ports)
                }
                Err(_) => (false, Vec::new()),
            };
            if !is_running {
                break;
            }
            if candidate_ports.iter().any(|&p| port_listening(p)) {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(120));
        }

        let snap = entry.lock().map_err(|_| "server entry lock poisoned")?;
        let tail: Vec<String> = snap
            .logs
            .iter()
            .rev()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        Ok(json!({
            "status": if snap.running { "running" } else { "exited" },
            "already_running": false,
            "id": snap.id,
            "name": snap.name,
            "pid": snap.pid,
            "running": snap.running,
            "ready": ready,
            "exit_code": snap.exit_code,
            "urls": snap.urls,
            "logs_tail": tail,
        }))
    }

    fn spawn_pipe_reader<R: Read + Send + 'static>(
        self: &Arc<Self>,
        entry: Arc<Mutex<ManagedServer>>,
        pipe: R,
    ) {
        let weak = Arc::downgrade(self);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(pipe);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                let Ok(n) = reader.read_until(b'\n', &mut buf) else {
                    break;
                };
                if n == 0 {
                    break;
                }
                let raw = String::from_utf8_lossy(&buf);
                let line = crate::proc::strip_ansi(raw.trim_end_matches(['\r', '\n']));
                if line.is_empty() {
                    continue;
                }
                let found_urls = extract_local_urls(&line);
                let mut url_added = false;
                if let Ok(mut s) = entry.lock() {
                    if s.logs.len() >= MAX_LOG_LINES {
                        s.logs.pop_front();
                    }
                    s.logs.push_back(line);
                    for u in found_urls {
                        if !s.urls.contains(&u) {
                            s.urls.push(u);
                            url_added = true;
                        }
                    }
                }
                if url_added {
                    if let Some(mgr) = weak.upgrade() {
                        mgr.emit_change();
                    }
                }
            }
        });
    }

    pub fn logs(&self, id: &str, tail: Option<usize>) -> Result<Value, String> {
        self.refresh_adopted();
        let want = tail.unwrap_or(80).clamp(1, MAX_LOG_LINES);
        let entry = self.find_entry(id)?;
        let s = entry.lock().map_err(|_| "server lock poisoned")?;
        let mut lines: Vec<String> = s
            .logs
            .iter()
            .rev()
            .take(want)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if lines.is_empty() && s.adopted {
            lines.push(format!(
                "Adopted live server (PID {}) after update restart; pre-restart log stream unavailable.",
                s.pid
            ));
        }
        Ok(json!({
            "id": s.id,
            "name": s.name,
            "pid": s.pid,
            "running": s.running,
            "urls": s.urls,
            "lines": lines,
        }))
    }

    pub fn stop(&self, id: &str) -> Result<Value, String> {
        let mut stopped = Vec::new();
        let entries: Vec<Arc<Mutex<ManagedServer>>> = self
            .state
            .lock()
            .map(|s| s.servers.clone())
            .unwrap_or_default();
        if id.eq_ignore_ascii_case("all") {
            for entry in entries {
                if let Ok(mut s) = entry.lock() {
                    if s.running {
                        let pid = s.pid;
                        s.running = false;
                        stopped.push(s.id.clone());
                        drop(s);
                        crate::proc::terminate_process_tree(pid);
                    }
                }
            }
        } else {
            let entry = self.find_entry(id)?;
            let mut s = entry.lock().map_err(|_| "server lock poisoned")?;
            let pid = s.pid;
            s.running = false;
            stopped.push(s.id.clone());
            drop(s);
            crate::proc::terminate_process_tree(pid);
        }
        self.emit_change();
        Ok(json!({ "stopped": stopped }))
    }

    fn find_entry(&self, id: &str) -> Result<Arc<Mutex<ManagedServer>>, String> {
        let st = self.state.lock().map_err(|_| "server lock poisoned")?;
        st.servers
            .iter()
            .find(|e| e.lock().is_ok_and(|s| s.id == id || s.name == id))
            .cloned()
            .ok_or_else(|| format!("Unknown local server '{id}'"))
    }

    fn handle_ipc_conn(self: Arc<Self>, mut stream: TcpStream) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
        let Ok(cloned) = stream.try_clone() else {
            return;
        };
        let mut line = String::new();
        let mut limited = BufReader::new(cloned).take(MAX_REQUEST_BYTES);
        if limited.read_line(&mut line).is_err() || line.trim().is_empty() {
            return;
        }
        let resp = match serde_json::from_str::<Value>(line.trim()) {
            Ok(req) => self.dispatch_ipc(&req),
            Err(e) => json!({ "ok": false, "error": format!("Invalid JSON: {e}") }),
        };
        let _ = writeln!(stream, "{resp}");
        let _ = stream.flush();
    }

    fn dispatch_ipc(self: &Arc<Self>, req: &Value) -> Value {
        let tok = req.get("token").and_then(Value::as_str).unwrap_or("");
        if !constant_time_eq(tok.as_bytes(), self.token.as_bytes()) {
            return json!({ "ok": false, "error": "Unauthorized" });
        }
        let action = req.get("action").and_then(Value::as_str).unwrap_or("");
        let res = match action {
            "start" => {
                let cmd = req.get("command").and_then(Value::as_str).unwrap_or("");
                let name = req.get("name").and_then(Value::as_str);
                let cwd = req.get("cwd").and_then(Value::as_str).map(PathBuf::from);
                let port = req.get("port").and_then(Value::as_u64).and_then(|p| u16::try_from(p).ok());
                let wait_ms = req.get("wait_ms").and_then(Value::as_u64);
                self.start(cmd, name, cwd.as_deref(), port, wait_ms)
            }
            "list" => {
                let items: Vec<Value> = self
                    .list_all()
                    .into_iter()
                    .map(|s| {
                        json!({
                            "id": s.id,
                            "name": s.name,
                            "command": s.command,
                            "cwd": s.cwd,
                            "pid": s.pid,
                            "running": s.running,
                            "exit_code": s.exit_code,
                            "urls": s.urls,
                        })
                    })
                    .collect();
                Ok(json!({ "servers": items }))
            }
            "logs" => {
                let id = req.get("id").and_then(Value::as_str).unwrap_or("");
                let tail = req
                    .get("tail")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize);
                self.logs(id, tail)
            }
            "stop" => {
                if self.read_only.load(Ordering::Acquire) {
                    Err("Local server control is disabled in read-only mode.".into())
                } else {
                    let id = req.get("id").and_then(Value::as_str).unwrap_or("");
                    self.stop(id)
                }
            }
            other => Err(format!("Unknown action '{other}'")),
        };
        match res {
            Ok(data) => json!({ "ok": true, "data": data }),
            Err(e) => json!({ "ok": false, "error": e }),
        }
    }
}

fn ipc_call(port: u16, token: &str, payload: Value) -> Result<Value, String> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream =
        TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| format!("Host IPC connect failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let mut body = payload.as_object().cloned().unwrap_or_default();
    body.insert("token".into(), Value::String(token.to_string()));
    let line = serde_json::to_string(&Value::Object(body)).map_err(|e| e.to_string())?;
    writeln!(stream, "{line}").map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;
    let mut reply = String::new();
    BufReader::new(stream)
        .read_line(&mut reply)
        .map_err(|e| format!("Host IPC read failed: {e}"))?;
    let v: Value = serde_json::from_str(reply.trim()).map_err(|e| format!("Invalid IPC reply: {e}"))?;
    if v.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(v.get("data").cloned().unwrap_or(Value::Null))
    } else {
        Err(v.get("error")
            .and_then(Value::as_str)
            .unwrap_or("Local server error")
            .to_string())
    }
}

fn mcp_tools_schema() -> Value {
    json!([
        {
            "name": "start_local_server",
            "description": "Start a persistent local backend or dev server (Laravel, Vite, Node, Python, etc.) owned by Tavryne Code so it stays alive across turns, cancellations, and restarts without blocking.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "Shell command to run (e.g. 'php artisan serve --host=127.0.0.1 --port=8000' or 'npm run dev')." },
                    "name": { "type": "string", "description": "Short label such as 'laravel' or 'vite'." },
                    "cwd": { "type": "string", "description": "Working directory path inside the workspace." },
                    "port": { "type": "integer", "description": "Optional expected TCP port to poll for readiness." },
                    "wait_ms": { "type": "integer", "description": "How long to wait for readiness or early crash (default 3500, max 15000)." }
                },
                "required": ["command"]
            }
        },
        {
            "name": "list_local_servers",
            "description": "List local servers managed by Tavryne Code with their status, PID, and detected URLs.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "local_server_logs",
            "description": "Read recent stdout/stderr log lines from a managed local server.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Server ID (e.g. 'srv-1') or name." },
                    "tail": { "type": "integer", "description": "Number of recent lines to return (default 80)." }
                },
                "required": ["id"]
            }
        },
        {
            "name": "stop_local_server",
            "description": "Stop a running managed local server (or pass 'all' to stop all of them).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Server ID, name, or 'all'." }
                },
                "required": ["id"]
            }
        }
    ])
}

fn handle_mcp_request(msg: &Value, port: u16, token: &str) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").unwrap_or(&Value::Null);

    let reply = match method {
        "initialize" => {
            let ver = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2024-11-05");
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": ver,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "tavrynecode-local", "version": crate::update::BUILD },
                    "instructions": "Use start_local_server to launch dev servers or backends (php artisan serve, npm run dev, vite, etc.) so they persist outside your command sandbox across turns and restarts."
                }
            })
        }
        "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": { "tools": mcp_tools_schema() }
        }),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").and_then(Value::as_object).cloned().unwrap_or_default();
            let action = match name {
                "start_local_server" => Some("start"),
                "list_local_servers" => Some("list"),
                "local_server_logs" => Some("logs"),
                "stop_local_server" => Some("stop"),
                _ => None,
            };
            let (payload, is_error) = match action {
                Some(act) => {
                    let mut req = args;
                    req.insert("action".into(), Value::String(act.into()));
                    match ipc_call(port, token, Value::Object(req)) {
                        Ok(v) => (v, false),
                        Err(e) => (json!({ "status": "error", "error": e }), true),
                    }
                }
                None => (json!({ "status": "error", "error": format!("Unknown tool '{name}'") }), true),
            };
            let text = serde_json::to_string_pretty(&payload).unwrap_or_default();
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [{ "type": "text", "text": text }],
                    "structuredContent": payload,
                    "isError": is_error,
                }
            })
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        }),
    };
    Some(reply)
}

pub fn mcp_cli() -> i32 {
    let port: u16 = std::env::var(PORT_ENV)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let token = std::env::var(TOKEN_ENV).unwrap_or_default();
    if port == 0 || token.is_empty() {
        eprintln!("tavrynecode --local-server-mcp: missing host IPC configuration");
        return 2;
    }
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();

    for line in BufReader::new(stdin.lock()).lines() {
        let Ok(raw) = line else {
            break;
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            let err = json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Parse error" } });
            let _ = writeln!(out, "{err}");
            let _ = out.flush();
            continue;
        };
        if let Some(reply) = handle_mcp_request(&msg, port, &token) {
            if writeln!(out, "{reply}").is_err() || out.flush().is_err() {
                break;
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::{extract_local_urls, LocalServerManager, SavedServer};
    use std::path::PathBuf;

    #[test]
    fn extract_local_urls_detects_and_normalizes_wildcard_hosts() {
        let line = "\u{1b}[32m  ➜  Local:\u{1b}[0m   http://0.0.0.0:5173/seller and http://[::]:8000/api";
        let urls = extract_local_urls(line);
        assert_eq!(
            urls,
            vec![
                "http://127.0.0.1:5173/seller",
                "http://127.0.0.1:8000/api",
            ]
        );
        assert_eq!(
            extract_local_urls("Server running on [http://127.0.0.1:8000]."),
            vec!["http://127.0.0.1:8000"]
        );
    }

    #[test]
    fn manager_start_list_logs_stop_and_read_only_guard() {
        let mgr = LocalServerManager::new();
        mgr.sync_policy(true, vec![std::env::temp_dir()]);
        let blocked = mgr.start("echo hi", Some("blocked"), Some(&std::env::temp_dir()), None, Some(200));
        assert!(blocked.is_err());

        mgr.sync_policy(false, vec![std::env::temp_dir()]);
        let cmd = if cfg!(windows) {
            "ping -n 30 127.0.0.1 >nul"
        } else {
            "sleep 30"
        };
        let started = mgr
            .start(cmd, Some("test-srv"), Some(&std::env::temp_dir()), None, Some(250))
            .expect("start server");
        let id = started["id"].as_str().unwrap().to_string();
        let pid = started["pid"].as_u64().unwrap() as u32;
        assert!(started["running"].as_bool().unwrap());
        assert!(crate::proc::pid_is_alive(pid));

        let listed = mgr.list_all();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].running);

        let logs = mgr.logs(&id, Some(20)).expect("logs");
        assert!(logs["lines"].is_array());

        let stopped = mgr.stop(&id).expect("stop");
        assert_eq!(stopped["stopped"].as_array().unwrap().len(), 1);
        std::thread::sleep(std::time::Duration::from_millis(120));
        assert!(!crate::proc::pid_is_alive(pid));
    }

    #[test]
    fn reattach_adopts_live_pid_and_drops_dead_pid() {
        let mgr = LocalServerManager::new();
        let live_pid = std::process::id();
        mgr.reattach(vec![
            SavedServer {
                id: "srv-1".into(),
                name: "live-self".into(),
                command: "self".into(),
                cwd: PathBuf::from("."),
                pid: live_pid,
                urls: vec!["http://127.0.0.1:8000".into()],
                started_ms: 1,
            },
            SavedServer {
                id: "srv-2".into(),
                name: "dead".into(),
                command: "dead".into(),
                cwd: PathBuf::from("."),
                pid: 999_999_999,
                urls: vec![],
                started_ms: 2,
            },
        ]);
        let list = mgr.list_all();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].pid, live_pid);
        assert_eq!(list[0].urls, vec!["http://127.0.0.1:8000"]);
    }
}
