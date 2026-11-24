//! The live session engine.
//!
//! A [`Session`] is either the host or a peer. Hosts own the authoritative text
//! and revision counter for every open file and accept TCP connections sealed
//! with the invite secret. Peers keep a shadow copy, send optimistic local
//! edits, and rebase incoming operations with [`crate::ot::Client`].
//!
//! Network I/O runs on background threads so [`Session::poll`] and
//! [`Session::recv`] only deliver semantic events. Every piece of shared state
//! sits behind one mutex; no `unsafe` is involved.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, unbounded};

use crate::crypto::{FrameCodec, Invite, SECRET_LEN, Secret, new_secret};
use crate::error::{CollabError, Result};
use crate::ot::{Client, Op, Server};
use crate::page::{PeerState, Role, SessionEvent, ShareStatus};
use crate::proto::{AiInfo, Msg, Peer};
use crate::ratelimit::Bucket;
use crate::reach;
use crate::share;

const MAX_SHARED_FILE: usize = 16 << 20;
const MAX_LISTED: usize = 20_000;
const MAX_GUESTS: usize = 16;
const MAX_CURSOR_PATH: usize = 1024;
const MAX_PEER_NAME: usize = 64;
const MAX_SCAN_DEPTH: usize = 16;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Options for [`Session::host`].
#[derive(Clone, Debug)]
pub struct HostConfig {
    /// Address to listen on. The default is loopback on an ephemeral port,
    /// which is what tests and local-only sessions want.
    pub addr: String,
    /// Name shown to peers.
    pub name: String,
    /// Folder name shown on the page.
    pub folder: String,
    /// Folder whose files may be opened. Defaults to `folder` when that is a
    /// directory.
    pub root: Option<PathBuf>,
    /// Extra files to advertise before scanning the root.
    pub files: Vec<String>,
}

impl Default for HostConfig {
    fn default() -> Self {
        Self {
            addr: "127.0.0.1:0".to_string(),
            name: "Host".to_string(),
            folder: "Shared folder".to_string(),
            root: None,
            files: Vec::new(),
        }
    }
}

impl HostConfig {
    pub fn new(name: impl Into<String>, folder: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            folder: folder.into(),
            ..Self::default()
        }
    }

    pub fn with_addr(mut self, addr: impl Into<String>) -> Self {
        self.addr = addr.into();
        self
    }

    pub fn with_root(mut self, root: impl Into<PathBuf>) -> Self {
        self.root = Some(root.into());
        self
    }

    pub fn with_files(mut self, files: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.files = files.into_iter().map(Into::into).collect();
        self
    }
}

/// A framed message transport.
///
/// [`TcpTransport`] is the production implementation. A test can provide an
/// in-memory transport, or wrap another stream, without touching the session
/// state machine.
pub trait Transport: Send {
    fn send(&mut self, msg: &Msg) -> Result<()>;
    fn recv(&mut self) -> Result<Msg>;
    fn shutdown(&mut self);
}

/// TCP transport using [`FrameCodec`].
pub struct TcpTransport {
    stream: TcpStream,
    codec: FrameCodec,
}

impl TcpTransport {
    /// Wrap an accepted or connected stream.
    pub fn from_stream(stream: TcpStream, secret: Secret) -> Self {
        let _ = stream.set_nodelay(true);
        Self {
            stream,
            codec: FrameCodec::new(secret),
        }
    }

    /// Connect to the first address that answers.
    pub fn connect<A: ToSocketAddrs>(address: A, secret: Secret) -> Result<Self> {
        let addresses = address
            .to_socket_addrs()
            .map_err(|error| CollabError::session(format!("could not resolve the host: {error}")))?
            .collect::<Vec<_>>();
        if addresses.is_empty() {
            return Err(CollabError::session("the host has no address"));
        }
        let mut last: Option<CollabError> = None;
        for address in addresses {
            match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
                Ok(stream) => return Ok(Self::from_stream(stream, secret)),
                Err(error) => {
                    last = Some(CollabError::session(format!(
                        "could not reach {address}: {error}"
                    )));
                }
            }
        }
        Err(last.unwrap_or_else(|| CollabError::session("the host could not be reached")))
    }

    /// A second handle on the same socket, for a reader thread.
    pub fn try_clone(&self) -> Result<Self> {
        Ok(Self {
            stream: self.stream.try_clone()?,
            codec: self.codec.clone(),
        })
    }

    pub fn stream(&self) -> &TcpStream {
        &self.stream
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> Result<()> {
        self.stream.set_read_timeout(timeout)?;
        Ok(())
    }

    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.stream.local_addr().ok()
    }

    pub fn peer_addr(&self) -> Option<SocketAddr> {
        self.stream.peer_addr().ok()
    }
}

impl Transport for TcpTransport {
    fn send(&mut self, msg: &Msg) -> Result<()> {
        self.codec.write_msg(&mut self.stream, msg)
    }

    fn recv(&mut self) -> Result<Msg> {
        self.codec.read_msg(&mut self.stream)
    }

