//! Agent settings, loaded and saved atomically under the user's config dir.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::util;
use crate::worktree::Account;

/// How much the agent may do without asking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    /// Read and search only; writes are refused.
    Read,
    /// Reads run freely, edits ask.
    #[default]
    Write,
    /// Everything runs freely.
    Full,
}

impl Access {
    pub const ALL: [Access; 3] = [Access::Read, Access::Write, Access::Full];

    pub fn id(self) -> &'static str {
        match self {
            Access::Read => "read",
            Access::Write => "write",
            Access::Full => "full",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Access::Read => "Read only",
            Access::Write => "Read and edit",
            Access::Full => "Full access",
        }
    }

    pub fn from_id(id: &str) -> Access {
        match id {
            "read" => Access::Read,
            "full" => Access::Full,
            _ => Access::Write,
        }
    }

    pub fn allows_write(self) -> bool {
        self != Access::Read
    }

    /// Whether a tool of `kind` may run without a prompt.
    ///
    /// `None` means ask: read-only work in `Write` mode still asks for edits,
    /// and `Read` mode asks about anything that changes the machine.
    pub fn auto_allow(self, kind: &str) -> Option<bool> {
        let reads = matches!(kind, "read" | "search" | "fetch" | "think");
        let writes = matches!(kind, "edit" | "delete" | "move");
        match self {
            Access::Full => Some(true),
            Access::Write if reads || writes => Some(true),
            Access::Read if reads => Some(true),
            Access::Read => Some(false),
            Access::Write => None,
        }
    }
}

/// Every persisted agent preference.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentSettings {
    /// Agent id, or `"auto"` to use the first installed one.
    pub cli: String,
    pub access: Access,
    /// Access level restored when leaving full access.
    pub access_off: Access,
    pub saver_packs: Vec<String>,
    pub saver_level: String,
    pub saver_compact: bool,
    pub saver_compact_at: u8,
    pub resume_at_reset: bool,
    pub notify: bool,
    pub follow_edits: bool,
    pub full_left_w: f32,
    pub full_right_w: f32,
    pub browser: String,
    pub browser_headless: bool,
    pub accounts: Vec<Account>,
    /// family -> account name.
    pub account: HashMap<String, String>,
    /// `"agent:option"` -> value.
    pub options: HashMap<String, String>,
    pub chat_view: String,
    pub idle_min: u32,
}

impl Default for AgentSettings {
    fn default() -> Self {
        Self {
            cli: "auto".into(),
            access: Access::Write,
            access_off: Access::Write,
            saver_packs: Vec::new(),
            saver_level: "full".into(),
            saver_compact: true,
            saver_compact_at: 70,
            resume_at_reset: false,
            notify: true,
            follow_edits: true,
            full_left_w: 0.0,
            full_right_w: 0.0,
            browser: "auto".into(),
            browser_headless: false,
            accounts: Vec::new(),
            account: HashMap::new(),
            options: HashMap::new(),
            chat_view: String::new(),
            idle_min: 10,
        }
    }
}

impl AgentSettings {
    /// Load from the default config path, falling back to defaults.
    pub fn load() -> Self {
        Self::load_from(&settings_path())
    }

    /// Load from `path`; a missing or unreadable file means defaults.
    pub fn load_from(path: &Path) -> Self {
        util::read_json(path).ok().flatten().unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        self.save_to(&settings_path())
    }

    /// Atomically write pretty JSON to `path`.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        util::write_json(path, self)
    }

    /// The access level actually in force.
    pub fn access(&self) -> Access {
        self.access
    }

    /// Access to restore when the user leaves full access.
    pub fn access_off(&self) -> Access {
        match self.access_off {
            Access::Read => Access::Read,
            _ => Access::Write,
        }
    }

    /// Read a stored agent option (`"opencode:model"`).
    pub fn option(&self, agent: &str, id: &str) -> Option<&str> {
        self.options
            .get(&format!("{agent}:{id}"))
            .map(String::as_str)
    }

    pub fn set_option(&mut self, agent: &str, id: &str, value: impl Into<String>) {
        self.options.insert(format!("{agent}:{id}"), value.into());
    }

    /// The preferred account name for `family`, if any.
    pub fn account_for(&self, family: &str) -> Option<&str> {
        self.account.get(family).map(String::as_str)
    }

    /// The full account record for `family`.
    pub fn find_account(&self, family: &str, name: &str) -> Option<&Account> {
        self.accounts
            .iter()
            .find(|a| a.family == family && a.name == name)
    }
}

/// `$XDG_CONFIG_HOME/tavryne`, or `~/.config/tavryne`.
pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| util::home_dir().map(|home| home.join(".config")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("tavryne")
}

/// `.../tavryne/settings.json`.
pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

#[cfg(test)]
mod tests {
    use super::{Access, AgentSettings};
    use crate::worktree::Account;

    #[test]
    fn access_levels_map_both_ways() {
        assert_eq!(Access::from_id("read"), Access::Read);
        assert_eq!(Access::from_id("full"), Access::Full);
        assert_eq!(Access::from_id("nonsense"), Access::Write);
        assert_eq!(Access::Full.auto_allow("edit"), Some(true));
        assert_eq!(Access::Write.auto_allow("edit"), Some(true));
        assert_eq!(Access::Write.auto_allow("other"), None);
        assert_eq!(Access::Read.auto_allow("read"), Some(true));
        assert_eq!(Access::Read.auto_allow("edit"), Some(false));
        assert!(!Access::Read.allows_write());
        assert!(Access::Write.allows_write());
    }

    #[test]
    fn settings_roundtrip_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.json");
        assert_eq!(AgentSettings::load_from(&path), AgentSettings::default());
        let mut s = AgentSettings {
            cli: "opencode-v2".into(),
            access: Access::Read,
            saver_packs: vec!["caveman".into()],
            ..Default::default()
        };
        s.set_option("opencode-v2", "model", "free");
        s.accounts.push(Account {
            name: "work".into(),
            family: "claude".into(),
            dir: dir.path().join("acct"),
        });
        s.account.insert("claude".into(), "work".into());
        s.save_to(&path).unwrap();
        let back = AgentSettings::load_from(&path);
        assert_eq!(back, s);
        assert_eq!(back.option("opencode-v2", "model"), Some("free"));
        assert_eq!(back.access(), Access::Read);
        assert_eq!(
            back.find_account("claude", "work").map(|a| a.name.as_str()),
            Some("work")
        );
        let names: Vec<String> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["settings.json"]);
    }

    #[test]
    fn corrupt_settings_fall_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(AgentSettings::load_from(&path), AgentSettings::default());
        std::fs::write(&path, "").unwrap();
        assert_eq!(AgentSettings::load_from(&path), AgentSettings::default());
    }

    #[test]
    fn defaults_are_sane() {
        let s = AgentSettings::default();
        assert_eq!(s.access_off(), Access::Write);
        assert_eq!(s.cli, "auto");
        assert!(s.saver_compact);
        assert_eq!(s.saver_compact_at, 70);
        let mut s = s;
        s.access_off = Access::Full;
        assert_eq!(s.access_off(), Access::Write);
    }
}
