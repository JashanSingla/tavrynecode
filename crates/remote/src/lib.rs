//! Remote workspaces for Tavryne Code.
//!
//! The desktop can drive a workspace on another machine through a small framed
//! JSON protocol: listing, scanning, reading, writing, searching and Git. The
//! same server code runs over stdio for SSH and WSL sessions, or on a loopback
//! TCP socket when the editor starts the helper itself.
//!
//! ```no_run
//! use tavryne_remote::{RemoteClient, spawn_server};
//!
//! let server = spawn_server(0)?;
//! let mut client = RemoteClient::connect_tcp(server.addr())?;
//! let entries = client.list("/home/me/project")?;
//! for entry in entries {
//!     println!("{}", entry.name);
//! }
//! # Ok::<(), tavryne_remote::RemoteError>(())
//! ```
//!
//! Every frame is one kind byte, a little-endian `u32` length and a payload of
//! at most [`MAX_FRAME_BYTES`]. JSON frames carry a [`Request`] or a
//! [`Response`]; byte frames carry file contents or the body of a write. The
//! transport is blocking and thread based; there is no async runtime.
//!
//! [`WslTarget`] converts between Linux paths and their `\\wsl.localhost`
//! shares, and [`normalize`], [`join`], [`parent`] and [`shorten`] are the
//! small path helpers shared by remote sessions.

#![forbid(unsafe_code)]

mod client;
mod error;
mod paths;
pub mod proto;
mod server;
mod wsl;

pub use client::RemoteClient;
pub use error::{RemoteError, Result};
pub use paths::{
    display_relative, expand_home, home_dir, is_absolute, join, normalize, parent, shorten,
};
pub use proto::{
    DirEntry, FRAME_BYTES, FRAME_JSON, FileHitsWire, GitWire, Hello, HitWire, MAX_FRAME_BYTES,
    PROTOCOL_VERSION, Request, Response, SearchWire, Stat, read_frame, write_frame,
};
pub use server::{Answer, ServerHandle, handle_request, serve_listener, serve_stdio, spawn_server};
pub use wsl::{
    WslTarget, parse_distros, windows_to_wsl, wsl_available, wsl_distros, wsl_to_windows,
};
