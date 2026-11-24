//! Live share for Tavryne Code.
//!
//! A host shares a workspace with peers over an encrypted TCP connection.
//! Edits are exchanged as operational-transform operations, cursors and file
//! opens are broadcast, and each session's traffic is sealed with the secret
//! carried in the invite code.
//!
//! The crate is UI-agnostic: [`page`] holds the values an egui surface renders,
//! [`session`] owns the network and document state, and `relay`/`reach` handle
//! the ways a guest can find the host. Nothing here depends on a GUI toolkit.

#![forbid(unsafe_code)]

pub mod crypto;
pub mod error;
pub mod ot;
pub mod page;
pub mod proto;
pub mod ratelimit;
pub mod reach;
pub mod relay;
pub mod session;
pub mod share;

pub use crypto::{
    FrameCodec, INVITE_PREFIX, Invite, MAX_FRAME, NONCE_LEN, SECRET_LEN, Secret, TAG_LEN,
    derive_key, new_secret, open, random, seal,
};
pub use error::{CollabError, Result};
pub use ot::{Client, Comp, Op, Server, invert};
pub use page::{PeerState, Role, SessionEvent, ShareStatus};
pub use proto::{AiInfo, Msg, Peer};
pub use ratelimit::Bucket;
pub use reach::{
    DualStackListener, PathKind, Reach, State, bind_dual_stack, bind_v6_only, is_global_v6,
    is_private_v4, lan_addresses, local_ip, reachable,
};
pub use relay::{RelayClient, RelayConfig, relay_answer, relay_answer_bytes};
pub use session::{
    HostConfig, SHARE_SECRET_LEN, Session, TcpTransport, Transport, read_message, write_message,
};
pub use share::{ensure_shareable, is_shareable, safe_components};
