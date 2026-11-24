//! Model metadata and the catalogue of knowable agent CLIs.
//!
//! Model limits come from opencode's `models.json` cache; agent programs are
//! found on `PATH` (and in the usual install directories that GUI processes
//! miss). Nothing here starts a process or touches the network.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::Value;

/// Context and output limits for one model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub context: u64,
    pub output: u64,
    pub free: bool,
}

static KEPT: Mutex<Option<HashMap<String, Meta>>> = Mutex::new(None);

/// opencode's cache of model metadata, when present.
pub fn file() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir).join("opencode").join("models.json"));
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(
        PathBuf::from(home)
            .join(".cache")
            .join("opencode")
            .join("models.json"),
    )
}

/// Read limits for the requested `provider/model` ids out of a models.json.
pub fn parse(json: &str, ids: &[String]) -> HashMap<String, Meta> {
    let Ok(value) = serde_json::from_str::<Value>(json) else {
        return HashMap::new();
    };
    let mut out = HashMap::new();
    for id in ids {
        let Some((provider, model)) = id.split_once('/') else {
            continue;
        };
        let found = &value[provider]["models"][model];
        let number = |v: &Value| {
            v.as_u64()
                .or_else(|| v.as_f64().map(|f| f as u64))
                .unwrap_or(0)
        };
        let context = number(&found["limit"]["context"]);
        if context == 0 {
            continue;
        }
        let cost = |key: &str| found["cost"][key].as_f64();
        let free = matches!(
            (cost("input"), cost("output")),
            (Some(i), Some(o)) if i == 0.0 && o == 0.0
        );
        out.insert(
            id.clone(),
            Meta {
                context,
                output: number(&found["limit"]["output"]),
                free,
            },
        );
    }
    out
}

/// Look up already-loaded metadata.
pub fn get(id: &str) -> Option<Meta> {
    KEPT.lock().ok()?.as_ref()?.get(id).copied()
}

/// Ids that still have no metadata after the last [`load`].
pub fn missing(ids: &[String]) -> Vec<String> {
    let Ok(guard) = KEPT.lock() else {
        return ids.to_vec();
    };
    match guard.as_ref() {
        None => ids.to_vec(),
        Some(known) => ids
            .iter()
            .filter(|id| !known.contains_key(*id))
            .cloned()
            .collect(),
    }
}

/// Merge metadata for `ids` from the cache file into the in-memory table.
///
/// A missing or malformed cache is not an error: the caller simply keeps the
/// ids in [`missing`] and can retry later.
pub fn load(ids: &[String]) {
    let found = file()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|json| parse(&json, ids))
        .unwrap_or_default();
    if let Ok(mut guard) = KEPT.lock() {
        guard.get_or_insert_with(HashMap::new).extend(found);
    }
}

/// Anthropic's model id spelling for a family and version.
pub fn claude_id(family: &str, version: f32) -> String {
    let version = format!("{version}").replace('.', "-");
    format!("anthropic/claude-{}-{version}", family.to_lowercase())
}

/// A compact token count: `512`, `131K`, `1M`, `1.5M`.
pub fn tokens(n: u64) -> String {
    if n >= 950_000 {
        let millions = (n as f64 / 1_000_000.0 * 10.0).round() / 10.0;
        if millions.fract() == 0.0 {
            format!("{}M", millions as u64)
        } else {
            format!("{millions}M")
        }
    } else if n >= 1_000 {
        format!("{}K", (n as f64 / 1_000.0).round() as u64)
    } else {
        n.to_string()
    }
}

// ---------------------------------------------------------------------------
// Agent catalogue
// ---------------------------------------------------------------------------

