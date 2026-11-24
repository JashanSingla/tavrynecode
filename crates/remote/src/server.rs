//! The remote helper: it answers [`Request`]s over stdio or a TCP socket.
//!
//! The same code backs both transports. A request is a JSON frame; a write is
//! followed by a byte frame carrying the file body. Answers are one JSON frame
//! and, for reads, a byte frame as well.

use std::io::{BufReader, BufWriter, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::Serialize;
use serde_json::json;

use crate::error::{RemoteError, Result};
use crate::proto::{
    DirEntry, FRAME_BYTES, FRAME_JSON, FileHitsWire, GitWire, Hello, HitWire, PROTOCOL_VERSION,
    Request, Response, SearchWire, Stat, read_frame, write_frame,
};

/// Directory names a walk never enters.
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "__pycache__",
    ".venv",
    "venv",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".tox",
    "dist",
    ".next",
    ".idea",
    ".svn",
    ".hg",
];

/// Search never reads files larger than this.
const MAX_SEARCH_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// Search stops after this many matching lines.
const MAX_SEARCH_HITS: usize = 5_000;

/// A listing never returns more entries than this.
const MAX_LIST_ENTRIES: usize = 10_000;

/// A scan never returns more files than this, whatever the caller asks for.
const MAX_SCAN_FILES: usize = 200_000;

/// How much of a matching line a preview shows.
const PREVIEW_WIDTH: usize = 160;

/// How much context a preview keeps before the match.
const PREVIEW_BEFORE: usize = 40;

/// The answer to one request: a JSON response plus an optional byte body.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// The JSON frame to send first.
    pub json: Response,
    /// A byte frame to send after the JSON frame, for reads.
    pub bytes: Option<Vec<u8>>,
}

impl Answer {
    fn json(value: impl Serialize) -> Self {
        Self {
            json: Response::json(value),
            bytes: None,
        }
    }

    fn bytes(bytes: Vec<u8>) -> Self {
        Self {
            json: Response::bytes(),
            bytes: Some(bytes),
        }
    }
}

/// Run one request. This is pure apart from the filesystem and Git access the
/// request itself asks for.
///
/// `body` is the byte frame that follows a [`Request::Write`]; every other
/// request ignores it.
pub fn handle_request(req: Request, body: Option<Vec<u8>>) -> Result<Answer> {
    Ok(match req {
        Request::Hello => Answer::json(hello()),
        Request::Ping => Answer::json(json!({ "pong": true })),
        Request::List { path } => Answer::json(list(&path)?),
        Request::Scan { root, max } => Answer::json(scan(&root, max)),
        Request::Stat { path } => Answer::json(stat(&path)),
        Request::Read { path, limit } => Answer::bytes(read_file(&path, limit)?),
        Request::Write { path, crlf } => {
            let Some(mut bytes) = body else {
                return Err(RemoteError::protocol("no bytes followed the write"));
            };
            if crlf {
                let text = String::from_utf8_lossy(&bytes)
                    .replace("\r\n", "\n")
                    .replace('\n', "\r\n");
                bytes = text.into_bytes();
            }
            write_file(&path, &bytes)?;
            Answer::json(json!({ "written": bytes.len() }))
        }
        Request::Search {
            root,
            query,
            match_case,
            whole_word,
        } => Answer::json(search(&root, &query, match_case, whole_word)),
        Request::Git { cwd, args, input } => Answer::json(git(&cwd, &args, input.as_deref())),
    })
}

/// Serve requests on stdin and stdout until stdin closes.
pub fn serve_stdio() -> Result<()> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut input = BufReader::new(stdin.lock());
    let mut out = BufWriter::new(stdout.lock());
    let result = serve_connection(&mut input, &mut out);
    let flushed = out.flush();
    result?;
    flushed?;
    Ok(())
}

