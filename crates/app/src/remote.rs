//! Remote workspace ownership.
//!
//! A [`RemoteClient`] speaks the framed JSON protocol from `tavryne-remote`.
//! Remote files are staged into a local cache so the editor can open them;
//! saving a staged tab writes the bytes back to the remote path.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tavryne_remote::{DirEntry, Hello, RemoteClient, ServerHandle, join, parent, spawn_server};

/// Connection and browsing state for the remote workspace modal.
pub struct RemoteState {
    /// Address typed into the connect field.
    pub address: String,
    /// Directory currently listed.
    pub path: String,
    /// Entry point of the remote workspace.
    pub root: String,
    pub entries: Vec<DirEntry>,
    pub connected: bool,
    pub hello: Option<Hello>,
    pub error: Option<String>,
    pub busy: bool,
    /// Whether the built-in helper is hosting this session.
    pub local: bool,
    client: Option<RemoteClient>,
    server: Option<ServerHandle>,
    /// Staged local path -> remote absolute path.
    staged: HashMap<PathBuf, String>,
}

impl Default for RemoteState {
    fn default() -> Self {
        Self {
            address: "127.0.0.1:0".to_string(),
            path: String::new(),
            root: String::new(),
            entries: Vec::new(),
            connected: false,
            hello: None,
            error: None,
            busy: false,
            local: false,
            client: None,
            server: None,
            staged: HashMap::new(),
        }
    }
}

impl RemoteState {
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// The remote path for a staged local file.
    pub fn remote_for(&self, local: &Path) -> Option<&str> {
        self.staged.get(local).map(String::as_str)
    }
}

/// Where staged copies of remote files live.
pub fn staging_dir() -> PathBuf {
    std::env::temp_dir().join("tavryne-remote")
}

impl crate::Application {
    pub fn remote(&self) -> &RemoteState {
        &self.remote
    }

    /// Connect to a helper over TCP.
    pub fn remote_connect(&mut self, address: &str) {
        self.remote_disconnect();
        self.remote.address = address.trim().to_string();
        self.remote.error = None;
        self.remote.busy = true;
        match RemoteClient::connect_tcp(self.remote.address.as_str()) {
            Ok(mut client) => match client.hello() {
                Ok(hello) => {
                    self.remote.root = if hello.home.is_empty() {
                        "/".to_string()
                    } else {
                        hello.home.clone()
                    };
                    self.remote.path = self.remote.root.clone();
                    self.remote.hello = Some(hello);
                    self.remote.client = Some(client);
                    self.remote.connected = true;
                    self.remote.local = false;
                    self.remote_list(self.remote.path.clone());
                }
                Err(error) => self.remote.error = Some(error.to_string()),
            },
            Err(error) => self.remote.error = Some(error.to_string()),
        }
        self.remote.busy = false;
    }

    /// Start the bundled helper and connect to it over loopback.
    pub fn remote_connect_local(&mut self) {
        self.remote_disconnect();
        self.remote.error = None;
        self.remote.busy = true;
        let server = match spawn_server(0) {
            Ok(server) => server,
            Err(error) => {
                self.remote.error = Some(error.to_string());
                self.remote.busy = false;
                return;
            }
        };
        let address = server.addr().to_string();
        match RemoteClient::connect_tcp(address.as_str()) {
            Ok(mut client) => match client.hello() {
                Ok(hello) => {
                    self.remote.address = address;
                    self.remote.root = if hello.home.is_empty() {
                        "/".to_string()
                    } else {
                        hello.home.clone()
                    };
                    self.remote.path = self.remote.root.clone();
                    self.remote.hello = Some(hello);
                    self.remote.client = Some(client);
                    self.remote.connected = true;
                    self.remote.local = true;
                    self.remote.server = Some(server);
                    self.remote_list(self.remote.path.clone());
                }
                Err(error) => self.remote.error = Some(error.to_string()),
            },
            Err(error) => self.remote.error = Some(error.to_string()),
        }
        self.remote.busy = false;
    }