/// A command that can start an agent in ACP mode.
pub type CommandSpec = (&'static str, &'static [&'static str]);

/// One agent we know how to find.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub id: &'static str,
    pub name: &'static str,
    pub vendor: &'static str,
    pub commands: &'static [CommandSpec],
}

/// The agents the menu offers. `commands` are tried in order on `PATH`.
pub const KNOWN: &[Known] = &[
    Known {
        id: "mura",
        name: "Mura",
        vendor: "MuaraAI",
        commands: &[("mura", &["acp"])],
    },
    Known {
        id: "opencode-v2",
        name: "OpenCode 2",
        vendor: "Anomaly · open source",
        commands: &[("opencode2", &["acp"]), ("opencode", &["acp"])],
    },
    Known {
        id: "opencode",
        name: "OpenCode",
        vendor: "Anomaly · open source",
        commands: &[("opencode", &["acp"])],
    },
    Known {
        id: "claude-acp",
        name: "Claude Agent",
        vendor: "Anthropic",
        commands: &[("claude-agent-acp", &[]), ("claude-code-acp", &[])],
    },
    Known {
        id: "codex-acp",
        name: "Codex",
        vendor: "OpenAI",
        commands: &[("codex-acp", &[])],
    },
    Known {
        id: "gemini",
        name: "Gemini CLI",
        vendor: "Google",
        commands: &[("gemini", &["--acp"])],
    },
    Known {
        id: "github-copilot-cli",
        name: "GitHub Copilot",
        vendor: "GitHub",
        commands: &[("copilot", &["--acp"])],
    },
    Known {
        id: "cursor",
        name: "Cursor",
        vendor: "Anysphere",
        commands: &[("cursor-agent", &["acp"])],
    },
    Known {
        id: "qwen-code",
        name: "Qwen Code",
        vendor: "Alibaba",
        commands: &[("qwen", &["--acp"])],
    },
    Known {
        id: "kimi-code",
        name: "Kimi Code",
        vendor: "Moonshot AI",
        commands: &[],
    },
    Known {
        id: "commandcode",
        name: "Command Code",
        vendor: "Command Code · open models",
        commands: &[("commandcode", &["acp"]), ("cmdc", &["acp"])],
    },
    Known {
        id: "goose",
        name: "goose",
        vendor: "Block",
        commands: &[("goose", &["acp"])],
    },
    Known {
        id: "mistral-vibe",
        name: "Mistral Vibe",
        vendor: "Mistral AI",
        commands: &[("vibe-acp", &[])],
    },
    Known {
        id: "cline",
        name: "Cline",
        vendor: "Cline",
        commands: &[("cline", &["--acp"])],
    },
    Known {
        id: "kilo",
        name: "Kilo",
        vendor: "Kilo Code",
        commands: &[("kilo", &["acp"])],
    },
    Known {
        id: "auggie",
        name: "Auggie CLI",
        vendor: "Augment Code",
        commands: &[("auggie", &["--acp"])],
    },
    Known {
        id: "factory-droid",
        name: "Factory Droid",
        vendor: "Factory",
        commands: &[("droid", &["exec", "--output-format", "acp-daemon"])],
    },
    Known {
        id: "junie",
        name: "Junie",
        vendor: "JetBrains",
        commands: &[("junie", &["--acp=true"])],
    },
];

/// A program plus arguments that starts an ACP agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl Launch {
    pub fn new(program: impl Into<PathBuf>, args: &[&str]) -> Self {
        Self {
            program: program.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// A `Command` ready to have stdio piped.
    pub fn command(&self) -> std::process::Command {
        let mut command = std::process::Command::new(&self.program);
        command.args(&self.args);
        command
    }
}

/// Look up an agent by id.
pub fn known(id: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.id == id)
}

/// The name shown in the UI; an unknown id is shown as itself.
pub fn display_name(id: &str) -> String {
    known(id)
        .map(|k| k.name.to_string())
        .unwrap_or_else(|| id.to_string())
}

pub fn is_opencode(id: &str) -> bool {
    id == "opencode" || id == "opencode-v2"
}

pub fn recommended(id: &str) -> bool {
    matches!(
        id,
        "opencode-v2" | "opencode" | "commandcode" | "claude-acp"
    )
}

pub fn experimental(id: &str) -> bool {
    id == "mura"
}

/// Directories searched for agent programs.
///
/// GUI processes often start with a shorter `PATH` than a shell, so the common
/// per-user install locations are appended.
pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    let var = |key: &str| {
        std::env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(home) = var("HOME").or_else(|| var("USERPROFILE")) {
        for rel in [
            ".local/bin",
            ".opencode/bin",
            ".bun/bin",
            ".cargo/bin",
            ".volta/bin",
            "scoop/shims",
            ".deno/bin",
            ".npm-global/bin",
        ] {
            dirs.push(home.join(rel));
        }
    }
    if let Some(appdata) = var("APPDATA") {
        dirs.push(appdata.join("npm"));
    }
    if let Some(local) = var("LOCALAPPDATA") {
        for rel in [
            "pnpm",
            "Microsoft/WinGet/Links",
            "GitHubCopilotCLI",
            "Programs/opencode",
        ] {
            dirs.push(local.join(rel));
        }
    }
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|dir| {
        !dir.as_os_str().is_empty() && seen.insert(dir.to_string_lossy().to_ascii_lowercase())
    });
    dirs
}