/// Accept loopback (or any) connections until `shutdown` is set.
///
/// Each connection is served on its own thread, so one idle client cannot stop
/// another from connecting. The listener itself is non-blocking and checks the
/// flag every few milliseconds.
pub fn serve_listener(listener: TcpListener, shutdown: Arc<AtomicBool>) -> Result<()> {
    listener.set_nonblocking(true)?;
    while !shutdown.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false)?;
                let _ = stream.set_nodelay(true);
                thread::Builder::new()
                    .name("tavryne-remote-connection".to_string())
                    .spawn(move || {
                        let _ = serve_stream(stream);
                    })?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// A running loopback server.
///
/// Dropping the handle asks the accept loop to stop and waits for it. Client
/// threads finish on their own when their connections close.
#[derive(Debug)]
pub struct ServerHandle {
    addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ServerHandle {
    /// The bound loopback address, including the real port when 0 was asked for.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The bound port.
    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    /// Ask the accept loop to stop. It exits within a few milliseconds.
    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::Relaxed);
    }

    /// Stop the accept loop and wait for its thread.
    pub fn join(&mut self) {
        self.shutdown();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }

    /// Whether the accept thread has already finished.
    pub fn is_finished(&self) -> bool {
        self.thread
            .as_ref()
            .map(JoinHandle::is_finished)
            .unwrap_or(true)
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.join();
    }
}

/// Bind `127.0.0.1:port` and serve it on a background thread.
///
/// A `port` of 0 picks a free port, readable through [`ServerHandle::port`].
pub fn spawn_server(port: u16) -> Result<ServerHandle> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let addr = listener.local_addr()?;
    let shutdown = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&shutdown);
    let thread = thread::Builder::new()
        .name("tavryne-remote-server".to_string())
        .spawn(move || {
            let _ = serve_listener(listener, flag);
        })?;
    Ok(ServerHandle {
        addr,
        shutdown,
        thread: Some(thread),
    })
}

fn serve_stream(stream: TcpStream) -> Result<()> {
    let mut reader = stream.try_clone()?;
    let mut writer = stream;
    serve_connection(&mut reader, &mut writer)
}