    fn shutdown(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

struct SharedDoc {
    text: String,
    rev: u64,
    /// Present on the host: the authoritative text and history.
    server: Option<Server>,
    /// Present on peers: operations waiting for acknowledgement.
    client: Client,
    pending_ai: Option<AiInfo>,
}

impl SharedDoc {
    fn host(path: &str, text: String) -> Self {
        Self {
            text: text.clone(),
            rev: 0,
            server: Some(Server::new(text)),
            client: Client::default(),
            pending_ai: None,
        }
    }

    fn peer(path: &str, text: String, rev: u64) -> Self {
        Self {
            text,
            rev,
            server: None,
            client: Client::default(),
            pending_ai: None,
        }
    }
}

struct Conn {
    tx: Sender<Msg>,
    shutdown: TcpStream,
    peer: Option<PeerState>,
    opens: Bucket,
    edits: Bucket,
    cursors: Bucket,
}

#[derive(Clone, Copy)]
enum Limb {
    Open,
    Edit,
    Cursor,
}

struct Core {
    role: Role,
    me: u64,
    host_name: String,
    folder: String,
    root: Option<PathBuf>,
    files: Vec<String>,
    peers: Vec<PeerState>,
    docs: HashMap<String, SharedDoc>,
    conns: HashMap<u64, Conn>,
    outbox: Option<Sender<Msg>>,
    events: Sender<SessionEvent>,
    connected: bool,
    closed: bool,
    error: Option<String>,
    host_opens: Bucket,
    reported_closed: bool,
}

impl Core {
    fn peer_list(&self) -> Vec<Peer> {
        self.peers.iter().map(PeerState::to_peer).collect()
    }

    fn send_to(&self, id: u64, msg: Msg) {
        if let Some(conn) = self.conns.get(&id) {
            let _ = conn.tx.send(msg);
        }
    }

    fn broadcast(&self, msg: &Msg, except: Option<u64>) {
        for (id, conn) in &self.conns {
            if Some(*id) != except && conn.peer.is_some() {
                let _ = conn.tx.send(msg.clone());
            }
        }
    }

    fn send_out(&self, msg: Msg) -> Result<()> {
        let Some(outbox) = &self.outbox else {
            return Err(CollabError::session("this session is not connected"));
        };
        outbox
            .send(msg)
            .map_err(|_| CollabError::Closed("the host connection ended".to_string()))
    }

    fn request_open(&self, path: &str) {
        let _ = self.send_out(Msg::Open {
            path: path.to_string(),
        });
    }

    fn push_event(&self, event: SessionEvent) {
        let _ = self.events.send(event);
    }

    fn note_error(&mut self, why: impl Into<String>) {
        self.error = Some(why.into());
    }

    fn guest_take(&mut self, id: u64, limb: Limb, weight: f64) -> bool {
        if matches!(limb, Limb::Open) && !self.host_opens.take_weight(1.0) {
            return false;
        }
        let Some(conn) = self.conns.get_mut(&id) else {
            return true;
        };
        let bucket = match limb {
            Limb::Open => &mut conn.opens,
            Limb::Edit => &mut conn.edits,
            Limb::Cursor => &mut conn.cursors,
        };
        bucket.take_weight(weight)
    }

    fn is_host(&self) -> bool {
        self.role == Role::Host
    }

    /// Resolve a shareable relative path below the root, refusing escapes and
    /// symlinks that leave it.
    fn abs_of(&self, rel: &str) -> Result<PathBuf> {
        let parts = share::safe_components(rel)
            .ok_or_else(|| CollabError::share(format!("\"{rel}\" can't be shared.")))?;
        let root = self
            .root
            .clone()
            .ok_or_else(|| CollabError::session("the host has no shared folder"))?;
        Ok(parts.iter().fold(root, |path, part| path.join(part)))
    }
}

/// A live share session.
pub struct Session {
    role: Role,
    core: Arc<Mutex<Core>>,
    events: Receiver<SessionEvent>,
    stop: Arc<AtomicBool>,
    addr: Option<SocketAddr>,
    wake: Option<SocketAddr>,
    sockets: Vec<TcpStream>,
    invite: Invite,
}

impl Session {
    /// Start hosting with loopback binding.
    pub fn new_host(name: impl Into<String>, folder: impl Into<String>) -> Result<Self> {
        Self::host(HostConfig::new(name, folder))
    }

    /// Start hosting on a specific address, for example `0.0.0.0:47615`.
    pub fn host_on(
        addr: impl Into<String>,
        name: impl Into<String>,
        folder: impl Into<String>,
    ) -> Result<Self> {
        Self::host(HostConfig::new(name, folder).with_addr(addr))
    }

    /// Start hosting a real folder, scanning its shareable files.
    pub fn host_with_root(
        root: impl Into<PathBuf>,
        name: impl Into<String>,
        folder: impl Into<String>,
    ) -> Result<Self> {
        Self::host(HostConfig::new(name, folder).with_root(root))
    }

    /// Start hosting from full options.
    pub fn host(config: HostConfig) -> Result<Self> {
        let listener = TcpListener::bind(config.addr.as_str()).map_err(|error| {
            CollabError::session(format!("could not open a port for the session: {error}"))
        })?;
        let addr = listener.local_addr().map_err(|error| {
            CollabError::session(format!("could not read the bound address: {error}"))
        })?;
        let secret = new_secret()?;
        let root = config.root.or_else(|| {
            let candidate = PathBuf::from(&config.folder);
            candidate.is_dir().then_some(candidate)
        });
        let mut files = config.files;
        if let Some(root) = &root {
            for file in scan_files(root) {
                if !files.iter().any(|known| known == &file) {
                    files.push(file);
                }
            }
        }
        files.sort();
        files.dedup();
        files.truncate(MAX_LISTED);

        let host_name = config.name;
        let folder = config.folder;
        let invite_host = invite_host_for(addr);
        let invite = Invite::new(invite_host, addr.port(), secret, host_name.clone());
        let (event_tx, event_rx) = unbounded();
        let peers = vec![PeerState::new(0, host_name.clone(), true)];
        let core = Arc::new(Mutex::new(Core {
            role: Role::Host,
            me: 0,
            host_name,
            folder,
            root,
            files,
            peers,
            docs: HashMap::new(),
            conns: HashMap::new(),
            outbox: None,
            events: event_tx,
            connected: true,
            closed: false,
            error: None,
            host_opens: Bucket::new(120, 40),
            reported_closed: false,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        spawn_accept_loop(listener, secret, core.clone(), stop.clone());
        let wake = match addr.ip() {
            IpAddr::V4(ip) if ip.is_unspecified() => {
                Some(SocketAddr::from(([127, 0, 0, 1], addr.port())))
            }
            IpAddr::V6(ip) if ip.is_unspecified() => Some(SocketAddr::new(
                IpAddr::V6(std::net::Ipv6Addr::LOCALHOST),
                addr.port(),
            )),
            _ => Some(addr),
        };
        Ok(Self {
            role: Role::Host,
            core,
            events: event_rx,
            stop,
            addr: Some(addr),
            wake,
            sockets: Vec::new(),
            invite,
        })
    }

    /// Join a session with an invite code.
    pub fn new_peer(invite: impl Borrow<Invite>, name: impl Into<String>) -> Result<Self> {
        let invite = invite.borrow().clone();
        let name = clean_name(&name.into());
        let mut writer = TcpTransport::connect((invite.host.as_str(), invite.port), invite.secret)?;
        let peer_addr = writer.local_addr();
        let shutdown = writer.stream().try_clone()?;
        let mut reader = writer.try_clone()?;
        let _ = reader.set_read_timeout(None);

        let (out_tx, out_rx) = unbounded::<Msg>();
        let (event_tx, event_rx) = unbounded::<SessionEvent>();
        let core = Arc::new(Mutex::new(Core {
            role: Role::Peer,
            me: 0,
            host_name: invite.name.clone(),
            folder: String::new(),
            root: None,
            files: Vec::new(),
            peers: Vec::new(),
            docs: HashMap::new(),
            conns: HashMap::new(),
            outbox: Some(out_tx.clone()),
            events: event_tx,
            connected: false,
            closed: false,
            error: None,
            host_opens: Bucket::new(120, 40),
            reported_closed: false,
        }));

        thread::spawn(move || {
            while let Ok(msg) = out_rx.recv() {
                let end = matches!(msg, Msg::Bye { .. });
                if writer.send(&msg).is_err() || end {
                    writer.shutdown();
                    break;
                }
            }
        });

        let reader_core = core.clone();
        thread::spawn(move || {
            loop {
                match reader.recv() {
                    Ok(msg) => {
                        let end = matches!(msg, Msg::Bye { .. });
                        handle_peer_msg(&reader_core, msg);
                        if end {
                            break;
                        }
                    }
                    Err(error) => {
                        peer_closed(&reader_core, &error.to_string());
                        break;
                    }
                }
            }
        });

        out_tx
            .send(Msg::Hello {
                name,
                github: false,
                build: format!("tavryne-collab/{}", env!("CARGO_PKG_VERSION")),
            })
            .map_err(|_| CollabError::Closed("the host connection ended".to_string()))?;

        Ok(Self {
            role: Role::Peer,
            core,
            events: event_rx,
            stop: Arc::new(AtomicBool::new(false)),
            addr: peer_addr,
            wake: None,
            sockets: vec![shutdown],
            invite,
        })
    }

    pub fn role(&self) -> Role {
        self.role
    }

    pub fn is_host(&self) -> bool {
        self.role == Role::Host
    }

    /// The local socket address (host listener or peer's side of the link).
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.addr
    }

    /// The invite to send to guests. It contains the secret, so treat it like
    /// a password.
    pub fn invite(&self) -> Invite {
        self.invite.clone()
    }

    pub fn invite_code(&self) -> String {
        self.invite.code()
    }

    /// The next event if one is waiting, without blocking.
    pub fn poll(&self) -> Option<SessionEvent> {
        self.events.try_recv().ok()
    }

    /// Wait for the next event.
    pub fn recv(&self) -> Option<SessionEvent> {
        self.events.recv().ok()
    }

    /// Wait for an event, giving up after `timeout`.
    pub fn recv_timeout(&self, timeout: Duration) -> Option<SessionEvent> {
        self.events.recv_timeout(timeout).ok()
    }

    /// Alias for [`Session::poll`].
    pub fn try_recv(&self) -> Option<SessionEvent> {
        self.poll()
    }

    /// Access to the event channel itself.
    pub fn event_receiver(&self) -> &Receiver<SessionEvent> {
        &self.events
    }

    /// A snapshot for the live-share page.
    pub fn status(&self) -> ShareStatus {
        let core = lock(&self.core);
        let mut open_files: Vec<String> = core.docs.keys().cloned().collect();
        open_files.sort();
        ShareStatus {
            role: Some(core.role),
            connected: core.connected,
            host_name: core.host_name.clone(),
            folder: core.folder.clone(),
            you: core.me,
            peers: core.peer_list(),
            files: core.files.clone(),
            open_files,
            error: core.error.clone(),
        }
    }

    pub fn text(&self, path: &str) -> Option<String> {
        lock(&self.core).docs.get(path).map(|doc| doc.text.clone())
    }

    pub fn revision(&self, path: &str) -> Option<u64> {
        lock(&self.core).docs.get(path).map(|doc| doc.rev)
    }

    pub fn open_files(&self) -> Vec<String> {
        let core = lock(&self.core);
        let mut files: Vec<String> = core.docs.keys().cloned().collect();
        files.sort();
        files
    }

    pub fn files(&self) -> Vec<String> {
        lock(&self.core).files.clone()
    }

    pub fn peers(&self) -> Vec<Peer> {
        lock(&self.core).peer_list()
    }

    pub fn error(&self) -> Option<String> {
        lock(&self.core).error.clone()
    }

    /// True once a peer has received `Welcome`, or immediately on a host.
    pub fn is_connected(&self) -> bool {
        lock(&self.core).connected
    }

    /// Open a file.
    ///
    /// On the host this reads the file under the shared root and publishes its
    /// text. A peer asks the host; the text arrives later as a [`Msg::Snapshot`]
    /// and is observable through [`SessionEvent::Opened`] and [`Session::text`].
    pub fn open_file(&self, path: &str) -> Result<()> {
        let mut core = lock(&self.core);
        if core.is_host() {
            let (rev, text) = open_host_doc(&mut core, path)?;
            core.push_event(SessionEvent::Opened {
                path: path.to_string(),
                rev,
                text,
            });
            Ok(())
        } else {
            core.send_out(Msg::Open {
                path: path.to_string(),
            })
        }
    }

    /// Publish an already-loaded file without touching the filesystem.
    ///
    /// Hosts only; useful for in-memory documents and tests.
    pub fn open_text(&self, path: &str, text: &str) -> Result<()> {
        share::ensure_shareable(path)?;
        let mut core = lock(&self.core);
        if !core.is_host() {
            return Err(CollabError::session("only the host can seed file text"));
        }
        if let Some(doc) = core.docs.get_mut(path) {
            let rev = doc.rev;
            let current = doc.text.clone();
            core.push_event(SessionEvent::Opened {
                path: path.to_string(),
                rev,
                text: current,
            });
            return Ok(());
        }
        let doc = SharedDoc::host(path, text.to_string());
        if !core.files.iter().any(|known| known == path) {
            core.files.push(path.to_string());
            core.files.sort();
        }
        core.docs.insert(path.to_string(), doc);
        core.push_event(SessionEvent::Opened {
            path: path.to_string(),
            rev: 0,
            text: text.to_string(),
        });
        Ok(())
    }

    /// Replace the text of an open file with a local edit.
    ///
    /// The difference from the previous shadow text is sent as one operation.
    /// A host applies it authoritatively and broadcasts it; a peer sends it to
    /// the host and updates its shadow copy immediately.
    pub fn local_edit(&self, path: &str, text: &str) -> Result<()> {
        self.local_edit_with_ai(path, text, None)
    }

    /// Like [`Session::local_edit`] but records AI attribution on the edit.
    pub fn local_edit_with_ai(&self, path: &str, text: &str, ai: Option<AiInfo>) -> Result<()> {
        let mut core = lock(&self.core);
        if core.is_host() {
            host_local_edit(&mut core, path, text, ai)
        } else {
            peer_local_edit(&mut core, path, text, ai)
        }
    }

    /// Report this participant's cursor to the others.
    pub fn cursor(&self, path: &str, line: u32) -> Result<()> {
        if path.chars().count() > MAX_CURSOR_PATH {
            return Err(CollabError::session("the cursor path is too long"));
        }
        let mut core = lock(&self.core);
        if core.is_host() {
            if let Some(peer) = core.peers.iter_mut().find(|peer| peer.id == 0) {
                peer.file = path.to_string();
                peer.line = line;
            }
            let peers = core.peer_list();
            core.broadcast(
                &Msg::Peers {
                    peers: peers.clone(),
                },
                None,
            );
            core.push_event(SessionEvent::Peers { peers });
            Ok(())
        } else {
            core.send_out(Msg::Cursor {
                path: path.to_string(),
                line,
            })
        }
    }

    /// End the session, telling the other side why.
    pub fn close(&self) -> Result<()> {
        {
            let mut core = lock(&self.core);
            if core.closed {
                return Ok(());
            }
            core.closed = true;
            core.connected = false;
            let bye = Msg::Bye {
                why: "The session ended.".to_string(),
            };
            if core.is_host() {
                core.broadcast(&bye, None);
            } else {
                let _ = core.send_out(bye);
            }
        }
        self.stop.store(true, Ordering::Relaxed);
        for socket in &self.sockets {
            let _ = socket.shutdown(Shutdown::Both);
        }
        let core = lock(&self.core);
        for conn in core.conns.values() {
            let _ = conn.shutdown.shutdown(Shutdown::Both);
        }
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if self.role == Role::Host {
            if let Some(wake) = self.wake {
                let _ = TcpStream::connect_timeout(&wake, Duration::from_millis(200));
            }
        }
        for socket in &self.sockets {
            let _ = socket.shutdown(Shutdown::Both);
        }
        let core = lock(&self.core);
        for conn in core.conns.values() {
            let _ = conn.shutdown.shutdown(Shutdown::Both);
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn clean_name(name: &str) -> String {
    let trimmed: String = name.trim().chars().take(MAX_PEER_NAME).collect();
    if trimmed.is_empty() {
        "Guest".to_string()
    } else {
        trimmed
    }
}

fn invite_host_for(addr: SocketAddr) -> String {
    match addr.ip() {
        IpAddr::V4(ip) if ip.is_loopback() => "127.0.0.1".to_string(),
        IpAddr::V6(ip) if ip.is_loopback() => "::1".to_string(),
        IpAddr::V4(ip) if ip.is_unspecified() => reach::local_ipv4()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".to_string()),
        IpAddr::V6(ip) if ip.is_unspecified() => reach::local_ipv6()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "::1".to_string()),
        other => other.to_string(),
    }
}

fn spawn_accept_loop(
    listener: TcpListener,
    secret: Secret,
    core: Arc<Mutex<Core>>,
    stop: Arc<AtomicBool>,
) {
    let next = Arc::new(AtomicU64::new(1));
    thread::spawn(move || {
        for incoming in listener.incoming() {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let stream = match incoming {
                Ok(stream) => stream,
                Err(_) => continue,
            };
            let id = next.fetch_add(1, Ordering::Relaxed);
            let _ = start_host_connection(stream, secret, id, core.clone());
        }
    });
}

fn start_host_connection(
    stream: TcpStream,
    secret: Secret,
    id: u64,
    core: Arc<Mutex<Core>>,
) -> Result<()> {
    let _ = stream.set_nodelay(true);
    let write_stream = stream.try_clone()?;
    let read_stream = stream.try_clone()?;
    let shutdown = stream.try_clone()?;
    let mut writer = TcpTransport::from_stream(write_stream, secret);
    let mut reader = TcpTransport::from_stream(read_stream, secret);
    let (tx, out_rx) = unbounded::<Msg>();

    {
        let mut session = lock(&core);
        session.conns.insert(
            id,
            Conn {
                tx,
                shutdown,
                peer: None,
                opens: Bucket::new(10, 1),
                edits: Bucket::new(60, 60),
                cursors: Bucket::new(20, 20),
            },
        );
    }

    thread::spawn(move || {
        while let Ok(msg) = out_rx.recv() {
            let end = matches!(msg, Msg::Bye { .. });
            if writer.send(&msg).is_err() || end {
                writer.shutdown();
                break;
            }
        }
    });

    thread::spawn(move || {
        loop {
            match reader.recv() {
                Ok(msg) => {
                    let end = matches!(msg, Msg::Bye { .. });
                    handle_host_msg(&core, id, msg);
                    if end {
                        break;
                    }
                }
                Err(error) => {
                    handle_host_close(&core, id, &error.to_string());
                    break;
                }
            }
        }
    });

    Ok(())
}

fn handle_host_msg(core: &Arc<Mutex<Core>>, id: u64, msg: Msg) {
    let mut session = lock(core);
    match msg {
        Msg::Hello { name, github, .. } => {
            if !session.guest_take(id, Limb::Open, 1.0) {
                session.send_to(
                    id,
                    Msg::Refused {
                        why: "Too many requests, slow down.".to_string(),
                    },
                );
                return;
            }
            if session
                .conns
                .get(&id)
                .and_then(|conn| conn.peer.as_ref())
                .is_none()
            {
                let guests = session.peers.iter().filter(|peer| !peer.host).count();
                if guests >= MAX_GUESTS {
                    session.send_to(
                        id,
                        Msg::Refused {
                            why: "This session is full.".to_string(),
                        },
                    );
                    session.send_to(
                        id,
                        Msg::Bye {
                            why: "This session is full.".to_string(),
                        },
                    );
                    if let Some(conn) = session.conns.get(&id) {
                        let _ = conn.shutdown.shutdown(Shutdown::Both);
                    }
                    return;
                }
            }
            let peer = PeerState {
                id,
                name: clean_name(&name),
                github,
                host: false,
                file: String::new(),
                line: 0,
            };
            if let Some(conn) = session.conns.get_mut(&id) {
                conn.peer = Some(peer.clone());
            }
            match session.peers.iter_mut().find(|known| known.id == id) {
                Some(slot) => *slot = peer.clone(),
                None => session.peers.push(peer.clone()),
            }
            let peers = session.peer_list();
            let welcome = Msg::Welcome {
                you: id,
                host: session.host_name.clone(),
                folder: session.folder.clone(),
                files: session.files.clone(),
                peers: peers.clone(),
            };
            session.send_to(id, welcome);
            session.broadcast(
                &Msg::Peers {
                    peers: peers.clone(),
                },
                Some(id),
            );
            session.push_event(SessionEvent::Peers { peers });
        }
        Msg::Open { path } => {
            if !session.guest_take(id, Limb::Open, 1.0) {
                session.send_to(
                    id,
                    Msg::Refused {
                        why: "Too many requests, slow down.".to_string(),
                    },
                );
                return;
            }
            match open_host_doc(&mut session, &path) {
                Ok((rev, text)) => session.send_to(id, Msg::Snapshot { path, rev, text }),
                Err(error) => session.send_to(
                    id,
                    Msg::Refused {
                        why: error.to_string(),
                    },
                ),
            }
        }
        Msg::Edit { path, rev, op, ai } => {
            let behind = session
                .docs
                .get(&path)
                .map(|doc| doc.rev.saturating_sub(rev) as f64)
                .unwrap_or(0.0);
            let weight = 1.0 + op.changed_bytes() as f64 / 1024.0 + behind / 64.0;
            if !session.guest_take(id, Limb::Edit, weight) {
                return;
            }
            let outcome = {
                let Some(doc) = session.docs.get_mut(&path) else {
                    session.send_to(
                        id,
                        Msg::Refused {
                            why: "Open the file first.".to_string(),
                        },
                    );
                    return;
                };
                let Some(server) = doc.server.as_mut() else {
                    session.send_to(
                        id,
                        Msg::Refused {
                            why: "That file is not hosted here.".to_string(),
                        },
                    );
                    return;
                };
                match server.receive(rev, op) {
                    Ok(applied) => {
                        let new_rev = server.rev;
                        let text = server.text.clone();
                        doc.text = text;
                        doc.rev = new_rev;
                        Ok((new_rev, applied))
                    }
                    Err(_) => Err((server.rev, server.text.clone())),
                }
            };
            match outcome {
                Ok((new_rev, applied)) => {
                    session.send_to(
                        id,
                        Msg::Ack {
                            path: path.clone(),
                            rev: new_rev,
                        },
                    );
                    let applied_msg = Msg::Applied {
                        path: path.clone(),
                        rev: new_rev,
                        op: applied.clone(),
                        author: id,
                        ai: ai.clone(),
                    };
                    session.broadcast(&applied_msg, Some(id));
                    session.push_event(SessionEvent::Applied {
                        path,
                        rev: new_rev,
                        op: applied,
                        author: id,
                        ai,
                    });
                }
                Err((rev, text)) => {
                    session.send_to(id, Msg::Snapshot { path, rev, text });
                }
            }
        }
        Msg::Cursor { path, line } => {
            if path.chars().count() > MAX_CURSOR_PATH || !session.guest_take(id, Limb::Cursor, 1.0)
            {
                return;
            }
            if let Some(peer) = session.peers.iter_mut().find(|peer| peer.id == id) {
                peer.file = path;
                peer.line = line;
            }
            let peers = session.peer_list();
            session.broadcast(
                &Msg::Peers {
                    peers: peers.clone(),
                },
                None,
            );
            session.push_event(SessionEvent::Peers { peers });
        }
        Msg::Bye { .. } => drop_guest(&mut session, id),
        _ => {}
    }
}

fn handle_host_close(core: &Arc<Mutex<Core>>, id: u64, why: &str) {
    let mut session = lock(core);
    session.conns.remove(&id);
    let gone = session.peers.iter().position(|peer| peer.id == id);
    if let Some(index) = gone {
        session.peers.remove(index);
    }
    let peers = session.peer_list();
    session.broadcast(
        &Msg::Peers {
            peers: peers.clone(),
        },
        None,
    );
    session.push_event(SessionEvent::Peers { peers });
    if !why.is_empty() {
        session.note_error(format!("a guest disconnected: {why}"));
    }
}

fn drop_guest(session: &mut Core, id: u64) {
    let conn = session.conns.remove(&id);
    if let Some(conn) = conn {
        let _ = conn.shutdown.shutdown(Shutdown::Both);
    }
    if let Some(index) = session.peers.iter().position(|peer| peer.id == id) {
        session.peers.remove(index);
    }
    let peers = session.peer_list();
    session.broadcast(
        &Msg::Peers {
            peers: peers.clone(),
        },
        None,
    );
    session.push_event(SessionEvent::Peers { peers });
}

fn handle_peer_msg(core: &Arc<Mutex<Core>>, msg: Msg) {
    let mut session = lock(core);
    match msg {
        Msg::Welcome {
            you,
            host,
            folder,
            files,
            peers,
        } => {
            session.me = you;
            session.host_name = host.clone();
            session.folder = folder.clone();
            session.files = files.clone();
            session.peers = peers.iter().cloned().map(PeerState::from).collect();
            session.connected = true;
            session.closed = false;
            session.error = None;
            session.push_event(SessionEvent::Welcome {
                you,
                host,
                folder,
                files,
                peers,
            });
        }
        Msg::Peers { peers } => {
            session.peers = peers.iter().cloned().map(PeerState::from).collect();
            session.push_event(SessionEvent::Peers { peers });
        }
        Msg::Snapshot { path, rev, text } => {
            match session.docs.get_mut(&path) {
                Some(doc) => {
                    doc.text = text.clone();
                    doc.rev = rev;
                    doc.server = None;
                    doc.client = Client::default();
                    doc.pending_ai = None;
                }
                None => {
                    session
                        .docs
                        .insert(path.clone(), SharedDoc::peer(&path, text.clone(), rev));
                }
            }
            if !session.files.iter().any(|known| known == &path) {
                session.files.push(path.clone());
                session.files.sort();
            }
            session.push_event(SessionEvent::Opened { path, rev, text });
        }
        Msg::Applied {
            path,
            rev,
            op,
            author,
            ai,
        } => {
            let outcome = match session.docs.get_mut(&path) {
                Some(doc) => match doc.client.remote(op) {
                    Ok(mine) => match mine.apply(&doc.text) {
                        Ok(text) => {
                            doc.text = text;
                            doc.rev = rev;
                            Some(Ok(mine))
                        }
                        Err(_) => Some(Err(())),
                    },
                    Err(_) => Some(Err(())),
                },
                None => None,
            };
            match outcome {
                Some(Ok(mine)) => session.push_event(SessionEvent::Applied {
                    path,
                    rev,
                    op: mine,
                    author,
                    ai,
                }),
                Some(Err(())) | None => session.request_open(&path),
            }
        }
        Msg::Ack { path, rev } => {
            let next = match session.docs.get_mut(&path) {
                Some(doc) => {
                    doc.rev = rev;
                    let ai = doc.pending_ai.take();
                    doc.client.ack().map(|op| (op, ai))
                }
                None => None,
            };
            if let Some((op, ai)) = next {
                let message = Msg::Edit { path, rev, op, ai };
                if session.send_out(message).is_err() {
                    session.note_error("the host connection ended");
                }
            }
        }
        Msg::Refused { why } => {
            session.note_error(why.clone());
            session.push_event(SessionEvent::Refused { why });
        }
        Msg::Bye { why } => {
            session.connected = false;
            session.closed = true;
            if !why.is_empty() {
                session.note_error(why.clone());
            }
            if !session.reported_closed {
                session.reported_closed = true;
                session.push_event(SessionEvent::Closed { why });
            }
        }
        _ => {}
    }
}

fn peer_closed(core: &Arc<Mutex<Core>>, why: &str) {
    let mut session = lock(core);
    if session.reported_closed {
        return;
    }
    session.connected = false;
    session.closed = true;
    session.reported_closed = true;
    let why = if why.is_empty() {
        "the host closed the connection".to_string()
    } else {
        why.to_string()
    };
    session.note_error(why.clone());
    session.push_event(SessionEvent::Closed { why });
}

fn open_host_doc(session: &mut Core, path: &str) -> Result<(u64, String)> {
    if let Some(doc) = session.docs.get(path) {
        if let Some(server) = &doc.server {
            return Ok((server.rev, server.text.clone()));
        }
        return Err(CollabError::session("that file is not hosted here"));
    }
    share::ensure_shareable(path)?;
    let root = session
        .root
        .clone()
        .ok_or_else(|| CollabError::session("the host has no shared folder"))?;
    let absolute = session.abs_of(path)?;
    let resolved = std::fs::canonicalize(&absolute)
        .map_err(|_| CollabError::session("that file is not there any more"))?;
    let canonical_root = std::fs::canonicalize(&root)
        .map_err(|_| CollabError::session("the shared folder is not there any more"))?;
    if !resolved.starts_with(&canonical_root) {
        return Err(CollabError::share("that file is outside the shared folder"));
    }
    let canonical_rel = resolved
        .strip_prefix(&canonical_root)
        .map_err(|_| CollabError::share("that file is outside the shared folder"))?
        .to_string_lossy()
        .replace('\\', "/");
    share::ensure_shareable(&canonical_rel)?;
    if !resolved.is_file() {
        return Err(CollabError::session("that file is not there any more"));
    }
    let bytes = std::fs::read(&resolved)?;
    if bytes.len() > MAX_SHARED_FILE {
        return Err(CollabError::session(
            "that file is too large to share live (over 16 MB)",
        ));
    }
    if bytes[..bytes.len().min(8192)].contains(&0) {
        return Err(CollabError::session(
            "that file is binary and cannot be shared",
        ));
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let doc = SharedDoc::host(path, text.clone());
    let rev = doc.rev;
    session.docs.insert(path.to_string(), doc);
    if !session.files.iter().any(|known| known == path) {
        session.files.push(path.to_string());
        session.files.sort();
    }
    Ok((rev, text))
}

fn host_local_edit(session: &mut Core, path: &str, text: &str, ai: Option<AiInfo>) -> Result<()> {
    let (rev, op, message) = {
        let Some(doc) = session.docs.get_mut(path) else {
            return Err(CollabError::session("that file is not open"));
        };
        if doc.text == text {
            return Ok(());
        }
        let op = Op::diff(&doc.text, text);
        let Some(server) = doc.server.as_mut() else {
            return Err(CollabError::session("that file is not hosted here"));
        };
        server.local(op.clone())?;
        let rev = server.rev;
        doc.text = server.text.clone();
        doc.rev = rev;
        let message = Msg::Applied {
            path: path.to_string(),
            rev,
            op: op.clone(),
            author: 0,
            ai: ai.clone(),
        };
        (rev, op, message)
    };
    session.broadcast(&message, None);
    session.push_event(SessionEvent::Applied {
        path: path.to_string(),
        rev,
        op,
        author: 0,
        ai,
    });
    Ok(())
}

fn peer_local_edit(session: &mut Core, path: &str, text: &str, ai: Option<AiInfo>) -> Result<()> {
    let me = session.me;
    let (event, outgoing) = {
        let Some(doc) = session.docs.get_mut(path) else {
            return Err(CollabError::session("that file is not open"));
        };
        if doc.text == text {
            return Ok(());
        }
        let op = Op::diff(&doc.text, text);
        let before = std::mem::replace(&mut doc.text, text.to_string());
        if ai.is_some() {
            doc.pending_ai = ai.clone();
        }
        let rev = doc.rev;
        let outgoing = match doc.client.local(op.clone()) {
            Ok(Some(send)) => {
                let attributed = doc.pending_ai.take().or_else(|| ai.clone());
                Some(Msg::Edit {
                    path: path.to_string(),
                    rev,
                    op: send,
                    ai: attributed,
                })
            }
            Ok(None) => None,
            Err(error) => {
                doc.text = before;
                return Err(error);
            }
        };
        let event = SessionEvent::Applied {
            path: path.to_string(),
            rev,
            op,
            author: me,
            ai,
        };
        (event, outgoing)
    };
    if let Some(message) = outgoing {
        session.send_out(message)?;
    }
    session.push_event(event);
    Ok(())
}

fn scan_files(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect_files(root, "", 0, &mut files);
    files.sort();
    files.dedup();
    files
}

fn collect_files(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<String>) {
    if depth > MAX_SCAN_DEPTH || out.len() >= MAX_LISTED {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        if out.len() >= MAX_LISTED {
            return;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if share::is_shareable(&rel) {
                collect_files(&entry.path(), &rel, depth + 1, out);
            }
        } else if kind.is_file() && share::is_shareable(&rel) {
            out.push(rel);
        }
    }
}

/// Read a whole sealed stream in one call; useful for tests and small
/// implementations of [`Transport`].
pub fn read_message<R: Read>(codec: &FrameCodec, reader: &mut R) -> Result<Msg> {
    codec.read_msg(reader)
}

/// Write a whole sealed message in one call.
pub fn write_message<W: Write>(codec: &FrameCodec, writer: &mut W, msg: &Msg) -> Result<()> {
    codec.write_msg(writer, msg)
}

/// The secret length is part of the public protocol; re-exported here so
/// downstream users of the transport do not need to know the crypto module.
pub const SHARE_SECRET_LEN: usize = SECRET_LEN;

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::time::Duration;

    use super::{HostConfig, Role, SHARE_SECRET_LEN, Session, TcpTransport, Transport};
    use crate::crypto::FrameCodec;
    use crate::page::SessionEvent;
    use crate::proto::Msg;

    fn host(name: &str, folder: &str) -> Session {
        Session::new_host(name, folder).expect("host starts")
    }

    fn peer(host: &Session, name: &str) -> Session {
        Session::new_peer(host.invite(), name).expect("peer joins")
    }

    fn welcome(peer: &Session) -> SessionEvent {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if let Some(event) = peer.recv_timeout(Duration::from_millis(100)) {
                if matches!(event, SessionEvent::Welcome { .. }) {
                    return event;
                }
            }
        }
        panic!("no welcome arrived: {:?}", peer.error());
    }

    fn opened(peer: &Session, path: &str) -> SessionEvent {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if let Some(event) = peer.recv_timeout(Duration::from_millis(100)) {
                if let SessionEvent::Opened { path: opened, .. } = &event {
                    if opened == path {
                        return event;
                    }
                }
            }
        }
        panic!("{path} never opened: {:?}", peer.error());
    }

    #[test]
    fn a_peer_joins_and_receives_the_file_list() {
        let host =
            Session::host(HostConfig::new("Ada", "project").with_files(["a.txt", "src/b.rs"]))
                .unwrap();
        let peer = peer(&host, "Grace");
        let event = welcome(&peer);
        match event {
            SessionEvent::Welcome {
                you,
                host,
                folder,
                files,
                peers,
            } => {
                assert_ne!(you, 0);
                assert_eq!(host, "Ada");
                assert_eq!(folder, "project");
                assert_eq!(files, ["a.txt", "src/b.rs"]);
                assert!(peers.iter().any(|peer| peer.name == "Ada" && peer.host));
                assert!(peers.iter().any(|peer| peer.name == "Grace" && !peer.host));
            }
            other => panic!("unexpected event: {other:?}"),
        }
        let status = peer.status();
        assert_eq!(status.role, Some(Role::Peer));
        assert!(status.connected);
        assert_eq!(status.host_name, "Ada");
        assert_eq!(status.you, 1);
    }

    #[test]
    fn a_host_shares_text_and_a_peer_reads_it() {
        let host = host("Ada", "project");
        host.open_text("a.txt", "hello").unwrap();
        let peer = peer(&host, "Grace");
        welcome(&peer);
        peer.open_file("a.txt").unwrap();
        let event = opened(&peer, "a.txt");
        assert!(matches!(
            event,
            SessionEvent::Opened { ref path, rev, ref text } if path == "a.txt" && rev == 0 && text == "hello"
        ));
        assert_eq!(peer.text("a.txt").as_deref(), Some("hello"));
        assert_eq!(peer.revision("a.txt"), Some(0));
    }

    #[test]
    fn host_edits_reach_peers_and_peer_edits_reach_the_host() {
        let host = host("Ada", "project");
        host.open_text("a.txt", "one").unwrap();
        let peer = peer(&host, "Grace");
        welcome(&peer);
        peer.open_file("a.txt").unwrap();
        opened(&peer, "a.txt");

        host.local_edit("a.txt", "one two").unwrap();
        assert_eq!(peer_tail(&peer, "a.txt"), "one two");
        assert_eq!(host.text("a.txt").as_deref(), Some("one two"));

        peer.local_edit("a.txt", "one two three").unwrap();
        assert_eq!(host_tail(&host, "a.txt"), "one two three");
        assert_eq!(peer.text("a.txt").as_deref(), Some("one two three"));
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while peer.revision("a.txt") != host.revision("a.txt") {
            assert!(
                std::time::Instant::now() < deadline,
                "the peer never acknowledged the host revision"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn peer_tail(peer: &Session, path: &str) -> String {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut text = peer.text(path).unwrap_or_default();
        while std::time::Instant::now() < deadline {
            if let Some(event) = peer.recv_timeout(Duration::from_millis(50)) {
                if let SessionEvent::Applied { path: changed, .. } = &event {
                    if changed == path {
                        text = peer.text(path).unwrap_or_default();
                    }
                }
            }
            if text != "one" {
                break;
            }
        }
        text
    }

    fn host_tail(host: &Session, path: &str) -> String {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut text = host.text(path).unwrap_or_default();
        while std::time::Instant::now() < deadline {
            if let Some(event) = host.recv_timeout(Duration::from_millis(50)) {
                if let SessionEvent::Applied { path: changed, .. } = &event {
                    if changed == path {
                        text = host.text(path).unwrap_or_default();
                    }
                }
            }
            if text == "one two three" {
                break;
            }
        }
        text
    }

    #[test]
    fn concurrent_edits_converge() {
        let host = host("Ada", "project");
        host.open_text("a.txt", "abcdef").unwrap();
        let alice = peer(&host, "Alice");
        let bob = peer(&host, "Bob");
        welcome(&alice);
        welcome(&bob);
        alice.open_file("a.txt").unwrap();
        bob.open_file("a.txt").unwrap();
        opened(&alice, "a.txt");
        opened(&bob, "a.txt");

        alice.local_edit("a.txt", "Xabcdef").unwrap();
        bob.local_edit("a.txt", "abcdefY").unwrap();

        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        loop {
            let values = [
                host.text("a.txt").unwrap_or_default(),
                alice.text("a.txt").unwrap_or_default(),
                bob.text("a.txt").unwrap_or_default(),
            ];
            if values
                .iter()
                .all(|value| value.contains('X') && value.contains('Y'))
            {
                assert_eq!(values[0], values[1]);
                assert_eq!(values[1], values[2]);
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "texts never converged: {values:?}"
            );
            let _ = host.recv_timeout(Duration::from_millis(30));
            let _ = alice.recv_timeout(Duration::from_millis(30));
            let _ = bob.recv_timeout(Duration::from_millis(30));
        }
    }

    #[test]
    fn a_new_peer_gets_a_snapshot_of_an_already_open_file() {
        let host = host("Ada", "project");
        host.open_text("a.txt", "shared").unwrap();
        host.local_edit("a.txt", "shared and changed").unwrap();
        let peer = peer(&host, "Grace");
        welcome(&peer);
        peer.open_file("a.txt").unwrap();
        opened(&peer, "a.txt");
        assert_eq!(peer.text("a.txt").as_deref(), Some("shared and changed"));
        assert_eq!(peer.revision("a.txt"), Some(1));
    }

    #[test]
    fn invite_codes_work_with_the_session_api() {
        let host = Session::host_on("127.0.0.1:0", "Ada", "project").unwrap();
        let invite = host.invite();
        let code = invite.code();
        let parsed = crate::crypto::Invite::parse(&code).unwrap();
        assert_eq!(parsed.host, "127.0.0.1");
        assert_eq!(parsed.port, invite.port);
        assert_eq!(host.invite_code(), code);
        let peer = Session::new_peer(&parsed, "Grace").unwrap();
        welcome(&peer);
    }

    #[test]
    fn transport_trait_round_trips_over_loopback() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let secret = crate::crypto::new_secret().unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut transport = TcpTransport::from_stream(stream, secret);
            let msg = transport.recv().unwrap();
            assert_eq!(
                msg,
                Msg::Cursor {
                    path: "a".into(),
                    line: 4
                }
            );
            transport
                .send(&Msg::Refused { why: "back".into() })
                .unwrap();
        });
        let mut client = TcpTransport::connect(addr, secret).unwrap();
        client
            .send(&Msg::Cursor {
                path: "a".into(),
                line: 4,
            })
            .unwrap();
        assert_eq!(client.recv().unwrap(), Msg::Refused { why: "back".into() });
        server.join().unwrap();
    }

    #[test]
    fn transport_helpers_use_the_frame_codec() {
        let secret = crate::crypto::new_secret().unwrap();
        let codec = FrameCodec::new(secret);
        let mut bytes = Vec::new();
        super::write_message(&codec, &mut bytes, &Msg::Refused { why: "x".into() }).unwrap();
        let msg = super::read_message(&codec, &mut Cursor::new(bytes)).unwrap();
        assert_eq!(msg, Msg::Refused { why: "x".into() });
        assert_eq!(SHARE_SECRET_LEN, 32);
    }

    #[test]
    fn a_bad_secret_cannot_join() {
        let host = host("Ada", "project");
        let mut invite = host.invite();
        invite.secret = crate::crypto::new_secret().unwrap();
        let peer = Session::new_peer(invite, "Mallory").unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if let Some(SessionEvent::Closed { .. }) = peer.recv_timeout(Duration::from_millis(50))
            {
                return;
            }
        }
        panic!("a peer with the wrong secret was not rejected");
    }

    #[test]
    fn opening_a_missing_file_is_refused() {
        let host = host("Ada", "project");
        assert!(host.open_file("missing.rs").is_err());
        host.open_text("a.rs", "ok").unwrap();
        assert_eq!(host.text("a.rs").as_deref(), Some("ok"));
        assert!(host.open_text("../escape", "x").is_err());
    }

    #[test]
    fn session_closes_cleanly() {
        let host = host("Ada", "project");
        let peer = peer(&host, "Grace");
        welcome(&peer);
        peer.close().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if let Some(SessionEvent::Closed { .. }) = peer.recv_timeout(Duration::from_millis(50))
            {
                return;
            }
        }
        panic!("peer did not report closing");
    }
}
