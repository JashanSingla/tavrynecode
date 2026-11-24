//! A blocking remote-workspace client.
//!
//! The client speaks the frame protocol over any pair of `Read` and `Write`
//! handles. The two constructors cover the useful cases: a child helper over
//! stdio (SSH or WSL) and a direct loopback TCP connection.
//!
//! A background thread reads frames and forwards them to the caller, which
//! gives every read a timeout without needing an async runtime. A timeout
//! leaves the stream in an unknown state, so the client refuses further calls
//! instead of returning a frame that belongs to an earlier request.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::process::Child;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::error::{RemoteError, Result};
use crate::proto::{
    DirEntry, FRAME_BYTES, FRAME_JSON, GitWire, Hello, PROTOCOL_VERSION, Request, Response,
    SearchWire, Stat, read_frame, write_frame,
};

/// How long a call waits for an answer before giving up.
const DEFAULT_READ_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a write may block before giving up.
const DEFAULT_WRITE_TIMEOUT: Duration = Duration::from_secs(30);

/// One frame, or the reason the reader stopped.
enum Event {
    Frame(u8, Vec<u8>),
    Failed(io::Error),
}

/// Platform-specific adjustments a transport may support.
trait TransportControl: Send + Sync {
    fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()>;
    fn shutdown(&self);
}

struct SocketControl(TcpStream);

