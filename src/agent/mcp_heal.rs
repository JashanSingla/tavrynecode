use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

const LOOPBACK_PROBE_TIMEOUT: Duration = Duration::from_millis(120);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpInitError {
    pub server: String,
    pub ipv6_refused_port: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HealAction {
    FixedIpv4 { name: String, port: u16 },
    Quarantined { name: String, detail: String },
    Restored { name: String },
    RepairedJson { path: String },
    DisabledInjected { name: String },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HealReport {
    pub actions: Vec<HealAction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopbackTarget {
    pub host_is_localhost: bool,
    pub port: u16,
    pub ipv4_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
struct QuarantineStore {
    entries: Vec<QuarantinedServer>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QuarantinedServer {
    config_path: String,
    name: String,
    entry: Value,
    reason: String,
    #[serde(default)]
    auto_restore: bool,
}

pub fn quarantine_path() -> PathBuf {
    crate::settings::config_dir().join("mcp_quarantine.json")
}

/// Returns primary MCP JSON config files read by the active ACP agent.
pub fn config_paths_for(agent_id: &str, account_dir: Option<&Path>) -> Vec<PathBuf> {
    let home = account_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(super::worktree::default_home_dir);
    let mut out = Vec::new();
    if agent_id == "antigravity-acp" || agent_id.starts_with("antigravity") {
        let primary = home.join(".gemini").join("config").join("mcp_config.json");
        if primary.is_file() {
            out.push(primary);
        }
        let legacy = home
            .join(".gemini")
            .join("antigravity")
            .join("mcp_config.json");
        if legacy.is_file() && !out.contains(&legacy) {
            out.push(legacy);
        }
    } else if agent_id.starts_with("claude") {
        let p = home.join(".claude.json");
        if p.is_file() {
            out.push(p);
        }
    } else if agent_id.starts_with("gemini") {
        let p = home.join(".gemini").join("settings.json");
        if p.is_file() {
            out.push(p);
        }
    }
    out
}

/// Also includes plugin `mcp_config.json` files for targeted runtime repair when a named server fails.
fn plugin_config_paths_for(agent_id: &str, account_dir: Option<&Path>) -> Vec<PathBuf> {
    if !(agent_id == "antigravity-acp" || agent_id.starts_with("antigravity")) {
        return Vec::new();
    }
    let home = account_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(super::worktree::default_home_dir);
    let plugins_dir = home.join(".gemini").join("config").join("plugins");
    let Ok(rd) = std::fs::read_dir(plugins_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path().join("mcp_config.json");
        if p.is_file() {
            out.push(p);
        }
    }
    out.sort();
    out
}

/// Parses an MCP initialization failure banner from ACP agent output or JSON-RPC errors.
pub fn parse_mcp_init_error(text: &str) -> Option<McpInitError> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 2000 {
        return None;
    }
    let head = if trimmed.len() > 400 {
        let mut cut = 400;
        while !trimmed.is_char_boundary(cut) {
            cut -= 1;
        }
        &trimmed[..cut]
    } else {
        trimmed
    };
    let low = head.to_ascii_lowercase();
    let looks_like_mcp_err = low.contains("mcp server")
        && (low.contains("failed to initialize")
            || low.contains("failed to connect")
            || low.contains("failed to start")
            || low.contains("error initializing")
            || low.contains("rejected by transport")
            || low.contains("connection refused")
            || low.contains("actively refused"));
    if !looks_like_mcp_err {
        return None;
    }

    let server = extract_server_name(head)?;
    let ipv6_refused_port = extract_ipv6_refused_port(trimmed);
    Some(McpInitError {
        server,
        ipv6_refused_port,
    })
}

fn extract_server_name(text: &str) -> Option<String> {
    let low = text.to_ascii_lowercase();
    let idx = low.find("mcp server")?;
    let after = text[idx + "mcp server".len()..].trim_start();
    for quote in ['\'', '"', '`'] {
        if let Some(rest) = after.strip_prefix(quote) {
            if let Some(end) = rest.find(quote) {
                let name = rest[..end].trim();
                if is_valid_server_name(name) {
                    return Some(name.to_string());
                }
            }
        }
    }
    let bare = after
        .trim_start_matches(':')
        .trim_start()
        .split(|c: char| c.is_whitespace() || matches!(c, ':' | ',' | ';' | ')' | '('))
        .next()
        .unwrap_or("");
    is_valid_server_name(bare).then(|| bare.to_string())
}

fn is_valid_server_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !matches!(
            name.to_ascii_lowercase().as_str(),
            "failed" | "error" | "is" | "was" | "did" | "could"
        )
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '@' | ':'))
}

fn extract_ipv6_refused_port(text: &str) -> Option<u16> {
    let marker = "[::1]:";
    let idx = text.find(marker)?;
    let digits: String = text[idx + marker.len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse::<u16>().ok()
}

pub fn parse_loopback_url(url: &str) -> Option<LoopbackTarget> {
    let trimmed = url.trim();
    let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("http://") {
        ("http://", r)
    } else if let Some(r) = trimmed.strip_prefix("https://") {
        ("https://", r)
    } else {
        return None;
    };
    let default_port = if scheme == "https://" { 443 } else { 80 };
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let (host, port_str) = if let Some(after_bracket) = authority.strip_prefix("[::1]") {
        let port_part = after_bracket.strip_prefix(':');
        ("[::1]", port_part)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        (h, Some(p))
    } else {
        (authority, None)
    };
    let host_low = host.to_ascii_lowercase();
    let host_is_localhost = host_low == "localhost";
    if !host_is_localhost && host_low != "127.0.0.1" && host_low != "[::1]" {
        return None;
    }
    let port = match port_str {
        Some(p) if !p.is_empty() => p.parse::<u16>().ok()?,
        Some(_) => return None,
        None => default_port,
    };
    let ipv4_url = match port_str {
        Some(p) => format!("{scheme}127.0.0.1:{p}{tail}"),
        None => format!("{scheme}127.0.0.1{tail}"),
    };
    Some(LoopbackTarget {
        host_is_localhost,
        port,
        ipv4_url,
    })
}

pub fn probe_loopback_port(port: u16) -> (bool, bool) {
    let v4 = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let v6 = SocketAddr::from((Ipv6Addr::LOCALHOST, port));
    let v4_ok = TcpStream::connect_timeout(&v4, LOOPBACK_PROBE_TIMEOUT).is_ok();
    let v6_ok = TcpStream::connect_timeout(&v6, LOOPBACK_PROBE_TIMEOUT).is_ok();
    (v4_ok, v6_ok)
}

/// Validates a Tavryne Code-injected ACP `mcpServers` entry before sending it in `session/new`.
pub fn validate_injected_server(entry: &Value) -> bool {
    let Some(obj) = entry.as_object() else {
        return false;
    };
    let Some(name) = obj.get("name").and_then(Value::as_str) else {
        return false;
    };
    if name.trim().is_empty() {
        return false;
    }
    if let Some(cmd) = obj.get("command").and_then(Value::as_str) {
        return stdio_entry_available(cmd, obj.get("args"));
    }
    obj.get("url")
        .or_else(|| obj.get("serverUrl"))
        .and_then(Value::as_str)
        .is_some_and(|u| !u.trim().is_empty())
}

fn stdio_entry_available(cmd: &str, args: Option<&Value>) -> bool {
    let cmd = cmd.trim();
    if cmd.is_empty() {
        return false;
    }
    let cmd_ok = if cmd.contains(['\\', '/']) {
        Path::new(cmd).is_file()
    } else {
        crate::term::on_path(cmd)
    };
    if !cmd_ok {
        return false;
    }
    let stem = Path::new(cmd)
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let is_runner = matches!(
        stem.as_str(),
        "node" | "python" | "python3" | "py" | "deno" | "bun"
    );
    if is_runner {
        if let Some(first_script) = args.and_then(Value::as_array).and_then(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .find(|a| !a.starts_with('-'))
        }) {
            let looks_like_file = first_script.contains(['\\', '/'])
                || first_script.ends_with(".js")
                || first_script.ends_with(".mjs")
                || first_script.ends_with(".cjs")
                || first_script.ends_with(".ts")
                || first_script.ends_with(".py");
            if looks_like_file && Path::new(first_script).is_absolute() {
                return Path::new(first_script).is_file();
            }
        }
    }
    true
}

fn entry_url_key(obj: &serde_json::Map<String, Value>) -> Option<(&'static str, &str)> {
    if let Some(u) = obj.get("url").and_then(Value::as_str) {
        return Some(("url", u));
    }
    if let Some(u) = obj.get("serverUrl").and_then(Value::as_str) {
        return Some(("serverUrl", u));
    }
    None
}

enum EntryHealth {
    Healthy,
    NeedsIpv4Rewrite {
        key: &'static str,
        new_url: String,
        port: u16,
    },
    Broken(String),
}

fn check_entry_health(entry: &Value, probe: &impl Fn(u16) -> (bool, bool)) -> EntryHealth {
    let Some(obj) = entry.as_object() else {
        return EntryHealth::Broken("invalid entry format".into());
    };
    if let Some((key, url)) = entry_url_key(obj) {
        if let Some(lb) = parse_loopback_url(url) {
            let (v4_ok, v6_ok) = probe(lb.port);
            if lb.host_is_localhost && v4_ok && !v6_ok {
                return EntryHealth::NeedsIpv4Rewrite {
                    key,
                    new_url: lb.ipv4_url,
                    port: lb.port,
                };
            }
            if !v4_ok && !v6_ok {
                return EntryHealth::Broken(format!("localhost:{} offline", lb.port));
            }
        }
        return EntryHealth::Healthy;
    }
    if let Some(cmd) = obj.get("command").and_then(Value::as_str) {
        if stdio_entry_available(cmd, obj.get("args")) {
            return EntryHealth::Healthy;
        }
        return EntryHealth::Broken(format!("missing executable or script ({cmd})"));
    }
    EntryHealth::Broken("missing 'command' or 'url'".into())
}

/// Removes trailing commas before `}` or `]` outside quoted strings so hand-edited JSON recovers cleanly.
fn strip_trailing_json_commas(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut in_str = false;
    let mut escape = false;
    let mut i = 0;
    while i < bytes.len() {
        let ch = raw[i..].chars().next().unwrap();
        let ch_len = ch.len_utf8();
        if in_str {
            out.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
            }
            i += ch_len;
            continue;
        }
        if ch == '"' {
            in_str = true;
            out.push(ch);
            i += ch_len;
            continue;
        }
        if ch == ',' {
            let rest = raw[i + ch_len..].trim_start();
            if rest.starts_with('}') || rest.starts_with(']') {
                i += ch_len;
                continue;
            }
        }
        out.push(ch);
        i += ch_len;
    }
    out
}

