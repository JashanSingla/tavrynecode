//! Shared state shown by the live-share page.
//!
//! This is deliberately UI-agnostic: the desktop shell renders these values
//! with egui, while the session engine in [`crate::session`] keeps them up to
//! date. No drawing code lives here.

use crate::ot::Op;
use crate::proto::{AiInfo, Peer};

/// Which end of a session this process is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Host,
    Peer,
}

impl Role {
    pub fn is_host(self) -> bool {
        matches!(self, Self::Host)
    }

    pub fn is_peer(self) -> bool {
        matches!(self, Self::Peer)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Peer => "peer",
        }
    }
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A participant as the local process tracks them.
///
/// The wire type is [`Peer`]; this adds small presentation helpers used by the
/// people list without changing the protocol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerState {
    pub id: u64,
    pub name: String,
    pub github: bool,
    pub host: bool,
    pub file: String,
    pub line: u32,
}

impl PeerState {
    pub fn new(id: u64, name: impl Into<String>, host: bool) -> Self {
        Self {
            id,
            name: name.into(),
            github: false,
            host,
            file: String::new(),
            line: 0,
        }
    }

    pub fn to_peer(&self) -> Peer {
        Peer {
            id: self.id,
            name: self.name.clone(),
            github: self.github,
            host: self.host,
            file: self.file.clone(),
            line: self.line,
        }
    }

    /// First character of the name, uppercased, for an avatar.
    pub fn initial(&self) -> String {
        self.name
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_else(|| "?".to_string())
    }

    /// `path:line`, or a friendly placeholder when no file is open.
    pub fn place(&self) -> String {
        if self.file.is_empty() {
            "No file open".to_string()
        } else {
            format!("{}:{}", self.file, self.line)
        }
    }
}

impl From<Peer> for PeerState {
    fn from(peer: Peer) -> Self {
        Self {
            id: peer.id,
            name: peer.name,
            github: peer.github,
            host: peer.host,
            file: peer.file,
            line: peer.line,
        }
    }
}

impl From<&Peer> for PeerState {
    fn from(peer: &Peer) -> Self {
        Self::from(peer.clone())
    }
}

/// A snapshot of a live session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareStatus {
    pub role: Option<Role>,
    pub connected: bool,
    pub host_name: String,
    pub folder: String,
    pub you: u64,
    pub peers: Vec<Peer>,
    pub files: Vec<String>,
    pub open_files: Vec<String>,
    pub error: Option<String>,
}

impl ShareStatus {
    pub fn is_host(&self) -> bool {
        self.role == Some(Role::Host)
    }

    pub fn peer_count(&self) -> usize {
        self.peers.len()
    }

    pub fn guest_count(&self) -> usize {
        self.peers.iter().filter(|peer| !peer.host).count()
    }

    pub fn is_active(&self) -> bool {
        self.role.is_some()
    }
}

/// Something the local user may want to show, log or react to.
#[derive(Clone, Debug, PartialEq)]
pub enum SessionEvent {
    /// The host accepted this peer and listed the shared files.
    Welcome {
        you: u64,
        host: String,
        folder: String,
        files: Vec<String>,
        peers: Vec<Peer>,
    },
    /// The participant list or a cursor moved.
    Peers { peers: Vec<Peer> },
    /// A file's initial text arrived (or the host opened it locally).
    Opened {
        path: String,
        rev: u64,
        text: String,
    },
    /// An operation was applied to an open file.
    Applied {
        path: String,
        rev: u64,
        op: Op,
        author: u64,
        ai: Option<AiInfo>,
    },
    /// The host refused a request or a guest was throttled.
    Refused { why: String },
    /// The session ended from the other side.
    Closed { why: String },
}
