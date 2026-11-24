//! Local preview server for HTML and Markdown documents.
//!
//! The server binds to loopback, serves files under the workspace root and
//! injects a reload script into HTML responses. `/__tavryne/wait?v=N` blocks
//! until the generation counter moves past `N`, which keeps the browser in
//! sync with edits without polling the whole document.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

/// A loopback HTTP server rooted at one folder.
pub struct PreviewServer {
    port: u16,
    root: Arc<Mutex<PathBuf>>,
    generation: Arc<(Mutex<u64>, Condvar)>,
    stop: Arc<AtomicBool>,
}

impl PreviewServer {
    /// Start a server on an ephemeral loopback port.
    pub fn start(root: impl AsRef<Path>) -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let root = Arc::new(Mutex::new(root.as_ref().to_path_buf()));
        let generation = Arc::new((Mutex::new(0u64), Condvar::new()));
        let stop = Arc::new(AtomicBool::new(false));
        {
            let root = Arc::clone(&root);
            let generation = Arc::clone(&generation);
            let stop = Arc::clone(&stop);
            thread::Builder::new()
                .name("tavryne-preview".into())
                .spawn(move || {
                    for stream in listener.incoming() {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let Ok(stream) = stream else {
                            continue;
                        };
                        let root = Arc::clone(&root);
                        let generation = Arc::clone(&generation);
                        let _ = thread::Builder::new()
                            .name("tavryne-preview-conn".into())
                            .spawn(move || {
                                let _ = serve(stream, &root, &generation);
                            });
                    }
                })?;
        }
        Ok(Self {
            port,
            root,
            generation,
            stop,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Retarget the server without restarting it.
    pub fn set_root(&self, root: impl AsRef<Path>) {
        if let Ok(mut value) = self.root.lock() {
            *value = root.as_ref().to_path_buf();
        }
        self.reload();
    }

    /// Ask open pages to reload.
    pub fn reload(&self) {
        let (lock, wake) = &*self.generation;
        if let Ok(mut value) = lock.lock() {
            *value = value.wrapping_add(1);
            wake.notify_all();
        }
    }

    /// URL for a file, or the root when the file is outside the folder.
    pub fn url_for(&self, file: Option<&Path>) -> String {
        let root = self
            .root
            .lock()
            .map(|root| root.clone())
            .unwrap_or_default();
        let relative = file
            .and_then(|file| file.strip_prefix(&root).ok())
            .map(|file| file.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let encoded = relative
            .split('/')
            .map(encode_segment)
            .collect::<Vec<_>>()
            .join("/");
        format!("http://127.0.0.1:{}/{}", self.port, encoded)
    }
}

impl Drop for PreviewServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn decode_path(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &text[index + 1..index + 3];
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs" | "cjs") => "text/javascript; charset=utf-8",
        Some("json" | "map") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("wasm") => "application/wasm",
        Some("md" | "txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn reply(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

fn serve(
    mut stream: TcpStream,
    root: &Mutex<PathBuf>,
    generation: &(Mutex<u64>, Condvar),
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut buffer = [0u8; 8192];
    let mut filled = 0;
    while filled < buffer.len() {
        let read = stream.read(&mut buffer[filled..])?;
        if read == 0 {
            break;
        }
        filled += read;
        if buffer[..filled]
            .windows(4)
            .any(|window| window == b"\r\n\r\n")
        {
            break;
        }
    }
    let head = String::from_utf8_lossy(&buffer[..filled]);
    let host_ok = head
        .lines()
        .find_map(|line| {
            line.split_once(':')
                .filter(|(name, _)| name.eq_ignore_ascii_case("host"))
                .map(|(_, value)| value.trim().to_string())
        })
        .is_some_and(|host| {
            let name = host.split(':').next().unwrap_or("");
            name.eq_ignore_ascii_case("127.0.0.1") || name.eq_ignore_ascii_case("localhost")
        });
    if !host_ok {
        reply(&mut stream, "403 Forbidden", "text/plain", b"Forbidden");
        return Ok(());
    }

    let target = head.split_whitespace().nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path == "/__tavryne/wait" {
        let seen = query
            .strip_prefix("v=")
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        let (lock, wake) = generation;
        let guard = match lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let (guard, _) =
            match wake.wait_timeout_while(guard, Duration::from_secs(25), |value| *value <= seen) {
                Ok(result) => result,
                Err(poisoned) => poisoned.into_inner(),
            };
        let current = *guard;
        drop(guard);
        reply(
            &mut stream,
            "200 OK",
            "text/plain",
            current.to_string().as_bytes(),
        );
        return Ok(());
    }

    let relative = decode_path(path.trim_start_matches('/'));
    let relative_path = Path::new(&relative);
    if relative_path
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        reply(&mut stream, "403 Forbidden", "text/plain", b"Forbidden");
        return Ok(());
    }

    let folder = match root.lock() {
        Ok(root) => root.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    };
    let mut file = folder.join(relative_path);
    if file.is_dir() {
        file = file.join("index.html");
    }
    let canonical_root = match std::fs::canonicalize(&folder) {
        Ok(path) => path,
        Err(_) => {
            reply(&mut stream, "403 Forbidden", "text/plain", b"Forbidden");
            return Ok(());
        }
    };
    if let Ok(canonical_file) = std::fs::canonicalize(&file) {
        if !canonical_file.starts_with(&canonical_root) {
            reply(&mut stream, "403 Forbidden", "text/plain", b"Forbidden");
            return Ok(());
        }
    }

    match std::fs::read(&file) {
        Ok(mut body) => {
            let kind = content_type(&file);
            if kind.starts_with("text/html") {
                let generation = generation.0.lock().map(|value| *value).unwrap_or_default();
                let script = format!(
                    "<script>(()=>{{let v={generation};const wait=()=>fetch('/__tavryne/wait?v='+v).then(r=>r.text()).then(t=>{{if(+t>v)location.reload();else wait()}}).catch(()=>setTimeout(wait,1500));wait()}})();</script>"
                );
                let html = String::from_utf8_lossy(&body);
                let injected = match html.rfind("</body>") {
                    Some(index) => format!("{}{}{}", &html[..index], script, &html[index..]),
                    None => format!("{html}{script}"),
                };
                body = injected.into_bytes();
            }
            reply(&mut stream, "200 OK", kind, &body);
        }
        Err(_) => {
            let escaped = relative.replace('&', "&amp;").replace('<', "&lt;");
            let body = format!(
                "<body style=\"font:14px system-ui;background:#1e1f22;color:#cfd2d8;padding:24px\">Not found: {escaped}</body>"
            );
            reply(
                &mut stream,
                "404 Not Found",
                "text/html; charset=utf-8",
                body.as_bytes(),
            );
        }
    }
    Ok(())
}

impl crate::Application {
    /// URL of the running preview, when one is active.
    pub fn preview_url(&self) -> Option<&str> {
        self.preview_url.as_deref()
    }

    pub fn preview_running(&self) -> bool {
        self.preview.is_some()
    }

    /// Start the preview server and open the page in the browser, or stop a
    /// running one.
    pub fn toggle_preview(&mut self) {
        if self.preview.is_some() {
            self.stop_preview();
            self.notify_info("Preview stopped");
            return;
        }
        let root = self
            .workspace()
            .map(|workspace| workspace.root().to_path_buf())
            .or_else(|| {
                self.active_tab()
                    .and_then(|tab| tab.path())
                    .and_then(|path| path.parent())
                    .map(std::path::Path::to_path_buf)
            });
        let Some(root) = root else {
            self.notify_warning("Open a folder before previewing");
            return;
        };
        match PreviewServer::start(&root) {
            Ok(server) => {
                let file = self.active_tab().and_then(|tab| tab.path());
                let url = server.url_for(file);
                self.preview_url = Some(url.clone());
                self.preview = Some(server);
                self.push_request(crate::AppRequest::OpenUrl(url));
                self.set_overlay(crate::state::Overlay::Preview);
            }
            Err(error) => self.notify_error(format!("Could not start the preview: {error}")),
        }
    }

    /// Ask the open pages to reload.
    pub fn reload_preview(&mut self) {
        let Some(server) = self.preview.as_ref() else {
            self.notify_warning("The preview is not running");
            return;
        };
        let file = self.active_tab().and_then(|tab| tab.path());
        let url = server.url_for(file);
        server.reload();
        self.preview_url = Some(url);
        self.notify_info("Preview reloaded");
    }

    /// Open the current preview URL in the default browser.
    pub fn open_preview(&mut self) {
        if let Some(url) = self.preview_url.clone() {
            self.push_request(crate::AppRequest::OpenUrl(url));
        }
    }

    /// Stop the preview server.
    pub fn stop_preview(&mut self) {
        self.preview = None;
        self.preview_url = None;
        if self.overlay() == crate::state::Overlay::Preview {
            self.close_overlay();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PreviewServer, decode_path};
    use std::io::{Read, Write};

    fn get(port: u16, path: &str) -> String {
        request(port, path, &format!("127.0.0.1:{port}"))
    }

    fn request(port: u16, path: &str, host: &str) -> String {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn serves_and_injects() {
        let dir = std::env::temp_dir().join("tavryne-preview-test");
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("index.html"), "<html><body>hello</body></html>").unwrap();
        let server = PreviewServer::start(&dir).unwrap();
        let page = get(server.port(), "/");
        assert!(page.starts_with("HTTP/1.1 200"));
        assert!(page.contains("/__tavryne/wait"));
        assert!(get(server.port(), "/../secret").starts_with("HTTP/1.1 403"));
        assert!(request(server.port(), "/", "evil.example").starts_with("HTTP/1.1 403"));
    }

    #[test]
    fn reload_wakes_waiters() {
        let dir = std::env::temp_dir().join("tavryne-preview-reload");
        let _ = std::fs::create_dir_all(&dir);
        let server = PreviewServer::start(&dir).unwrap();
        let port = server.port();
        let waiter = std::thread::spawn(move || get(port, "/__tavryne/wait?v=0"));
        std::thread::sleep(std::time::Duration::from_millis(150));
        server.reload();
        assert!(waiter.join().unwrap().ends_with("\r\n\r\n1"));
    }

    #[test]
    fn encodes_and_decodes() {
        assert_eq!(decode_path("my%20page.html"), "my page.html");
        assert_eq!(decode_path("a%2Fb"), "a/b");
        assert_eq!(decode_path("100%"), "100%");
    }
}