fn read_json_repairing(path: &Path) -> Option<(Value, bool)> {
    let raw = std::fs::read_to_string(path).ok()?;
    let trimmed = raw.trim_start_matches('\u{feff}');
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Some((v, false));
    }
    let cleaned = strip_trailing_json_commas(trimmed);
    if let Ok(v) = serde_json::from_str::<Value>(&cleaned) {
        return Some((v, true));
    }
    None
}

fn write_json_atomic(path: &Path, val: &Value) -> bool {
    let Ok(text) = serde_json::to_string_pretty(val) else {
        return false;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    if std::fs::write(&tmp, format!("{text}\n")).is_err() {
        return false;
    }
    if std::fs::rename(&tmp, path).is_err() {
        // Windows rename fails if destination already exists; fall back to direct overwrite.
        let ok = std::fs::write(path, format!("{text}\n")).is_ok();
        let _ = std::fs::remove_file(&tmp);
        return ok;
    }
    true
}

fn load_quarantine(path: &Path) -> QuarantineStore {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

fn save_quarantine(path: &Path, store: &QuarantineStore) {
    if let Ok(val) = serde_json::to_value(store) {
        let _ = write_json_atomic(path, &val);
    }
}

fn upsert_quarantine(
    store: &mut QuarantineStore,
    cfg: &Path,
    name: &str,
    entry: Value,
    reason: String,
    auto_restore: bool,
) {
    let cfg_str = cfg.to_string_lossy().into_owned();
    store
        .entries
        .retain(|e| !(same_cfg_path(&e.config_path, &cfg_str) && e.name == name));
    store.entries.push(QuarantinedServer {
        config_path: cfg_str,
        name: name.to_string(),
        entry,
        reason,
        auto_restore,
    });
}

fn entry_can_auto_restore(entry: &Value) -> bool {
    let Some(obj) = entry.as_object() else {
        return false;
    };
    if let Some((_, url)) = entry_url_key(obj) {
        return parse_loopback_url(url).is_some();
    }
    false
}

fn same_cfg_path(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.replace('/', "\\")
            .eq_ignore_ascii_case(&b.replace('/', "\\"))
    } else {
        a == b
    }
}

/// Runs before starting an agent: restores quarantined servers that are healthy again, fixes
/// localhost IPv6->IPv4 mismatches, and quarantines offline local HTTP / broken stdio entries.
pub fn preflight_and_heal(agent_id: &str, account_dir: Option<&Path>) -> HealReport {
    let paths = config_paths_for(agent_id, account_dir);
    let qpath = quarantine_path();
    preflight_and_heal_in(&paths, &qpath, probe_loopback_port)
}

pub fn preflight_and_heal_in(
    config_paths: &[PathBuf],
    quarantine_file: &Path,
    probe: impl Fn(u16) -> (bool, bool),
) -> HealReport {
    let mut report = HealReport::default();
    if config_paths.is_empty() {
        return report;
    }
    let mut store = load_quarantine(quarantine_file);
    let mut store_dirty = false;

    for cfg_path in config_paths {
        let Some((mut root, was_repaired)) = read_json_repairing(cfg_path) else {
            continue;
        };
        let mut cfg_dirty = was_repaired;
        if was_repaired {
            report.actions.push(HealAction::RepairedJson {
                path: cfg_path.display().to_string(),
            });
        }
        let Some(servers) = root.get_mut("mcpServers").and_then(Value::as_object_mut) else {
            if cfg_dirty {
                let _ = write_json_atomic(cfg_path, &root);
            }
            continue;
        };

        // 1. Auto-restore previously quarantined local entries for this config if they are healthy again.
        let cfg_str = cfg_path.to_string_lossy().into_owned();
        let mut keep = Vec::with_capacity(store.entries.len());
        for q in store.entries.drain(..) {
            if !q.auto_restore || !same_cfg_path(&q.config_path, &cfg_str) {
                keep.push(q);
                continue;
            }
            if servers.contains_key(&q.name) {
                store_dirty = true;
                continue;
            }
            match check_entry_health(&q.entry, &probe) {
                EntryHealth::Healthy => {
                    servers.insert(q.name.clone(), q.entry);
                    cfg_dirty = true;
                    store_dirty = true;
                    report.actions.push(HealAction::Restored { name: q.name });
                }
                EntryHealth::NeedsIpv4Rewrite { key, new_url, .. } => {
                    let mut restored = q.entry;
                    if let Some(o) = restored.as_object_mut() {
                        o.insert(key.to_string(), Value::String(new_url));
                    }
                    servers.insert(q.name.clone(), restored);
                    cfg_dirty = true;
                    store_dirty = true;
                    report.actions.push(HealAction::Restored { name: q.name });
                }
                EntryHealth::Broken(_) => keep.push(q),
            }
        }
        store.entries = keep;

        // 2. Check active entries: fix localhost->127.0.0.1 or quarantine unreachable/broken ones.
        let names: Vec<String> = servers.keys().cloned().collect();
        for name in names {
            let Some(entry) = servers.get(&name).cloned() else {
                continue;
            };
            match check_entry_health(&entry, &probe) {
                EntryHealth::Healthy => {}
                EntryHealth::NeedsIpv4Rewrite { key, new_url, port } => {
                    if let Some(o) = servers.get_mut(&name).and_then(Value::as_object_mut) {
                        o.insert(key.to_string(), Value::String(new_url));
                        cfg_dirty = true;
                        report.actions.push(HealAction::FixedIpv4 { name, port });
                    }
                }
                EntryHealth::Broken(reason) => {
                    if let Some(removed) = servers.remove(&name) {
                        let auto_restore = removed.as_object().is_some_and(|o| {
                            entry_url_key(o).is_some_and(|(_, u)| parse_loopback_url(u).is_some())
                                || o.get("command").and_then(Value::as_str).is_some()
                        });
                        upsert_quarantine(
                            &mut store,
                            cfg_path,
                            &name,
                            removed,
                            reason.clone(),
                            auto_restore,
                        );
                        cfg_dirty = true;
                        store_dirty = true;
                        report.actions.push(HealAction::Quarantined {
                            name,
                            detail: reason,
                        });
                    }
                }
            }
        }

        if cfg_dirty {
            let _ = write_json_atomic(cfg_path, &root);
        }
    }

    if store_dirty {
        save_quarantine(quarantine_file, &store);
    }
    report
}

/// Repairs a specific failing MCP server reported at runtime during `session/new` or `session/prompt`.
pub fn repair_failed_server(
    agent_id: &str,
    account_dir: Option<&Path>,
    err: &McpInitError,
    injected_names: &[String],
) -> Option<HealAction> {
    let mut paths = config_paths_for(agent_id, account_dir);
    for p in plugin_config_paths_for(agent_id, account_dir) {
        if !paths.contains(&p) {
            paths.push(p);
        }
    }
    let qpath = quarantine_path();
    repair_failed_server_in(&paths, &qpath, err, injected_names, probe_loopback_port)
}

pub fn repair_failed_server_in(
    config_paths: &[PathBuf],
    quarantine_file: &Path,
    err: &McpInitError,
    injected_names: &[String],
    probe: impl Fn(u16) -> (bool, bool),
) -> Option<HealAction> {
    if injected_names
        .iter()
        .any(|n| n.eq_ignore_ascii_case(&err.server))
    {
        return Some(HealAction::DisabledInjected {
            name: err.server.clone(),
        });
    }

    let mut store = load_quarantine(quarantine_file);
    for cfg_path in config_paths {
        let Some((mut root, _)) = read_json_repairing(cfg_path) else {
            continue;
        };
        let found = root
            .get("mcpServers")
            .and_then(Value::as_object)
            .and_then(|servers| {
                let key_name = servers
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(&err.server))?
                    .clone();
                let entry = servers.get(&key_name)?.clone();
                Some((key_name, entry))
            });
        let Some((key_name, entry)) = found else {
            continue;
        };
        if let Some(obj) = entry.as_object() {
            if let Some((url_key, url)) = entry_url_key(obj) {
                if let Some(lb) = parse_loopback_url(url) {
                    let (v4_ok, v6_ok) = probe(lb.port);
                    if lb.host_is_localhost
                        && v4_ok
                        && (!v6_ok || err.ipv6_refused_port == Some(lb.port))
                    {
                        if let Some(o) = root
                            .get_mut("mcpServers")
                            .and_then(Value::as_object_mut)
                            .and_then(|s| s.get_mut(&key_name))
                            .and_then(Value::as_object_mut)
                        {
                            o.insert(url_key.to_string(), Value::String(lb.ipv4_url));
                        }
                        if write_json_atomic(cfg_path, &root) {
                            return Some(HealAction::FixedIpv4 {
                                name: key_name,
                                port: lb.port,
                            });
                        }
                    }
                }
            }
        }
        let removed = root
            .get_mut("mcpServers")
            .and_then(Value::as_object_mut)
            .and_then(|s| s.remove(&key_name));
        if let Some(removed) = removed {
            if write_json_atomic(cfg_path, &root) {
                let auto_restore = entry_can_auto_restore(&removed);
                let detail = err
                    .ipv6_refused_port
                    .map(|p| format!("localhost:{p} offline"))
                    .unwrap_or_else(|| "failed to initialize".to_string());
                upsert_quarantine(
                    &mut store,
                    cfg_path,
                    &key_name,
                    removed,
                    detail.clone(),
                    auto_restore,
                );
                save_quarantine(quarantine_file, &store);
                return Some(HealAction::Quarantined {
                    name: key_name,
                    detail,
                });
            }
        }
    }
    None
}

