//! AI agent workspace core.
//!
//! Tavryne Code's agent support without any UI: an Agent Client Protocol (ACP)
//! client that spawns an installed agent CLI over stdio, a persisted chat
//! history, a token-saver policy, usage/limit parsing, web fetches and
//! worktree accounts. The egui shell renders this state and forwards intent;
//! nothing here opens a window and nothing here is async.

#![forbid(unsafe_code)]

pub mod acp;
pub mod catalog;
pub mod chat;
pub mod limit;
pub mod saver;
pub mod settings;
pub mod usage;
pub mod util;
pub mod web;
pub mod worktree;

pub use acp::{
    AcpClient, AcpError, AcpEvent, PermissionOption, PermissionRequest, Status, content_text,
    item_from_update, permission_from_params,
};
pub use catalog::{KNOWN, Known, Launch, Meta};
pub use chat::{Chat, ChatStore, ChatView, Item, Recency};
pub use limit::{LimitState, is_limit_text, next_reset_timestamp, reset_clock};
pub use saver::{SaverState, guidance, instruction, pack_labels, trim_prose, trim_tool_output};
pub use settings::{Access, AgentSettings, config_dir, settings_path};
pub use usage::{
    Limit, LiveUsage, UsageReport, UsageState, Window, parse_context, parse_usage, until,
};
pub use web::Web;
pub use worktree::{Account, WorktreeEntry, parse_worktree_list};