impl TransportControl for SocketControl {
    fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.0.set_write_timeout(timeout)
    }

    fn shutdown(&self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

/// A connected remote helper.
pub struct RemoteClient {
    output: Box<dyn Write + Send>,
    events: Receiver<Event>,
    reader: Option<JoinHandle<()>>,
    control: Option<Arc<dyn TransportControl>>,
    child: Option<Child>,
    read_timeout: Duration,
    write_timeout: Duration,
    poisoned: bool,
    /// The helper's build string, from the hello handshake.
    pub build: String,
    /// The helper's platform, from the hello handshake.
    pub platform: String,
    /// The helper user's home directory, from the hello handshake.
    pub home: String,
    /// The distribution name when the caller connected through WSL.
    pub distro: String,
}

impl RemoteClient {
    /// Connect to a helper child over its stdin and stdout.
    ///
    /// The caller configures the child with piped stdin and stdout; stderr is
    /// left untouched. The hello handshake runs before this returns.
    pub fn over_stdio(child: Child) -> Result<Self> {
        Self::over_stdio_with_timeouts(child, DEFAULT_READ_TIMEOUT, DEFAULT_WRITE_TIMEOUT)
    }

    /// Like [`RemoteClient::over_stdio`] with explicit timeouts.
    ///
    /// A child's pipes cannot enforce a write timeout on every platform; the
    /// read timeout is always enforced.
    pub fn over_stdio_with_timeouts(
        mut child: Child,
        read_timeout: Duration,
        write_timeout: Duration,
    ) -> Result<Self> {
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(RemoteError::Spawn(
                "the helper was started without piped stdin and stdout".to_string(),
            ));
        };
        Self::start(
            Box::new(stdout),
            Box::new(stdin),
            None,
            Some(child),
            read_timeout,
            write_timeout,
        )
    }

    /// Connect directly to a helper listening on `addr`.
    pub fn connect_tcp(addr: impl ToSocketAddrs) -> Result<Self> {
        Self::connect_tcp_with_timeouts(addr, DEFAULT_READ_TIMEOUT, DEFAULT_WRITE_TIMEOUT)
    }

    /// Like [`RemoteClient::connect_tcp`] with explicit timeouts.
    pub fn connect_tcp_with_timeouts(
        addr: impl ToSocketAddrs,
        read_timeout: Duration,
        write_timeout: Duration,
    ) -> Result<Self> {
        let stream = TcpStream::connect(addr)?;
        let _ = stream.set_nodelay(true);
        stream.set_write_timeout(Some(write_timeout))?;
        let reader = stream.try_clone()?;
        let control: Arc<dyn TransportControl> = Arc::new(SocketControl(stream.try_clone()?));
        Self::start(
            Box::new(reader),
            Box::new(stream),
            Some(control),
            None,
            read_timeout,
            write_timeout,
        )
    }

    fn start(
        reader: Box<dyn Read + Send>,
        output: Box<dyn Write + Send>,
        control: Option<Arc<dyn TransportControl>>,
        child: Option<Child>,
        read_timeout: Duration,
        write_timeout: Duration,
    ) -> Result<Self> {
        let (sender, events) = mpsc::channel();
        let reader = thread::Builder::new()
            .name("tavryne-remote-reader".to_string())
            .spawn(move || read_loop(reader, sender))?;
        let mut client = Self {
            output,
            events,
            reader: Some(reader),
            control,
            child,
            read_timeout,
            write_timeout,
            poisoned: false,
            build: String::new(),
            platform: String::new(),
            home: String::new(),
            distro: String::new(),
        };
        client.handshake()?;
        Ok(client)
    }

    /// Send [`Request::Hello`] and return the helper's details.
    pub fn hello(&mut self) -> Result<Hello> {
        self.json(Request::Hello)
    }

    /// Check that the helper is alive.
    pub fn ping(&mut self) -> Result<()> {
        let _ = self.exchange(&Request::Ping, None)?;
        Ok(())
    }

    /// List the immediate children of a directory.
    pub fn list(&mut self, path: &str) -> Result<Vec<DirEntry>> {
        self.json(Request::List {
            path: path.to_string(),
        })
    }

    /// Walk a tree and list the files under it.
    pub fn scan(&mut self, root: &str, max: usize) -> Result<Vec<String>> {
        self.json(Request::Scan {
            root: root.to_string(),
            max,
        })
    }

    /// Stat a path. A missing path is reported in the [`Stat`], not as an error.
    pub fn stat(&mut self, path: &str) -> Result<Stat> {
        self.json(Request::Stat {
            path: path.to_string(),
        })
    }

    /// Read at most `limit` bytes of a file.
    pub fn read(&mut self, path: &str, limit: u64) -> Result<Vec<u8>> {
        let _header = self.exchange(
            &Request::Read {
                path: path.to_string(),
                limit,
            },
            None,
        )?;
        let (kind, bytes) = self.next_frame()?;
        if kind != FRAME_BYTES {
            self.poisoned = true;
            return Err(RemoteError::protocol(
                "the helper sent something other than a byte frame",
            ));
        }
        Ok(bytes)
    }

    /// Write a file through the helper.
    pub fn write(&mut self, path: &str, bytes: &[u8], crlf: bool) -> Result<()> {
        let request = Request::Write {
            path: path.to_string(),
            crlf,
        };
        let _ = self.exchange(&request, Some(bytes))?;
        Ok(())
    }

    /// Search a tree for a literal query.
    pub fn search(
        &mut self,
        root: &str,
        query: &str,
        match_case: bool,
        whole_word: bool,
    ) -> Result<SearchWire> {
        self.json(Request::Search {
            root: root.to_string(),
            query: query.to_string(),
            match_case,
            whole_word,
        })
    }

    /// Run Git in `cwd`, optionally feeding `input` on stdin.
    pub fn git<S: AsRef<str>>(
        &mut self,
        cwd: &str,
        args: &[S],
        input: Option<&str>,
    ) -> Result<GitWire> {
        let args = args.iter().map(|arg| arg.as_ref().to_string()).collect();
        self.json(Request::Git {
            cwd: cwd.to_string(),
            args,
            input: input.map(str::to_string),
        })
    }

    /// How long a read waits for the next frame.
    pub fn read_timeout(&self) -> Duration {
        self.read_timeout
    }

    /// Change the read timeout for later calls.
    pub fn set_read_timeout(&mut self, timeout: Duration) -> Result<()> {
        self.read_timeout = timeout;
        Ok(())
    }

    /// How long a write may block.
    pub fn write_timeout(&self) -> Duration {
        self.write_timeout
    }

    /// Change the write timeout for later calls.
    pub fn set_write_timeout(&mut self, timeout: Duration) -> Result<()> {
        if let Some(control) = &self.control {
            control.set_write_timeout(Some(timeout))?;
        }
        self.write_timeout = timeout;
        Ok(())
    }

    /// Whether the helper child has exited. Always `false` for TCP connections.
    pub fn exited(&mut self) -> bool {
        match self.child.as_mut() {
            Some(child) => matches!(child.try_wait(), Ok(Some(_)) | Err(_)),
            None => false,
        }
    }

    /// Whether a timeout has left the stream out of sync.
    pub fn is_poisoned(&self) -> bool {
        self.poisoned
    }

    fn handshake(&mut self) -> Result<()> {
        let hello: Hello = self.hello()?;
        if hello.protocol != PROTOCOL_VERSION {
            return Err(RemoteError::VersionMismatch {
                got: hello.protocol,
                expected: PROTOCOL_VERSION,
            });
        }
        self.build = hello.build;
        self.platform = hello.platform;
        self.home = hello.home;
        Ok(())
    }

    fn json<T: DeserializeOwned>(&mut self, request: Request) -> Result<T> {
        let value = self.exchange(&request, None)?;
        Ok(serde_json::from_value(value)?)
    }

    fn exchange(&mut self, request: &Request, body: Option<&[u8]>) -> Result<serde_json::Value> {
        let payload = serde_json::to_vec(request)?;
        self.send(FRAME_JSON, &payload)?;
        if let Some(body) = body {
            self.send(FRAME_BYTES, body)?;
        }
        self.read_json()
    }

    fn read_json(&mut self) -> Result<serde_json::Value> {
        let (kind, payload) = self.next_frame()?;
        if kind != FRAME_JSON {
            self.poisoned = true;
            return Err(RemoteError::protocol(
                "the helper sent something other than JSON",
            ));
        }
        let response: Response = match serde_json::from_slice(&payload) {
            Ok(response) => response,
            Err(e) => {
                self.poisoned = true;
                return Err(RemoteError::from(e));
            }
        };
        if !response.ok {
            return Err(RemoteError::Refused(
                response
                    .error
                    .unwrap_or_else(|| "the helper refused the request".to_string()),
            ));
        }
        Ok(response.json.unwrap_or(serde_json::Value::Null))
    }

    fn send(&mut self, kind: u8, payload: &[u8]) -> Result<()> {
        if self.poisoned {
            return Err(RemoteError::message(
                "the connection is out of sync after a timeout",
            ));
        }
        match write_frame(&mut self.output, kind, payload) {
            Ok(()) => Ok(()),
            Err(e) => {
                self.poisoned = true;
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) {
                    Err(RemoteError::timeout("write", self.write_timeout))
                } else {
                    Err(RemoteError::from(e))
                }
            }
        }
    }

    fn next_frame(&mut self) -> Result<(u8, Vec<u8>)> {
        if self.poisoned {
            return Err(RemoteError::message(
                "the connection is out of sync after a timeout",
            ));
        }
        match self.events.recv_timeout(self.read_timeout) {
            Ok(Event::Frame(kind, payload)) => Ok((kind, payload)),
            Ok(Event::Failed(e)) => {
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) {
                    Err(RemoteError::timeout("read", self.read_timeout))
                } else {
                    Err(RemoteError::from(e))
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                self.poisoned = true;
                Err(RemoteError::timeout("read", self.read_timeout))
            }
            Err(RecvTimeoutError::Disconnected) => Err(RemoteError::Closed),
        }
    }
}