/// Find an executable on `PATH` (and the fallback install directories).
pub fn which(exe: &str) -> Option<PathBuf> {
    let extensions: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ".com", ""]
    } else {
        &[""]
    };
    for dir in search_dirs() {
        for ext in extensions {
            let candidate = dir.join(format!("{exe}{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Resolve `agent_id` to a runnable program, searching `PATH`.
pub fn locate(agent_id: &str) -> Option<Launch> {
    let known = known(agent_id)?;
    for (exe, args) in known.commands {
        if let Some(program) = which(exe) {
            return Some(Launch {
                program,
                args: args.iter().map(|a| a.to_string()).collect(),
            });
        }
    }
    None
}

/// Ids of every known agent that is reachable on this machine.
pub fn installed() -> Vec<String> {
    KNOWN
        .iter()
        .filter(|k| locate(k.id).is_some())
        .map(|k| k.id.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{KNOWN, claude_id, known, locate, missing, parse, tokens};

    #[test]
    fn reads_limits_and_free_models() {
        let json = r#"{"opencode":{"models":{
            "glm-5.3-flash-free":{"limit":{"context":200000,"output":32000},"cost":{"input":0,"output":0}},
            "glm-5.3":{"limit":{"context":1000000,"output":131072},"cost":{"input":1.4,"output":4}}}},
            "anthropic":{"models":{"claude-opus-5-5":{"limit":{"context":1000000,"output":128000},"cost":{"input":4,"output":20}}}}}"#;
        let ids: Vec<String> = [
            "opencode/glm-5.3-flash-free",
            "opencode/glm-5.3",
            "opencode/nope",
            "anthropic/claude-opus-5-5",
        ]
        .map(String::from)
        .to_vec();
        let meta = parse(json, &ids);
        assert!(meta["opencode/glm-5.3-flash-free"].free);
        assert_eq!(meta["opencode/glm-5.3-flash-free"].context, 200_000);
        assert_eq!(meta["opencode/glm-5.3-flash-free"].output, 32_000);
        assert!(!meta["opencode/glm-5.3"].free);
        assert!(!meta.contains_key("opencode/nope"));
        assert_eq!(meta[&claude_id("Opus", 5.5)].output, 128_000);
        assert_eq!(claude_id("Sonnet", 5.0), "anthropic/claude-sonnet-5");
        assert!(parse("not json", &ids).is_empty());
    }

    #[test]
    fn token_counts_read_short() {
        assert_eq!(tokens(1_048_576), "1M");
        assert_eq!(tokens(1_000_000), "1M");
        assert_eq!(tokens(262_144), "262K");
        assert_eq!(tokens(131_072), "131K");
        assert_eq!(tokens(1_500_000), "1.5M");
        assert_eq!(tokens(999), "999");
    }

    #[test]
    fn missing_metadata_is_reported() {
        let ids = vec!["unknown/none".to_string()];
        assert_eq!(missing(&ids), ids);
    }

    #[test]
    fn known_agents_have_unique_ids_and_commands() {
        let mut ids: Vec<&str> = KNOWN.iter().map(|k| k.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), KNOWN.len());

        let commandcode = known("commandcode").expect("Command Code is in the known list");
        assert!(commandcode.vendor.contains("Command Code"));
        assert!(
            commandcode
                .commands
                .iter()
                .any(|(exe, args)| *exe == "commandcode" && *args == ["acp"])
        );
        assert!(
            commandcode
                .commands
                .iter()
                .all(|(exe, _)| *exe != "cmd" && *exe != "sh")
        );
        assert_eq!(super::display_name("commandcode"), "Command Code");
        assert_eq!(super::display_name("made-up"), "made-up");
    }

    #[test]
    fn locating_a_missing_agent_is_not_an_error() {
        assert_eq!(locate("definitely-not-an-agent-id"), None);
        assert_eq!(locate("kimi-code"), None);
    }
}