pub fn format_heal_note(actions: &[HealAction], retrying: bool) -> Option<String> {
    if actions.is_empty() {
        return None;
    }
    let parts: Vec<String> = actions
        .iter()
        .map(|a| match a {
            HealAction::FixedIpv4 { name, port } => crate::trf!(
                "MCP '{name}' switched from localhost to 127.0.0.1:{port}";
                name => name,
                port => port
            ),
            HealAction::Quarantined { name, detail } => crate::trf!(
                "MCP '{name}' paused automatically ({detail}); it will reconnect once available";
                name => name,
                detail => detail
            ),
            HealAction::Restored { name } => crate::trf!(
                "MCP '{name}' is back online and reconnected";
                name => name
            ),
            HealAction::RepairedJson { .. } => {
                crate::i18n::tr("Repaired invalid MCP config JSON automatically").to_string()
            }
            HealAction::DisabledInjected { name } => crate::trf!(
                "MCP '{name}' skipped for this session after failing to start";
                name => name
            ),
        })
        .collect();
    let joined = parts.join(" · ");
    if retrying {
        Some(crate::trf!(
            "{0}. Restarting session and retrying your message…";
            0 => joined
        ))
    } else {
        Some(joined)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_antigravity_and_generic_mcp_init_errors() {
        let agy_err = "The MCP server 'blockbench' failed to initialize: calling \"initialize\": sending \"initialize\": rejected by transport: Post \"http://localhost:3000/bb-mcp\": dial tcp [::1]:3000: connectex: No connection could be made because the target machine actively refused it. Fix the MCP server, or remove it from your configuration and start a new session, to continue.";
        let parsed = parse_mcp_init_error(agy_err).expect("should parse Antigravity error");
        assert_eq!(parsed.server, "blockbench");
        assert_eq!(parsed.ipv6_refused_port, Some(3000));

        let generic = "Failed to initialize MCP server \"mine-imator\": process exited";
        let parsed2 = parse_mcp_init_error(generic).expect("should parse generic error");
        assert_eq!(parsed2.server, "mine-imator");
        assert_eq!(parsed2.ipv6_refused_port, None);

        assert!(parse_mcp_init_error("Here is how to configure an MCP server in JSON.").is_none());
    }

    #[test]
    fn parses_loopback_urls_and_ignores_remote_hosts() {
        let lb = parse_loopback_url("http://localhost:3000/bb-mcp").unwrap();
        assert!(lb.host_is_localhost);
        assert_eq!(lb.port, 3000);
        assert_eq!(lb.ipv4_url, "http://127.0.0.1:3000/bb-mcp");

        let v6 = parse_loopback_url("http://[::1]:8080/mcp?x=1").unwrap();
        assert!(!v6.host_is_localhost);
        assert_eq!(v6.port, 8080);
        assert_eq!(v6.ipv4_url, "http://127.0.0.1:8080/mcp?x=1");

        assert!(parse_loopback_url("https://mcp.cloudflare.com/mcp").is_none());
    }

    #[test]
    fn preflight_quarantines_offline_local_mcp_and_restores_when_online() {
        let dir = std::env::temp_dir().join(format!(
            "tavrynecode_mcp_heal_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("mcp_config.json");
        let quar = dir.join("mcp_quarantine.json");
        std::fs::write(
            &cfg,
            r#"{
  "mcpServers": {
    "blockbench": { "url": "http://localhost:3000/bb-mcp" },
    "cloudflare": { "url": "https://mcp.cloudflare.com/mcp" },
  }
}"#,
        )
        .unwrap();

        // Offline port 3000 + trailing comma -> repairs JSON & quarantines blockbench, keeps cloudflare.
        let r1 = preflight_and_heal_in(&[cfg.clone()], &quar, |_| (false, false));
        assert!(r1
            .actions
            .iter()
            .any(|a| matches!(a, HealAction::RepairedJson { .. })));
        assert!(r1
            .actions
            .iter()
            .any(|a| matches!(a, HealAction::Quarantined { name, .. } if name == "blockbench")));
        let after1: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert!(after1["mcpServers"].get("blockbench").is_none());
        assert!(after1["mcpServers"].get("cloudflare").is_some());

        // Blockbench comes online on IPv4 only -> auto-restores with 127.0.0.1!
        let r2 = preflight_and_heal_in(&[cfg.clone()], &quar, |p| (p == 3000, false));
        assert!(r2
            .actions
            .iter()
            .any(|a| matches!(a, HealAction::Restored { name } if name == "blockbench")));
        let after2: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(
            after2["mcpServers"]["blockbench"]["url"].as_str(),
            Some("http://127.0.0.1:3000/bb-mcp")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_repair_rewrites_ipv4_when_listening_or_quarantines_when_dead() {
        let dir = std::env::temp_dir().join(format!(
            "tavrynecode_mcp_rt_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("mcp_config.json");
        let quar = dir.join("mcp_quarantine.json");
        std::fs::write(
            &cfg,
            serde_json::to_string_pretty(&json!({
                "mcpServers": {
                    "blockbench": { "url": "http://localhost:3000/bb-mcp" }
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let err = McpInitError {
            server: "blockbench".into(),
            ipv6_refused_port: Some(3000),
        };
        let act = repair_failed_server_in(&[cfg.clone()], &quar, &err, &[], |p| (p == 3000, false));
        assert_eq!(
            act,
            Some(HealAction::FixedIpv4 {
                name: "blockbench".into(),
                port: 3000
            })
        );
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert_eq!(
            v["mcpServers"]["blockbench"]["url"].as_str(),
            Some("http://127.0.0.1:3000/bb-mcp")
        );

        // If it still fails when offline, quarantine cleanly.
        let act2 = repair_failed_server_in(&[cfg.clone()], &quar, &err, &[], |_| (false, false));
        assert!(matches!(act2, Some(HealAction::Quarantined { name, .. }) if name == "blockbench"));
        let v2: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).unwrap()).unwrap();
        assert!(v2["mcpServers"].get("blockbench").is_none());

        // Injected Tavryne Code server gets disabled cleanly without editing config files.
        let inj_err = McpInitError {
            server: "browser".into(),
            ipv6_refused_port: None,
        };
        let act3 = repair_failed_server_in(
            &[cfg.clone()],
            &quar,
            &inj_err,
            &["browser".to_string()],
            |_| (false, false),
        );
        assert_eq!(
            act3,
            Some(HealAction::DisabledInjected {
                name: "browser".into()
            })
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