impl std::fmt::Debug for RemoteClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteClient")
            .field("build", &self.build)
            .field("platform", &self.platform)
            .field("home", &self.home)
            .field("distro", &self.distro)
            .field("read_timeout", &self.read_timeout)
            .field("write_timeout", &self.write_timeout)
            .field("poisoned", &self.poisoned)
            .finish_non_exhaustive()
    }
}

impl Drop for RemoteClient {
    fn drop(&mut self) {
        if let Some(control) = &self.control {
            control.shutdown();
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn read_loop(mut reader: Box<dyn Read + Send>, sender: Sender<Event>) {
    loop {
        match read_frame(&mut reader) {
            Ok(Some((kind, payload))) => {
                if sender.send(Event::Frame(kind, payload)).is_err() {
                    return;
                }
            }
            Ok(None) => return,
            Err(e) => {
                let _ = sender.send(Event::Failed(e));
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::spawn_server;
    use std::net::TcpListener;
    use std::path::Path;

    fn text(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn a_loopback_client_round_trips_every_operation() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("a.txt"), b"needle in a haystack\n").unwrap();
        std::fs::write(dir.path().join("sub").join("b.txt"), b"nested\n").unwrap();
        let root = text(dir.path());

        let mut server = spawn_server(0).unwrap();
        let mut client = RemoteClient::connect_tcp(server.addr()).unwrap();
        assert_eq!(client.build, env!("CARGO_PKG_VERSION"));
        assert!(client.platform.contains('-'), "{}", client.platform);
        assert_eq!(client.distro, "");
        assert!(!client.exited());

        let hello = client.hello().unwrap();
        assert_eq!(hello.protocol, PROTOCOL_VERSION);
        client.ping().unwrap();

        let entries = client.list(&root).unwrap();
        assert!(entries[0].is_dir, "{entries:?}");
        assert!(entries.iter().any(|entry| entry.name == "a.txt"));

        let files = client.scan(&root, 100).unwrap();
        assert!(
            files.iter().any(|p| Path::new(p).ends_with("sub/b.txt")),
            "{files:?}"
        );

        let stat = client.stat(&text(&dir.path().join("sub"))).unwrap();
        assert!(stat.exists && stat.is_dir && !stat.is_file);

        let missing = client.stat(&text(&dir.path().join("nope"))).unwrap();
        assert!(!missing.exists);

        assert_eq!(
            client.read(&text(&dir.path().join("a.txt")), 64).unwrap(),
            b"needle in a haystack\n"
        );
        assert_eq!(
            client.read(&text(&dir.path().join("a.txt")), 6).unwrap(),
            b"needle"
        );

        client
            .write(&text(&dir.path().join("written.txt")), b"one\ntwo\n", false)
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("written.txt")).unwrap(),
            "one\ntwo\n"
        );

        let hits = client.search(&root, "needle", false, false).unwrap();
        assert_eq!(hits.total, 1);
        assert_eq!(hits.files[0].hits[0].line, 1);

        let error = client.list("/nope/not/here").unwrap_err();
        assert!(matches!(error, RemoteError::Refused(_)), "{error:?}");

        client.set_read_timeout(Duration::from_secs(5)).unwrap();
        client.set_write_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(client.read_timeout(), Duration::from_secs(5));
        assert_eq!(client.write_timeout(), Duration::from_secs(5));
        assert!(!client.is_poisoned());

        drop(client);
        server.join();
    }

    #[test]
    fn an_idle_server_times_out_a_read() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                thread::sleep(Duration::from_millis(300));
                drop(stream);
            }
        });

        let short = Duration::from_millis(50);
        let err = RemoteClient::connect_tcp_with_timeouts(addr, short, short).unwrap_err();
        assert!(matches!(err, RemoteError::Timeout { .. }), "{err:?}");
        server.join().unwrap();
    }

    #[test]
    fn a_refused_connection_is_an_error_not_a_panic() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let err = RemoteClient::connect_tcp(addr).unwrap_err();
        assert!(matches!(err, RemoteError::Io(_)), "{err:?}");
    }

    #[test]
    fn a_helper_without_piped_handles_is_refused() {
        let err = RemoteClient::over_stdio(
            std::process::Command::new("sh")
                .arg("-c")
                .arg("exit 0")
                .spawn()
                .unwrap(),
        )
        .unwrap_err();
        assert!(matches!(err, RemoteError::Spawn(_)), "{err:?}");
    }
}