    /// Close the connection and forget staged mappings.
    pub fn remote_disconnect(&mut self) {
        self.remote.client = None;
        self.remote.server = None;
        self.remote.connected = false;
        self.remote.local = false;
        self.remote.hello = None;
        self.remote.entries.clear();
        self.remote.staged.clear();
    }

    /// List a remote directory.
    pub fn remote_list(&mut self, path: String) {
        let Some(client) = self.remote.client.as_mut() else {
            self.remote.error = Some("Not connected to a remote workspace.".to_string());
            return;
        };
        match client.list(&path) {
            Ok(mut entries) => {
                entries.sort_by(|a, b| {
                    b.is_dir
                        .cmp(&a.is_dir)
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
                self.remote.entries = entries;
                self.remote.path = path;
                self.remote.error = None;
            }
            Err(error) => self.remote.error = Some(error.to_string()),
        }
    }

    /// Go to the parent directory.
    pub fn remote_up(&mut self) {
        if let Some(parent) = parent(&self.remote.path) {
            self.remote_list(parent);
        }
    }

    /// Open a remote file by staging it in the local cache.
    pub fn remote_open(&mut self, path: String) {
        let Some(client) = self.remote.client.as_mut() else {
            self.remote.error = Some("Not connected to a remote workspace.".to_string());
            return;
        };
        let bytes = match client.read(&path, 64 << 20) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.remote.error = Some(error.to_string());
                return;
            }
        };
        let stage = staging_dir()
            .join(self.stage_prefix())
            .join(clean_relative(&path));
        if let Some(parent) = stage.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                self.remote.error = Some(error.to_string());
                return;
            }
        }
        if let Err(error) = std::fs::write(&stage, &bytes) {
            self.remote.error = Some(error.to_string());
            return;
        }
        let canonical = match std::fs::canonicalize(&stage) {
            Ok(path) => path,
            Err(_) => stage.clone(),
        };
        self.remote.staged.insert(canonical.clone(), path.clone());
        match self.open_any(&canonical) {
            Ok(()) => self.notify_success(format!("Opened remote {path}")),
            Err(error) => self.remote.error = Some(error.to_string()),
        }
    }

    /// After saving a staged tab, push its bytes to the remote path.
    pub fn remote_sync_saved(&mut self, local: &Path) {
        let Some(remote) = self.remote.remote_for(local).map(str::to_string) else {
            return;
        };
        let Some(client) = self.remote.client.as_mut() else {
            return;
        };
        let bytes = match std::fs::read(local) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.remote.error = Some(error.to_string());
                return;
            }
        };
        let crlf = bytes.windows(2).any(|pair| pair == b"\r\n");
        match client.write(&remote, &bytes, crlf) {
            Ok(()) => self.notify_success(format!("Saved remote {remote}")),
            Err(error) => self.remote.error = Some(error.to_string()),
        }
    }

    /// Jump to a path typed into the modal, expanding `~` on the helper.
    pub fn remote_goto(&mut self, path: &str) {
        let path = path.trim();
        if path.is_empty() {
            return;
        }
        let path = tavryne_remote::expand_home(path);
        self.remote_list(path);
    }

    /// Join a child entry to the current directory.
    pub fn remote_child(&self, name: &str) -> String {
        join(&self.remote.path, name)
    }

    fn stage_prefix(&self) -> String {
        let address = self
            .remote
            .address
            .chars()
            .map(|ch| {
                if ch.is_alphanumeric() || ch == '-' {
                    ch
                } else {
                    '_'
                }
            })
            .collect::<String>();
        if address.is_empty() {
            "remote".to_string()
        } else {
            address
        }
    }
}

/// Strip the leading separators so `join` stays inside the staging root.
pub(crate) fn clean_relative(path: &str) -> PathBuf {
    let trimmed = path.trim_start_matches(['/', '\\']);
    let mut out = PathBuf::new();
    for part in trimmed.split(['/', '\\']) {
        if part.is_empty() || part == "." || part == ".." {
            continue;
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        out.push("root");
    }
    out
}