fn serve_connection<R: Read, W: Write>(input: &mut R, out: &mut W) -> Result<()> {
    loop {
        let frame = match read_frame(input) {
            Ok(Some(frame)) => frame,
            Ok(None) => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let (kind, payload) = frame;
        if kind != FRAME_JSON {
            send(out, &Response::error("expected a JSON request"))?;
            continue;
        }
        let req = match serde_json::from_slice::<Request>(&payload) {
            Ok(req) => req,
            Err(_) => {
                send(out, &Response::error("malformed request"))?;
                continue;
            }
        };
        let body = if matches!(req, Request::Write { .. }) {
            match read_frame(input) {
                Ok(Some((FRAME_BYTES, bytes))) => Some(bytes),
                Ok(Some(_)) => {
                    send(
                        out,
                        &Response::error("a write must be followed by a byte frame"),
                    )?;
                    continue;
                }
                Ok(None) => {
                    send(out, &Response::error("no bytes followed the write"))?;
                    return Ok(());
                }
                Err(e) => return Err(e.into()),
            }
        } else {
            None
        };
        match handle_request(req, body) {
            Ok(answer) => {
                send(out, &answer.json)?;
                if let Some(bytes) = answer.bytes {
                    write_frame(out, FRAME_BYTES, &bytes)?;
                }
            }
            Err(e) => send(out, &Response::error(e.to_string()))?,
        }
    }
}

fn send(out: &mut impl Write, response: &Response) -> Result<()> {
    let payload = serde_json::to_vec(response)?;
    write_frame(out, FRAME_JSON, &payload)?;
    Ok(())
}

fn hello() -> Hello {
    Hello {
        protocol: PROTOCOL_VERSION,
        build: env!("CARGO_PKG_VERSION").to_string(),
        platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        home: crate::paths::home_dir()
            .map(|home| home.to_string_lossy().into_owned())
            .unwrap_or_default(),
    }
}

fn list(path: &str) -> Result<Vec<DirEntry>> {
    let mut out: Vec<DirEntry> = std::fs::read_dir(path)?
        .flatten()
        .map(|entry| {
            let meta = entry.metadata().ok();
            DirEntry {
                name: entry.file_name().to_string_lossy().into_owned(),
                is_dir: meta.as_ref().map(|m| m.is_dir()).unwrap_or(false),
                len: meta.map(|m| m.len()).unwrap_or(0),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out.truncate(MAX_LIST_ENTRIES);
    Ok(out)
}

fn scan(root: &str, max: usize) -> Vec<String> {
    let max = max.min(MAX_SCAN_FILES);
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::from(root)];
    while let Some(dir) = stack.pop() {
        if out.len() >= max {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if out.len() >= max {
                break;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                let name = entry.file_name();
                if !SKIP_DIRS
                    .iter()
                    .any(|skip| name.to_string_lossy().eq_ignore_ascii_case(skip))
                {
                    stack.push(entry.path());
                }
            } else if file_type.is_file() {
                out.push(entry.path().to_string_lossy().into_owned());
            }
        }
    }
    out.sort();
    out
}

fn stat(path: &str) -> Stat {
    match std::fs::metadata(path) {
        Ok(meta) => Stat {
            exists: true,
            is_dir: meta.is_dir(),
            is_file: meta.is_file(),
            len: meta.len(),
        },
        Err(_) => Stat::default(),
    }
}

fn read_file(path: &str, limit: u64) -> Result<Vec<u8>> {
    let mut file = std::fs::File::open(path)?;
    let mut buf = Vec::new();
    Read::by_ref(&mut file).take(limit).read_to_end(&mut buf)?;
    Ok(buf)
}

fn write_file(path: &str, bytes: &[u8]) -> Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let target = Path::new(path);
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let pid = std::process::id();
    for _ in 0..16 {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let temp = target.with_file_name(format!(".{name}.tavryne-tmp-{pid}-{seq}"));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&temp) {
            Ok(mut file) => {
                if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
                    let _ = std::fs::remove_file(&temp);
                    return Err(e.into());
                }
                drop(file);
                return std::fs::rename(&temp, target).map_err(|e| {
                    let _ = std::fs::remove_file(&temp);
                    RemoteError::from(e)
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(RemoteError::message("could not create a unique temp file"))
}

fn search(root: &str, query: &str, match_case: bool, whole_word: bool) -> SearchWire {
    let needle = if match_case {
        query.to_string()
    } else {
        query.to_lowercase()
    };
    let mut out = SearchWire::default();
    if needle.is_empty() {
        return out;
    }
    let mut stack = vec![PathBuf::from(root)];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = entries.filter_map(|entry| entry.ok()).collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries.iter().rev() {
            if entry.file_type().is_ok_and(|file_type| file_type.is_dir()) {
                let name = entry.file_name();
                if !SKIP_DIRS
                    .iter()
                    .any(|skip| name.to_string_lossy().eq_ignore_ascii_case(skip))
                {
                    stack.push(entry.path());
                }
            }
        }
        for entry in &entries {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() || meta.len() > MAX_SEARCH_FILE_BYTES {
                continue;
            }
            let Ok(bytes) = std::fs::read(entry.path()) else {
                continue;
            };
            if bytes[..bytes.len().min(8192)].contains(&0) {
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            let mut hits = Vec::new();
            for (number, line) in text.lines().enumerate() {
                let hay = if match_case {
                    std::borrow::Cow::Borrowed(line)
                } else {
                    std::borrow::Cow::Owned(line.to_lowercase())
                };
                if let Some(at) = find_match(&hay, &needle, whole_word) {
                    let chars = hay[..at].chars().count();
                    hits.push(HitWire {
                        line: number as u32 + 1,
                        text: preview(line, chars),
                    });
                    out.total += 1;
                    if out.total >= MAX_SEARCH_HITS {
                        out.truncated = true;
                        break;
                    }
                }
            }
            if !hits.is_empty() {
                out.files.push(FileHitsWire {
                    path: entry.path().to_string_lossy().into_owned(),
                    hits,
                });
            }
            if out.truncated {
                return out;
            }
        }
    }
    out
}

fn find_match(hay: &str, needle: &str, whole_word: bool) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    let mut from = 0;
    while let Some(offset) = hay[from..].find(needle) {
        let at = from + offset;
        if !whole_word {
            return Some(at);
        }
        let before = hay[..at].chars().next_back();
        let after = hay[at + needle.len()..].chars().next();
        let is_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        if !is_word(before) && !is_word(after) {
            return Some(at);
        }
        from = at + needle.len().max(1);
        if from >= hay.len() {
            break;
        }
    }
    None
}

fn preview(line: &str, match_char: usize) -> String {
    let indent = line.chars().take_while(|c| c.is_whitespace()).count();
    let text: Vec<char> = line.chars().skip(indent).collect();
    let at = match_char.saturating_sub(indent);
    if text.len() <= PREVIEW_WIDTH {
        return text.into_iter().collect();
    }
    let start = at
        .saturating_sub(PREVIEW_BEFORE)
        .min(text.len().saturating_sub(PREVIEW_WIDTH));
    let mut out: String = text[start..(start + PREVIEW_WIDTH).min(text.len())]
        .iter()
        .collect();
    if start > 0 {
        out.insert(0, '…');
    }
    out
}

fn git(cwd: &str, args: &[String], input: Option<&str>) -> GitWire {
    use std::process::Stdio;
    let mut command = std::process::Command::new("git");
    command
        .args(args)
        .current_dir(cwd)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => {
            return GitWire {
                success: false,
                stdout: String::new(),
                stderr: format!("git could not start: {e}"),
            };
        }
    };
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        let _ = stdin.write_all(text.as_bytes());
    }
    match child.wait_with_output() {
        Ok(output) => GitWire {
            success: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        },
        Err(e) => GitWire {
            success: false,
            stdout: String::new(),
            stderr: e.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{read_frame as read, write_frame as write};

    fn path_text(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    fn value<T: serde::de::DeserializeOwned>(answer: &Answer) -> T {
        let value = answer.json.json.clone().expect("a JSON payload");
        serde_json::from_value(value).unwrap()
    }

    fn git_missing(out: &GitWire) -> bool {
        !out.success && out.stderr.contains("git could not start")
    }

    #[test]
    fn a_write_is_atomic_and_a_read_honours_its_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = path_text(&dir.path().join("a.txt"));
        let answer = handle_request(
            Request::Write {
                path: path.clone(),
                crlf: false,
            },
            Some(b"one\ntwo\n".to_vec()),
        )
        .unwrap();
        assert!(answer.json.ok, "{:?}", answer.json);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\ntwo\n");

        let read = handle_request(
            Request::Read {
                path: path.clone(),
                limit: 4,
            },
            None,
        )
        .unwrap();
        assert_eq!(read.bytes.as_deref(), Some(b"one\n".as_slice()));
        assert!(read.json.ok);

        let all = handle_request(
            Request::Read {
                path: path.clone(),
                limit: 1024,
            },
            None,
        )
        .unwrap();
        assert_eq!(all.bytes.as_deref(), Some(b"one\ntwo\n".as_slice()));
    }

    #[test]
    fn a_crlf_write_converts_lone_newlines() {
        let dir = tempfile::tempdir().unwrap();
        let path = path_text(&dir.path().join("crlf.txt"));
        handle_request(
            Request::Write {
                path: path.clone(),
                crlf: true,
            },
            Some(b"one\r\ntwo\n".to_vec()),
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\r\ntwo\r\n");
    }

    #[test]
    fn a_write_without_a_body_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let err = handle_request(
            Request::Write {
                path: path_text(&dir.path().join("x.txt")),
                crlf: false,
            },
            None,
        )
        .unwrap_err();
        assert!(err.to_string().contains("no bytes"), "{err}");
    }

    #[test]
    fn stat_reports_missing_paths_without_failing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, b"hello").unwrap();

        let answer = handle_request(
            Request::Stat {
                path: path_text(&file),
            },
            None,
        )
        .unwrap();
        let stat: Stat = value(&answer);
        assert!(stat.exists && stat.is_file && !stat.is_dir);
        assert_eq!(stat.len, 5);

        let answer = handle_request(
            Request::Stat {
                path: path_text(&dir.path().join("nope")),
            },
            None,
        )
        .unwrap();
        let stat: Stat = value(&answer);
        assert_eq!(stat, Stat::default());
    }

    #[test]
    fn a_listing_puts_folders_first() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("zzz")).unwrap();
        std::fs::write(dir.path().join("aaa.txt"), b"x").unwrap();
        let answer = handle_request(
            Request::List {
                path: path_text(dir.path()),
            },
            None,
        )
        .unwrap();
        let entries: Vec<DirEntry> = value(&answer);
        assert!(entries[0].is_dir, "{entries:?}");
        assert_eq!(entries[1].name, "aaa.txt");
    }

    #[test]
    fn a_scan_lists_files_and_stops_at_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("a.txt"), b"x").unwrap();
        std::fs::write(dir.path().join("sub").join("b.txt"), b"x").unwrap();
        for skip in ["node_modules", ".git", "target"] {
            let folder = dir.path().join(skip);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("noise.js"), b"x").unwrap();
        }

        let answer = handle_request(
            Request::Scan {
                root: path_text(dir.path()),
                max: 100,
            },
            None,
        )
        .unwrap();
        let all: Vec<String> = value(&answer);
        assert_eq!(all.len(), 2, "{all:?}");
        assert!(
            all.iter().any(|p| Path::new(p).ends_with("sub/b.txt")),
            "{all:?}"
        );
        assert!(all.iter().all(|p| !p.contains("node_modules")), "{all:?}");

        let answer = handle_request(
            Request::Scan {
                root: path_text(dir.path()),
                max: 1,
            },
            None,
        )
        .unwrap();
        let one: Vec<String> = value(&answer);
        assert_eq!(one.len(), 1, "{one:?}");

        let answer = handle_request(
            Request::Scan {
                root: path_text(dir.path()),
                max: 0,
            },
            None,
        )
        .unwrap();
        let none: Vec<String> = value(&answer);
        assert!(none.is_empty());
    }

    #[test]
    fn search_respects_case_and_whole_words() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("a.txt"),
            b"needle in a haystack\nconcat here\nCat and cat\nCat only\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("b.txt"), b"nothing\n").unwrap();

        let answer = handle_request(
            Request::Search {
                root: path_text(dir.path()),
                query: "needle".into(),
                match_case: false,
                whole_word: false,
            },
            None,
        )
        .unwrap();
        let hits: SearchWire = value(&answer);
        assert_eq!(hits.total, 1, "{hits:?}");
        assert_eq!(hits.files[0].hits[0].line, 1);

        let answer = handle_request(
            Request::Search {
                root: path_text(dir.path()),
                query: "cat".into(),
                match_case: false,
                whole_word: true,
            },
            None,
        )
        .unwrap();
        let hits: SearchWire = value(&answer);
        assert_eq!(hits.total, 2, "{hits:?}");

        let answer = handle_request(
            Request::Search {
                root: path_text(dir.path()),
                query: "cat".into(),
                match_case: true,
                whole_word: true,
            },
            None,
        )
        .unwrap();
        let hits: SearchWire = value(&answer);
        assert_eq!(hits.total, 1, "{hits:?}");
    }

    #[test]
    fn search_stops_at_the_hit_cap_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let mut body = String::new();
        for _ in 0..MAX_SEARCH_HITS + 10 {
            body.push_str("hit\n");
        }
        std::fs::write(dir.path().join("many.txt"), body).unwrap();
        let answer = handle_request(
            Request::Search {
                root: path_text(dir.path()),
                query: "hit".into(),
                match_case: false,
                whole_word: false,
            },
            None,
        )
        .unwrap();
        let hits: SearchWire = value(&answer);
        assert!(hits.truncated, "{hits:?}");
        assert_eq!(hits.total, MAX_SEARCH_HITS);
    }

    #[test]
    fn hello_and_ping_answer() {
        let answer = handle_request(Request::Hello, None).unwrap();
        let hello: Hello = value(&answer);
        assert_eq!(hello.protocol, PROTOCOL_VERSION);
        assert!(!hello.build.is_empty());
        assert!(hello.platform.contains('-'), "{}", hello.platform);

        let answer = handle_request(Request::Ping, None).unwrap();
        assert!(answer.json.ok);
        assert_eq!(answer.json.json, Some(json!({ "pong": true })));
    }

    #[test]
    fn a_listing_of_a_missing_folder_is_an_error() {
        let err = handle_request(
            Request::List {
                path: "/nope/not/here".into(),
            },
            None,
        )
        .unwrap_err();
        assert!(matches!(err, RemoteError::Io(_)), "{err:?}");
    }

    #[test]
    fn a_whole_word_match_skips_a_prefix() {
        assert_eq!(find_match("cheating cat", "cat", true), Some(9));
        assert_eq!(find_match("concat", "cat", true), None);
        assert_eq!(find_match("concat", "cat", false), Some(3));
    }

    #[test]
    fn a_long_line_is_cut_around_the_match() {
        let line = format!("{}{}NEEDLE{}", "a".repeat(300), "  ", "b".repeat(300));
        let preview = preview(&line, 300);
        assert!(preview.starts_with('…'), "{preview}");
        assert!(preview.contains("NEEDLE"), "{preview}");
        assert_eq!(preview.chars().count(), 161);
    }

    #[test]
    fn git_receives_stdin_when_input_is_given() {
        let dir = tempfile::tempdir().unwrap();
        let args = vec!["hash-object".to_string(), "--stdin".to_string()];
        let out = git(&path_text(dir.path()), &args, Some("hello\n"));
        if git_missing(&out) {
            eprintln!("git is not on PATH; skipping");
            return;
        }
        assert!(out.success, "{out:?}");
        assert_eq!(
            out.stdout.trim(),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
    }

    #[test]
    fn git_with_no_input_sees_eof() {
        let dir = tempfile::tempdir().unwrap();
        let args = vec!["hash-object".to_string(), "--stdin".to_string()];
        let out = git(&path_text(dir.path()), &args, None);
        if git_missing(&out) {
            eprintln!("git is not on PATH; skipping");
            return;
        }
        assert!(out.success, "{out:?}");
        assert_eq!(
            out.stdout.trim(),
            "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391"
        );
    }

    fn ask(stream: &mut TcpStream, req: &Request) -> Response {
        let payload = serde_json::to_vec(req).unwrap();
        write(stream, FRAME_JSON, &payload).unwrap();
        let (kind, payload) = read(stream).unwrap().expect("a frame");
        assert_eq!(kind, FRAME_JSON);
        serde_json::from_slice(&payload).unwrap()
    }

    #[test]
    fn a_loopback_server_answers_a_tcp_client() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, b"over tcp\n").unwrap();

        let mut server = spawn_server(0).unwrap();
        assert_ne!(server.port(), 0);
        let mut stream = TcpStream::connect(server.addr()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .unwrap();

        let hello = ask(&mut stream, &Request::Hello);
        assert!(hello.ok, "{hello:?}");
        let hello: Hello = serde_json::from_value(hello.json.unwrap()).unwrap();
        assert_eq!(hello.protocol, PROTOCOL_VERSION);

        let read_response = ask(
            &mut stream,
            &Request::Read {
                path: path_text(&file),
                limit: 64,
            },
        );
        assert!(read_response.ok, "{read_response:?}");
        let (kind, bytes) = read(&mut stream).unwrap().expect("a body frame");
        assert_eq!(kind, FRAME_BYTES);
        assert_eq!(bytes, b"over tcp\n");

        let missing = ask(
            &mut stream,
            &Request::List {
                path: "/nope/not/here".into(),
            },
        );
        assert!(!missing.ok);
        assert!(missing.error.is_some());

        drop(stream);
        server.join();
    }
}
