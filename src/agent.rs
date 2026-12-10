use crate::agent_ctx::{self, RemoteSession};
use crate::core;
use crate::i18n::tr;
use crate::theme::{self, c, GlassExt};
use crate::workbench::{tool_button, SideView, Workbench};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    input::{InputEvent, InputState, Textarea, TextareaState},
    v_flex, Icon, IconName, Selectable, Sizable,
};
use gpui_kit::{prelude::FluentBuilder, *};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, PartialEq)]
pub enum Status {
    Off,
    Starting,
    Ready,
    Busy,
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AuthMethod {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Clone, Copy)]
pub(crate) enum Req {
    Initialize,
    Authenticate,
    Logout,
    NewSession,
    LoadSession,
    Prompt,
    SetOption { silent: bool, apply_effort: bool },
    Probe,
}

mod activity;
mod catalog;
pub(crate) mod chats;
mod find;
mod follow;
mod full;
mod limit;
mod markdown;
pub(crate) mod mcp_heal;
mod menu;
pub(crate) mod opt;
mod provider_form;
mod saver;
mod settings_modal;
pub(crate) mod shots;
mod table;
mod tidy;
pub(crate) mod updates;
mod usage;
mod web;
pub(crate) mod worktree;
pub(crate) use menu::Menu;

const MODE_ID: &str = "__mode";
const MODEL_ID: &str = "__model";
const FLAG_PREFIX: &str = "__flag:";

#[derive(Clone, Debug, PartialEq)]
pub struct ConfigOpt {
    pub id: String,
    pub name: String,
    pub category: String,
    pub current: String,
    pub choices: Vec<(String, String, String)>,
    pub boolean: bool,
}

impl ConfigOpt {
    fn from_acp(option: &Value) -> Option<Self> {
        let str_of = |o: &Value, k: &str| {
            o.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let kind = option
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("select");
        let id = str_of(option, "id");
        if id.is_empty() {
            return None;
        }
        let name = option
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(&id)
            .to_owned();
        if kind == "boolean" {
            return Some(Self {
                id,
                name,
                category: str_of(option, "category"),
                current: option.get("currentValue")?.as_bool()?.to_string(),
                choices: [("false", "Off"), ("true", "On")]
                    .map(|(value, label)| {
                        (
                            value.into(),
                            crate::i18n::tr(label).to_string(),
                            String::new(),
                        )
                    })
                    .into(),
                boolean: true,
            });
        }
        if kind != "select" {
            return None;
        }
        let category = str_of(option, "category");
        let category = match if category.is_empty() {
            id.as_str()
        } else {
            category.as_str()
        } {
            "effort" | "reasoning" | "reasoning_effort" | "reasoningEffort"
            | "reasoning-effort" | "thinking" | "thinking_level" | "thinkingLevel"
            | "thought_level" => "thought_level",
            "model" => "model",
            "agent" if category.is_empty() => "mode",
            "mode" => "mode",
            _ => &category,
        }
        .to_owned();
        let choices: Vec<_> = option
            .get("options")?
            .as_array()?
            .iter()
            .flat_map(|entry| {
                entry
                    .get("options")
                    .and_then(Value::as_array)
                    .map_or(std::slice::from_ref(entry), Vec::as_slice)
            })
            .filter_map(|entry| {
                let value = str_of(entry, "value");
                if value.is_empty() {
                    return None;
                }
                let name = str_of(entry, "name");
                let name = if name.is_empty() { value.clone() } else { name };
                Some((value, name, str_of(entry, "description")))
            })
            .collect();
        (!choices.is_empty()).then(|| Self {
            id,
            name,
            category,
            current: str_of(option, "currentValue"),
            choices,
            boolean: false,
        })
    }

    fn current_name(&self) -> &str {
        self.choices
            .iter()
            .find(|c| c.0 == self.current)
            .map(|c| c.1.as_str())
            .unwrap_or(&self.current)
    }
}

fn config_option_params(session: &str, id: &str, value: &str, boolean: bool) -> Value {
    if boolean {
        json!({ "sessionId": session, "configId": id, "type": "boolean", "value": value == "true" })
    } else {
        json!({ "sessionId": session, "configId": id, "value": value })
    }
}

pub fn model_groups(choices: &[(String, String, String)]) -> Vec<(String, Vec<(String, String)>)> {
    let mut free = Vec::new();
    let mut by: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for (value, name, _) in choices {
        let provider = value
            .split_once('/')
            .or_else(|| name.split_once('/'))
            .map(|(p, _)| p)
            .unwrap_or("")
            .to_string();
        let short = name
            .split_once('/')
            .map(|(_, n)| n)
            .unwrap_or(name)
            .trim()
            .to_string();
        let is_free = value.ends_with("-free") || short.to_lowercase().ends_with(" free");
        if is_free {
            let clean = short
                .strip_suffix(" Free")
                .or_else(|| short.strip_suffix(" free"))
                .unwrap_or(&short)
                .to_string();
            free.push((value.clone(), clean));
            continue;
        }
        match by.iter_mut().find(|g| g.0 == provider) {
            Some(g) => g.1.push((value.clone(), short)),
            None => by.push((provider, vec![(value.clone(), short)])),
        }
    }
    let mut out = Vec::new();
    if !free.is_empty() {
        out.push(("free".to_string(), free));
    }
    out.extend(by);
    out
}

pub enum Item {
    User(String),
    Text(String),
    Thought(String),
    Tool {
        id: String,
        title: String,
        status: String,
        kind: String,
    },
    Plan(Vec<(String, String)>),
    Note(String, bool),
    Branch(String),
    Web(web::Web),
    Images {
        tool: Option<String>,
        shots: Vec<shots::Shot>,
        hidden: bool,
    },
}

pub struct Queued {
    pub text: String,
    pub files: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InterruptedTask {
    pub user_prompt: String,
    pub progress: String,
}

pub(crate) struct PendingSteer {
    pub item: Queued,
    pub interrupted: Option<InterruptedTask>,
}

pub struct Permission {
    rpc_id: Value,
    title: String,
    options: Vec<(String, String, String)>, // (id, name, kind)
    kind: String,
    detail: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Chat {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub renamed: bool,
    pub updated: u64,
    pub messages: Vec<(String, String)>,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub keep: bool,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub session: Option<String>,
    #[serde(default)]
    pub pinned: bool,
}

fn when_label(ms: u64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let Some(t) = Local.timestamp_millis_opt(ms as i64).single() else {
        return String::new();
    };
    let now = Local::now();
    let days = (now.date_naive() - t.date_naive()).num_days();
    if days == 0 {
        t.format("%H.%M").to_string()
    } else if days == 1 {
        format!("{} {}", crate::i18n::tr("Yesterday"), t.format("%H.%M"))
    } else if t.year() == now.year() {
        t.format("%d %b %H.%M").to_string()
    } else {
        t.format("%d %b %Y").to_string()
    }
}

const HISTORY_FILE: &str = "agent-history.json";
const RECENT: usize = 4096;
const HISTORY_MAX: usize = 200;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn ago(ms: u64) -> String {
    let s = now_ms().saturating_sub(ms) / 1000;
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=86_399 => format!("{} h ago", s / 3600),
        86_400..=172_799 => "yesterday".into(),
        172_800..=1_209_599 => format!("{} days ago", s / 86_400),
        _ => format!("{} weeks ago", s / 604_800),
    }
}

fn transcript(items: &[Item]) -> String {
    let mut lines: Vec<String> = items
        .iter()
        .filter_map(|i| match i {
            Item::User(t) => Some(format!(
                "User: {}",
                t.chars().take(2000).collect::<String>()
            )),
            Item::Text(t) if !t.trim().is_empty() => Some(format!(
                "Assistant: {}",
                t.chars().take(2000).collect::<String>()
            )),
            _ => None,
        })
        .collect();
    let n = lines.len();
    lines.drain(..n.saturating_sub(20));
    lines.join("\n\n")
}

pub struct Change {
    pub path: PathBuf,
    pub before: Option<String>,
    pub added: usize,
    pub removed: usize,
    pub counted: bool,
}

pub struct AgentState {
    pub(crate) run: Run,
    pub(crate) runs: Vec<Run>,
    pub(crate) bg: bool,
    pub attachments: Vec<PathBuf>,
    chips_scroll: ScrollHandle,
    pub reloads: Vec<PathBuf>,
    pub follow_q: Vec<PathBuf>,
    pub(crate) user_nav: Option<std::time::Instant>,
    pub account_wait: Option<worktree::Account>,
    antigravity_default_signed_in: std::cell::Cell<Option<bool>>,
    pub auth_key_input: Entity<InputState>,
    pub gflow_busy: bool,
    pub gflow_note: Option<(String, bool)>,
    pub(crate) input: Entity<TextareaState>,
    pub(crate) draft_text: String,
    pub history: Vec<Chat>,
    pub show_history: bool,
    find: Option<find::Find>,
    pub mention: Option<(usize, Vec<usize>, usize)>,
    pub off_ctx: HashSet<String>,
    pub remote: Vec<RemoteSession>,
    pub remote_state: u8,
    pub remote_err: Option<String>,
    pub slash: Option<(Vec<SlashCmd>, usize)>,
    pub show_options: bool,
    pub editing: Option<usize>,
    pub installing: Option<(
        String,
        crate::acp::Tracker,
        Entity<crate::flux_anim::InstallAnim>,
    )>,
    pub ask_inputs: Vec<Entity<InputState>>,
    pub ask_clear: Vec<usize>,
    pub ask_missing: Option<String>,
    pub uninstall: Option<String>,
    pub uninstall_inputs: [Entity<InputState>; 2],
    pub install_err: Option<(
        String,
        String,
        Option<Entity<crate::flux_anim::InstallAnim>>,
    )>,
    pub(crate) updates: Vec<updates::Pending>,
    pub(crate) updates_hidden: bool,
    pub menu: menu::MenuState,
    pub saver: saver::SaverState,
    pub full: full::FullState,
    pub lightbox: Option<shots::Lightbox>,
    pub effort_from: std::cell::Cell<Option<f32>>,
    pub effort_drag: std::cell::Cell<Option<f32>>,
    pub effort_gen: std::cell::Cell<u32>,
    pub geom: std::rc::Rc<std::cell::Cell<(f32, f32)>>,
    pub compose_w: std::rc::Rc<std::cell::Cell<f32>>,
    pub settings_tab: settings_modal::Tab,
    provider_form: Option<Result<provider_form::Form, &'static str>>,
    pub settings_focus: FocusHandle,
    pub link_previews: crate::smart_link::LinkPreviewStore,
    _sub: Subscription,
    _sub_un: Vec<Subscription>,
}

pub struct Run {
    pub(crate) key: u64,
    pub(crate) agent: String,
    pub(crate) folder: Option<PathBuf>,
    pub(crate) account: Option<String>,
    pub(crate) status: Status,
    pub(crate) proc_id: Option<u32>,
    pub(crate) framer: opt::StreamFramer,
    pub(crate) log_tail: Vec<String>,
    pub(crate) next_id: u64,
    pub(crate) pending: HashMap<u64, Req>,
    pub(crate) session: Option<String>,
    pub(crate) queue: Vec<Queued>,
    pub(crate) queue_paused: bool,
    pub(crate) pending_steer: Option<PendingSteer>,
    pub(crate) turn_start_ix: usize,
    pub(crate) active_user_prompt: Option<String>,
    pub(crate) open_thoughts: HashSet<usize>,
    pub(crate) can_image: bool,
    pub(crate) items: Vec<Item>,
    pub(crate) permission: Option<Permission>,
    pub(crate) perm_queue: std::collections::VecDeque<Permission>,
    pub(crate) changes: Vec<Change>,
    pub(crate) tool_paths: HashMap<String, Vec<PathBuf>>,
    pub(crate) changes_folded: bool,
    pub(crate) open_groups: HashSet<usize>,
    pub(crate) worktree: Option<worktree::Worktree>,
    pub(crate) worktree_busy: bool,
    pub(crate) list: ListState,
    pub(crate) list_seen: std::cell::RefCell<ListSeen>,
    pub(crate) view_start: std::cell::Cell<usize>,
    pub(crate) remeasure: std::cell::RefCell<Vec<std::ops::Range<usize>>>,
    pub(crate) follow: bool,
    pub(crate) chat_id: Option<u64>,
    pub(crate) carry: Option<String>,
    pub(crate) can_load: bool,
    pub(crate) pending_load: Option<String>,
    pub(crate) loading_id: Option<String>,
    pub(crate) hinted: bool,
    pub(crate) ws_sig: u64,
    pub(crate) commands: Vec<SlashCmd>,
    pub(crate) config: Vec<ConfigOpt>,
    pub(crate) quiet_stop: bool,
    pub(crate) compacting: bool,
    pub(crate) compact_from: usize,
    pub(crate) last_active: Option<std::time::Instant>,
    pub(crate) silent_load: bool,
    pub(crate) resume_id: Option<String>,
    pub(crate) ask: Option<crate::agent_ask::Ask>,
    pub(crate) relaunch: bool,
    pub(crate) usage: usage::UsageState,
    pub(crate) web_open: HashSet<String>,
    pub(crate) times: activity::Times,
    pub(crate) limit: limit::LimitState,
    pub(crate) open_thought: Option<String>,
    table_sorts: table::Sorts,
    pub(crate) thermal: opt::ThermalController,
    pub(crate) ctx_cache: opt::ContextCache,
    pub(crate) coalescer: opt::StreamCoalescer,
    pub(crate) notify_pending: bool,
    pub(crate) auth_methods: Vec<AuthMethod>,
    pub(crate) can_logout: bool,
    pub(crate) auth_required: Option<String>,
    pub(crate) auth_busy: bool,
    pub(crate) auth_picker_open: bool,
    pub(crate) auth_picker_pinned: bool,
    pub(crate) auth_after_init: Option<(String, bool)>,
    pub(crate) auth_api_key_mode: bool,
    pub(crate) active_email: Option<String>,
    pub(crate) active_tier: Option<String>,
    pub(crate) start_gen: u64,
    pub(crate) pending_startup_opts: u8,
    pub(crate) startup_opts_gen: u64,
    pub(crate) prompt_gen: u64,
    pub(crate) prompt_activity: bool,
    pub(crate) prompt_retries: u8,
    pub(crate) mcp_disabled: HashSet<String>,
    pub(crate) mcp_heal_retries: u8,
    pub(crate) mcp_retry_prompt: Option<(String, Vec<PathBuf>)>,
}

static RUN_KEY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Run {
    pub(crate) fn new(agent: String, folder: Option<PathBuf>) -> Self {
        let thermal = opt::ThermalController::for_agent(&agent);
        Self {
            key: RUN_KEY.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            agent,
            folder,
            account: None,
            status: Status::Off,
            proc_id: None,
            framer: Default::default(),
            log_tail: Vec::new(),
            next_id: 0,
            pending: HashMap::new(),
            session: None,
            queue: Vec::new(),
            queue_paused: false,
            pending_steer: None,
            turn_start_ix: 0,
            active_user_prompt: None,
            open_thoughts: HashSet::new(),
            can_image: false,
            items: Vec::new(),
            permission: None,
            perm_queue: Default::default(),
            changes: Vec::new(),
            tool_paths: HashMap::new(),
            changes_folded: false,
            limit: Default::default(),
            open_groups: HashSet::new(),
            worktree: None,
            worktree_busy: false,
            list: {
                let l = ListState::new(0, ListAlignment::Top, px(600.));
                l.set_follow_mode(FollowMode::Tail);
                l
            },
            list_seen: Default::default(),
            view_start: Default::default(),
            remeasure: Default::default(),
            follow: true,
            chat_id: None,
            carry: None,
            can_load: false,
            pending_load: None,
            loading_id: None,
            hinted: false,
            ws_sig: 0,
            commands: Vec::new(),
            config: Vec::new(),
            quiet_stop: false,
            compacting: false,
            compact_from: 0,
            last_active: None,
            silent_load: false,
            resume_id: None,
            relaunch: false,
            usage: Default::default(),
            web_open: HashSet::new(),
            times: Default::default(),
            open_thought: None,
            table_sorts: Default::default(),
            thermal,
            ctx_cache: Default::default(),
            coalescer: Default::default(),
            notify_pending: false,
            ask: None,
            auth_methods: Vec::new(),
            can_logout: false,
            auth_required: None,
            auth_busy: false,
            auth_picker_open: false,
            auth_picker_pinned: false,
            auth_after_init: None,
            auth_api_key_mode: false,
            active_email: None,
            active_tier: None,
            start_gen: 0,
            pending_startup_opts: 0,
            startup_opts_gen: 0,
            prompt_gen: 0,
            prompt_activity: false,
            prompt_retries: 0,
            mcp_disabled: HashSet::new(),
            mcp_heal_retries: 0,
            mcp_retry_prompt: None,
        }
    }

    pub(crate) fn live(&self) -> bool {
        self.proc_id.is_some()
    }

    pub(crate) fn working(&self) -> bool {
        (self.status == Status::Busy && self.usage.probe.is_none())
            || self.permission.is_some()
            || self.ask.is_some()
    }

    pub(crate) fn has_active_work(&self) -> bool {
        self.working()
            || (self.status == Status::Starting
                && (!self.queue.is_empty() || self.pending_steer.is_some()))
            || (self.live()
                && ((!self.queue.is_empty() && !self.queue_paused) || self.pending_steer.is_some()))
    }
}

impl std::ops::Deref for AgentState {
    type Target = Run;
    fn deref(&self) -> &Run {
        &self.run
    }
}

impl std::ops::DerefMut for AgentState {
    fn deref_mut(&mut self) -> &mut Run {
        &mut self.run
    }
}

static CHOICE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn set_choice(cli: &str) {
    if let Ok(mut g) = CHOICE.lock() {
        *g = cli.to_string();
    }
}

pub(crate) fn full_bounds() -> (f32, f32) {
    (full::MIN_W, full::MAX_W)
}

pub fn agent_id() -> String {
    let c = CHOICE.lock().map(|g| g.clone()).unwrap_or_default();
    if !c.is_empty() && c != "auto" && !crate::acp::hidden(&c) {
        return c;
    }
    crate::acp::installed()
        .into_iter()
        .next()
        .unwrap_or_else(|| "opencode-v2".into())
}

#[derive(Clone)]
pub struct SlashCmd {
    pub name: String,
    pub desc: String,
    pub builtin: bool,
    pub takes_input: bool,
}

fn builtin_commands() -> Vec<SlashCmd> {
    let c = |name: &str, desc: &str, takes_input: bool| SlashCmd {
        name: name.into(),
        desc: desc.into(),
        builtin: true,
        takes_input,
    };
    vec![
        c("new", crate::i18n::tr("Start a new chat"), false),
        c(
            "history",
            crate::i18n::tr("Saved chats and agent sessions for this folder"),
            false,
        ),
        c("stop", crate::i18n::tr("Turn the agent off"), false),
    ]
}

pub fn agent_name() -> &'static str {
    static NAMES: std::sync::Mutex<Option<HashMap<String, &'static str>>> =
        std::sync::Mutex::new(None);
    let id = agent_id();
    let Ok(mut g) = NAMES.lock() else {
        return "Agent";
    };
    let map = g.get_or_insert_with(HashMap::new);
    if let Some(n) = map.get(&id) {
        return n;
    }
    let name: &'static str = Box::leak(crate::acp::display_name(&id).into_boxed_str());
    map.insert(id, name);
    name
}

pub(crate) fn find_opencode() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    {
        let path = crate::acp::fresh_path();
        for dir in std::env::split_paths(&path) {
            if cfg!(windows) {
                candidates.push(dir.join("opencode.exe"));
                if dir.join("opencode.cmd").is_file() {
                    candidates.push(
                        dir.join("node_modules")
                            .join("@opencode")
                            .join("cli")
                            .join("bin")
                            .join("opencode.exe"),
                    );
                    candidates.push(
                        dir.join("node_modules")
                            .join("opencode-ai")
                            .join("bin")
                            .join("opencode.exe"),
                    );
                }
            } else {
                candidates.push(dir.join("opencode"));
            }
        }
    }
    for var in ["USERPROFILE", "LOCALAPPDATA", "APPDATA", "HOME"] {
        if let Ok(base) = std::env::var(var) {
            let b = Path::new(&base);
            candidates.push(b.join(".opencode").join("bin").join(if cfg!(windows) {
                "opencode.exe"
            } else {
                "opencode"
            }));
            candidates.push(b.join("Programs").join("opencode").join("opencode.exe"));
            candidates.push(
                b.join("npm")
                    .join("node_modules")
                    .join("@opencode")
                    .join("cli")
                    .join("bin")
                    .join("opencode.exe"),
            );
            candidates.push(
                b.join("npm")
                    .join("node_modules")
                    .join("opencode-ai")
                    .join("bin")
                    .join("opencode.exe"),
            );
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn sessions_cmd() -> Option<std::process::Command> {
    let id = agent_id();
    if !crate::acp::is_opencode(&id) {
        return None;
    }
    let mut l = crate::acp::locate(&id)?;
    l.args.clear();
    Some(l.command())
}

impl AgentState {
    pub fn new(window: &mut Window, cx: &mut Context<Workbench>) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 8)
                .submit_on_enter(true)
                .placeholder(tr("Message the agent…"))
        });
        let sub = cx.subscribe_in(
            &input,
            window,
            |this: &mut Workbench, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { shift: false, .. } if this.agent.slash.is_some() => {
                    this.agent_slash_accept(window, cx)
                }
                InputEvent::PressEnter { shift: false, .. } if this.agent.mention.is_some() => {
                    this.agent_mention_accept(window, cx)
                }
                InputEvent::PressEnter { shift: false, .. } => this.agent_send(window, cx),
                InputEvent::Change => {
                    this.agent.draft_text = this.agent.input.read(cx).value().to_string();
                    this.agent_update_mention(cx);
                }
                _ => {}
            },
        );
        let uninstall_inputs = [
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("Type the name"))),
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("Type it again"))),
        ];
        let auth_key_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(tr("Paste API key"))
        });
        Self {
            run: Run::new(String::new(), None),
            runs: Vec::new(),
            bg: false,
            attachments: Vec::new(),
            chips_scroll: ScrollHandle::new(),
            reloads: Vec::new(),
            follow_q: Vec::new(),
            user_nav: None,
            saver: Default::default(),
            lightbox: None,
            full: Default::default(),
            account_wait: None,
            antigravity_default_signed_in: std::cell::Cell::new(None),
            auth_key_input,
            gflow_busy: false,
            gflow_note: None,
            input,
            draft_text: String::new(),
            history: {
                let mut h: Vec<Chat> = crate::settings::load_json(HISTORY_FILE);
                if chats::auto_archive(&mut h, now_ms(), None) {
                    crate::settings::save_json(HISTORY_FILE, &h);
                }
                h
            },
            show_history: false,
            find: None,
            mention: None,
            off_ctx: HashSet::new(),
            remote: Vec::new(),
            remote_state: 0,
            remote_err: None,
            slash: None,
            show_options: false,
            editing: None,
            installing: None,
            install_err: None,
            updates: Vec::new(),
            updates_hidden: false,
            menu: menu::MenuState::new(window, cx),
            effort_from: std::cell::Cell::new(None),
            effort_drag: std::cell::Cell::new(None),
            effort_gen: std::cell::Cell::new(0),
            geom: std::rc::Rc::new(std::cell::Cell::new((0., 0.))),
            compose_w: std::rc::Rc::new(std::cell::Cell::new(0.)),
            settings_tab: Default::default(),
            provider_form: None,
            settings_focus: cx.focus_handle(),
            link_previews: Default::default(),
            ask_inputs: crate::agent_ask::make_inputs(window, cx),
            ask_clear: Vec::new(),
            ask_missing: None,
            uninstall: None,
            _sub_un: uninstall_inputs
                .iter()
                .map(|i| cx.subscribe(i, |_: &mut Workbench, _, _: &InputEvent, cx| cx.notify()))
                .collect(),
            uninstall_inputs,
            _sub: sub,
        }
    }

    fn save_chat(&mut self, folder: Option<String>) {
        let messages: Vec<(String, String)> = self
            .items
            .iter()
            .filter_map(|i| match i {
                Item::User(t) => Some(("user".to_string(), t.clone())),
                Item::Text(t) if !t.trim().is_empty() => Some(("agent".to_string(), t.clone())),
                Item::Note(t, _) => Some(("note".to_string(), t.clone())),
                _ => None,
            })
            .collect();
        if !messages.iter().any(|m| m.0 == "user") {
            return;
        }
        let id = *self.chat_id.get_or_insert_with(now_ms);
        let old = self.history.iter().find(|c| c.id == id);
        if old.is_some_and(|c| c.messages == messages) {
            return;
        }
        let renamed = old
            .map(|c| (c.renamed, c.title.clone()))
            .filter(|(r, _)| *r);
        let keep = old.is_some_and(|c| c.keep);
        let pinned = old.is_some_and(|c| c.pinned);
        let folder = folder.or_else(|| old.and_then(|c| c.folder.clone()));
        let account = self
            .run
            .account
            .clone()
            .or_else(|| old.and_then(|c| c.account.clone()));
        let session = self
            .run
            .session
            .clone()
            .or_else(|| self.run.resume_id.clone())
            .or_else(|| old.and_then(|c| c.session.clone()));
        let title = match &renamed {
            Some((_, t)) => t.clone(),
            None => messages
                .iter()
                .find(|m| m.0 == "user")
                .map(|m| {
                    m.1.lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(70)
                        .collect::<String>()
                })
                .unwrap_or_default(),
        };
        self.history.retain(|c| c.id != id);
        self.history.insert(
            0,
            Chat {
                id,
                title,
                renamed: renamed.is_some(),
                updated: now_ms(),
                messages,
                archived: false,
                keep,
                folder,
                agent: Some(agent_id()),
                account,
                session,
                pinned,
            },
        );
        self.history.truncate(HISTORY_MAX);
        crate::settings::save_json(HISTORY_FILE, &self.history);
    }

    pub fn owns(&self, id: u32) -> bool {
        self.proc_id == Some(id)
    }

    pub fn run_of(&self, id: u32) -> Option<u64> {
        self.runs
            .iter()
            .find(|r| r.proc_id == Some(id))
            .map(|r| r.key)
    }

    pub(crate) fn working_ids(&self) -> Vec<u64> {
        std::iter::once(&self.run)
            .chain(&self.runs)
            .filter(|r| r.working())
            .filter_map(|r| r.chat_id)
            .collect()
    }

    fn append_user(&mut self, text: &str) {
        match self.items.last_mut() {
            Some(Item::User(t)) => t.push_str(text),
            _ => self.items.push(Item::User(text.into())),
        }
    }

    fn append(&mut self, thought: bool, text: &str) {
        match (self.items.last_mut(), thought) {
            (Some(Item::Text(t)), false) | (Some(Item::Thought(t)), true) => t.push_str(text),
            _ => self.items.push(if thought {
                Item::Thought(text.into())
            } else {
                Item::Text(text.into())
            }),
        }
    }
}

impl Workbench {
    fn agent_chat_title(&self) -> String {
        self.agent
            .chat_id
            .and_then(|id| self.agent.history.iter().find(|c| c.id == id))
            .map(|c| c.title.clone())
            .unwrap_or_default()
    }

    pub(crate) fn agent_save(&mut self) {
        let folder = self
            .agent
            .folder
            .clone()
            .or_else(|| self.root.clone())
            .map(|r| r.display().to_string());
        self.agent.save_chat(folder);
    }

    pub(crate) fn agent_save_all_runs(&mut self) {
        self.agent_save();
        let n = self.agent.runs.len();
        for ix in 0..n {
            std::mem::swap(&mut self.agent.run, &mut self.agent.runs[ix]);
            let folder = self
                .agent
                .folder
                .clone()
                .or_else(|| self.root.clone())
                .map(|r| r.display().to_string());
            self.agent.save_chat(folder);
            std::mem::swap(&mut self.agent.run, &mut self.agent.runs[ix]);
        }
    }

    pub(crate) fn agent_with_run(
        &mut self,
        key: u64,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Self, &mut Context<Self>),
    ) -> bool {
        if self.agent.run.key == key {
            f(self, cx);
            return true;
        }
        let Some(ix) = self.agent.runs.iter().position(|r| r.key == key) else {
            return false;
        };
        let front = self.agent.run.key;
        std::mem::swap(&mut self.agent.run, &mut self.agent.runs[ix]);
        set_choice(&self.agent.run.agent);
        let was_bg = std::mem::replace(&mut self.agent.bg, true);
        f(self, cx);
        self.agent.bg = was_bg;
        if let Some(ix) = self.agent.runs.iter().position(|r| r.key == front) {
            std::mem::swap(&mut self.agent.run, &mut self.agent.runs[ix]);
        }
        set_choice(&self.agent.run.agent);
        self.agent
            .runs
            .retain(|r| r.live() || r.status != Status::Off);
        true
    }

    fn agent_switch_to(
        &mut self,
        mut next: Run,
        new_session: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        self.agent_save();
        let next_cwd = match &next.worktree {
            Some(w) => w.path.clone(),
            None => next
                .folder
                .clone()
                .or_else(|| self.root.clone())
                .unwrap_or_else(|| self.terms[self.term_ix].cwd.clone()),
        };
        let cur = &self.agent.run;
        let cur_alive = cur.proc_id.is_some_and(|id| self.procs.is_alive(id));
        let handoff = !next.live()
            && cur_alive
            && cur.status == Status::Ready
            && !cur.working()
            && cur.queue.is_empty()
            && cur.agent == next.agent
            && cur.account == next.account
            && cur.worktree.is_none()
            && next.worktree.is_none()
            && self.agent_cwd() == next_cwd;
        if handoff {
            let r = &mut self.agent.run;
            next.proc_id = r.proc_id.take();
            next.framer = std::mem::take(&mut r.framer);
            next.coalescer = std::mem::take(&mut r.coalescer);
            next.notify_pending = false;
            next.log_tail = std::mem::take(&mut r.log_tail);
            next.next_id = r.next_id;
            next.pending = std::mem::take(&mut r.pending);
            next.can_load = r.can_load;
            next.can_image = r.can_image;
            next.can_logout = r.can_logout;
            next.auth_methods = r.auth_methods.clone();
            next.commands = r.commands.clone();
            next.config = r.config.clone();
            next.thermal =
                std::mem::replace(&mut r.thermal, opt::ThermalController::for_agent(&r.agent));
            next.ctx_cache.clear();
            r.ctx_cache.clear();
            next.folder = Some(next_cwd);
            if r.can_load {
                r.resume_id = r.session.take();
            } else {
                r.session = None;
                r.carry = Some(transcript(&r.items));
            }
            r.status = Status::Off;
            r.hinted = false;
            r.ws_sig = 0;
        }
        self.agent.editing = None;
        self.agent.show_history = false;
        self.agent.find = None;
        self.agent.mention = None;
        self.agent.slash = None;
        let mut old = std::mem::replace(&mut self.agent.run, next);
        if old.chat_id.is_none() && old.live() && !old.queue.is_empty() {
            old.chat_id = Some(now_ms());
        }
        if old.chat_id.is_some() && (old.live() || matches!(old.status, Status::Error(_))) {
            if old.status == Status::Ready && !old.working() {
                if let Some(pid) = old.proc_id {
                    let ws = self.procs.job_working_set_mb(pid);
                    if old.thermal.should_trim(ws, std::time::Instant::now(), true) {
                        self.procs.cool_job(pid, true, None);
                        old.thermal.record_trim();
                    }
                }
            }
            self.agent.runs.push(old);
        } else if let Some(id) = old.proc_id {
            self.procs.kill(id);
        }
        set_choice(&self.agent.run.agent);
        if handoff {
            let resume = self.agent.resume_id.take();
            if !new_session {
                self.agent.status = Status::Ready;
            } else if let Some(id) = resume.clone().filter(|_| self.agent.can_load) {
                self.agent.silent_load = true;
                self.agent_load_session(id);
            } else {
                if resume.is_some() {
                    self.agent.carry = Some(transcript(&self.agent.items));
                }
                self.agent.status = Status::Starting;
                let cwd = self.agent_cwd();
                self.agent_request(
                    Req::NewSession,
                    "session/new",
                    json!({ "cwd": cwd, "mcpServers": self.agent_mcp_servers() }),
                );
            }
            self.agent_schedule_idle(false, cx);
        }
        self.agent.follow = true;
        self.agent_to_end();
        cx.notify();
        handoff
    }

    pub(crate) fn agent_proc_alive(&self) -> bool {
        self.agent.proc_id.is_some_and(|id| self.procs.is_alive(id))
    }

    pub(crate) fn agent_wake_if_cooled(&mut self) {
        if self.agent.thermal.eco_active || self.agent.thermal.stage > 0 {
            if let Some(id) = self.agent.proc_id {
                self.procs.wake_job(id);
            }
            self.agent.thermal.eco_active = false;
            self.agent.thermal.stage = 0;
        }
    }

    pub(crate) fn agent_write(&mut self, msg: Value) -> bool {
        let Some(id) = self.agent.proc_id else {
            return false;
        };
        if self.agent.thermal.eco_active || self.agent.thermal.stage > 0 {
            self.procs.wake_job(id);
            self.agent.thermal.eco_active = false;
            self.agent.thermal.stage = 0;
        }
        self.procs.write_stdin(id, &format!("{msg}\n"))
    }

    fn agent_wake_thermal(&mut self) {
        self.agent.last_active = None;
        self.agent.thermal.on_turn_start(std::time::Instant::now());
        if let Some(id) = self.agent.proc_id {
            self.procs.wake_job(id);
        }
    }

    fn agent_take_config(&mut self, v: &Value) {
        if let Some(opts) = v.get("configOptions").and_then(Value::as_array) {
            let mut config: Vec<_> = opts.iter().filter_map(ConfigOpt::from_acp).collect();
            // Older agents can advertise models or modes separately from configOptions.
            for legacy in self
                .agent
                .config
                .iter()
                .filter(|o| matches!(o.id.as_str(), MODE_ID | MODEL_ID))
            {
                if !config.iter().any(|o| o.category == legacy.category) {
                    config.push(legacy.clone());
                }
            }
            let effort =
                |opts: &[ConfigOpt]| opts.iter().position(|o| o.category == "thought_level");
            let old = effort(&self.agent.config).map(|i| &self.agent.config[i]);
            let new = effort(&config).map(|i| &config[i]);
            if old != new {
                self.agent.effort_drag.set(None);
                self.agent.effort_from.set(None);
            }
            self.agent.config = config;
        }
        for (id, name, category, group, available, value_key, current) in [
            (
                MODE_ID,
                "Mode",
                "mode",
                "modes",
                "availableModes",
                "id",
                "currentModeId",
            ),
            (
                MODEL_ID,
                "Model",
                "model",
                "models",
                "availableModels",
                "modelId",
                "currentModelId",
            ),
        ] {
            let Some(group) = v.get(group).filter(|m| m.is_object()) else {
                continue;
            };
            self.agent.config.retain(|o| o.id != id);
            if self.agent.config.iter().any(|o| o.category == category) {
                continue;
            }
            let Some(available) = group.get(available).and_then(Value::as_array) else {
                continue;
            };
            let choices: Vec<_> = available
                .iter()
                .filter_map(|option| {
                    let value = option.get(value_key)?.as_str()?;
                    let name = option.get("name").and_then(Value::as_str).unwrap_or(value);
                    let desc = option
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    Some((value.into(), name.into(), desc.into()))
                })
                .collect();
            if !choices.is_empty() {
                self.agent.config.push(ConfigOpt {
                    id: id.into(),
                    name: name.into(),
                    category: category.into(),
                    current: group
                        .get(current)
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .into(),
                    choices,
                    boolean: false,
                });
            }
        }
    }

    pub(crate) fn agent_set_option(
        &mut self,
        id: &str,
        value: String,
        remember: bool,
        cx: &mut Context<Self>,
    ) {
        let _ = self.agent_set_option_opts(id, value, remember, !remember, false, cx);
    }

    fn agent_set_option_opts(
        &mut self,
        id: &str,
        value: String,
        remember: bool,
        silent: bool,
        apply_effort: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if remember {
            let key = format!("{}:{id}", self.agent.agent);
            if self.settings.agent_options.get(&key) != Some(&value) {
                self.settings.agent_options.insert(key, value.clone());
                self.settings.save();
            }
        }
        if let Some(flag) = id.strip_prefix(FLAG_PREFIX) {
            let key = format!("{}:{FLAG_PREFIX}{flag}", self.agent.agent);
            self.settings.agent_options.insert(key, value);
            self.settings.save();
            self.agent_relaunch(cx);
            cx.notify();
            return false;
        }
        let mut boolean = false;
        if let Some(o) = self.agent.config.iter_mut().find(|o| o.id == id) {
            boolean = o.boolean;
            o.current = value.clone();
        }
        let sent = if let Some(session) = self.agent.session.clone() {
            let req = Req::SetOption {
                silent,
                apply_effort,
            };
            if id == MODE_ID {
                self.agent_request(
                    req,
                    "session/set_mode",
                    json!({ "sessionId": session, "modeId": value }),
                )
            } else if id == MODEL_ID {
                self.agent_request(
                    req,
                    "session/set_model",
                    json!({ "sessionId": session, "modelId": value }),
                )
            } else {
                self.agent_request(
                    req,
                    "session/set_config_option",
                    config_option_params(&session, id, &value, boolean),
                )
            }
        } else {
            false
        };
        cx.notify();
        sent
    }

    fn agent_apply_effort_option(&mut self, cx: &mut Context<Self>) -> bool {
        let harness = self.agent.agent.clone();
        let wanted = self
            .agent
            .config
            .iter()
            .find(|o| o.category == "thought_level")
            .and_then(|o| {
                let target = self
                    .settings
                    .agent_options
                    .get(&format!("{harness}:{}", o.id))
                    .map(String::as_str)
                    .unwrap_or("medium");
                (o.current != target && o.choices.iter().any(|c| c.0 == target))
                    .then(|| (o.id.clone(), target.to_string()))
            });
        if let Some((id, value)) = wanted {
            self.agent_set_option_opts(&id, value, false, true, false, cx)
        } else {
            false
        }
    }

    pub(crate) fn agent_config_view(&self) -> Vec<ConfigOpt> {
        let cli = self.agent.agent.clone();
        let agent = agent_id();
        let mut v = self.agent.config.clone();
        for f in crate::acp::flag_opts(&agent) {
            if v.iter().any(|o| o.category == f.category) {
                continue;
            }
            let current = self
                .settings
                .agent_options
                .get(&format!("{cli}:{FLAG_PREFIX}{}", f.id))
                .cloned()
                .unwrap_or_else(|| crate::acp::FLAG_DEFAULT.into());
            let mut choices = crate::acp::flag_choices(&agent, f.id);
            if !choices.iter().any(|c| c.0 == current) {
                choices.push((
                    current.clone(),
                    crate::acp::model_label(&current),
                    String::new(),
                ));
            }
            v.push(ConfigOpt {
                id: format!("{FLAG_PREFIX}{}", f.id),
                name: f.name.into(),
                category: f.category.into(),
                current,
                choices,
                boolean: false,
            });
        }
        v
    }

    fn agent_flag_args(&self) -> Vec<String> {
        let cli = &self.agent.agent;
        crate::acp::flag_opts(&agent_id())
            .iter()
            .filter_map(|f| {
                let v = self
                    .settings
                    .agent_options
                    .get(&format!("{cli}:{FLAG_PREFIX}{}", f.id))?;
                (v != crate::acp::FLAG_DEFAULT).then(|| [f.flag.to_string(), v.clone()])
            })
            .flatten()
            .collect()
    }

    fn agent_relaunch(&mut self, cx: &mut Context<Self>) {
        match self.agent.status {
            Status::Busy => {
                self.agent.relaunch = true;
                return;
            }
            Status::Ready | Status::Starting => {}
            _ => return,
        }
        self.agent.relaunch = false;
        let session = self.agent.session.clone();
        let chatted = self.agent.items.iter().any(|i| matches!(i, Item::User(_)));
        let can_load = self.agent.can_load;
        self.agent_save();
        self.agent_stop(cx);
        if chatted {
            match session {
                Some(id) if can_load => {
                    self.agent.pending_load = Some(id);
                    self.agent.silent_load = true;
                }
                _ => self.agent.carry = Some(transcript(&self.agent.items)),
            }
        }
        self.agent_start(cx);
    }

    pub(crate) fn agent_set_access(&mut self, level: &str, cx: &mut Context<Self>) {
        if level != "full" {
            self.settings.agent_access_off = level.into();
        }
        self.settings.agent_access = level.into();
        self.settings.save();
        self.sync_local_server_policy();
        if level == "full" {
            while let Some(p) = &self.agent.permission {
                let Some(oid) = p
                    .options
                    .iter()
                    .find(|o| o.2.starts_with("allow_once"))
                    .or_else(|| p.options.iter().find(|o| o.2.starts_with("allow")))
                    .map(|o| o.0.clone())
                else {
                    break;
                };
                self.agent_answer_permission(Some(oid), cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn agent_toggle_full(&mut self, on: bool, cx: &mut Context<Self>) {
        let level = if on {
            "full"
        } else {
            self.settings.access_off()
        };
        self.agent_set_access(level, cx);
    }

    pub(crate) fn on_agent_show_options(
        &mut self,
        _: &crate::workbench::AgentShowOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.agent_open_options(window, cx);
    }

    pub(crate) fn agent_open_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.agent.show_options = true;
        if self.agent.settings_tab == settings_modal::Tab::Config {
            self.open_provider_form(window, cx);
        }
        self.agent.menu.open = None;
        self.agent.usage.open = false;
        gpui_kit::base::TextSelection::clear(window, cx);
        let h = self.agent.settings_focus.clone();
        h.focus(window, cx);
        self.agent_refresh_profile_identity(cx);
        cx.notify();
    }

    pub(crate) fn agent_close_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.agent.show_options = false;
        self.agent.provider_form = None;
        let h = self.agent.input.focus_handle(cx);
        h.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn agent_open_auth_picker(&mut self, cx: &mut Context<Self>) {
        self.agent.auth_picker_open = true;
        self.agent.auth_picker_pinned = true;
        self.agent.auth_api_key_mode = worktree::family(&agent_id()) == Some("opencode");
        cx.notify();
    }

    pub(crate) fn agent_close_auth_picker(&mut self, cx: &mut Context<Self>) {
        self.agent.auth_picker_open = false;
        self.agent.auth_picker_pinned = false;
        self.agent.auth_api_key_mode = false;
        cx.notify();
    }

    pub(crate) fn agent_active_identity(&self) -> Option<worktree::ProfileIdentity> {
        let fam = worktree::family(&agent_id())?;
        let acc = self.agent_account();
        Some(worktree::profile_identity(
            fam,
            acc.as_ref(),
            self.agent.active_email.as_deref(),
            self.agent.active_tier.as_deref(),
        ))
    }

    pub(crate) fn agent_refresh_profile_identity(&mut self, cx: &mut Context<Self>) {
        let Some(fam) = worktree::family(&agent_id()) else {
            return;
        };
        if fam != "antigravity" {
            return;
        }
        self.agent.antigravity_default_signed_in.set(None);
        let mut targets: Vec<(Option<String>, PathBuf, PathBuf)> = vec![(
            None,
            worktree::default_home_dir(),
            worktree::antigravity_meta_dir(None),
        )];
        for a in &self.settings.agent_accounts {
            if a.family == fam {
                targets.push((Some(a.name.clone()), a.dir.clone(), a.dir.clone()));
            }
        }
        let tier_live = self.agent.active_tier.clone();
        let key = self.agent.key;
        let fam_s = fam.to_string();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(260))
                .await;
            let resolved: Vec<(Option<String>, PathBuf, Option<String>)> = cx
                .background_spawn(async move {
                    targets
                        .into_iter()
                        .map(|(name, base, meta)| {
                            let em = worktree::resolve_antigravity_email_blocking(&base, &meta);
                            (name, meta, em)
                        })
                        .collect()
                })
                .await;
            _ = this.update(cx, |this, cx| {
                let mut dirty_settings = false;
                let cur_active = this.agent_account().map(|a| a.name);
                for (name, meta, em_opt) in &resolved {
                    let is_active = *name == cur_active;
                    let em = em_opt.as_deref();
                    if is_active {
                        if let Some(t) = tier_live.as_deref() {
                            worktree::save_profile_meta(meta, em, Some(t), None);
                        }
                    }
                    if let Some(target_name) = name.as_ref() {
                        if let Some(saved) = this
                            .settings
                            .agent_accounts
                            .iter_mut()
                            .find(|a| a.family == fam_s && a.name == *target_name)
                        {
                            let want_tier = if is_active { tier_live.as_ref() } else { None };
                            let email_changed = em.is_some() && saved.email.as_deref() != em;
                            let tier_changed =
                                want_tier.is_some() && saved.tier.as_ref() != want_tier;
                            if email_changed || tier_changed {
                                if let Some(new_em) = em {
                                    saved.email = Some(new_em.to_string());
                                }
                                if let Some(t) = want_tier {
                                    saved.tier = Some(t.clone());
                                }
                                dirty_settings = true;
                            }
                        }
                    }
                }
                if dirty_settings {
                    this.settings.save();
                }
                this.agent_with_run(key, cx, |this, cx| {
                    let active_now = this.agent_account().map(|a| a.name);
                    if let Some(em) = resolved
                        .iter()
                        .find(|(n, _, _)| *n == active_now)
                        .and_then(|(_, _, em)| em.as_deref())
                    {
                        this.agent.active_email = Some(em.to_string());
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    pub(crate) fn agent_start_auth_method(
        &mut self,
        method_id: String,
        logout_first: bool,
        cx: &mut Context<Self>,
    ) {
        if matches!(method_id.as_str(), "gemini-api-key" | "opencode-api-key") {
            self.agent.auth_api_key_mode = true;
            cx.notify();
            return;
        }
        self.agent.auth_api_key_mode = false;
        self.agent.auth_busy = true;
        if self.agent.proc_id.is_some() && self.agent.status == Status::Ready {
            self.agent_send_authenticate(method_id, logout_first, cx);
        } else if self.agent.proc_id.is_some() && self.agent.status == Status::Starting {
            self.agent.auth_after_init = Some((method_id, logout_first));
        } else {
            if self.agent.proc_id.is_some() {
                self.agent_stop(cx);
            }
            self.agent.auth_after_init = Some((method_id, logout_first));
            self.agent_start(cx);
        }
        cx.notify();
    }

    fn agent_send_authenticate(
        &mut self,
        method_id: String,
        logout_first: bool,
        cx: &mut Context<Self>,
    ) {
        self.agent.auth_busy = true;
        if logout_first && self.agent.can_logout {
            self.agent.auth_after_init = Some((method_id, false));
            self.agent_request(Req::Logout, "logout", json!({}));
        } else {
            self.agent_request(
                Req::Authenticate,
                "authenticate",
                json!({ "methodId": method_id }),
            );
        }
        cx.notify();
    }

    fn agent_submit_api_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = self
            .agent
            .auth_key_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if key.is_empty() {
            return;
        }
        let fam = worktree::family(&agent_id()).unwrap_or("antigravity");
        let target_dir = self
            .agent_account()
            .map(|a| a.dir)
            .unwrap_or_else(|| worktree::default_profile_dir(fam));
        let auth_method = if fam == "opencode" {
            "opencode-api-key"
        } else {
            "gemini-api-key"
        };
        match worktree::save_profile_api_key_for(&target_dir, &key, auth_method) {
            Ok(()) => {
                self.agent
                    .auth_key_input
                    .update(cx, |s, cx| s.set_value("", window, cx));
                self.agent.auth_api_key_mode = false;
                self.agent.auth_picker_open = false;
                self.agent.auth_picker_pinned = false;
                self.agent.auth_required = None;
                let was_on = self.agent.live()
                    || matches!(
                        self.agent.status,
                        Status::Starting | Status::Ready | Status::Busy
                    );
                if was_on {
                    self.agent_stop(cx);
                    self.agent_start(cx);
                }
            }
            Err(e) => {
                self.agent.auth_required = Some(e);
            }
        }
        cx.notify();
    }

    fn agent_clear_api_key(&mut self, cx: &mut Context<Self>) {
        let fam = worktree::family(&agent_id()).unwrap_or("antigravity");
        let target_dir = self
            .agent_account()
            .map(|a| a.dir)
            .unwrap_or_else(|| worktree::default_profile_dir(fam));
        worktree::clear_profile_api_key(&target_dir);
        self.agent.auth_required = None;
        let was_on = self.agent.live()
            || matches!(
                self.agent.status,
                Status::Starting | Status::Ready | Status::Busy
            );
        if was_on {
            self.agent_stop(cx);
            self.agent_start(cx);
        }
        cx.notify();
    }

    fn agent_edit(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Item::User(t)) = self.agent.items.get(ix) else {
            return;
        };
        let t = t.clone();
        self.agent.editing = Some(ix);
        self.agent.input.update(cx, |s, cx| {
            let end = t.len();
            s.set_value(t, window, cx);
            s.set_selected_range(end..end, cx);
        });
        let h = self.agent.input.focus_handle(cx);
        h.focus(window, cx);
        cx.notify();
    }

    fn agent_cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.agent.editing.take().is_some() {
            self.agent
                .input
                .update(cx, |s, cx| s.set_value("", window, cx));
            cx.notify();
        }
    }

    fn agent_send_edit(&mut self, ix: usize, text: String, cx: &mut Context<Self>) {
        let files = std::mem::take(&mut self.agent.attachments);
        self.agent.items.truncate(ix);
        self.agent.find = None;
        if let Ok(mut sorts) = self.agent.table_sorts.lock() {
            sorts.clear();
        }
        self.agent.open_thoughts.retain(|k| *k < ix);
        self.agent.open_groups.retain(|k| *k < ix);
        self.agent.items.push(Item::Note(
            crate::i18n::tr("Edited: the answer starts over from this message.").into(),
            false,
        ));
        self.agent.carry = self
            .agent
            .items
            .iter()
            .any(|i| matches!(i, Item::User(_) | Item::Text(_)))
            .then(|| transcript(&self.agent.items));
        self.agent.queue = vec![Queued { text, files }];
        self.agent.queue_paused = false;
        self.agent.pending_steer = None;
        self.agent.active_user_prompt = None;
        self.agent.changes.clear();
        self.agent.permission = None;
        self.agent.perm_queue.clear();
        self.agent.resume_id = None;
        self.agent.hinted = false;
        self.agent.ws_sig = 0;
        self.agent.ctx_cache.clear();
        match self.agent.status {
            Status::Busy | Status::Ready if self.agent.proc_id.is_some() => {
                if self.agent.status == Status::Busy {
                    self.agent.quiet_stop = true;
                    if let Some(s) = self.agent.session.clone() {
                        self.agent_write(json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": s } }));
                    }
                }
                self.agent.session = None;
                self.agent.status = Status::Starting;
                let cwd = self.agent_cwd();
                self.agent_request(
                    Req::NewSession,
                    "session/new",
                    json!({ "cwd": cwd, "mcpServers": self.agent_mcp_servers() }),
                );
            }
            Status::Starting => {}
            _ => self.agent_start(cx),
        }
        self.agent.follow = true;
        self.agent_to_end();
        cx.notify();
    }

    fn agent_request(&mut self, kind: Req, method: &str, params: Value) -> bool {
        self.agent.next_id += 1;
        let id = self.agent.next_id;
        self.agent.pending.insert(id, kind);
        let ok = self
            .agent_write(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        if !ok {
            self.agent.pending.remove(&id);
        }
        ok
    }

    fn agent_config_has_mcp_server(&self, target: &str) -> bool {
        let id = agent_id();
        let account_dir = self.agent_account().map(|a| a.dir);
        for path in mcp_heal::config_paths_for(&id, account_dir.as_deref()) {
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            if let Some(map) = v.get("mcpServers").and_then(Value::as_object) {
                if map.keys().any(|k| k.eq_ignore_ascii_case(target)) {
                    return true;
                }
            }
        }
        false
    }

    fn agent_mcp_servers(&self) -> Value {
        let s = &self.settings;
        let mut list: Vec<Value> = crate::browser::mcp_server(
            &s.agent_browser,
            s.agent_browser_headless,
            self.root.as_deref(),
        )
        .into_iter()
        .collect();
        let has_native_gflow = self.agent_config_has_mcp_server("gflow");
        list.extend(crate::gflow::mcp_server_entries(
            s.agent_gflow_mcp,
            has_native_gflow,
        ));
        if s.access() != "read" {
            if let Some(entry) = self.local_servers.mcp_server_entry() {
                list.push(entry);
            }
        }
        list.retain(|entry| {
            let name = entry
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            !self.agent.mcp_disabled.contains(&name) && mcp_heal::validate_injected_server(entry)
        });
        Value::Array(list)
    }

    pub(crate) fn agent_browser_setup(&mut self, cx: &mut Context<Self>) {
        if !matches!(
            crate::browser::state(&self.settings.agent_browser),
            crate::browser::State::NotInstalled(_)
        ) {
            return;
        }
        let task = cx.background_spawn(async move { crate::browser::install() });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            _ = this.update(cx, |this, cx| {
                this.status = match res {
                    Ok(()) => crate::i18n::tr("Browser tools are ready: agents can open and use web pages from their next session.").into(),
                    Err(e) => crate::trf!("Browser tools could not be installed: {e}"; e => e).into(),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn agent_start(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.agent.status,
            Status::Starting | Status::Ready | Status::Busy
        ) {
            return;
        }
        self.agent_browser_setup(cx);
        if self.agent.folder.is_none() {
            self.agent.folder = self.root.clone();
        }
        let id = agent_id();
        if crate::acp::locate(&id).is_none() {
            self.agent.status = Status::Error(
                crate::trf!("{name} isn't installed yet. Download it from the agent menu above, or pick another agent."; name => agent_name()),
            );
            cx.notify();
            return;
        }
        self.agent.auth_required = None;
        self.agent.auth_busy = false;
        self.agent.status = Status::Starting;
        self.agent.start_gen = self.agent.start_gen.wrapping_add(1);
        let gen = self.agent.start_gen;
        let key = self.agent.key;
        let account_dir = self.agent_account().map(|a| a.dir);
        let id_bg = id.clone();
        // Run MCP config preflight off the UI thread so loopback TCP probes never stutter rendering.
        let preflight = cx.background_spawn(async move {
            mcp_heal::preflight_and_heal(&id_bg, account_dir.as_deref())
        });
        cx.spawn(async move |this, cx| {
            let report = preflight.await;
            _ = this.update(cx, |this, cx| {
                this.agent_with_run(key, cx, |this, cx| {
                    if this.agent.start_gen != gen || this.agent.status != Status::Starting {
                        return;
                    }
                    if let Some(note) = mcp_heal::format_heal_note(&report.actions, false) {
                        this.agent.items.push(Item::Note(note, false));
                    }
                    this.agent_spawn_process(cx);
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn agent_spawn_process(&mut self, cx: &mut Context<Self>) {
        let id = agent_id();
        let Some(launch) = crate::acp::locate(&id) else {
            self.agent.status = Status::Error(
                crate::trf!("{name} isn't installed yet. Download it from the agent menu above, or pick another agent."; name => agent_name()),
            );
            cx.notify();
            return;
        };
        let mut cmd = launch.command();
        cmd.args(self.agent_flag_args());
        opt::apply_agent_runtime_env(&mut cmd, &id, &launch.cmd);
        crate::github::apply_env(&mut cmd);
        let fam = worktree::family(&id);
        if let Some(a) = self.agent_account() {
            for (k, v) in worktree::account_envs(&a) {
                cmd.env(k, v);
            }
            if let Some(api_key) = worktree::load_profile_api_key(&a.dir) {
                let var = if fam == Some("opencode") {
                    "OPENCODE_API_KEY"
                } else {
                    "GEMINI_API_KEY"
                };
                cmd.env(var, api_key);
            }
        } else {
            if let Some(f) = fam {
                let default_key_dir = worktree::default_profile_dir(f);
                if let Some(api_key) = worktree::load_profile_api_key(&default_key_dir) {
                    let var = if f == "opencode" {
                        "OPENCODE_API_KEY"
                    } else {
                        "GEMINI_API_KEY"
                    };
                    cmd.env(var, api_key);
                }
            }
            if self.settings.agent_gflow_mcp {
                if let Ok(crate::gflow::Selection { profile, .. }) =
                    crate::gflow::select_profile("image", None, false)
                {
                    cmd.env("GFLOW_CLI_PROFILE", &profile);
                }
            }
        }
        if let Some(old) = self.agent.proc_id.take() {
            self.procs.kill(old);
        }
        self.agent.pending.clear();
        self.agent.pending_startup_opts = 0;
        self.agent.startup_opts_gen = self.agent.startup_opts_gen.wrapping_add(1);
        self.agent.prompt_gen = self.agent.prompt_gen.wrapping_add(1);
        self.agent.prompt_activity = false;
        self.agent.framer.clear();
        self.agent.coalescer.reset();
        self.agent.notify_pending = false;
        self.agent.thermal = opt::ThermalController::for_agent(&id);
        self.agent.log_tail.clear();
        let gen = self.agent.start_gen;
        match self
            .procs
            .spawn_isolated(cmd, Some(self.agent_cwd().as_path()), &id)
        {
            Ok(id) => {
                self.agent.proc_id = Some(id);
                let ok = self.agent_request(
                    Req::Initialize,
                    "initialize",
                    json!({
                        "protocolVersion": 1,
                        "clientCapabilities": { "fs": { "readTextFile": true, "writeTextFile": true }, "terminal": false, "elicitation": { "form": {}, "url": {} } },
                        "clientInfo": { "name": "FluxCode", "version": crate::update::BUILD }
                    }),
                );
                if ok {
                    self.agent_arm_startup_watchdog(gen, cx);
                } else {
                    self.agent_stop(cx);
                    self.agent.status = Status::Error(
                        crate::trf!("{name} closed before initialization finished."; name => agent_name()),
                    );
                }
            }
            Err(e) => {
                self.agent.status = Status::Error(format!("{} could not start: {e}", agent_name()))
            }
        }
        cx.notify();
    }

    fn agent_arm_startup_watchdog(&mut self, gen: u64, cx: &mut Context<Self>) {
        let key = self.agent.key;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(30))
                .await;
            _ = this.update(cx, |this, cx| {
                this.agent_with_run(key, cx, |this, cx| {
                    if this.agent.start_gen != gen || this.agent.status != Status::Starting {
                        return;
                    }
                    // If session/load hung on a stale remote session ID, fall back cleanly to a fresh session.
                    if this.agent.loading_id.take().is_some() && this.agent_proc_alive() {
                        this.agent.pending.retain(|_, req| !matches!(req, Req::LoadSession));
                        this.agent.silent_load = false;
                        if this.agent.carry.is_none()
                            && this
                                .agent
                                .items
                                .iter()
                                .any(|i| matches!(i, Item::User(_) | Item::Text(_)))
                        {
                            this.agent.carry = Some(transcript(&this.agent.items));
                        }
                        let cwd = this.agent_cwd();
                        if this.agent_request(
                            Req::NewSession,
                            "session/new",
                            json!({ "cwd": cwd, "mcpServers": this.agent_mcp_servers() }),
                        ) {
                            this.agent_arm_startup_watchdog(gen, cx);
                            cx.notify();
                            return;
                        }
                    }
                    let has_work = !this.agent.queue.is_empty()
                        || this.agent.mcp_retry_prompt.is_some()
                        || this.agent.pending_steer.is_some();
                    if has_work && this.agent.prompt_retries == 0 {
                        this.agent.prompt_retries += 1;
                        let retry = this.agent.mcp_retry_prompt.take();
                        let steer = this.agent.pending_steer.take();
                        this.agent_stop(cx);
                        this.agent.mcp_retry_prompt = retry;
                        this.agent.pending_steer = steer;
                        this.agent_start(cx);
                        return;
                    }
                    this.agent_stop(cx);
                    this.agent.status = Status::Error(
                        crate::trf!("{name} didn't respond while starting. Try sending your message again."; name => agent_name()),
                    );
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn agent_try_heal_mcp_error(
        &mut self,
        error_text: &str,
        retry_last_prompt: bool,
        remove_last_text: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(err) = mcp_heal::parse_mcp_init_error(error_text) else {
            return false;
        };
        if self.agent.mcp_heal_retries >= 3 {
            return false;
        }
        self.agent.mcp_heal_retries += 1;

        if remove_last_text {
            if let Some(pos) = self
                .agent
                .items
                .iter()
                .rposition(|i| matches!(i, Item::Text(_)))
            {
                let after_user = self
                    .agent
                    .items
                    .iter()
                    .rposition(|i| matches!(i, Item::User(_)))
                    .map_or(true, |u| pos > u);
                if after_user {
                    self.agent.items.remove(pos);
                }
            }
        }

        let retry_prompt = if retry_last_prompt {
            self.agent.limit.last.clone()
        } else {
            None
        };
        let prior_carry = if retry_prompt.is_some() {
            let cut = self.agent.turn_start_ix.min(self.agent.items.len());
            let earlier = transcript(&self.agent.items[..cut]);
            (!earlier.is_empty()).then_some(earlier)
        } else {
            let earlier = transcript(&self.agent.items);
            (!earlier.is_empty()).then_some(earlier)
        };

        let injected_names: Vec<String> = self
            .agent_mcp_servers()
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.get("name").and_then(Value::as_str).map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let id = agent_id();
        let account_dir = self.agent_account().map(|a| a.dir);
        let fallback_err = error_text.to_string();

        self.agent_stop(cx);
        self.agent.status = Status::Starting;
        self.agent.start_gen = self.agent.start_gen.wrapping_add(1);
        let gen = self.agent.start_gen;
        let key = self.agent.key;

        let repair = cx.background_spawn(async move {
            mcp_heal::repair_failed_server(&id, account_dir.as_deref(), &err, &injected_names)
        });
        cx.spawn(async move |this, cx| {
            let action = repair.await;
            _ = this.update(cx, |this, cx| {
                this.agent_with_run(key, cx, |this, cx| {
                    if this.agent.start_gen != gen {
                        return;
                    }
                    match action {
                        Some(act) => {
                            if let mcp_heal::HealAction::DisabledInjected { ref name } = act {
                                this.agent.mcp_disabled.insert(name.to_ascii_lowercase());
                            }
                            if let Some(note) = mcp_heal::format_heal_note(&[act], true) {
                                this.agent.items.push(Item::Note(note, false));
                            }
                            this.agent.mcp_retry_prompt = retry_prompt;
                            this.agent.carry = prior_carry;
                            this.agent.status = Status::Off;
                            this.agent_start(cx);
                        }
                        None => {
                            if retry_last_prompt {
                                this.agent.status = Status::Off;
                                this.agent.items.push(Item::Note(fallback_err, true));
                            } else {
                                this.agent.status = Status::Error(fallback_err);
                            }
                            cx.notify();
                        }
                    }
                });
            });
        })
        .detach();
        cx.notify();
        true
    }

    pub(crate) fn agent_stop(&mut self, cx: &mut Context<Self>) {
        self.agent.start_gen = self.agent.start_gen.wrapping_add(1);
        self.agent.startup_opts_gen = self.agent.startup_opts_gen.wrapping_add(1);
        self.agent.prompt_gen = self.agent.prompt_gen.wrapping_add(1);
        self.agent.pending_startup_opts = 0;
        self.agent.prompt_activity = false;
        self.agent.mcp_retry_prompt = None;
        if let Some(id) = self.agent.proc_id.take() {
            self.procs.kill(id);
        }
        self.agent.status = Status::Off;
        self.agent.session = None;
        self.agent.pending.clear();
        self.agent.permission = None;
        self.agent.perm_queue.clear();
        self.agent.ask = None;
        self.agent.pending_steer = None;
        self.agent.active_user_prompt = None;
        self.agent.queue_paused = false;
        self.agent.hinted = false;
        self.agent.ws_sig = 0;
        self.agent.framer.clear();
        self.agent.coalescer.reset();
        self.agent.notify_pending = false;
        self.agent.ctx_cache.clear();
        self.agent.thermal = opt::ThermalController::for_agent(&self.agent.agent);
        self.agent.loading_id = None;
        self.agent.pending_load = None;
        self.agent.silent_load = false;
        self.agent.compacting = false;
        self.agent.quiet_stop = false;
        self.agent.usage.probe = None;
        self.agent.auth_busy = false;
        self.agent.auth_after_init = None;
        self.sync_tray_agent_state();
        cx.notify();
    }

    pub(crate) fn any_agent_working(&self) -> bool {
        self.agent.run.has_active_work() || self.agent.runs.iter().any(Run::has_active_work)
    }

    pub(crate) fn agent_stop_all(&mut self) {
        self.agent_save();
        self.agent.run.start_gen = self.agent.run.start_gen.wrapping_add(1);
        self.agent.run.mcp_retry_prompt = None;
        if let Some(id) = self.agent.run.proc_id.take() {
            self.procs.kill(id);
        }
        self.agent.run.status = Status::Off;
        self.agent.run.session = None;
        self.agent.run.pending.clear();
        self.agent.run.permission = None;
        self.agent.run.perm_queue.clear();
        self.agent.run.ask = None;
        self.agent.run.pending_steer = None;
        self.agent.run.active_user_prompt = None;
        self.agent.run.queue.clear();
        self.agent.run.queue_paused = false;
        for r in &mut self.agent.runs {
            if let Some(id) = r.proc_id.take() {
                self.procs.kill(id);
            }
            r.status = Status::Off;
            r.session = None;
            r.pending.clear();
            r.permission = None;
            r.perm_queue.clear();
            r.ask = None;
            r.pending_steer = None;
            r.active_user_prompt = None;
            r.queue.clear();
            r.queue_paused = false;
        }
        self.agent.runs.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SendRoute {
    DispatchNow,
    SteerBusy,
    WaitInQueue,
    NewSessionOnLiveProc,
    RecoverAndStart,
    StartFresh,
}

#[derive(Debug, PartialEq, Eq)]
enum PromptWatchdogAction {
    Wait,
    Retry,
    Stop,
}

fn prompt_watchdog_action(
    disconnected: bool,
    waking: bool,
    elapsed: std::time::Duration,
    activity: bool,
    awaiting_user: bool,
    retries: u8,
) -> PromptWatchdogAction {
    let timed_out = (waking || retries > 0)
        && elapsed >= std::time::Duration::from_secs(30)
        && !activity
        && !awaiting_user;
    if !disconnected && !timed_out {
        PromptWatchdogAction::Wait
    } else if retries == 0 && !activity && !awaiting_user {
        PromptWatchdogAction::Retry
    } else {
        PromptWatchdogAction::Stop
    }
}

fn route_send(
    status: &Status,
    has_session: bool,
    proc_id_present: bool,
    proc_alive: bool,
    force_steer: bool,
) -> SendRoute {
    match (status, has_session, proc_alive) {
        (Status::Busy, true, true) => {
            if force_steer {
                SendRoute::SteerBusy
            } else {
                SendRoute::WaitInQueue
            }
        }
        (Status::Busy, _, false) => SendRoute::RecoverAndStart,
        (Status::Busy, false, true) => SendRoute::WaitInQueue,
        (Status::Ready, true, true) => SendRoute::DispatchNow,
        (Status::Ready, true, false) => SendRoute::RecoverAndStart,
        (Status::Ready, false, true) => SendRoute::NewSessionOnLiveProc,
        (Status::Ready, false, false) => SendRoute::RecoverAndStart,
        (Status::Starting, _, false) if proc_id_present => SendRoute::RecoverAndStart,
        (Status::Starting, _, _) => SendRoute::WaitInQueue,
        (Status::Off | Status::Error(_), _, _) => SendRoute::StartFresh,
    }
}

fn startup_opts_advance(pending: u8, chained_opt_sent: bool) -> u8 {
    pending
        .saturating_sub(1)
        .saturating_add(u8::from(chained_opt_sent))
}

impl Workbench {
    fn agent_recover_for_queued(&mut self, cx: &mut Context<Self>) {
        let session = self.agent.session.clone();
        let can_load = self.agent.can_load;
        let has_history = self
            .agent
            .items
            .iter()
            .any(|i| matches!(i, Item::User(_) | Item::Text(_)));
        let carry = has_history.then(|| transcript(&self.agent.items));
        let prev_resume = self.agent.resume_id.take();
        self.agent_stop(cx);
        if has_history {
            if let Some(sid) = session.or(prev_resume).filter(|_| can_load) {
                self.agent.pending_load = Some(sid);
                self.agent.silent_load = true;
            } else {
                self.agent.carry = carry;
            }
        }
        self.agent_start(cx);
    }

    fn agent_open_session_on_live_proc(&mut self, cx: &mut Context<Self>) {
        self.agent.status = Status::Starting;
        self.agent.start_gen = self.agent.start_gen.wrapping_add(1);
        let gen = self.agent.start_gen;
        let cwd = self.agent_cwd();
        if self.agent_request(
            Req::NewSession,
            "session/new",
            json!({ "cwd": cwd, "mcpServers": self.agent_mcp_servers() }),
        ) {
            self.agent_arm_startup_watchdog(gen, cx);
        } else {
            self.agent_recover_for_queued(cx);
        }
    }

    fn agent_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.agent.input.read(cx).value().trim().to_string();
        if text.is_empty() && self.agent.attachments.is_empty() {
            return;
        }
        self.agent
            .input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.agent.draft_text.clear();
        self.agent.mention = None;
        self.agent.slash = None;
        match text.as_str() {
            "/new" => return self.agent_new_chat(cx),
            "/history" => {
                self.agent.show_history = true;
                self.agent_load_remote_list(cx);
                return cx.notify();
            }
            "/stop" => return self.agent_set_on(false, cx),
            "/usage" | "/context" if self.agent_has_usage() => return self.agent_usage_open(cx),
            _ => {}
        }
        if let Some(ix) = self.agent.editing.take() {
            return self.agent_send_edit(ix, text, cx);
        }
        let files = std::mem::take(&mut self.agent.attachments);
        if !matches!(self.agent.status, Status::Starting | Status::Busy) {
            self.agent.mcp_heal_retries = 0;
            self.agent.mcp_retry_prompt = None;
            self.agent.prompt_retries = 0;
        }
        let was_empty = self.agent.queue.is_empty();
        self.agent.queue.push(Queued { text, files });
        if was_empty {
            self.agent.queue_paused = false;
        }
        self.agent.follow = true;
        self.agent_to_end();
        match route_send(
            &self.agent.status,
            self.agent.session.is_some(),
            self.agent.proc_id.is_some(),
            self.agent_proc_alive(),
            false,
        ) {
            SendRoute::DispatchNow => {
                self.agent.queue_paused = false;
                self.agent_flush_queue(cx);
            }
            SendRoute::WaitInQueue | SendRoute::SteerBusy => {}
            SendRoute::NewSessionOnLiveProc => {
                self.agent.queue_paused = false;
                self.agent_open_session_on_live_proc(cx);
            }
            SendRoute::RecoverAndStart => {
                self.agent.queue_paused = false;
                self.agent_recover_for_queued(cx);
            }
            SendRoute::StartFresh => {
                self.agent.queue_paused = false;
                if let Some(id) = self.agent.resume_id.take() {
                    self.agent.pending_load = Some(id);
                    self.agent.silent_load = true;
                }
                self.agent_start(cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn on_agent_force_send(
        &mut self,
        _: &crate::workbench::AgentForceSend,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.agent_force_send_input(window, cx);
    }

    fn agent_force_send_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.agent.input.read(cx).value().trim().to_string();
        if text.is_empty() && self.agent.attachments.is_empty() {
            if !self.agent.queue.is_empty() {
                self.agent_force_send_queued(0, cx);
            }
            return;
        }
        self.agent
            .input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.agent.draft_text.clear();
        self.agent.mention = None;
        self.agent.slash = None;
        if let Some(ix) = self.agent.editing.take() {
            return self.agent_send_edit(ix, text, cx);
        }
        let files = std::mem::take(&mut self.agent.attachments);
        if !matches!(self.agent.status, Status::Starting | Status::Busy) {
            self.agent.mcp_heal_retries = 0;
            self.agent.mcp_retry_prompt = None;
            self.agent.prompt_retries = 0;
        }
        self.agent_force_send_item(Queued { text, files }, cx);
    }

    fn agent_force_send_queued(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.agent.queue.len() {
            return;
        }
        let item = self.agent.queue.remove(ix);
        self.agent_force_send_item(item, cx);
    }

    fn agent_force_send_item(&mut self, item: Queued, cx: &mut Context<Self>) {
        self.agent.queue_paused = false;
        self.agent.follow = true;
        self.agent_to_end();
        match route_send(
            &self.agent.status,
            self.agent.session.is_some(),
            self.agent.proc_id.is_some(),
            self.agent_proc_alive(),
            true,
        ) {
            SendRoute::SteerBusy => {
                // Capture only when a turn is genuinely mid-flight; finished turns need no continuation.
                let interrupted = self.capture_interrupted_task();
                self.agent.pending_steer = Some(PendingSteer { item, interrupted });
                self.agent.quiet_stop = true;
                self.agent_cancel_internal(false, cx);
            }
            SendRoute::DispatchNow => {
                self.agent_dispatch_item(item, None, cx);
            }
            SendRoute::WaitInQueue => {
                self.agent.queue.insert(0, item);
            }
            SendRoute::NewSessionOnLiveProc => {
                self.agent.queue.insert(0, item);
                self.agent_open_session_on_live_proc(cx);
            }
            SendRoute::RecoverAndStart => {
                self.agent.queue.insert(0, item);
                self.agent_recover_for_queued(cx);
            }
            SendRoute::StartFresh => {
                self.agent.queue.insert(0, item);
                if let Some(id) = self.agent.resume_id.take() {
                    self.agent.pending_load = Some(id);
                    self.agent.silent_load = true;
                }
                self.agent_start(cx);
            }
        }
        cx.notify();
    }

    fn capture_interrupted_task(&self) -> Option<InterruptedTask> {
        if self.agent.status != Status::Busy {
            return None;
        }
        let user_prompt = self.agent.active_user_prompt.as_deref()?.trim();
        if user_prompt.is_empty() {
            return None;
        }
        let start = self.agent.turn_start_ix.min(self.agent.items.len());
        let progress = summarize_turn_progress(&self.agent.items[start..], &self.agent.changes);
        Some(InterruptedTask {
            user_prompt: truncate_chars(user_prompt, 800),
            progress,
        })
    }

    fn agent_dispatch_item(
        &mut self,
        item: Queued,
        interrupted: Option<InterruptedTask>,
        cx: &mut Context<Self>,
    ) {
        let shown = item.text.clone();
        if !shown.trim().is_empty() {
            self.agent_queue_link_previews(&shown, false, cx);
        }
        if interrupted.is_some() {
            self.agent.items.push(Item::Note(
                crate::i18n::tr("Priority send: handling this first, then continuing the paused task if unfinished.").into(),
                false,
            ));
        }
        self.agent.mcp_heal_retries = 0;
        self.agent.prompt_retries = 0;
        self.agent.turn_start_ix = self.agent.items.len();
        self.agent.active_user_prompt = (!item.text.trim().is_empty()).then(|| item.text.clone());
        self.agent.items.push(Item::User(if shown.is_empty() {
            "(attachments)".into()
        } else {
            shown
        }));
        if !item.files.is_empty() {
            let names: Vec<String> = item
                .files
                .iter()
                .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .collect();
            self.agent.items.push(Item::Note(
                crate::trf!("Attached: {0}"; 0 => names.join(", ")),
                false,
            ));
        }
        let prompt_text = build_steer_prompt(&item.text, interrupted.as_ref());
        self.agent_prompt(prompt_text, item.text, item.files, cx);
    }

    fn agent_flush_queue(&mut self, cx: &mut Context<Self>) {
        if self.agent.session.is_none() || self.agent.status != Status::Ready {
            return;
        }
        if let Some(steer) = self.agent.pending_steer.take() {
            self.agent_dispatch_item(steer.item, steer.interrupted, cx);
            return;
        }
        if self.agent.queue_paused || self.agent.queue.is_empty() {
            return;
        }
        let next = self.agent.queue.remove(0);
        self.agent_dispatch_item(next, None, cx);
    }

    fn agent_queue_move(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from < self.agent.queue.len() && to < self.agent.queue.len() && from != to {
            let item = self.agent.queue.remove(from);
            self.agent.queue.insert(to, item);
            cx.notify();
        }
    }

    fn agent_queue_edit(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.agent.queue.len() {
            return;
        }
        let item = self.agent.queue.remove(ix);
        if self.agent.queue.is_empty() {
            self.agent.queue_paused = false;
        }
        for f in item.files {
            if !self.agent.attachments.contains(&f) {
                self.agent.attachments.push(f);
            }
        }
        let text = item.text;
        self.agent.input.update(cx, |s, cx| {
            let cur = s.value().trim().to_string();
            let merged = if cur.is_empty() {
                text.clone()
            } else {
                format!("{text}\n{cur}")
            };
            let end = merged.len();
            s.set_value(merged, window, cx);
            s.set_selected_range(end..end, cx);
        });
        let h = self.agent.input.focus_handle(cx);
        h.focus(window, cx);
        cx.notify();
    }

    fn agent_queue_remove(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix < self.agent.queue.len() {
            self.agent.queue.remove(ix);
            if self.agent.queue.is_empty() {
                self.agent.queue_paused = false;
            }
            cx.notify();
        }
    }

    fn agent_queue_clear(&mut self, cx: &mut Context<Self>) {
        self.agent.queue.clear();
        self.agent.queue_paused = false;
        cx.notify();
    }

    fn agent_queue_toggle_pause(&mut self, cx: &mut Context<Self>) {
        self.agent.queue_paused = !self.agent.queue_paused;
        if !self.agent.queue_paused {
            self.agent_flush_queue(cx);
        }
        cx.notify();
    }

    fn agent_recover_prompt(
        &mut self,
        text: String,
        files: Vec<PathBuf>,
        note: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let cut = self.agent.turn_start_ix.min(self.agent.items.len());
        let earlier = transcript(&self.agent.items[..cut]);
        let prior_carry = (!earlier.is_empty()).then_some(earlier);
        let active_prompt = self.agent.active_user_prompt.take();
        let queue_paused = self.agent.queue_paused;
        self.agent_stop(cx);
        self.agent.active_user_prompt = active_prompt;
        self.agent.queue_paused = queue_paused;
        if let Some(n) = note {
            self.agent.items.push(Item::Note(n, false));
        }
        self.agent.carry = prior_carry;
        self.agent.mcp_retry_prompt = Some((text, files));
        self.agent_start(cx);
    }

    fn agent_arm_prompt_watchdog(
        &mut self,
        pgen: u64,
        was_idle_stale: bool,
        retry_text: String,
        retry_files: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let key = self.agent.key;
        cx.spawn(async move |this, cx| {
            let started = std::time::Instant::now();
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(15))
                    .await;
                let mut keep = false;
                let ok = this.update(cx, |this, cx| {
                    this.agent_with_run(key, cx, |this, cx| {
                        if this.agent.prompt_gen != pgen || this.agent.status != Status::Busy {
                            return;
                        }
                        let disconnected = !this.agent_proc_alive();
                        match prompt_watchdog_action(
                            disconnected,
                            was_idle_stale,
                            started.elapsed(),
                            this.agent.prompt_activity,
                            this.agent.permission.is_some() || this.agent.ask.is_some(),
                            this.agent.prompt_retries,
                        ) {
                            PromptWatchdogAction::Wait => keep = true,
                            PromptWatchdogAction::Retry => {
                                this.agent.prompt_retries += 1;
                                let note = if disconnected {
                                    crate::trf!("{name} disconnected: restarting session and resending…"; name => agent_name())
                                } else {
                                    crate::trf!("{name} stopped responding after being idle: restarting session and resending…"; name => agent_name())
                                };
                                this.agent_recover_prompt(
                                    retry_text.clone(),
                                    retry_files.clone(),
                                    Some(note),
                                    cx,
                                );
                            }
                            PromptWatchdogAction::Stop => {
                                this.agent.carry = Some(transcript(&this.agent.items));
                                this.agent_stop(cx);
                                this.agent.status = Status::Error(
                                    crate::trf!("{name} stopped responding. Send a message to reconnect."; name => agent_name()),
                                );
                                cx.notify();
                            }
                        }
                    });
                });
                if ok.is_err() || !keep {
                    break;
                }
            }
        })
        .detach();
    }

    fn agent_prompt(
        &mut self,
        text: String,
        context_text: String,
        files: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.agent.session.clone() else {
            return;
        };
        let was_idle_stale = self.agent.thermal.eco_active
            || self
                .agent
                .last_active
                .is_some_and(|t| t.elapsed() >= std::time::Duration::from_secs(45));
        if !self.agent_proc_alive() {
            if self.agent.prompt_retries == 0 {
                self.agent.prompt_retries += 1;
                self.agent_recover_prompt(text, files, None, cx);
            } else {
                self.agent_stop(cx);
                self.agent.status = Status::Error(
                    crate::trf!("{name} stopped before receiving your message."; name => agent_name()),
                );
                cx.notify();
            }
            return;
        }
        self.agent_wake_thermal();
        let mut prompt = Vec::new();
        if let Some(earlier) = self.agent.carry.take() {
            prompt.push(json!({ "type": "text", "text": format!("Earlier messages of this conversation, for context:\n\n{earlier}\n\n---\n") }));
        }
        prompt.push(json!({ "type": "text", "text": text.clone() }));
        if let Some(style) = self.agent_saver_block() {
            prompt.push(json!({ "type": "text", "text": style }));
        }
        prompt.extend(self.agent_attachment_blocks(&files));
        prompt.extend(self.agent_context_blocks(&context_text, cx));
        if !text.starts_with("(Your previous answer stopped at a usage limit.") {
            self.agent.limit.last = Some((text.clone(), files.clone()));
        }
        self.agent.limit.hit = None;
        self.agent.status = Status::Busy;
        self.agent.prompt_gen = self.agent.prompt_gen.wrapping_add(1);
        let pgen = self.agent.prompt_gen;
        self.agent.prompt_activity = false;
        let sent = self.agent_request(
            Req::Prompt,
            "session/prompt",
            json!({ "sessionId": session, "prompt": prompt }),
        );
        if !sent {
            if self.agent.prompt_retries == 0 {
                self.agent.prompt_retries += 1;
                self.agent_recover_prompt(text, files, None, cx);
            } else {
                self.agent_stop(cx);
                self.agent.status = Status::Error(
                    crate::trf!("{name} closed while sending your message."; name => agent_name()),
                );
                cx.notify();
            }
            return;
        }
        self.agent_arm_prompt_watchdog(pgen, was_idle_stale, text, files, cx);
    }

    fn agent_close_thought(&mut self) {
        if let Some(k) = self.agent.open_thought.take() {
            if let Some((start, end @ None)) = self.agent.times.get_mut(&k) {
                *end = Some(start.elapsed());
            }
        }
    }

    fn agent_send_probe(&mut self, command: &str) {
        let Some(session) = self.agent.session.clone() else {
            return;
        };
        self.agent.status = Status::Busy;
        if !self.agent_request(
            Req::Probe,
            "session/prompt",
            json!({ "sessionId": session, "prompt": [{ "type": "text", "text": command }] }),
        ) {
            self.agent.status = Status::Ready;
        }
    }

    fn agent_cancel(&mut self, cx: &mut Context<Self>) {
        self.agent.pending_steer = None;
        if !self.agent.queue.is_empty() {
            self.agent.queue_paused = true;
        }
        self.agent_cancel_internal(true, cx);
    }

    fn agent_force_finish_hung_cancel(&mut self, cx: &mut Context<Self>) {
        let steer = self.agent.pending_steer.take().map(|s| s.item);
        let has_history = self
            .agent
            .items
            .iter()
            .any(|i| matches!(i, Item::User(_) | Item::Text(_)));
        let carry = has_history.then(|| transcript(&self.agent.items));
        self.agent_stop(cx);
        self.agent.carry = carry;
        if let Some(item) = steer {
            self.agent.queue.insert(0, item);
            self.agent_start(cx);
        } else {
            self.agent.items.push(Item::Note(
                crate::trf!("{name} stopped after not responding to cancel."; name => agent_name()),
                false,
            ));
            cx.notify();
        }
    }

    fn agent_cancel_internal(&mut self, _user_stop: bool, cx: &mut Context<Self>) {
        if let (Status::Busy, Some(s)) = (&self.agent.status, self.agent.session.clone()) {
            let pgen = self.agent.prompt_gen;
            let wrote = self.agent_write(json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": s } }));
            let waiting: Vec<Permission> = self
                .agent
                .permission
                .take()
                .into_iter()
                .chain(self.agent.perm_queue.drain(..))
                .collect();
            for p in waiting {
                let _ = self.agent_write(json!({ "jsonrpc": "2.0", "id": p.rpc_id, "result": { "outcome": { "outcome": "cancelled" } } }));
            }
            if self.agent.ask.is_some() {
                self.agent_answer_ask(None, cx);
            }
            if !wrote {
                self.agent_force_finish_hung_cancel(cx);
                return;
            }
            let key = self.agent.key;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(4))
                    .await;
                _ = this.update(cx, |this, cx| {
                    this.agent_with_run(key, cx, |this, cx| {
                        if this.agent.prompt_gen == pgen && this.agent.status == Status::Busy {
                            this.agent_force_finish_hung_cancel(cx);
                        }
                    });
                });
            })
            .detach();
        }
        cx.notify();
    }

    pub(crate) fn agent_on_output(
        &mut self,
        text: &str,
        err: bool,
        cx: &mut Context<Self>,
    ) -> opt::NotifyAction {
        if err {
            for l in text.lines().filter(|l| !l.trim().is_empty()) {
                self.agent.log_tail.push(l.to_string());
            }
            let n = self.agent.log_tail.len();
            if n > 40 {
                self.agent.log_tail.drain(..n - 40);
            }
            return opt::NotifyAction::None;
        }
        let mut msgs: Vec<Value> = Vec::new();
        let count = self.agent.framer.push_and_drain(text, |line| {
            if let Ok(v) = serde_json::from_str::<Value>(line) {
                msgs.push(v);
            }
        });
        let mut urgent = false;
        for msg in &msgs {
            if msg.get("method").is_some() {
                let su = msg
                    .pointer("/params/update/sessionUpdate")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let stream_text = matches!(
                    su,
                    "agent_message_chunk" | "agent_thought_chunk" | "user_message_chunk"
                );
                if !stream_text || msg.get("id").is_some() {
                    urgent = true;
                }
            } else {
                urgent = true;
            }
        }
        for msg in msgs {
            self.agent_on_message(msg, cx);
        }
        self.agent_follow();
        self.agent
            .coalescer
            .on_batch(count, urgent, std::time::Instant::now())
    }

    pub(crate) fn agent_on_exit(&mut self, cx: &mut Context<Self>) {
        self.agent.start_gen = self.agent.start_gen.wrapping_add(1);
        self.agent.startup_opts_gen = self.agent.startup_opts_gen.wrapping_add(1);
        self.agent.prompt_gen = self.agent.prompt_gen.wrapping_add(1);
        self.agent.pending_startup_opts = 0;
        self.agent.prompt_activity = false;
        self.agent.proc_id = None;
        self.agent.session = None;
        self.agent.pending.clear();
        self.agent.permission = None;
        self.agent.perm_queue.clear();
        self.agent.ask = None;
        self.agent.pending_steer = None;
        self.agent.active_user_prompt = None;
        self.agent.loading_id = None;
        self.agent.pending_load = None;
        self.agent.silent_load = false;
        self.agent.compacting = false;
        self.agent.quiet_stop = false;
        self.agent.usage.probe = None;
        if self.agent.status != Status::Off {
            let tail = self
                .agent
                .log_tail
                .iter()
                .rev()
                .take(3)
                .rev()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n");
            let name = agent_name();
            self.agent.status = Status::Error(if tail.is_empty() {
                format!("{name} stopped.")
            } else {
                format!("{name} stopped:\n{tail}")
            });
        }
        self.sync_tray_agent_state();
        cx.notify();
    }

    fn agent_on_message(&mut self, msg: Value, cx: &mut Context<Self>) {
        if let Some(method) = msg.get("method").and_then(Value::as_str) {
            let params = msg.get("params").cloned().unwrap_or(Value::Null);
            match msg.get("id") {
                Some(id) => self.agent_on_request(id.clone(), method, params, cx),
                None => self.agent_on_notification(method, params),
            }
            return;
        }
        let Some(id) = msg.get("id").and_then(Value::as_u64) else {
            return;
        };
        let Some(kind) = self.agent.pending.remove(&id) else {
            return;
        };
        if let Some(e) = msg.get("error") {
            let m = e
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Agent error")
                .to_string();
            match kind {
                Req::Prompt => {
                    self.agent_close_thought();
                    self.agent.active_user_prompt = None;
                    self.agent.prompt_gen = self.agent.prompt_gen.wrapping_add(1);
                    self.agent.prompt_activity = false;
                    let low = m.to_lowercase();
                    let quiet = std::mem::take(&mut self.agent.quiet_stop);
                    let was_steer_cancel = self.agent.pending_steer.is_some()
                        && (quiet || low.contains("cancel") || low.contains("abort"));
                    self.agent.status = Status::Ready;
                    if was_steer_cancel {
                        self.agent_flush_queue(cx);
                        return;
                    }
                    if self.agent_try_heal_mcp_error(&m, true, false, cx) {
                        return;
                    }
                    let model_problem = [
                        "credential",
                        "api key",
                        "apikey",
                        "unauthorized",
                        "401",
                        "403",
                        "quota",
                        "rate limit",
                        "model",
                    ]
                    .iter()
                    .any(|k| low.contains(k));
                    self.agent_check_limit(&m, cx);
                    self.agent.items.push(Item::Note(m, true));
                    let models = self
                        .agent
                        .config
                        .iter()
                        .find(|o| o.category == "model")
                        .map_or(0, |o| o.choices.len());
                    if model_problem && models > 1 {
                        self.agent.items.push(Item::Note(crate::i18n::tr("This looks like a problem with the model. Pick another one with the model button under the message box, then send again.").into(), false));
                    }
                    self.sync_tray_agent_state();
                    self.agent_schedule_idle(false, cx);
                }
                Req::SetOption { silent, .. } => {
                    if !silent {
                        self.agent.items.push(Item::Note(
                            crate::trf!("Couldn't change the setting: {m}"; m => m),
                            true,
                        ));
                    }
                    if self.agent.pending_startup_opts > 0 {
                        self.agent.pending_startup_opts =
                            startup_opts_advance(self.agent.pending_startup_opts, false);
                        if self.agent.pending_startup_opts == 0
                            && self.agent.status == Status::Starting
                            && self.agent.session.is_some()
                        {
                            self.agent_finish_session_ready(cx);
                        }
                    }
                }
                Req::Probe => {
                    self.agent.status = Status::Ready;
                    if std::mem::take(&mut self.agent.compacting) {
                        self.agent_compact_done(false);
                    }
                    self.agent_probe_done(Some(m), cx);
                    self.agent_flush_queue(cx);
                    self.agent_probe_next(cx);
                }
                Req::LoadSession if self.agent.silent_load => {
                    self.agent.silent_load = false;
                    self.agent.loading_id = None;
                    self.agent.carry = Some(transcript(&self.agent.items));
                    let cwd = self.agent_cwd();
                    self.agent_request(
                        Req::NewSession,
                        "session/new",
                        json!({ "cwd": cwd, "mcpServers": self.agent_mcp_servers() }),
                    );
                }
                Req::Authenticate => {
                    self.agent.auth_busy = false;
                    self.agent.auth_required = Some(m);
                    self.agent.auth_picker_open = true;
                    self.agent.status = Status::Off;
                }
                Req::Logout => {
                    if let Some((method_id, _)) = self.agent.auth_after_init.take() {
                        self.agent_request(
                            Req::Authenticate,
                            "authenticate",
                            json!({ "methodId": method_id }),
                        );
                    } else {
                        self.agent.auth_busy = false;
                    }
                }
                Req::NewSession | Req::LoadSession => {
                    let code = e.get("code").and_then(Value::as_i64);
                    let low = m.to_ascii_lowercase();
                    let is_auth_err = code == Some(-32000)
                        || low.contains("authentication required")
                        || low.contains("not logged")
                        || low.contains("unauthenticated")
                        || low.contains("unauthorized");
                    if is_auth_err {
                        self.agent.auth_busy = false;
                        self.agent.auth_required = Some(m);
                        self.agent.auth_picker_open = true;
                        self.agent.status = Status::Off;
                    } else if self.agent_try_heal_mcp_error(&m, false, false, cx) {
                        return;
                    } else {
                        self.agent.status = Status::Error(m);
                    }
                }
                _ => self.agent.status = Status::Error(m),
            }
            cx.notify();
            return;
        }
        let result = msg.get("result").cloned().unwrap_or(Value::Null);
        match kind {
            Req::Initialize => {
                self.agent.can_load = result
                    .pointer("/agentCapabilities/loadSession")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.agent.can_image = result
                    .pointer("/agentCapabilities/promptCapabilities/image")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.agent.can_logout = result.pointer("/agentCapabilities/auth/logout").is_some();
                if let Some(methods) = result.get("authMethods").and_then(Value::as_array) {
                    self.agent.auth_methods = methods
                        .iter()
                        .filter_map(|m| {
                            let id = m.get("id").and_then(Value::as_str)?.to_string();
                            let name = m
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or(&id)
                                .to_string();
                            let description = m
                                .get("description")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            Some(AuthMethod {
                                id,
                                name,
                                description,
                            })
                        })
                        .collect();
                }
                if let Some((method_id, logout_first)) = self.agent.auth_after_init.take() {
                    self.agent_send_authenticate(method_id, logout_first, cx);
                    return;
                }
                let cwd = self.agent_cwd();
                match self.agent.pending_load.take() {
                    Some(id) if self.agent.can_load => self.agent_load_session(id),
                    _ => {
                        if std::mem::take(&mut self.agent.silent_load) {
                            self.agent.carry = Some(transcript(&self.agent.items));
                        }
                        let _ = self.agent_request(
                            Req::NewSession,
                            "session/new",
                            json!({ "cwd": cwd, "mcpServers": self.agent_mcp_servers() }),
                        );
                    }
                }
            }
            Req::Logout => {
                if let Some((method_id, _)) = self.agent.auth_after_init.take() {
                    self.agent_request(
                        Req::Authenticate,
                        "authenticate",
                        json!({ "methodId": method_id }),
                    );
                } else {
                    self.agent.auth_busy = false;
                }
            }
            Req::Authenticate => {
                self.agent.auth_busy = false;
                self.agent.auth_required = None;
                self.agent.auth_picker_open = false;
                self.agent.auth_picker_pinned = false;
                self.agent.auth_api_key_mode = false;
                self.agent.active_email = None;
                self.agent.active_tier = None;
                self.agent.usage = Default::default();
                let acc = self.agent_account();
                let meta_dir = worktree::antigravity_meta_dir(acc.as_ref());
                worktree::clear_profile_meta_email(&meta_dir);
                if let Some(ref target) = acc {
                    if let Some(saved) = self
                        .settings
                        .agent_accounts
                        .iter_mut()
                        .find(|a| a.family == target.family && a.name == target.name)
                    {
                        saved.email = None;
                        saved.tier = None;
                        self.settings.save();
                    }
                    worktree::save_profile_meta(&target.dir, None, None, Some("oauth"));
                } else {
                    worktree::save_profile_meta(&meta_dir, None, None, Some("oauth"));
                }
                self.agent.status = Status::Starting;
                let cwd = self.agent_cwd();
                self.agent_request(
                    Req::NewSession,
                    "session/new",
                    json!({ "cwd": cwd, "mcpServers": self.agent_mcp_servers() }),
                );
            }
            Req::LoadSession => {
                self.agent_take_config(&result);
                self.agent.session = self.agent.loading_id.take();
                self.agent.auth_required = None;
                if !self.agent.auth_picker_pinned {
                    self.agent.auth_picker_open = false;
                }
                self.agent.auth_busy = false;
                self.agent.silent_load = false;
                self.agent.hinted = false;
                self.agent.ws_sig = 0;
                self.agent.ctx_cache.clear();
                self.agent_save();
                if self.agent.session.is_some() {
                    self.agent_finish_session_ready(cx);
                } else {
                    self.agent.status = Status::Error(
                        crate::trf!("{name} returned an empty session."; name => agent_name()),
                    );
                }
            }
            Req::NewSession => {
                self.agent.session = result
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from);
                if self.agent.session.is_none() {
                    self.agent.status = Status::Error(
                        crate::trf!("{name} started without returning a session ID."; name => agent_name()),
                    );
                    cx.notify();
                    return;
                }
                self.agent.active_tier = result
                    .pointer("/_meta/antigravity/tier/name")
                    .and_then(Value::as_str)
                    .and_then(worktree::normalize_tier);
                self.agent.auth_required = None;
                if !self.agent.auth_picker_pinned {
                    self.agent.auth_picker_open = false;
                }
                self.agent.auth_busy = false;
                self.agent.auth_api_key_mode = false;
                self.agent.silent_load = false;
                self.agent.loading_id = None;
                self.agent.compacting = false;
                self.agent.usage.probe = None;
                self.agent.ctx_cache.clear();
                self.agent_take_config(&result);
                let harness = self.agent.agent.clone();
                let mut model_opt: Option<(String, String)> = None;
                let mut other_opts: Vec<(String, String)> = Vec::new();
                for o in &self.agent.config {
                    if o.category == "thought_level" {
                        continue;
                    }
                    let Some(v) = self
                        .settings
                        .agent_options
                        .get(&format!("{harness}:{}", o.id))
                    else {
                        continue;
                    };
                    if o.current != *v && o.choices.iter().any(|c| c.0 == *v) {
                        if o.category == "model" {
                            model_opt = Some((o.id.clone(), v.clone()));
                        } else {
                            other_opts.push((o.id.clone(), v.clone()));
                        }
                    }
                }
                let mut pending = 0u8;
                for (id, v) in other_opts {
                    if self.agent_set_option_opts(&id, v, false, true, false, cx) {
                        pending = pending.saturating_add(1);
                    }
                }
                // Apply thought_level only after any saved model switch updates the model's valid choices.
                if let Some((id, v)) = model_opt {
                    if self.agent_set_option_opts(&id, v, false, true, true, cx) {
                        pending = pending.saturating_add(1);
                    }
                } else if self.agent_apply_effort_option(cx) {
                    pending = pending.saturating_add(1);
                }
                if pending == 0 {
                    self.agent_finish_session_ready(cx);
                } else {
                    // Hold first prompt briefly until startup config mutations settle so providers don't race them.
                    self.agent.pending_startup_opts = pending;
                    self.agent.status = Status::Starting;
                    self.agent.startup_opts_gen = self.agent.startup_opts_gen.wrapping_add(1);
                    let opt_gen = self.agent.startup_opts_gen;
                    let key = self.agent.key;
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_secs(4))
                            .await;
                        _ = this.update(cx, |this, cx| {
                            this.agent_with_run(key, cx, |this, cx| {
                                if this.agent.startup_opts_gen == opt_gen
                                    && this.agent.status == Status::Starting
                                    && this.agent.session.is_some()
                                {
                                    this.agent_finish_session_ready(cx);
                                    cx.notify();
                                }
                            });
                        });
                    })
                    .detach();
                }
            }
            Req::SetOption { apply_effort, .. } => {
                self.agent_take_config(&result);
                let chained = apply_effort && self.agent_apply_effort_option(cx);
                if self.agent.pending_startup_opts > 0 {
                    self.agent.pending_startup_opts =
                        startup_opts_advance(self.agent.pending_startup_opts, chained);
                    if self.agent.pending_startup_opts == 0
                        && self.agent.status == Status::Starting
                        && self.agent.session.is_some()
                    {
                        self.agent_finish_session_ready(cx);
                    }
                }
            }
            Req::Probe => {
                self.agent.status = Status::Ready;
                if std::mem::take(&mut self.agent.compacting) {
                    self.agent.ctx_cache.clear();
                    self.agent_compact_done(true);
                }
                self.agent_probe_done(None, cx);
                self.agent_flush_queue(cx);
                self.agent_probe_next(cx);
            }
            Req::Prompt => {
                self.agent_close_thought();
                self.agent_recount();
                self.agent.active_user_prompt = None;
                self.agent.prompt_gen = self.agent.prompt_gen.wrapping_add(1);
                self.agent.prompt_activity = false;
                self.agent.prompt_retries = 0;
                let stop = result
                    .get("stopReason")
                    .and_then(Value::as_str)
                    .unwrap_or("end_turn");
                let quiet = std::mem::take(&mut self.agent.quiet_stop);
                if stop != "end_turn" && !quiet {
                    self.agent
                        .items
                        .push(Item::Note(stop.replace('_', " "), false));
                }
                self.agent.permission = None;
                self.agent.perm_queue.clear();
                self.agent.status = Status::Ready;
                let last = self
                    .agent
                    .items
                    .iter()
                    .rev()
                    .take_while(|i| !matches!(i, Item::User(_)))
                    .find_map(|i| {
                        if let Item::Text(t) = i {
                            Some(t.clone())
                        } else {
                            None
                        }
                    });
                if let Some(t) = last {
                    if self.agent_try_heal_mcp_error(&t, true, true, cx) {
                        return;
                    }
                    self.agent.mcp_heal_retries = 0;
                    self.agent_queue_link_previews(&t, true, cx);
                    self.agent_check_limit(&t, cx);
                } else {
                    self.agent.mcp_heal_retries = 0;
                }
                self.agent_save();
                if self.agent.bg
                    && self.agent.queue.is_empty()
                    && self.agent.pending_steer.is_none()
                {
                    self.status = crate::trf!("{name} finished in “{chat}”."; name => agent_name(), chat => self.agent_chat_title()).into();
                }
                self.refresh_tree(cx);
                if std::mem::take(&mut self.agent.relaunch) {
                    return self.agent_relaunch(cx);
                }
                if self.agent.pending_steer.is_none() && self.agent_auto_compact(cx) {
                    return cx.notify();
                }
                self.agent_flush_queue(cx);
                self.agent_probe_next(cx);
                if self.agent.status == Status::Ready {
                    self.agent_schedule_idle(false, cx);
                }
                self.sync_tray_agent_state();
            }
        }
    }

    fn agent_finish_session_ready(&mut self, cx: &mut Context<Self>) {
        if self.agent.session.is_none() {
            return;
        }
        self.agent.pending_startup_opts = 0;
        self.agent.startup_opts_gen = self.agent.startup_opts_gen.wrapping_add(1);
        self.agent.silent_load = false;
        self.agent.loading_id = None;
        self.agent.status = Status::Ready;
        self.agent_refresh_profile_identity(cx);
        if let Some((text, files)) = self.agent.mcp_retry_prompt.take() {
            self.agent_prompt(text.clone(), text, files, cx);
        } else {
            self.agent_flush_queue(cx);
        }
        self.agent_probe_next(cx);
        if self.agent.status == Status::Ready {
            self.agent_schedule_idle(true, cx);
        }
    }

    fn agent_on_notification(&mut self, method: &str, params: Value) {
        if method != "session/update" {
            return;
        }
        let Some(u) = params.get("update") else {
            return;
        };
        if u.get("sessionUpdate").and_then(Value::as_str) == Some("config_option_update") {
            self.agent_take_config(u);
            return;
        }
        if u.get("sessionUpdate").and_then(Value::as_str) == Some("available_commands_update") {
            self.agent.commands = u
                .get("availableCommands")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|c| {
                            Some(SlashCmd {
                                name: c.get("name")?.as_str()?.to_string(),
                                desc: c
                                    .get("description")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string(),
                                builtin: false,
                                takes_input: c.get("input").is_some_and(|i| !i.is_null()),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            return;
        }
        if u.get("sessionUpdate").and_then(Value::as_str) == Some("usage_update") {
            self.agent
                .usage
                .live
                .get_or_insert_with(Default::default)
                .take(u);
            return;
        }
        if self.agent.compacting {
            return;
        }
        if let Some((_, buf)) = self.agent.usage.probe.as_mut() {
            if u.get("sessionUpdate").and_then(Value::as_str) == Some("agent_message_chunk") {
                buf.push_str(
                    u.pointer("/content/text")
                        .and_then(Value::as_str)
                        .unwrap_or(""),
                );
            }
            return;
        }
        if self.agent.silent_load {
            return;
        }
        fn text_of(u: &Value) -> &str {
            u.pointer("/content/text")
                .and_then(Value::as_str)
                .unwrap_or("")
        }
        let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(String::from);
        let kind_now = u.get("sessionUpdate").and_then(Value::as_str).unwrap_or("");
        if self.agent.status == Status::Busy
            && matches!(
                kind_now,
                "agent_message_chunk"
                    | "agent_thought_chunk"
                    | "tool_call"
                    | "tool_call_update"
                    | "plan"
            )
        {
            self.agent.prompt_activity = true;
        }
        if kind_now != "agent_thought_chunk" {
            self.agent_close_thought();
        }
        match kind_now {
            "tool_call" => {
                if let Some(id) = s(u, "toolCallId") {
                    self.agent
                        .times
                        .entry(id)
                        .or_insert((std::time::Instant::now(), None));
                }
            }
            "tool_call_update"
                if matches!(s(u, "status").as_deref(), Some("completed" | "failed")) =>
            {
                if let Some((start, end @ None)) =
                    s(u, "toolCallId").and_then(|id| self.agent.times.get_mut(&id))
                {
                    *end = Some(start.elapsed());
                }
            }
            _ => {}
        }
        self.agent_take_images(u);
        match u.get("sessionUpdate").and_then(Value::as_str).unwrap_or("") {
            "agent_message_chunk" => self.agent.append(false, text_of(u)),
            "user_message_chunk" if self.agent.loading_id.is_some() => self.agent.append_user(text_of(u)),
            "agent_thought_chunk" => {
                self.agent.append(true, text_of(u));
                let key = format!("think-{}", self.agent.items.len().saturating_sub(1));
                self.agent.times.entry(key.clone()).or_insert((std::time::Instant::now(), None));
                self.agent.open_thought = Some(key);
            }
            "tool_call" if web::hidden_tool(u) => {}
            "tool_call" if web::is_web(u) => self.agent.items.push(Item::Web(web::Web::new(u))),
            "tool_call_update" if self.agent.items.iter().rev().take(RECENT).any(|i| matches!(i, Item::Web(w) if Some(w.id.as_str()) == u.get("toolCallId").and_then(Value::as_str))) => {
                let id = u.get("toolCallId").and_then(Value::as_str).unwrap_or("");
                if let Some(Item::Web(w)) = self.agent.items.iter_mut().rev().take(RECENT).find(|i| matches!(i, Item::Web(w) if w.id == id)) {
                    w.take(u);
                }
            }
            "tool_call" => {
                let kind = s(u, "kind").unwrap_or_else(|| "other".into());
                let status = s(u, "status").unwrap_or_else(|| "pending".into());
                self.agent_track_edit(u, &kind, status == "completed");
                self.agent.items.push(Item::Tool {
                    id: s(u, "toolCallId").unwrap_or_default(),
                    title: s(u, "title").unwrap_or_else(|| "Tool".into()),
                    status,
                    kind,
                });
            }
            "tool_call_update" => {
                let id = s(u, "toolCallId").unwrap_or_default();
                let known = self.agent.items.iter().rev().take(RECENT).find_map(|i| match i {
                    Item::Tool { id: tid, kind, .. } if *tid == id => Some(kind.clone()),
                    _ => None,
                });
                let kind = s(u, "kind").or(known).unwrap_or_default();
                self.agent_track_edit(u, &kind, s(u, "status").as_deref() == Some("completed"));
                for item in self.agent.items.iter_mut().rev().take(RECENT) {
                    if let Item::Tool { id: tid, title, status, kind } = item {
                        if *tid == id {
                            if let Some(k) = s(u, "kind") {
                                *kind = k;
                            }
                            if let Some(t) = s(u, "title") {
                                *title = t;
                            }
                            if let Some(st) = s(u, "status") {
                                *status = st;
                            }
                            break;
                        }
                    }
                }
            }
            "plan" => {
                let entries = u
                    .get("entries")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().map(|e| (s(e, "content").unwrap_or_default(), s(e, "status").unwrap_or_default())).collect())
                    .unwrap_or_default();
                match self.agent.items.last_mut() {
                    Some(Item::Plan(p)) => *p = entries,
                    _ => self.agent.items.push(Item::Plan(entries)),
                }
            }
            _ => {}
        }
    }

    fn agent_take_images(&mut self, u: &Value) {
        let kind = u.get("sessionUpdate").and_then(Value::as_str).unwrap_or("");
        let found = match kind {
            "tool_call" | "tool_call_update" => {
                let mut v = Vec::new();
                for k in ["content", "rawOutput"] {
                    if let Some(x) = u.get(k) {
                        v.extend(shots::collect(x));
                    }
                }
                v
            }
            "agent_message_chunk" => u.get("content").map(shots::collect).unwrap_or_default(),
            _ => return,
        };
        if found.is_empty() {
            return;
        }
        let tool = u
            .get("toolCallId")
            .and_then(Value::as_str)
            .map(String::from);
        if tool.is_some() {
            if let Some(Item::Images { shots, .. }) = self
                .agent
                .items
                .iter_mut()
                .rev()
                .take(RECENT)
                .find(|i| matches!(i, Item::Images { tool: t, .. } if *t == tool))
            {
                for s in found {
                    if !shots.contains(&s) {
                        shots.push(s);
                    }
                }
                return;
            }
        }
        self.agent.items.push(Item::Images {
            tool,
            shots: found,
            hidden: false,
        });
    }

    fn agent_on_request(&mut self, id: Value, method: &str, params: Value, cx: &mut Context<Self>) {
        if self.agent.status == Status::Busy {
            self.agent.prompt_activity = true;
        }
        let respond = |this: &mut Self, result: Result<Value, String>| {
            let msg = match result {
                Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
                Err(e) => {
                    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": e } })
                }
            };
            this.agent_write(msg);
        };
        let path = params
            .get("path")
            .and_then(Value::as_str)
            .map(PathBuf::from);
        match (method, path) {
            ("session/request_permission", _) => {
                let title = params
                    .pointer("/toolCall/title")
                    .and_then(Value::as_str)
                    .unwrap_or("The agent wants to run a tool")
                    .to_string();
                let options: Vec<(String, String, String)> = params
                    .get("options")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .map(|o| {
                                let g = |k: &str| {
                                    o.get(k).and_then(Value::as_str).unwrap_or("").to_string()
                                };
                                (g("optionId"), g("name"), g("kind"))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let kind = params
                    .pointer("/toolCall/kind")
                    .and_then(Value::as_str)
                    .unwrap_or("other");
                let reads = matches!(kind, "read" | "search" | "fetch" | "think");
                let writes = matches!(kind, "edit" | "delete" | "move");
                let auto = match self.settings.access() {
                    "full" => Some(true),
                    "write" if reads || writes => Some(true),
                    "read" if reads => Some(true),
                    "read" => Some(false),
                    _ => None,
                };
                if let Some(allow) = auto {
                    let want = if allow { "allow" } else { "reject" };
                    if let Some((oid, ..)) = options.iter().find(|o| o.2.starts_with(want)) {
                        let oid = oid.clone();
                        if !allow {
                            self.agent.items.push(Item::Note(
                                crate::trf!("Refused (read only): {0}"; 0 => title),
                                false,
                            ));
                            cx.notify();
                        }
                        respond(
                            self,
                            Ok(json!({ "outcome": { "outcome": "selected", "optionId": oid } })),
                        );
                        return;
                    }
                }
                let detail = [
                    "/toolCall/rawInput/command",
                    "/toolCall/rawInput/cmd",
                    "/toolCall/rawInput/filePath",
                    "/toolCall/rawInput/file_path",
                    "/toolCall/rawInput/path",
                    "/toolCall/locations/0/path",
                ]
                .iter()
                .find_map(|p| params.pointer(p).and_then(Value::as_str))
                .filter(|d| !d.trim().is_empty() && !title.contains(d.trim()))
                .map(str::to_string);
                let req = Permission {
                    rpc_id: id.clone(),
                    title,
                    options,
                    kind: kind.to_string(),
                    detail,
                };
                if self.agent.permission.is_some() {
                    self.agent.perm_queue.push_back(req);
                } else {
                    self.agent.permission = Some(req);
                }
                if self.agent.bg {
                    self.status = crate::trf!("{name} waits for your answer in “{chat}”."; name => agent_name(), chat => self.agent_chat_title()).into();
                }
                if self.settings.agent_right {
                    self.agent_open = true;
                    self.right_view = SideView::Agent;
                } else if !(self.sidebar_open && self.view == SideView::Agent) {
                    self.view = SideView::Agent;
                    self.sidebar_open = true;
                }
                self.agent.follow = true;
                self.agent_to_end();
                if self.settings.agent_notify {
                    crate::wintitle::flash_attention();
                }
                cx.notify();
            }
            ("elicitation/create", _) => self.agent_on_elicitation(id.clone(), &params, cx),
            ("fs/read_text_file", Some(raw_p)) => {
                let p = if raw_p.is_absolute() {
                    raw_p
                } else {
                    self.agent_cwd().join(raw_p)
                };
                let open_doc = self.docs.iter().find(|d| d.path == p);
                if open_doc.is_none() && !self.agent_path_allowed(&p) {
                    respond(self, Err("Path is outside the workspace.".into()));
                    return;
                }
                let text = match open_doc {
                    Some(d) => Ok(d.text(cx)),
                    None => core::read_text(&p).map(|f| f.text),
                };
                let result = text.map(|t| {
                    let line = params.get("line").and_then(Value::as_u64);
                    let limit = params.get("limit").and_then(Value::as_u64);
                    let content = if line.is_some() || limit.is_some() {
                        let start = line.unwrap_or(1).saturating_sub(1) as usize;
                        let it = t.split('\n').skip(start);
                        match limit {
                            Some(n) => it.take(n as usize).collect::<Vec<_>>().join("\n"),
                            None => it.collect::<Vec<_>>().join("\n"),
                        }
                    } else {
                        t
                    };
                    json!({ "content": content })
                });
                respond(self, result);
            }
            ("fs/write_text_file", Some(_)) if self.settings.access() == "read" => {
                respond(self, Err(crate::i18n::tr("FluxCode is in read-only mode: files can't be changed. Describe the change instead.").into()));
            }
            ("fs/write_text_file", Some(raw_p)) => {
                let p = if raw_p.is_absolute() {
                    raw_p
                } else {
                    self.agent_cwd().join(raw_p)
                };
                if !self.agent_path_allowed(&p) {
                    respond(self, Err("Path is outside the workspace.".into()));
                    return;
                }
                let content = params
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let before = std::fs::read_to_string(&p).ok();
                let crlf = before.as_deref().is_some_and(|b| b.contains("\r\n"));
                let r = core::write_text(&p, &content, crlf);
                if r.is_ok() {
                    if !self.agent.changes.iter().any(|ch| ch.path == p) {
                        self.agent.changes.push(Change {
                            path: p.clone(),
                            before,
                            added: 0,
                            removed: 0,
                            counted: false,
                        });
                    }
                    if let Some(ch) = self.agent.changes.iter_mut().find(|ch| ch.path == p) {
                        (ch.added, ch.removed) =
                            crate::diff::counts(ch.before.as_deref().unwrap_or(""), &content);
                        ch.counted = true;
                    }
                    self.agent_follow_edit(p.clone());
                    if self.docs.iter().any(|d| d.path == p) {
                        self.agent.reloads.push(p);
                    }
                    cx.notify();
                }
                respond(self, r.map(|_| json!({})));
            }
            _ => respond(self, Err(format!("Method not supported: {method}"))),
        }
    }

    fn agent_set_on(&mut self, on: bool, cx: &mut Context<Self>) {
        if on {
            self.agent_start(cx);
        } else {
            self.agent_save();
            self.agent_stop(cx);
        }
    }

    fn agent_new_chat(&mut self, cx: &mut Context<Self>) {
        let next = Run::new(self.settings.agent_cli.clone(), None);
        self.agent_switch_to(next, true, cx);
    }

    pub(crate) fn agent_open_chat(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.agent.chat_id == Some(id) {
            self.agent.show_history = false;
            return cx.notify();
        }
        if let Some(ix) = self.agent.runs.iter().position(|r| r.chat_id == Some(id)) {
            let run = self.agent.runs.remove(ix);
            self.agent_switch_to(run, false, cx);
            return;
        }
        let Some(chat) = self.agent.history.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        let folder = chat
            .folder
            .as_ref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir());
        let mut next = Run::new(
            chat.agent
                .clone()
                .unwrap_or_else(|| self.settings.agent_cli.clone()),
            folder,
        );
        next.account = chat.account.clone();
        next.items = chat
            .messages
            .iter()
            .map(|(role, t)| match role.as_str() {
                "user" => Item::User(t.clone()),
                "note" => Item::Note(t.clone(), false),
                _ => Item::Text(t.clone()),
            })
            .collect();
        let mut earlier = String::new();
        for (role, t) in chat.messages.iter().rev().take(20).rev() {
            let who = if role == "user" { "User" } else { "Assistant" };
            let t: String = t.chars().take(2000).collect();
            earlier.push_str(&format!("{who}: {t}\n\n"));
        }
        match chat.session.clone() {
            Some(sid) => next.resume_id = Some(sid),
            None => next.carry = Some(earlier),
        }
        next.chat_id = Some(id);
        let recent_msgs: Vec<(bool, String)> = next
            .items
            .iter()
            .rev()
            .take(8)
            .filter_map(|it| match it {
                Item::User(t) => Some((false, t.clone())),
                Item::Text(t) => Some((true, t.clone())),
                _ => None,
            })
            .collect();
        self.agent_switch_to(next, true, cx);
        for (skip_code, msg) in recent_msgs {
            self.agent_queue_link_previews(&msg, skip_code, cx);
        }
    }

    pub(crate) fn agent_archive_chat(&mut self, id: u64, archive: bool, cx: &mut Context<Self>) {
        if let Some(chat) = self.agent.history.iter_mut().find(|c| c.id == id) {
            chat.archived = archive;
            chat.keep = !archive;
            crate::settings::save_json(HISTORY_FILE, &self.agent.history);
        }
        cx.notify();
    }

    pub(crate) fn agent_pin_chat(&mut self, id: u64, pin: bool, cx: &mut Context<Self>) {
        if let Some(chat) = self.agent.history.iter_mut().find(|c| c.id == id) {
            chat.pinned = pin;
            if pin {
                chat.archived = false;
            }
            crate::settings::save_json(HISTORY_FILE, &self.agent.history);
        }
        cx.notify();
    }

    fn agent_delete_chat(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(ix) = self.agent.runs.iter().position(|r| r.chat_id == Some(id)) {
            let run = self.agent.runs.remove(ix);
            if let Some(p) = run.proc_id {
                self.procs.kill(p);
            }
        }
        self.agent.history.retain(|c| c.id != id);
        crate::settings::save_json(HISTORY_FILE, &self.agent.history);
        if self.agent.chat_id == Some(id) {
            self.agent.chat_id = None;
        }
        cx.notify();
    }

    fn agent_move_dock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.agent_right = !self.settings.agent_right;
        self.settings.save();
        if self.settings.agent_right {
            self.agent_open = true;
            self.right_view = SideView::Agent;
            if self.view == SideView::Agent {
                self.view = SideView::Explorer;
            }
        } else {
            self.agent_open = false;
            self.view = SideView::Agent;
            self.sidebar_open = true;
        }
        let h = self.agent.input.focus_handle(cx);
        h.focus(window, cx);
        cx.notify();
    }

    fn agent_fill_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.agent_right {
            self.agent_move_dock(window, cx);
        }
        self.agent_open = true;
        self.right_view = SideView::Agent;
        self.agent_full = true;
        cx.notify();
    }

    pub(crate) fn agent_input_focus(&self, cx: &App) -> FocusHandle {
        self.agent.input.focus_handle(cx)
    }

    pub(crate) fn render_agent_dock(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        v_flex()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .bg(c(theme::BG_SIDE))
            .border_l_1()
            .border_color(c(theme::BORDER))
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .h(theme::u(35.))
                    .pl_3()
                    .pr_2()
                    .gap_1()
                    .flex_none()
                    .child(
                        div()
                            .min_w_0()
                            .when(self.agent_width >= 520., |d| d.min_w(theme::u(96.)))
                            .flex_shrink(1.)
                            .overflow_hidden()
                            .child(self.render_agent_picker(cx)),
                    )
                    .child(div().flex_none().child(self.render_agent_switch(cx)))
                    .children(self.render_agent_opt_badge(self.agent_width, cx))
                    .children(self.render_antigravity_accounts(cx))
                    .when(self.agent_width >= 640., |h| {
                        h.children(self.render_agent_profile_pill(false, cx))
                    })
                    .child(div().flex_1())
                    .child(div().flex_none().child(self.render_agent_tools(cx)))
                    .children(self.render_right_tabs(cx))
                    .child(div().flex_none().child(tool_button(
                        "ag-dock-close",
                        IconName::Close,
                        crate::i18n::tr("Hide (Ctrl+L)"),
                        cx,
                        |this, _, cx| {
                            this.set_right_open(false, cx);
                        },
                    ))),
            )
            .children(self.render_worktree_strip(cx))
            .child(
                h_flex().flex_1().min_h_0().justify_center().child(
                    div()
                        .h_full()
                        .w_full()
                        .when(self.agent_full && self.settings.agent_right, |d| {
                            d.max_w(theme::u(860.))
                        })
                        .child(self.render_agent(window, cx)),
                ),
            )
            .into_any_element()
    }

    fn agent_use(&mut self, cli: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.agent.agent == cli {
            return;
        }
        let old = agent_name();
        gpui_kit::base::TextSelection::clear(window, cx);
        self.agent_save();
        self.agent_stop(cx);
        self.agent.install_err = None;
        self.agent.agent = cli.into();
        self.agent.account = None;
        self.settings.agent_cli = cli.into();
        self.settings.save();
        set_choice(cli);
        let name = agent_name();
        if self
            .agent
            .items
            .iter()
            .any(|i| matches!(i, Item::User(_) | Item::Text(_)))
        {
            self.agent.carry = Some(transcript(&self.agent.items));
            self.agent.items.push(Item::Branch(crate::trf!("Continued with {name}. It gets the conversation with {old} above as context."; name => name, old => old)));
        }
        self.agent.resume_id = None;
        self.agent.relaunch = false;
        self.agent.auth_methods.clear();
        self.agent.can_logout = false;
        self.agent.auth_required = None;
        self.agent.auth_busy = false;
        self.agent.auth_picker_open = false;
        self.agent.auth_picker_pinned = false;
        self.agent.auth_after_init = None;
        self.agent.auth_api_key_mode = false;
        self.agent.active_email = None;
        self.agent.active_tier = None;
        self.agent.config.clear();
        self.agent.usage = Default::default();
        self.agent_refresh_profile_identity(cx);
        if !self.agent.queue.is_empty() {
            self.agent_start(cx);
        }
        cx.notify();
    }

    pub(crate) fn on_agent_use_opencode(
        &mut self,
        _: &crate::workbench::AgentUseOpenCode,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.agent_use("opencode-v2", w, cx);
    }

    pub(crate) fn render_agent_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_agent_picker_for(self.agent_panel_width(), cx)
    }

    pub(crate) fn render_agent_picker_for(
        &self,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current = agent_id();
        let open = self.agent.menu.open == Some(Menu::Agent);
        let full_name = agent_name();
        let compact_hdr = width < 500.;
        let name_min_width = if worktree::family(&current) == Some("antigravity") {
            390.
        } else {
            320.
        };
        let icon_only = width < f32::from(theme::u(name_min_width));
        let display_name = if compact_hdr {
            full_name.strip_prefix("Google ").unwrap_or(full_name)
        } else {
            full_name
        };
        let mut button = Button::new("ag-pick")
            .when(!icon_only, |button| button.label(display_name))
            .accessibility_label(full_name)
            .ghost()
            .xsmall()
            .dropdown_caret(!icon_only)
            .selected(open)
            .tooltip(crate::trf!("Choose the agent ({name})"; name => full_name));
        if let Some(path) = crate::acp::icon_asset(&current) {
            button = button.icon(Icon::new(IconName::Bot).path(path));
        } else if icon_only {
            button = button.icon(IconName::Bot);
        }
        button.on_click(cx.listener(|this, _, w, cx| {
            crate::acp::refresh_registry_soon();
            this.agent_menu_toggle(Menu::Agent, w, cx)
        }))
    }

    pub(crate) fn agent_install(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.agent.installing.is_some() {
            return;
        }
        crate::acp::rescan();
        if crate::acp::locate(&id).is_some() {
            self.agent_use(&id, window, cx);
            self.status = crate::trf!("{name} is already on this PC: FluxCode uses that copy."; name => crate::acp::display_name(&id)).into();
            return;
        }
        if id == "commandcode" {
            cx.open_url("https://commandcode.ai/docs/quickstart");
            return;
        }
        let tracker = crate::acp::Tracker::default();
        let title: SharedString =
            crate::trf!("Installing {name}"; name => crate::acp::display_name(&id)).into();
        let anim = cx.new(|cx| crate::flux_anim::InstallAnim::new(tracker.clone(), title, cx));
        self.agent.installing = Some((id.clone(), tracker.clone(), anim));
        self.agent.install_err = None;
        cx.notify();
        let id2 = id.clone();
        let task = cx.background_spawn(async move {
            let find = |reg: &[crate::acp::Entry]| reg.iter().find(|e| e.id == id2).cloned();
            let entry = match find(&crate::acp::registry()) {
                Some(e) if !crate::acp::registry_stale() => Ok(e),
                _ => {
                    let fetched = crate::acp::refresh_registry();
                    crate::acp::fetch_icons_soon();
                    match (find(&crate::acp::registry()), fetched) {
                        (Some(e), _) => Ok(e),
                        (None, Err(e)) => {
                            Err(format!("{}: {e}", tr("Could not read the ACP registry")))
                        }
                        (None, Ok(())) => {
                            Err(tr("This agent is no longer in the ACP registry.").to_string())
                        }
                    }
                }
            };
            let res = entry.and_then(|e| crate::acp::install(&e, &tracker));
            tracker.phase(if res.is_ok() {
                crate::acp::Phase::Done
            } else {
                crate::acp::Phase::Failed
            });
            res
        });
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            if res.is_ok() {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(800))
                    .await;
            }
            _ = this.update_in(cx, |this, window, cx| {
                let anim = this.agent.installing.take().map(|(_, _, a)| a);
                match res {
                    Ok(_) => this.agent_use(&id, window, cx),
                    Err(e) => this.agent.install_err = Some((id.clone(), e, anim)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn agent_ask_uninstall(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.agent.uninstall = Some(id.to_string());
        for i in &self.agent.uninstall_inputs {
            i.update(cx, |s, cx| s.set_value("", window, cx));
        }
        let h = self.agent.uninstall_inputs[0].focus_handle(cx);
        h.focus(window, cx);
        cx.notify();
    }

    fn render_uninstall(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let name = crate::acp::display_name(id);
        let typed: Vec<String> = self
            .agent
            .uninstall_inputs
            .iter()
            .map(|i| i.read(cx).value().to_string())
            .collect();
        let ok = typed.iter().all(|t| t.trim() == name);
        let folder = crate::acp::agents_dir().join(id);
        let id2 = id.to_string();
        let mismatch = typed
            .iter()
            .any(|t| !t.trim().is_empty() && !name.starts_with(t.trim()));
        v_flex()
            .size_full()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .child(agent_glyph(id, 20.))
                    .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(c(theme::FG_STRONG)).child(crate::trf!("Remove {name}?"; name => name))),
            )
            .child(div().text_xs().text_color(c(theme::FG_MUTED)).child(crate::trf!("This deletes {path}: the program and its files. Your chats stay. To be sure it is the right agent, type {name} twice."; path => folder.display(), name => name)))
            .child(v_flex().gap_2().children(self.agent.uninstall_inputs.iter().map(|i| crate::ui::McInput::new(i).small())))
            .when(mismatch, |v| v.child(div().text_xs().text_color(c(theme::WARN)).child(crate::trf!("That is not “{name}”. Check the spelling (capital letters count)."; name => name))))
            .child(
                h_flex()
                    .gap_2()
                    .child(Button::new("un-cancel").label(tr("Cancel")).small().ghost().on_click(cx.listener(|this, _, _, cx| {
                        this.agent.uninstall = None;
                        cx.notify();
                    })))
                    .child(
                        Button::new("un-go")
                            .label(crate::trf!("Remove {name}"; name => name))
                            .small()
                            .danger()
                            .when(!ok, |b| b.ghost())
                            .on_click(cx.listener(move |this, _, w, cx| {
                                let name = crate::acp::display_name(&id2);
                                if !this.agent.uninstall_inputs.iter().all(|i| i.read(cx).value().trim() == name) {
                                    return;
                                }
                                this.agent.uninstall = None;
                                this.agent_uninstall(&id2, w, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    fn agent_uninstall(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if agent_id() == id {
            self.agent_stop(cx);
        }
        for r in self.agent.runs.iter_mut().filter(|r| r.agent == id) {
            if let Some(p) = r.proc_id.take() {
                self.procs.kill(p);
            }
            r.status = Status::Off;
        }
        self.agent.runs.retain(|r| r.live());
        if let Err(e) = crate::acp::uninstall(id) {
            self.agent.install_err = Some((id.to_string(), e, None));
        }
        if self.agent.agent == id {
            self.agent_use("auto", window, cx);
        } else if self.settings.agent_cli == id {
            self.settings.agent_cli = "auto".into();
            self.settings.save();
        }
        cx.notify();
    }

    pub(crate) fn agent_panel_width(&self) -> f32 {
        let w = self.agent.compose_w.get();
        if w > 0. {
            w
        } else if self.agent_full {
            900.
        } else if self.settings.agent_right {
            self.agent_width
        } else {
            self.sidebar_width
        }
    }

    pub(crate) fn render_agent_opt_badge(
        &self,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = agent_id();
        if crate::acp::locate(&id).is_none() || !opt::is_optimized(&id) {
            return None;
        }
        let state_label = if self.agent.thermal.eco_active {
            tr("EcoQoS idle")
        } else if self.agent.thermal.trims_done > 0 {
            tr("RAM trimmed")
        } else {
            tr("Auto RAM & delta")
        };
        let tip: SharedString = crate::trf!(
            "Optimized · {state}";
            state => state_label
        )
        .into();
        Some(
            Button::new("ag-opt-badge")
                .xsmall()
                .ghost()
                .when(width >= f32::from(theme::u(330.)), |b| {
                    b.label(tr("Optimized"))
                })
                .when(width < f32::from(theme::u(330.)), |b| {
                    b.icon(gpui_kit::assets::IconName::Gauge)
                })
                .accessibility_label(tr("Optimization"))
                .tooltip(tip)
                .on_click(cx.listener(|this, _, w, cx| {
                    cx.stop_propagation();
                    this.agent.settings_tab = settings_modal::Tab::Agent;
                    this.agent_open_options(w, cx);
                }))
                .into_any_element(),
        )
    }

    pub(crate) fn render_antigravity_accounts(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if worktree::family(&self.agent.agent) != Some("antigravity") {
            return None;
        }
        let profiles = self
            .settings
            .agent_accounts
            .iter()
            .filter(|a| a.family == "antigravity");
        let signed_in = self
            .agent
            .antigravity_default_signed_in
            .get()
            .unwrap_or_else(|| {
                let signed_in = worktree::antigravity_default_signed_in();
                self.agent
                    .antigravity_default_signed_in
                    .set(Some(signed_in));
                signed_in
            });
        let count = profiles.count() + usize::from(signed_in);
        Some(
            Button::new("ag-google-accounts")
                .xsmall()
                .ghost()
                .child(
                    h_flex()
                        .gap_1()
                        .child(
                            img(SharedString::from("material-icons/google.svg"))
                                .flex_none()
                                .size(theme::u(14.))
                                .object_fit(ObjectFit::Contain),
                        )
                        .child(count.to_string()),
                )
                .accessibility_label(crate::trf!("Google accounts ({n})"; n => count))
                .tooltip(tr("Google accounts"))
                .on_click(cx.listener(|this, _, w, cx| {
                    this.agent.settings_tab = settings_modal::Tab::Agent;
                    this.agent_open_options(w, cx);
                }))
                .into_any_element(),
        )
    }

    pub(crate) fn render_agent_profile_pill(
        &self,
        in_strip: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let fam = worktree::family(&agent_id())?;
        if fam == "antigravity" {
            return None;
        }
        let id = self.agent_active_identity()?;
        let is_default = self.agent_account().is_none();
        let label = if let Some(em) = &id.email {
            em.clone()
        } else if let Some(mask) = &id.key_mask {
            if is_default {
                format!("Key {mask}")
            } else {
                format!("{} · {mask}", id.name)
            }
        } else if fam == "opencode" {
            if is_default {
                tr("API key").to_string()
            } else {
                id.name.clone()
            }
        } else if !id.synced {
            if is_default {
                tr("Sign in").to_string()
            } else {
                format!("{} · {}", id.name, tr("Sign in"))
            }
        } else {
            id.name.clone()
        };
        let tip: SharedString = match (&id.email, &id.key_mask, &id.tier) {
            (Some(em), _, Some(tier)) => format!("{} ({em}) · {tier}", id.name).into(),
            (Some(em), _, None) => format!("{} ({em})", id.name).into(),
            (None, Some(mask), _) => {
                crate::trf!("{name}: API key {mask}"; name => id.name, mask => mask).into()
            }
            (None, None, _) if fam == "opencode" => tr("Set OpenCode API key").into(),
            (None, None, _) => id.name.clone().into(),
        };
        let synced = id.synced;
        let open_auth = fam == "opencode" || (!synced && self.agent.auth_required.is_some());
        let dot_col = if self.agent.auth_busy {
            theme::BLUE
        } else if synced {
            theme::GREEN
        } else if fam == "opencode" {
            theme::FG_DIM
        } else {
            theme::WARN
        };
        Some(
            h_flex()
                .id("ag-profile-pill")
                .flex_shrink(1.)
                .min_w_0()
                .overflow_hidden()
                .when(in_strip, |h| h.max_w_full())
                .when(!in_strip, |h| h.max_w(theme::u(260.)))
                .h(theme::u(20.))
                .px_1p5()
                .gap_1()
                .items_center()
                .rounded(px(4.))
                .border_1()
                .border_color(if theme::glass() {
                    theme::glass_edge()
                } else {
                    c(theme::BORDER)
                })
                .bg(c(theme::BG_ELEVATED).opacity(if theme::glass() { 0.72 } else { 1.0 }))
                .cursor_pointer()
                .hover(|s| {
                    s.bg(c(theme::BG_HOVER))
                        .border_color(c(theme::ACCENT).opacity(0.45))
                })
                .tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                })
                .on_click(cx.listener(move |this, _, w, cx| {
                    cx.stop_propagation();
                    if open_auth {
                        this.agent_open_auth_picker(cx);
                    } else {
                        this.agent.settings_tab = settings_modal::Tab::Agent;
                        this.agent_open_options(w, cx);
                    }
                }))
                .child(div().size(px(5.)).flex_none().rounded_full().bg(c(dot_col)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(theme::u(11.))
                        .text_color(c(theme::FG_STRONG))
                        .child(label),
                )
                .when_some(id.tier.as_ref(), |h, tier| {
                    let is_free = tier.eq_ignore_ascii_case("Free Plan");
                    let short_tier = tier.strip_prefix("Google AI ").unwrap_or(tier.as_str());
                    h.child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .px_1()
                            .rounded(px(3.))
                            .when(is_free, |d| {
                                d.border_1()
                                    .border_color(c(theme::BORDER_STRONG))
                                    .bg(c(theme::BG_EDITOR).opacity(0.7))
                                    .text_color(c(theme::FG_MUTED))
                            })
                            .when(!is_free, |d| {
                                d.bg(c(theme::ACCENT).opacity(0.16))
                                    .text_color(c(theme::ACCENT_TEXT))
                            })
                            .text_size(theme::u(9.5))
                            .font_weight(FontWeight::MEDIUM)
                            .child(short_tier.to_string()),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_agent_profile_strip(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let wide_header = if self.agent_full {
            self.full_center_width(f32::from(window.viewport_size().width)) >= 820.
        } else {
            self.settings.agent_right && self.agent_width >= 640.
        };
        if wide_header {
            return None;
        }
        let pill = self.render_agent_profile_pill(true, cx)?;
        Some(
            h_flex()
                .id("ag-profile-strip")
                .flex_none()
                .w_full()
                .min_w_0()
                .h(theme::u(26.))
                .px_2()
                .overflow_hidden()
                .border_b_1()
                .border_color(if theme::glass() {
                    theme::glass_edge()
                } else {
                    c(theme::BORDER)
                })
                .when(theme::glass(), |h| {
                    h.bg(c(theme::BG_ELEVATED).opacity(0.32))
                })
                .child(pill)
                .into_any_element(),
        )
    }

    pub(crate) fn render_agent_switch(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let on = matches!(
            self.agent.status,
            Status::Starting | Status::Ready | Status::Busy
        );
        let working = self.agent.working();
        let dot = if working {
            theme::ACCENT
        } else if on {
            theme::GREEN
        } else {
            theme::FG_DIM
        };
        let tip: SharedString = if on {
            format!("{} is on. Click to turn it off", agent_name()).into()
        } else {
            format!("{} is off. Click to turn it on", agent_name()).into()
        };
        h_flex()
            .id("ag-on")
            .h(theme::u(22.))
            .px_1p5()
            .gap_1()
            .items_center()
            .rounded(px(3.))
            .border_1()
            .border_color(if on {
                c(theme::BORDER_STRONG)
            } else {
                c(theme::BORDER)
            })
            .bg(if on {
                c(theme::BG_ELEVATED)
            } else {
                gpui_kit::transparent_black()
            })
            .cursor_pointer()
            .whitespace_nowrap()
            .text_xs()
            .text_color(c(if on { theme::FG_STRONG } else { theme::FG_DIM }))
            .hover(|s| {
                s.bg(c(theme::BG_HOVER))
                    .border_color(c(theme::BORDER_STRONG))
                    .text_color(c(theme::FG_STRONG))
            })
            .tooltip(move |w, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
            })
            .on_click(cx.listener(move |this, _, _, cx| this.agent_set_on(!on, cx)))
            .child(div().flex_none().size(px(6.)).rounded_full().bg(c(dot)))
            .child(if on { tr("On") } else { tr("Off") })
    }

    pub(crate) fn render_agent_tools(&self, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_agent_tools_for(false, cx)
    }

    pub(crate) fn render_agent_tools_for(
        &self,
        hide_chat_nav: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let right = self.settings.agent_right;
        let full = self.agent_full;
        h_flex()
            .gap_px()
            .when(
                !self.agent.show_history && !self.agent.items.is_empty(),
                |h| h.child(self.render_chat_find_button(cx)),
            )
            .when(!hide_chat_nav, |h| {
                h.child(
                    Button::new("ag-toolbar-new-chat")
                        .icon(IconName::Plus)
                        .xsmall()
                        .ghost()
                        .cursor_pointer()
                        .accessibility_label(tr("New chat"))
                        .tooltip(tr("New chat"))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.agent_new_chat(cx);
                            this.agent_input_focus(cx).focus(w, cx);
                        })),
                )
            })
            .when(self.agent_has_usage(), |h| {
                h.child(
                    Button::new("ag-usage-btn")
                        .icon(Icon::new(gpui_kit::assets::IconName::Gauge))
                        .xsmall()
                        .ghost()
                        .selected(self.agent.usage.open)
                        .tooltip(if self.agent_model_free().is_some() {
                            crate::i18n::tr("Usage: context (free model, no limits)")
                        } else {
                            crate::i18n::tr("Usage: limits, context and cost")
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.agent_usage_toggle(cx))),
                )
            })
            .when(!hide_chat_nav, |h| {
                h.child(
                    Button::new("ag-history-btn")
                        .icon(if self.agent.show_history {
                            gpui_kit::component::Icon::new(
                                gpui_kit::assets::IconName::MessageSquareCode,
                            )
                        } else {
                            gpui_kit::component::Icon::new(gpui_kit::assets::IconName::Clock)
                        })
                        .xsmall()
                        .ghost()
                        .tooltip(if self.agent.show_history {
                            crate::i18n::tr("Back to the chat")
                        } else {
                            crate::i18n::tr("Saved chats")
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.agent.show_history = !this.agent.show_history;
                            if this.agent.show_history {
                                this.agent_load_remote_list(cx);
                            }
                            cx.notify();
                        })),
                )
            })
            .when(!right && !full, |h| {
                h.child(
                    Button::new("ag-move-right")
                        .icon(IconName::PanelRight)
                        .xsmall()
                        .ghost()
                        .tooltip(crate::i18n::tr("Move to the right side bar"))
                        .on_click(cx.listener(|this, _, w, cx| this.agent_move_dock(w, cx))),
                )
                .child(
                    Button::new("ag-full-left")
                        .icon(IconName::Maximize)
                        .xsmall()
                        .ghost()
                        .tooltip(crate::i18n::tr("Fill the window"))
                        .on_click(cx.listener(|this, _, w, cx| this.agent_fill_window(w, cx))),
                )
            })
            .when(right || full, |h| {
                h.child(
                    Button::new("ag-full")
                        .icon(if full {
                            IconName::Minimize
                        } else {
                            IconName::Maximize
                        })
                        .xsmall()
                        .ghost()
                        .selected(full)
                        .tooltip(if full {
                            crate::i18n::tr("Back beside the editor")
                        } else {
                            crate::i18n::tr("Fill the window")
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.agent_full = !this.agent_full;
                            cx.notify();
                        })),
                )
            })
            .child(self.render_provider_settings_button(cx))
    }

    fn render_history(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let a = &self.agent;
        let archived_n = a.history.iter().filter(|c| c.archived).count();
        let working = a.working_ids();
        let motion = !cx.reduce_motion();
        let view_id = window.current_view();
        let liq = crate::ui::liquid::keyed_state("ag-hist-liq", window, cx);
        let row_cross = 260.0f32;
        let mut active_ix = None;
        let mut vis_ix = 0usize;
        let mut rows_box = v_flex().w_full().gap_px();
        if a.history.is_empty() {
            rows_box = rows_box.child(
                div()
                    .px_1()
                    .py_2()
                    .text_sm()
                    .text_color(c(theme::FG_DIM))
                    .child(tr("No saved chats yet. Chats are saved after each answer.")),
            );
        }
        for (i, chat) in a.history.iter().enumerate() {
            if chat.archived {
                continue;
            }
            let r_ix = vis_ix;
            vis_ix += 1;
            let id = chat.id;
            let current = a.chat_id == Some(id);
            if current {
                active_ix = Some(r_ix);
            }
            let working = working.contains(&id);
            let count = chat.messages.iter().filter(|m| m.0 == "user").count();
            let probe = crate::ui::liquid::keyed_item_probe(liq.clone(), r_ix, view_id);
            let liq_h = liq.clone();
            rows_box = rows_box.child(
                h_flex()
                    .id(("ag-chat", i))
                    .relative()
                    .w_full()
                    .px_2()
                    .py_1()
                    .gap_2()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .when(!motion && current, |d| d.bg(c(theme::SELECT)))
                    .when(!motion, |d| d.hover(|s| s.bg(c(theme::BG_HOVER))))
                    .on_hover(move |entered: &bool, _, cx| {
                        if *entered && motion {
                            crate::ui::liquid::keyed_hover_enter(
                                &liq_h, r_ix, true, row_cross, 150, view_id, cx,
                            );
                        }
                    })
                    .child(probe)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .truncate()
                                    .text_color(c(theme::FG_STRONG))
                                    .child(chat.title.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(c(theme::FG_DIM))
                                    .when(working, |d| d.text_color(c(theme::ACCENT_TEXT)))
                                    .child(if working {
                                        format!(
                                            "{} · {count} message{}",
                                            tr("Working"),
                                            if count == 1 { "" } else { "s" }
                                        )
                                    } else {
                                        format!(
                                            "{} · {count} message{}",
                                            ago(chat.updated),
                                            if count == 1 { "" } else { "s" }
                                        )
                                    }),
                            ),
                    )
                    .child(
                        Button::new(("ag-chat-arch", i))
                            .icon(gpui_kit::assets::IconName::Archive)
                            .ghost()
                            .xsmall()
                            .tooltip(tr("Archive"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.agent_archive_chat(id, true, cx);
                            })),
                    )
                    .child(
                        Button::new(("ag-chat-del", i))
                            .icon(IconName::Delete)
                            .ghost()
                            .xsmall()
                            .tooltip(tr("Delete this chat"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.agent_delete_chat(id, cx);
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.agent_open_chat(id, cx))),
            );
        }
        let (frame, _) = crate::ui::liquid::keyed_sync_and_sample(
            &liq, true, vis_ix, active_ix, row_cross, 180, motion,
        );
        let layer = frame.map(|fr| {
            crate::ui::liquid::render_coalesced_layer(
                "ag-hist-liq-l",
                true,
                crate::ui::liquid::agent_liquid_style(row_cross, 5.0),
                fr,
            )
        });
        let inner = v_flex()
            .id("ag-history-inner")
            .relative()
            .w_full()
            .on_hover({
                let h = liq.clone();
                move |entered: &bool, _, cx| {
                    if !*entered && motion {
                        crate::ui::liquid::keyed_hover_leave(&h, view_id, cx);
                    }
                }
            })
            .child(crate::ui::liquid::keyed_origin_probe(liq, view_id))
            .children(layer)
            .child(rows_box);
        let list = v_flex()
            .id("ag-history")
            .flex_1()
            .min_h_0()
            .px_2()
            .overflow_y_scroll()
            .child(inner)
            .child(self.render_remote_sessions(cx));
        v_flex()
            .size_full()
            .child(
                div().px_3().pb_2().child(
                    Button::new("ag-new-chat")
                        .icon(IconName::Plus)
                        .label(tr("New chat"))
                        .small()
                        .w_full()
                        .on_click(cx.listener(|this, _, _, cx| this.agent_new_chat(cx))),
                ),
            )
            .child(list)
            .when(archived_n > 0, |v| {
                v.child(
                    div()
                        .id("ag-archived")
                        .mx_3()
                        .my_1()
                        .px_2()
                        .py_1()
                        .rounded(px(4.))
                        .cursor_pointer()
                        .text_xs()
                        .text_color(c(theme::FG_MUTED))
                        .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
                        .child(crate::trf!("Archived chats ({n})"; n => archived_n))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings.chat_view = "archived".into();
                            this.settings.save();
                            this.agent_full = true;
                            this.agent.full.left = true;
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }

    fn agent_answer_permission(&mut self, option: Option<String>, cx: &mut Context<Self>) {
        if let Some(p) = self.agent.permission.take() {
            let outcome = match option {
                Some(o) => json!({ "outcome": "selected", "optionId": o }),
                None => json!({ "outcome": "cancelled" }),
            };
            self.agent_write(
                json!({ "jsonrpc": "2.0", "id": p.rpc_id, "result": { "outcome": outcome } }),
            );
        }
        self.agent.permission = self.agent.perm_queue.pop_front();
        cx.notify();
    }

    pub(crate) fn apply_agent_reloads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for p in std::mem::take(&mut self.agent.reloads) {
            if let Some(ix) = self.docs.iter().position(|d| d.path == p) {
                self.check_external_file(ix, true, window, cx);
            }
        }
    }

    fn agent_track_edit(&mut self, u: &Value, kind: &str, done: bool) {
        let has_diff = u.get("content").and_then(Value::as_array).is_some_and(|c| {
            c.iter()
                .any(|x| x.get("type").and_then(Value::as_str) == Some("diff"))
        });
        if !matches!(kind, "edit" | "delete" | "move") && !has_diff {
            return;
        }
        let cwd = self.agent_cwd();
        let temp = std::env::temp_dir();
        let scratch = |p: &Path| p.starts_with(&temp) && !cwd.starts_with(&temp);
        let abs = |p: &str| -> PathBuf {
            let p = PathBuf::from(p);
            if p.is_absolute() {
                p
            } else {
                cwd.join(p)
            }
        };
        let mut touched: Vec<PathBuf> = Vec::new();
        for c in u
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if c.get("type").and_then(Value::as_str) != Some("diff") {
                continue;
            }
            let Some(p) = c
                .get("path")
                .and_then(Value::as_str)
                .map(abs)
                .filter(|p| !scratch(p))
            else {
                continue;
            };
            if !self.agent.changes.iter().any(|ch| ch.path == p) {
                let before = before_edit(
                    std::fs::read_to_string(&p).ok(),
                    c.get("oldText").and_then(Value::as_str),
                    c.get("newText").and_then(Value::as_str).unwrap_or(""),
                );
                self.agent.changes.push(Change {
                    path: p.clone(),
                    before,
                    added: 0,
                    removed: 0,
                    counted: false,
                });
            }
            touched.push(p);
        }
        for l in u
            .get("locations")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(p) = l
                .get("path")
                .and_then(Value::as_str)
                .map(abs)
                .filter(|p| !scratch(p))
            else {
                continue;
            };
            if !self.agent.changes.iter().any(|ch| ch.path == p) {
                if done {
                    continue; // too late to know how it looked before
                }
                let before = std::fs::read_to_string(&p).ok();
                self.agent.changes.push(Change {
                    path: p.clone(),
                    before,
                    added: 0,
                    removed: 0,
                    counted: false,
                });
            }
            touched.push(p);
        }
        let id = u
            .get("toolCallId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !done {
            let known = self.agent.tool_paths.entry(id).or_default();
            for p in touched {
                if !known.contains(&p) {
                    known.push(p);
                }
            }
            return;
        }
        for p in self.agent.tool_paths.remove(&id).unwrap_or_default() {
            if !touched.contains(&p) {
                touched.push(p);
            }
        }
        for p in touched {
            let after = std::fs::read_to_string(&p).unwrap_or_default();
            if let Some(ix) = self.agent.changes.iter().position(|ch| ch.path == p) {
                let ch = &mut self.agent.changes[ix];
                (ch.added, ch.removed) =
                    crate::diff::counts(ch.before.as_deref().unwrap_or(""), &after);
                ch.counted = true;
                if ch.added == 0 && ch.removed == 0 && ch.before.is_some() && p.exists() {
                    self.agent.changes.remove(ix);
                }
            }
            if self.agent.changes.iter().any(|ch| ch.path == p) {
                self.agent_follow_edit(p.clone());
            }
            if self.docs.iter().any(|d| d.path == p) && !self.agent.reloads.contains(&p) {
                self.agent.reloads.push(p);
            }
        }
    }

    fn agent_recount(&mut self) {
        self.agent.tool_paths.clear();
        self.agent.changes.retain_mut(|ch| {
            let after = std::fs::read_to_string(&ch.path).ok();
            (ch.added, ch.removed) = crate::diff::counts(
                ch.before.as_deref().unwrap_or(""),
                after.as_deref().unwrap_or(""),
            );
            ch.counted = true;
            match (&ch.before, &after) {
                (None, None) => false,
                (Some(_), Some(_)) => ch.added > 0 || ch.removed > 0,
                _ => true,
            }
        });
    }

    fn agent_show_diff(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ch) = self.agent.changes.get(ix) else {
            return;
        };
        let path = ch.path.clone();
        let before = ch.before.clone();
        let rel = self
            .rel_display(&ch.path.to_string_lossy())
            .replace('\\', "/");
        if self.agent_full {
            self.agent_full = false;
        }
        self.open_agent_diff_tab(path, rel, before, window, cx);
        cx.notify();
    }

    fn agent_path_allowed(&self, path: &Path) -> bool {
        let mut allowed = self.roots();
        let cwd = self.agent_cwd();
        if !allowed.contains(&cwd) {
            allowed.push(cwd);
        }
        path_within_roots(path, &allowed)
    }

    fn agent_undo(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.agent.changes.len() {
            return;
        }
        let ch = self.agent.changes.remove(ix);
        if !self.agent_path_allowed(&ch.path) {
            self.status =
                crate::trf!("Undo failed: {e}"; e => "path is outside the workspace").into();
            cx.notify();
            return;
        }
        let r = match &ch.before {
            Some(b) => std::fs::write(&ch.path, b).map_err(|e| e.to_string()),
            None => core::delete_path(&ch.path),
        };
        self.status = match r {
            Ok(()) => crate::trf!("Reverted {0}"; 0 => ch.path.display()).into(),
            Err(e) => crate::trf!("Undo failed: {e}"; e => e).into(),
        };
        if self.docs.iter().any(|d| d.path == ch.path) && ch.before.is_some() {
            self.agent.reloads.push(ch.path.clone());
        }
        self.refresh_tree(cx);
        cx.notify();
    }

    pub(crate) fn agent_queue_link_previews(
        &mut self,
        text: &str,
        skip_code: bool,
        cx: &mut Context<Self>,
    ) {
        if !crate::smart_link::has_detectable_link(text) {
            return;
        }
        for link in crate::smart_link::extract_unique_urls(text, skip_code)
            .into_iter()
            .take(4)
        {
            if !self.agent.link_previews.should_fetch(&link.url) {
                continue;
            }
            self.agent.link_previews.mark_loading(&link.url);
            let url = link.url.clone();
            cx.spawn(async move |this, cx| {
                let preview = cx
                    .background_spawn(async move { crate::smart_link::fetch_preview(&link) })
                    .await;
                _ = this.update(cx, |this, cx| {
                    this.agent.link_previews.finish(&url, preview);
                    let mut rem = this.agent.remeasure.borrow_mut();
                    for (ix, it) in this.agent.items.iter().enumerate() {
                        let hit = match it {
                            Item::User(t) | Item::Text(t) => t.contains(&url),
                            _ => false,
                        };
                        if hit {
                            rem.push(ix..ix + 1);
                        }
                    }
                    drop(rem);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(crate) fn agent_update_mention(&mut self, cx: &mut Context<Self>) {
        let (text, cursor) = {
            let s = self.agent.input.read(cx);
            (s.value().to_string(), s.cursor())
        };
        self.agent_queue_link_previews(&text, false, cx);
        let head = &text[..cursor.min(text.len())];
        if head.starts_with('/') && !head.contains(char::is_whitespace) {
            let q = head[1..].to_lowercase();
            let mut list: Vec<SlashCmd> = builtin_commands()
                .into_iter()
                .chain(self.agent.commands.iter().cloned())
                .filter(|c| c.name.to_lowercase().contains(&q))
                .collect();
            list.sort_by_key(|c| {
                (
                    !c.name.to_lowercase().starts_with(&q),
                    !c.builtin,
                    c.name.len(),
                )
            });
            list.truncate(12);
            self.agent.slash = Some((list, 0));
            self.agent.mention = None;
            cx.notify();
            return;
        }
        if self.agent.slash.take().is_some() {
            cx.notify();
        }
        let Some((at, q)) = agent_ctx::mention_query(&text, cursor) else {
            if self.agent.mention.take().is_some() {
                cx.notify();
            }
            return;
        };
        let qb: Vec<u8> = q.to_lowercase().into_bytes();
        let mut scored: Vec<(i32, usize)> = self
            .all_lower
            .iter()
            .enumerate()
            .filter_map(|(i, p)| crate::quick::fuzzy_lower(&qb, p.as_bytes()).map(|s| (s, i)))
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        let mut hits: Vec<usize> = scored.into_iter().take(8).map(|(_, i)| i).collect();
        let ql = q.to_lowercase();
        if (ql.is_empty() || "wiztree".starts_with(&ql) || "disk".starts_with(&ql))
            && (self.wiztree.tree.is_some() || self.root.is_some())
        {
            hits.insert(0, usize::MAX);
            hits.truncate(8);
        }
        self.agent.mention = Some((at, hits, 0));
        cx.notify();
    }

    pub(crate) fn agent_mention_accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((at, hits, sel)) = self.agent.mention.take() else {
            return;
        };
        let Some(&ix) = hits.get(sel) else {
            cx.notify();
            return;
        };
        let rel = if ix == usize::MAX {
            "wiztree".to_string()
        } else {
            self.rel_path(&self.all_files[ix]).replace('\\', "/")
        };
        let (text, cursor) = {
            let s = self.agent.input.read(cx);
            (s.value().to_string(), s.cursor().min(s.value().len()))
        };
        let new = format!("{}@{} {}", &text[..at], rel, &text[cursor..]);
        let caret = at + rel.len() + 2;
        self.agent.input.update(cx, |s, cx| {
            s.set_value(new, window, cx);
            s.set_selected_range(caret..caret, cx);
        });
        self.agent.mention = None;
        cx.notify();
    }

    pub(crate) fn on_agent_mention_up(
        &mut self,
        _: &crate::workbench::AgentMentionUp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((_, sel)) = self.agent.slash.as_mut() {
            *sel = sel.saturating_sub(1);
            return cx.notify();
        }
        if let Some((_, _, sel)) = self.agent.mention.as_mut() {
            *sel = sel.saturating_sub(1);
            return cx.notify();
        }
        window.dispatch_action(Box::new(gpui_kit::component::input::MoveUp), cx);
    }

    pub(crate) fn on_agent_mention_down(
        &mut self,
        _: &crate::workbench::AgentMentionDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((list, sel)) = self.agent.slash.as_mut() {
            if *sel + 1 < list.len() {
                *sel += 1;
            }
            return cx.notify();
        }
        if let Some((_, hits, sel)) = self.agent.mention.as_mut() {
            if *sel + 1 < hits.len() {
                *sel += 1;
            }
            return cx.notify();
        }
        window.dispatch_action(Box::new(gpui_kit::component::input::MoveDown), cx);
    }

    pub(crate) fn on_agent_mention_accept(
        &mut self,
        _: &crate::workbench::AgentMentionAccept,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.agent.slash.is_some() {
            return self.agent_slash_fill(w, cx).map_or((), |_| ());
        }
        if self.agent.mention.is_some() {
            self.agent_mention_accept(w, cx);
        }
    }

    pub(crate) fn on_agent_mention_close(
        &mut self,
        _: &crate::workbench::AgentMentionClose,
        _w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.agent.mention.take().is_some() || self.agent.slash.take().is_some() {
            cx.notify();
        } else if self.agent.editing.is_some() {
            self.agent_cancel_edit(_w, cx);
        }
    }

    fn agent_slash_fill(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<SlashCmd> {
        let (list, sel) = self.agent.slash.take()?;
        let cmd = list.get(sel)?.clone();
        let text = format!("/{} ", cmd.name);
        let caret = text.len();
        self.agent.input.update(cx, |s, cx| {
            s.set_value(text, window, cx);
            s.set_selected_range(caret..caret, cx);
        });
        self.agent.slash = None;
        cx.notify();
        Some(cmd)
    }

    fn agent_slash_accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cmd) = self.agent_slash_fill(window, cx) {
            if !cmd.takes_input {
                self.agent_send(window, cx);
            }
        }
    }

    fn agent_schedule_idle(&mut self, post_boot: bool, cx: &mut Context<Self>) {
        let stamp = std::time::Instant::now();
        self.agent.last_active = Some(stamp);
        let key = self.agent.key;
        let boot_d = self.agent.thermal.boot_settle_delay();
        let s1_d = self.agent.thermal.stage1_delay();
        let s2_d = self.agent.thermal.stage2_delay();

        // Non-destructive thermodynamic + critically damped memory cooling (always active, keeps agent 100% live).
        cx.spawn(async move |this, cx| {
            let mut elapsed = std::time::Duration::ZERO;
            if post_boot {
                cx.background_executor().timer(boot_d).await;
                elapsed += boot_d;
                let mut keep = false;
                _ = this.update(cx, |this, cx| {
                    this.agent_with_run(key, cx, |this, _| {
                        if this.agent.last_active == Some(stamp)
                            && this.agent.status == Status::Ready
                            && this.agent.permission.is_none()
                            && this.agent.ask.is_none()
                        {
                            keep = true;
                            if let Some(id) = this.agent.proc_id {
                                let ws = this.procs.job_working_set_mb(id);
                                if this.agent.thermal.should_trim(
                                    ws,
                                    std::time::Instant::now(),
                                    true,
                                ) {
                                    this.procs.cool_job(id, true, None);
                                    this.agent.thermal.record_trim();
                                }
                            }
                        }
                    });
                });
                if !keep {
                    return;
                }
            }
            let wait1 = s1_d
                .saturating_sub(elapsed)
                .max(std::time::Duration::from_secs(1));
            cx.background_executor().timer(wait1).await;
            elapsed += wait1;
            let mut keep = false;
            _ = this.update(cx, |this, cx| {
                this.agent_with_run(key, cx, |this, _| {
                    if this.agent.last_active == Some(stamp)
                        && this.agent.status == Status::Ready
                        && this.agent.permission.is_none()
                        && this.agent.ask.is_none()
                    {
                        keep = true;
                        if let Some(id) = this.agent.proc_id {
                            let ws = this.procs.job_working_set_mb(id);
                            if this
                                .agent
                                .thermal
                                .should_trim(ws, std::time::Instant::now(), false)
                            {
                                this.procs.cool_job(id, true, None);
                                this.agent.thermal.record_trim();
                                this.agent.thermal.stage = 1;
                            }
                        }
                    }
                });
            });
            if !keep {
                return;
            }
            let wait2 = s2_d
                .saturating_sub(elapsed)
                .max(std::time::Duration::from_secs(5));
            cx.background_executor().timer(wait2).await;
            _ = this.update(cx, |this, cx| {
                this.agent_with_run(key, cx, |this, _| {
                    if this.agent.last_active == Some(stamp)
                        && this.agent.status == Status::Ready
                        && this.agent.permission.is_none()
                        && this.agent.ask.is_none()
                    {
                        if let Some(id) = this.agent.proc_id {
                            let ws = this.procs.job_working_set_mb(id);
                            let trim =
                                this.agent
                                    .thermal
                                    .should_trim(ws, std::time::Instant::now(), true);
                            this.procs.cool_job(id, trim, Some(true));
                            if trim {
                                this.agent.thermal.record_trim();
                            }
                            this.agent.thermal.stage = 2;
                            this.agent.thermal.eco_active = true;
                        }
                    }
                });
            });
        })
        .detach();

        let mins = self.settings.agent_idle_min;
        if mins == 0 {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(mins as u64 * 60))
                .await;
            _ = this.update(cx, |this, cx| {
                this.agent_with_run(key, cx, |this, cx| {
                    if this.agent.last_active == Some(stamp)
                        && this.agent.status == Status::Ready
                        && this.agent.permission.is_none()
                    {
                        this.agent_idle_stop(mins, cx);
                    }
                });
            });
        })
        .detach();
    }

    fn agent_idle_stop(&mut self, mins: u32, cx: &mut Context<Self>) {
        let session = self.agent.session.clone();
        let can_load = self.agent.can_load;
        self.agent_save();
        self.agent_stop(cx);
        if can_load {
            self.agent.resume_id = session;
        } else {
            self.agent.carry = Some(transcript(&self.agent.items));
        }
        let name = agent_name();
        self.agent.items.push(Item::Note(
            format!("{name} turned off after {mins} quiet minutes to free memory. Your next message continues this chat."),
            false,
        ));
        cx.notify();
    }

    fn rel_path(&self, full: &str) -> String {
        self.rel_display(full)
    }

    fn agent_chips(&self, cx: &App) -> Vec<(String, String, AnyElement, bool)> {
        let text = self.agent.input.read(cx).value().to_string();
        self.agent_chips_for(&text, cx)
    }

    fn agent_chips_for(&self, text: &str, cx: &App) -> Vec<(String, String, AnyElement, bool)> {
        let off = |k: &str| self.agent.off_ctx.contains(k);
        fn chip_ico(name: impl Into<Icon>) -> AnyElement {
            name.into()
                .size(theme::u(12.))
                .flex_none()
                .into_any_element()
        }
        let mut chips = Vec::new();
        if let Some(d) = self
            .active
            .map(|ix| &self.docs[ix])
            .filter(|d| d.image.is_none() && !self.is_provider_config_path(&d.path))
        {
            chips.push((
                "file".into(),
                d.name.to_string(),
                crate::files::file_icon_el(&d.name, theme::u(12.)),
                !off("file"),
            ));
            if let Some(ed) = d.editor.as_ref() {
                let ed = ed.read(cx);
                let range = ed.selected_range();
                if !range.is_empty() {
                    let v = ed.value();
                    let (a, b) = agent_ctx::line_span(&v, range.start, range.end);
                    let label = if a == b {
                        crate::trf!("Selection · line {a}"; a => a)
                    } else {
                        crate::trf!("Selection · lines {a}-{b}"; a => a, b => b)
                    };
                    chips.push((
                        "sel".into(),
                        label,
                        chip_ico(gpui_kit::assets::IconName::TextCursorInput),
                        !off("sel"),
                    ));
                }
            }
        }
        if agent_ctx::wants_error(text) {
            if let Some(p) = self.problems.first() {
                let name = p
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let kind = p.message.split(':').next().unwrap_or("Error").to_string();
                chips.push((
                    "err".into(),
                    format!("{kind} · {name}:{}", p.line),
                    chip_ico(IconName::CircleX),
                    !off("err"),
                ));
            } else if self.agent_last_failure().is_some() {
                chips.push((
                    "err".into(),
                    crate::i18n::tr("Last failed command").into(),
                    chip_ico(IconName::CircleX),
                    !off("err"),
                ));
            }
        }
        if agent_ctx::wants_output(text) && !self.terms[self.term_ix].lines.is_empty() {
            chips.push((
                "out".into(),
                crate::i18n::tr("Terminal output").into(),
                chip_ico(IconName::SquareTerminal),
                !off("out"),
            ));
        }
        let mentions = agent_ctx::mentions(text);
        let has_wiz_mention = mentions
            .iter()
            .any(|m| m.eq_ignore_ascii_case("wiztree") || m.eq_ignore_ascii_case("wizztree"));
        let wants_wiz = self.wiztree.page
            || self.wiztree.pin_agent
            || has_wiz_mention
            || agent_ctx::wants_disk(text);
        if wants_wiz && (self.wiztree.tree.is_some() || self.root.is_some()) {
            let label = match &self.wiztree.tree {
                Some(t) if self.wiztree.focus != 0 => {
                    let name = t
                        .nodes
                        .get(self.wiztree.focus as usize)
                        .map(|n| n.name.as_str())
                        .unwrap_or("WizTree");
                    format!("WizTree · {name}")
                }
                _ => "WizTree".to_string(),
            };
            chips.push((
                "wiztree".into(),
                label,
                chip_ico(gpui_kit::assets::IconName::HardDrive),
                !off("wiztree"),
            ));
        }
        if self.root.is_some() && self.agent_ws_signature(cx) != self.agent.ws_sig {
            chips.insert(
                0,
                (
                    "ws".into(),
                    crate::i18n::tr("Workspace").into(),
                    chip_ico(IconName::FolderOpen),
                    !off("ws"),
                ),
            );
        }
        for m in mentions {
            if m.eq_ignore_ascii_case("wiztree") || m.eq_ignore_ascii_case("wizztree") {
                continue;
            }
            if let Some(root) = &self.root {
                if root.join(&m).exists() {
                    let name = Path::new(&m)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or(m.clone());
                    let key = format!("@{m}");
                    let on = !off(&key);
                    chips.push((key, name, chip_ico(gpui_kit::assets::IconName::AtSign), on));
                }
            }
        }
        chips
    }

    fn agent_ws_parts(&self, cx: &App) -> (Vec<PathBuf>, Vec<String>) {
        let mut tabs = Vec::new();
        if let Some(d) = self.active.map(|ix| &self.docs[ix]) {
            let line = d.cursor_position(cx).line + 1;
            tabs.push(format!(
                "{} (active, line {line})",
                self.rel_path(&d.path.to_string_lossy())
            ));
        }
        for (i, d) in self.docs.iter().enumerate() {
            if Some(i) != self.active {
                tabs.push(self.rel_path(&d.path.to_string_lossy()));
            }
        }
        (self.roots(), tabs)
    }

    fn agent_ws_signature(&self, cx: &App) -> u64 {
        let (roots, tabs) = self.agent_ws_parts(cx);
        let wiz = self
            .wiztree
            .tree
            .as_deref()
            .filter(|t| self.root.as_ref().is_some_and(|r| t.root == *r));
        crate::ws_context::signature(&crate::ws_context::Inputs {
            roots: &roots,
            files: &self.all_files,
            git: self.scm.repo.as_ref().map(|_| &self.scm.status),
            tabs,
            python: None,
            wiztree: wiz,
        })
    }

    fn agent_last_failure(&self) -> Option<String> {
        for lines in [&self.terms[self.term_ix].lines, &self.out_lines] {
            let end = lines
                .iter()
                .rposition(|l| l.kind == crate::term::LineKind::Status && l.err)?;
            let start = lines[..end]
                .iter()
                .rposition(|l| l.kind == crate::term::LineKind::Cmd)
                .unwrap_or(0);
            let body: Vec<&str> = lines[start..=end].iter().map(|l| l.text.as_ref()).collect();
            let tail = body.len().saturating_sub(60);
            return Some(body[tail..].join("\n"));
        }
        None
    }

    fn agent_context_blocks(&mut self, user_text: &str, cx: &mut Context<Self>) -> Vec<Value> {
        let chips = self.agent_chips_for(user_text, cx);
        let mut blocks = Vec::new();
        let mut ambient: Vec<(f64, usize, String)> = Vec::new();
        let mut sent_ws = false;
        let resource = |path: &Path, body: String| json!({ "type": "resource", "resource": { "uri": crate::docs::file_uri(path), "text": body, "mimeType": "text/plain" } });
        for (key, _, _, on) in &chips {
            if !on {
                continue;
            }
            match key.as_str() {
                "ws" => {
                    let (roots, tabs) = self.agent_ws_parts(cx);
                    let wiz = self
                        .wiztree
                        .tree
                        .as_deref()
                        .filter(|t| self.root.as_ref().is_some_and(|r| t.root == *r));
                    let git = self.scm.repo.as_ref().map(|_| &self.scm.status);
                    let inputs = crate::ws_context::Inputs {
                        roots: &roots,
                        files: &self.all_files,
                        git,
                        tabs,
                        python: self.python_version.as_deref(),
                        wiztree: wiz,
                    };
                    self.agent.ws_sig = crate::ws_context::signature(&inputs);
                    self.agent.ctx_cache.git_sig = crate::ws_context::git_signature(git);
                    sent_ws = true;
                    let mut text = crate::ws_context::overview(&inputs);
                    if let Some(w) = &self.agent.worktree {
                        text.push_str(&format!(
                            "\nYou work in a git worktree of this repository: {} (branch {}). Your working directory is there; \
                             read and edit the files in it, not in the main folder (the user merges the branch when the work is done).\n",
                            w.path.display(),
                            w.branch
                        ));
                    }
                    if let Some(notes) = self.ext_agent_notes() {
                        text.push_str(&notes);
                    }
                    ambient.push((1.2, 3200, text));
                }
                "file" => {
                    let active_info = self.active.map(|ix| {
                        let d = &self.docs[ix];
                        let body = d.text(cx);
                        let path = d.path.clone();
                        let line = d.cursor_position(cx).line as usize + 1;
                        (path, body, line)
                    });
                    if let Some((path, body, line)) = active_info {
                        if body.len() < 200_000 {
                            let rel = self.rel_path(&path.to_string_lossy());
                            match self
                                .agent
                                .ctx_cache
                                .encode_file(&path, &rel, &body, Some(line))
                            {
                                opt::FilePayload::Full => blocks.push(resource(&path, body)),
                                opt::FilePayload::Unchanged(note) => {
                                    blocks.push(json!({ "type": "text", "text": note }))
                                }
                                opt::FilePayload::Delta(diff) => {
                                    blocks.push(json!({ "type": "text", "text": diff }))
                                }
                            }
                        }
                    }
                }
                "sel" => {
                    if let Some(d) = self.active.map(|ix| &self.docs[ix]) {
                        if let Some(ed) = d.editor.as_ref() {
                            let ed = ed.read(cx);
                            let r = ed.selected_range();
                            let v = ed.value();
                            let (a, b) = agent_ctx::line_span(&v, r.start, r.end);
                            let sel = v.get(r.clone()).unwrap_or("").to_string();
                            let rel = self.rel_path(&d.path.to_string_lossy());
                            blocks.push(json!({ "type": "text", "text": format!(
                                "The user selected lines {a}-{b} of {rel}; the question is most likely about this part:\n```{}\n{sel}\n```",
                                agent_ctx::fence_lang(&d.path)
                            ) }));
                        }
                    }
                }
                "err" => {
                    let mut t = String::from("The most recent error in FluxCode (the user is probably asking about it):\n");
                    for p in &self.problems {
                        t.push_str(&format!(
                            "- {} at {}:{}\n",
                            p.message,
                            self.rel_path(&p.path.to_string_lossy()),
                            p.line
                        ));
                    }
                    if let Some(f) = self.agent_last_failure() {
                        t.push_str(&format!("```\n{f}\n```\n"));
                    }
                    ambient.push((0.2, 2400, t));
                }
                "out" => {
                    let n = self.terms[self.term_ix].lines.len();
                    let tail: Vec<&str> = self.terms[self.term_ix].lines[n.saturating_sub(60)..]
                        .iter()
                        .map(|l| l.text.as_ref())
                        .collect();
                    ambient.push((
                        0.8,
                        1800,
                        format!("Recent terminal output:\n```\n{}\n```", tail.join("\n")),
                    ));
                }
                "wiztree" => {
                    if self.wiztree.tree.is_none() {
                        if let Some(root) = self.root.clone() {
                            if let Ok(tree) = crate::wiztree::scan_quick(&root) {
                                self.wiztree.target = Some(root);
                                self.wiztree.focus = 0;
                                self.wiztree.tree = Some(std::sync::Arc::new(tree));
                            }
                        }
                    }
                    if let Some(tree) = &self.wiztree.tree {
                        let summary = tree.ai_summary(self.wiztree.focus, 3600);
                        if !summary.is_empty() {
                            ambient.push((0.1, 2400, summary));
                        }
                    }
                    self.wiztree.pin_agent = false;
                }
                k if k.starts_with('@') => {
                    if let Some(root) = &self.root {
                        let p = root.join(&k[1..]);
                        if p.is_file() {
                            let body = core::read_text(&p)
                                .ok()
                                .map(|f| f.text)
                                .or_else(|| crate::nbt::decode_path(&p).map(|d| d.snbt));
                            if let Some(text) = body {
                                if text.len() < 200_000 {
                                    let rel = self.rel_path(&p.to_string_lossy());
                                    match self.agent.ctx_cache.encode_file(&p, &rel, &text, None) {
                                        opt::FilePayload::Full => blocks.push(resource(&p, text)),
                                        opt::FilePayload::Unchanged(note) => {
                                            blocks.push(json!({ "type": "text", "text": note }))
                                        }
                                        opt::FilePayload::Delta(diff) => {
                                            blocks.push(json!({ "type": "text", "text": diff }))
                                        }
                                    }
                                }
                            }
                        } else if p.is_dir() {
                            let names: Vec<String> = std::fs::read_dir(&p)
                                .map(|rd| {
                                    rd.flatten()
                                        .take(200)
                                        .map(|e| e.file_name().to_string_lossy().into_owned())
                                        .collect()
                                })
                                .unwrap_or_default();
                            blocks.push(json!({ "type": "text", "text": format!("Contents of the folder {}:\n{}", &k[1..], names.join("\n")) }));
                        }
                    }
                }
                _ => {}
            }
        }
        if !ambient.is_empty() {
            let spec: Vec<(f64, usize, usize)> = ambient
                .iter()
                .map(|(e, min_b, s)| (*e, *min_b, s.len()))
                .collect();
            let budgets = opt::boltzmann_allocate(&spec, 18_000, 1.6);
            for ((_, _, text), budget) in ambient.into_iter().zip(budgets) {
                let out = if text.len() > budget {
                    let mut end = budget.min(text.len());
                    while end > 0 && !text.is_char_boundary(end) {
                        end -= 1;
                    }
                    format!("{}\n... (trimmed to fit context budget; use your tools to read more if needed)", &text[..end])
                } else {
                    text
                };
                blocks.push(json!({ "type": "text", "text": out }));
            }
        }
        if !sent_ws && self.agent.ws_sig != 0 {
            let git = self.scm.repo.as_ref().map(|_| &self.scm.status);
            let gsig = crate::ws_context::git_signature(git);
            if gsig != self.agent.ctx_cache.git_sig {
                self.agent.ctx_cache.git_sig = gsig;
                if let Some(g) = git {
                    blocks.push(json!({ "type": "text", "text": crate::ws_context::git_delta(g) }));
                }
            }
        }
        if self.settings.access() == "read" {
            blocks.push(json!({ "type": "text", "text":
                "FluxCode is in read-only mode for this message: read files and explain, but do not edit files or run commands \
                 that change anything. If a change is needed, describe it or show it as a code block." }));
        }
        if !self.agent.hinted {
            self.agent.hinted = true;
            let lang = match crate::i18n::code() {
                "en" => "FluxCode's interface is in English. ".to_string(),
                _ => format!("FluxCode's interface is in {0}: when the user's language is unclear, answer in {0}. ", crate::i18n::name()),
            };
            let text = concat!(
                "FluxCode note: answer in the language the user writes in. ",
                "When starting a local backend or dev server (php artisan serve, npm run dev, ",
                "vite, uvicorn, etc.), use the `start_local_server` tool from ",
                "`fluxcode-local` (or `IsDaemon: true` if unavailable) so it keeps running ",
                "persistently across turns instead of blocking or stopping.",
            );
            blocks.push(json!({ "type": "text", "text": format!("{lang}{text}") }));
        }
        blocks
    }

    fn agent_load_session(&mut self, id: String) {
        let cwd = self.agent_cwd();
        self.agent.loading_id = Some(id.clone());
        self.agent.status = Status::Starting;
        self.agent_request(
            Req::LoadSession,
            "session/load",
            json!({ "sessionId": id, "cwd": cwd, "mcpServers": self.agent_mcp_servers() }),
        );
    }

    fn agent_open_remote(&mut self, id: String, cx: &mut Context<Self>) {
        let mut next = Run::new(self.agent.agent.clone(), self.agent.folder.clone());
        next.account = self.agent.account.clone();
        self.agent_switch_to(next, false, cx);
        match self.agent.status {
            Status::Ready if self.agent.proc_id.is_some() => {
                if self.agent.can_load {
                    self.agent_load_session(id);
                } else {
                    self.agent.items.push(Item::Note(
                        format!("{} can't reopen saved sessions.", agent_name()),
                        true,
                    ));
                }
            }
            Status::Starting | Status::Busy => self.agent.items.push(Item::Note(
                crate::i18n::tr("Wait for the current answer, then open the session again.").into(),
                true,
            )),
            _ => {
                self.agent.pending_load = Some(id);
                self.agent_start(cx);
            }
        }
        cx.notify();
    }

    fn agent_load_remote_list(&mut self, cx: &mut Context<Self>) {
        if self.agent.remote_state == 1 {
            return;
        }
        let Some(root) = self.root.clone() else {
            self.agent.remote_state = 2;
            return;
        };
        let Some(mut cmd) = sessions_cmd() else {
            self.agent.remote_state = 2;
            self.agent.remote.clear();
            if crate::acp::locate(&agent_id()).is_none() {
                self.agent.remote_err = Some(format!(
                    "{} isn't installed, so its sessions can't be read.",
                    agent_name()
                ));
            }
            return;
        };
        let harness = agent_name();
        cmd.args(["session", "list", "--format", "json", "-n", "40"])
            .current_dir(&root)
            .env("NO_COLOR", "1");
        if crate::acp::is_opencode(&agent_id()) {
            cmd.arg("--standalone");
        }
        self.agent.remote_state = 1;
        self.agent.remote_err = None;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_spawn(async move {
                    let out = cmd.output().map_err(|e| e.to_string())?;
                    agent_ctx::parse_session_list(&String::from_utf8_lossy(&out.stdout), harness)
                })
                .await;
            _ = this.update(cx, |this, cx| {
                this.agent.remote_state = 2;
                match res {
                    Ok(list) => this.agent.remote = list,
                    Err(e) => this.agent.remote_err = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn on_agent_insert_code(
        &mut self,
        _: &crate::workbench::AgentInsertCode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(code) = PENDING_INSERT.lock().ok().and_then(|mut p| p.take()) else {
            return;
        };
        match self.active.filter(|ix| self.docs[*ix].image.is_none()) {
            Some(ix) => {
                let name = self.docs[ix].name.clone();
                let lines = code.lines().count();
                if let Some(ed) = self.ensure_doc_editor(ix, window, cx) {
                    ed.update(cx, |s, cx| s.replace(code, window, cx));
                    let h = ed.focus_handle(cx);
                    h.focus(window, cx);
                }
                self.status = if lines == 1 {
                    crate::trf!("Inserted 1 line into {name}"; name => name)
                } else {
                    crate::trf!("Inserted {lines} lines into {name}"; lines => lines, name => name)
                }
                .into();
            }
            None => {
                cx.write_to_clipboard(ClipboardItem::new_string(code));
                self.status = tr("No file is open: the code was copied instead").into();
            }
        }
        cx.notify();
    }

    fn render_remote_sessions(&self, cx: &mut Context<Self>) -> AnyElement {
        let a = &self.agent;
        let name = agent_name();
        let mut v = v_flex().gap_px().child(
            div()
                .px_2()
                .pt_3()
                .pb_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(theme::FG_MUTED))
                .child(format!("{} SESSIONS IN THIS FOLDER", name.to_uppercase())),
        );
        if a.remote_state == 1 {
            v = v.child(
                div()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(crate::trf!("Reading {name}'s sessions…"; name => name)),
            );
        }
        if let Some(e) = &a.remote_err {
            v = v.child(
                div()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(e.clone()),
            );
        }
        if a.remote_state == 2 && a.remote.is_empty() && a.remote_err.is_none() {
            v = v.child(
                div()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(format!("{name} has no saved sessions for this folder.")),
            );
        }
        for (i, s) in a.remote.iter().enumerate() {
            let id = s.id.clone();
            let current = a.session.as_deref() == Some(s.id.as_str());
            v = v.child(
                h_flex()
                    .id(("ag-remote", i))
                    .w_full()
                    .px_2()
                    .py_1()
                    .gap_2()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when(current, |d| d.bg(c(theme::SELECT)))
                    .hover(|s| s.bg(c(theme::BG_HOVER)))
                    .child(
                        Icon::new(gpui_kit::assets::IconName::MessagesSquare)
                            .size(theme::u(14.))
                            .text_color(c(theme::FG_DIM)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .truncate()
                                    .text_color(c(theme::FG_STRONG))
                                    .child(s.title.clone()),
                            )
                            .child(div().text_xs().text_color(c(theme::FG_DIM)).child(format!(
                                "{} · {}",
                                s.harness,
                                ago(s.updated)
                            ))),
                    )
                    .when(current, |h| {
                        h.child(div().text_xs().text_color(c(theme::GREEN)).child("open"))
                    })
                    .tooltip(|w, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tr("Resume this session here"))
                            .build(w, cx)
                    })
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.agent_open_remote(id.clone(), cx)),
                    ),
            );
        }
        v.into_any_element()
    }

    fn agent_status_line(&self) -> Option<(theme::Tok, String)> {
        self.agent
            .permission
            .is_some()
            .then(|| (theme::WARN, tr("Waiting for you").into()))
    }

    fn agent_chip_go(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        match key {
            "file" => {
                if let Some(path) = self
                    .active
                    .and_then(|ix| self.docs.get(ix))
                    .map(|d| d.path.clone())
                {
                    self.jump_to_file_smooth(path, None, window, cx);
                    return;
                }
            }
            "sel" => {
                if let Some(d) = self.active.and_then(|ix| self.docs.get(ix)) {
                    let path = d.path.clone();
                    let line = d.editor.as_ref().and_then(|ed| {
                        let ed = ed.read(cx);
                        let r = ed.selected_range();
                        (!r.is_empty())
                            .then(|| agent_ctx::line_span(&ed.value(), r.start, r.end).0 as u32)
                    });
                    self.jump_to_file_smooth(path, line, window, cx);
                    return;
                }
            }
            "err" => {
                if let Some(p) = self.problems.first() {
                    let (path, line) = (p.path.clone(), p.line);
                    self.jump_to_file_smooth(path, Some(line), window, cx);
                    return;
                } else {
                    self.agent_full = false;
                    self.panel_open = true;
                    self.panel_tab = crate::workbench::PanelTab::Terminal;
                }
            }
            "out" => {
                self.agent_full = false;
                self.panel_open = true;
                self.panel_tab = crate::workbench::PanelTab::Terminal;
            }
            "wiztree" => {
                self.agent_full = false;
                self.open_wiztree(window, cx);
                return;
            }
            "ws" => {
                self.agent_full = false;
                self.view = crate::workbench::SideView::Explorer;
                self.sidebar_open = true;
            }
            k if k.starts_with('@') => {
                if let Some(root) = self.root.clone() {
                    let p = root.join(&k[1..]);
                    if p.is_file() {
                        self.jump_to_file_smooth(p, None, window, cx);
                        return;
                    } else if p.is_dir() {
                        self.agent_full = false;
                        self.selected = Some(p);
                        self.view = crate::workbench::SideView::Explorer;
                        self.sidebar_open = true;
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn render_context_chips(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let chips: Vec<_> = self
            .agent_chips(cx)
            .into_iter()
            .filter(|c| c.0 != "ws")
            .collect();
        let hidden: Vec<(String, String)> = chips
            .iter()
            .filter(|c| !c.3)
            .map(|c| (c.0.clone(), c.1.clone()))
            .collect();
        let mut out: Vec<AnyElement> = chips
            .into_iter()
            .filter(|c| c.3)
            .enumerate()
            .map(|(i, (key, label, icon, _))| {
                let close_key = key.clone();
                let thumb = key
                    .strip_prefix('@')
                    .and_then(|m| self.root.as_ref().map(|r| r.join(m)))
                    .filter(|p| {
                        p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                            matches!(
                                e.to_ascii_lowercase().as_str(),
                                "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "svg"
                            )
                        })
                    });
                let lead: AnyElement = match thumb {
                    Some(p) => img(p)
                        .flex_none()
                        .size(theme::u(14.))
                        .rounded(px(3.))
                        .object_fit(ObjectFit::Cover)
                        .into_any_element(),
                    None => icon,
                };
                let go_tip: SharedString =
                    crate::trf!("Go to {name}"; name => label.clone()).into();
                chip_shell(SharedString::from(format!("ag-chip-{i}")), true)
                    .child(
                        h_flex()
                            .id(SharedString::from(format!("ag-chip-open-{i}")))
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .items_center()
                            .pl_1p5()
                            .gap_1()
                            .cursor_pointer()
                            .hover(|s| s.text_color(c(theme::FG_STRONG)))
                            .tooltip(move |w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(go_tip.clone())
                                    .build(w, cx)
                            })
                            .on_click(cx.listener(move |this, _, w, cx| {
                                cx.stop_propagation();
                                this.agent_chip_go(&key, w, cx);
                            }))
                            .child(lead)
                            .child(div().min_w_0().truncate().child(label)),
                    )
                    .child(
                        chip_x(
                            SharedString::from(format!("ag-chip-x-{i}")),
                            IconName::Close,
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.agent.off_ctx.insert(close_key.clone());
                                if close_key == "wiztree" {
                                    this.wiztree.pin_agent = false;
                                }
                                cx.notify();
                            }),
                        )
                        .tooltip(|w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr(
                                "Leave it out of the message",
                            ))
                            .build(w, cx)
                        }),
                    )
                    .into_any_element()
            })
            .collect();
        if !hidden.is_empty() {
            let names = hidden
                .iter()
                .map(|h| h.1.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let tip: SharedString = crate::trf!("Send again: {names}"; names => names).into();
            let keys: Vec<String> = hidden.into_iter().map(|h| h.0).collect();
            out.push(
                div()
                    .id("ag-chip-restore")
                    .flex_none()
                    .size(theme::u(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(c(theme::BORDER))
                    .cursor_pointer()
                    .text_color(c(theme::FG_DIM))
                    .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
                    .tooltip(move |w, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                    })
                    .child(Icon::new(IconName::Plus).size(theme::u(12.)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        for k in &keys {
                            this.agent.off_ctx.remove(k);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        out
    }

    fn render_slash_popup(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (list, sel) = self.agent.slash.as_ref()?;
        let name = agent_name();
        let motion = !cx.reduce_motion();
        let view_id = window.current_view();
        let liq = crate::ui::liquid::keyed_state("ag-slash-liq", window, cx);
        let row_cross = 260.0f32;
        let mut rows_box = v_flex().w_full();
        if list.is_empty() {
            rows_box = rows_box.child(
                div()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(tr("No command matches")),
            );
        }
        for (row, cmd) in list.iter().enumerate() {
            let probe = crate::ui::liquid::keyed_item_probe(liq.clone(), row, view_id);
            let liq_h = liq.clone();
            rows_box = rows_box.child(
                h_flex()
                    .id(("ag-slash", row))
                    .relative()
                    .mx_1()
                    .px_2()
                    .h(theme::u(24.))
                    .gap_2()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when(!motion && row == *sel, |d| d.bg(c(theme::SELECT)))
                    .when(!motion, |d| d.hover(|s| s.bg(c(theme::BG_HOVER))))
                    .on_hover(move |entered: &bool, _, cx| {
                        if *entered && motion {
                            crate::ui::liquid::keyed_hover_enter(
                                &liq_h, row, true, row_cross, 140, view_id, cx,
                            );
                        }
                    })
                    .child(probe)
                    .child(
                        div()
                            .flex_shrink_0()
                            .max_w(relative(0.6))
                            .truncate()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(theme::FG_STRONG))
                            .child(format!("/{}", cmd.name)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(c(theme::FG_DIM))
                            .child(cmd.desc.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .px_1()
                            .rounded(px(3.))
                            .text_xs()
                            .text_color(c(theme::FG_DIM))
                            .bg(c(theme::BG_ELEVATED))
                            .child(if cmd.builtin {
                                "FluxCode".to_string()
                            } else {
                                name.to_string()
                            }),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if let Some(s) = this.agent.slash.as_mut() {
                            s.1 = row;
                        }
                        this.agent_slash_accept(w, cx);
                    })),
            );
        }
        let active_ix = (!list.is_empty()).then_some((*sel).min(list.len().saturating_sub(1)));
        let (frame, _) = crate::ui::liquid::keyed_sync_and_sample(
            &liq,
            true,
            list.len(),
            active_ix,
            row_cross,
            150,
            motion,
        );
        let layer = frame.map(|fr| {
            crate::ui::liquid::render_coalesced_layer(
                "ag-slash-liq-l",
                true,
                crate::ui::liquid::agent_liquid_style(row_cross, 5.0),
                fr,
            )
        });
        let rows_inner = v_flex()
            .id("ag-slash-rows")
            .relative()
            .w_full()
            .on_hover({
                let h = liq.clone();
                move |entered: &bool, _, cx| {
                    if !*entered && motion {
                        crate::ui::liquid::keyed_hover_leave(&h, view_id, cx);
                    }
                }
            })
            .child(crate::ui::liquid::keyed_origin_probe(liq, view_id))
            .children(layer)
            .child(rows_box);
        let mut v = v_flex()
            .relative()
            .mx_3()
            .mb_1()
            .py_1()
            .glass_pop()
            .child(crate::ui::liquid::fresnel_top_sheen())
            .child(rows_inner);
        let more = if self.agent.commands.is_empty()
            && !matches!(self.agent.status, Status::Ready | Status::Busy)
        {
            format!(
                " · {}",
                crate::trf!("{name}'s own commands appear once it is on"; name => name)
            )
        } else {
            String::new()
        };
        v = v.child(
            div()
                .px_3()
                .pt_1()
                .text_xs()
                .text_color(c(theme::FG_DIM))
                .child(format!(
                    "{}{more}",
                    tr("↑↓ choose · Tab fills · Enter runs · Esc closes")
                )),
        );
        Some(if !motion {
            v.into_any_element()
        } else {
            v.with_animation(
                "ag-slash-glass-in",
                Animation::new(std::time::Duration::from_millis(145)),
                |el, t| {
                    let pose = crate::ui::liquid::spring_glass_pose(t, 11.0, 5.0);
                    el.opacity(pose.opacity).mt(px(pose.offset_px))
                },
            )
            .into_any_element()
        })
    }

    fn render_mention_popup(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (_, hits, sel) = self.agent.mention.as_ref()?;
        let motion = !cx.reduce_motion();
        let view_id = window.current_view();
        let liq = crate::ui::liquid::keyed_state("ag-mention-liq", window, cx);
        let row_cross = 260.0f32;
        let mut rows_box = v_flex().w_full();
        if hits.is_empty() {
            rows_box = rows_box.child(
                div()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(tr("No file matches")),
            );
        }
        for (row, &ix) in hits.iter().enumerate() {
            let (icon_el, name, dir): (AnyElement, String, String) = if ix == usize::MAX {
                (
                    Icon::new(gpui_kit::assets::IconName::HardDrive)
                        .size(theme::u(13.))
                        .text_color(c(theme::ACCENT_TEXT))
                        .into_any_element(),
                    "wiztree".to_string(),
                    tr("Disk usage summary").to_string(),
                )
            } else {
                let rel = self.rel_path(&self.all_files[ix]);
                let (dir, name) = match rel.rfind(['\\', '/']) {
                    Some(i) => (rel[..i].to_string(), rel[i + 1..].to_string()),
                    None => (String::new(), rel.clone()),
                };
                let icon_el = crate::files::file_icon_el(&name, theme::u(13.));
                (icon_el, name, dir)
            };
            let probe = crate::ui::liquid::keyed_item_probe(liq.clone(), row, view_id);
            let liq_h = liq.clone();
            rows_box = rows_box.child(
                h_flex()
                    .id(("ag-mention", row))
                    .relative()
                    .mx_1()
                    .px_2()
                    .h(theme::u(22.))
                    .gap_2()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when(!motion && row == *sel, |d| d.bg(c(theme::SELECT)))
                    .when(!motion, |d| d.hover(|s| s.bg(c(theme::BG_HOVER))))
                    .on_hover(move |entered: &bool, _, cx| {
                        if *entered && motion {
                            crate::ui::liquid::keyed_hover_enter(
                                &liq_h, row, true, row_cross, 140, view_id, cx,
                            );
                        }
                    })
                    .child(probe)
                    .child(icon_el)
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(c(theme::FG_STRONG))
                            .child(name),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(c(theme::FG_DIM))
                            .child(dir),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if let Some(m) = this.agent.mention.as_mut() {
                            m.2 = row;
                        }
                        this.agent_mention_accept(w, cx);
                    })),
            );
        }
        let active_ix = (!hits.is_empty()).then_some((*sel).min(hits.len().saturating_sub(1)));
        let (frame, _) = crate::ui::liquid::keyed_sync_and_sample(
            &liq,
            true,
            hits.len(),
            active_ix,
            row_cross,
            150,
            motion,
        );
        let layer = frame.map(|fr| {
            crate::ui::liquid::render_coalesced_layer(
                "ag-mention-liq-l",
                true,
                crate::ui::liquid::agent_liquid_style(row_cross, 5.0),
                fr,
            )
        });
        let rows_inner = v_flex()
            .id("ag-mention-rows")
            .relative()
            .w_full()
            .on_hover({
                let h = liq.clone();
                move |entered: &bool, _, cx| {
                    if !*entered && motion {
                        crate::ui::liquid::keyed_hover_leave(&h, view_id, cx);
                    }
                }
            })
            .child(crate::ui::liquid::keyed_origin_probe(liq, view_id))
            .children(layer)
            .child(rows_box);
        let list = v_flex()
            .relative()
            .mx_3()
            .mb_1()
            .py_1()
            .glass_pop()
            .child(crate::ui::liquid::fresnel_top_sheen())
            .child(rows_inner)
            .child(
                div()
                    .px_3()
                    .pt_1()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(tr("↑↓ choose · Tab or Enter adds · Esc closes")),
            );
        Some(if !motion {
            list.into_any_element()
        } else {
            list.with_animation(
                "ag-mention-glass-in",
                Animation::new(std::time::Duration::from_millis(145)),
                |el, t| {
                    let pose = crate::ui::liquid::spring_glass_pose(t, 11.0, 5.0);
                    el.opacity(pose.opacity).mt(px(pose.offset_px))
                },
            )
            .into_any_element()
        })
    }

    pub(crate) fn render_agent(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let body = self.render_agent_body(window, cx);
        let geom = self.agent.geom.clone();
        let id = cx.entity_id();
        let probe = canvas(
            move |b, _, cx| {
                let y = f32::from(b.origin.y);
                let (top, box_top) = geom.get();
                if (top - y).abs() > 0.5 {
                    geom.set((y, box_top));
                    cx.defer(move |cx| cx.notify(id));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size(px(0.));
        div()
            .relative()
            .size_full()
            .child(body)
            .child(probe)
            .children(self.render_agent_menu(true, window, cx).map(|m| {
                div()
                    .absolute()
                    .top_1()
                    .left_2()
                    .right_2()
                    .child(deferred(m))
            }))
            .children(self.render_usage_modal(cx))
            .children(self.render_saver_panel(cx).map(|p| {
                div()
                    .absolute()
                    .right_3()
                    .bottom(theme::u(118.))
                    .child(deferred(p))
            }))
            .into_any_element()
    }

    fn render_agent_body(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let a = &self.agent;
        let on = matches!(a.status, Status::Starting | Status::Ready | Status::Busy);
        let header = self
            .render_agent_profile_strip(window, cx)
            .unwrap_or_else(|| div().into_any_element());
        if a.show_history {
            return v_flex()
                .size_full()
                .child(self.render_history(window, cx))
                .into_any_element();
        }
        if let Some(id) = &a.uninstall {
            return self.render_uninstall(id, cx);
        }

        self.agent_sync_list();
        let auth_card = self.render_agent_auth_card(cx);
        let error = if auth_card.is_some() {
            None
        } else {
            match &a.status {
                Status::Error(e) => Some(
                    div()
                        .mx_3()
                        .mb_2()
                        .p_2()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(c(theme::DANGER))
                        .bg(c(theme::BG_ELEVATED))
                        .text_xs()
                        .text_color(c(theme::DANGER))
                        .child(e.clone()),
                ),
                _ => None,
            }
        };
        let waiting_row = if a.permission.is_none() && a.ask.is_none() {
            match &a.status {
                Status::Starting if a.loading_id.is_some() => Some((
                    theme::FG_MUTED,
                    crate::i18n::tr("Opening the session…").to_string(),
                )),
                Status::Starting => Some((
                    theme::FG_MUTED,
                    crate::trf!("{name} is starting…"; name => agent_name()),
                )),
                Status::Busy => Some((theme::BLUE, tr("Working on your request…").to_string())),
                _ => None,
            }
            .map(|(wdot, wlabel)| {
                h_flex()
                    .id("ag-waiting")
                    .flex_none()
                    .px_3()
                    .py_1p5()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(div().flex_none().size(px(6.)).rounded_full().bg(c(wdot)))
                    .child(div().min_w_0().truncate().child(wlabel))
            })
        } else {
            None
        };
        let centered_empty = self.agent_full
            && a.items.is_empty()
            && matches!(a.status, Status::Off | Status::Ready)
            && auth_card.is_none()
            && a.installing.is_none()
            && a.install_err.is_none()
            && crate::acp::locate(&a.agent).is_some();
        let log: AnyElement = if a.items.is_empty() {
            v_flex()
                .id("ag-log")
                .w_full()
                .when(!centered_empty, |v| v.h_full().overflow_y_scroll())
                .px_3()
                .pb_3()
                .children(
                    centered_empty.then(|| {
                        let workspace = self
                            .root
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .map(|s| s.to_string_lossy());
                        div()
                            .pt_2()
                            .pb_3()
                            .text_size(theme::u(22.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_center()
                            .text_color(c(theme::FG_STRONG))
                            .child(match workspace {
                                Some(workspace) => crate::trf!("What should we build in {workspace}?"; workspace => workspace),
                                None => tr("New chat").to_string(),
                            })
                    }),
                )
                .children(
                    (!centered_empty && error.is_none() && auth_card.is_none())
                        .then(|| self.render_agent_welcome(on, cx)),
                )
                .children(auth_card)
                .children(error)
                .children(waiting_row)
                .into_any_element()
        } else {
            v_flex()
                .size_full()
                .children(auth_card)
                .children(error)
                .child(
                    list(
                        a.list.clone(),
                        cx.processor(|this, ix: usize, window, cx| {
                            let start = this.agent.view_start.get();
                            match (start > 0, ix) {
                                (true, 0) => this.render_agent_pager(start, cx),
                                (pager, _) => {
                                    this.render_agent_item(start + ix - pager as usize, window, cx)
                                }
                            }
                        }),
                    )
                    .flex_1()
                    .min_h_0(),
                )
                .children(waiting_row)
                .into_any_element()
        };
        let permission = a.permission.as_ref().map(|p| self.render_permission(p, cx));

        let folded = a.changes_folded;
        let show_inline_changes = !a.changes.is_empty()
            && !(self.agent_full
                && self
                    .full_panels_visible(f32::from(window.viewport_size().width))
                    .1);
        let changes = show_inline_changes.then(|| {
            let (add, del) = a
                .changes
                .iter()
                .fold((0, 0), |t, ch| (t.0 + ch.added, t.1 + ch.removed));
            let files = if a.changes.len() == 1 {
                crate::i18n::tr("1 file").to_string()
            } else {
                crate::trf!("{n} files"; n => a.changes.len())
            };
            let counts = |added: usize, removed: usize| {
                h_flex()
                    .flex_none()
                    .gap_1()
                    .font_family("Cascadia Code")
                    .child(div().text_color(c(theme::GREEN)).child(format!("+{added}")))
                    .child(
                        div()
                            .text_color(c(theme::DANGER))
                            .child(format!("-{removed}")),
                    )
            };
            let rows = a.changes.iter().enumerate().map(|(i, ch)| {
                let path = ch.path.clone();
                let name = ch
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let rel = self.rel_display(&ch.path.to_string_lossy());
                let dir = rel
                    .rsplit_once(['\\', '/'])
                    .map(|(d, _)| d.to_string())
                    .unwrap_or_default();
                let icon_el = crate::files::file_icon_el(&name, theme::u(13.));
                h_flex()
                    .id(("ag-ch", i))
                    .px_2()
                    .h(theme::u(26.))
                    .gap_2()
                    .hover(|s| s.bg(c(theme::BG_HOVER)))
                    .child(
                        h_flex()
                            .id(("ag-ch-open", i))
                            .flex_1()
                            .min_w_0()
                            .gap_1p5()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.agent.user_nav = Some(std::time::Instant::now());
                                this.agent_show_diff(i, w, cx)
                            }))
                            .child(icon_el)
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(c(theme::FG))
                                    .child(name),
                            )
                            .when(ch.before.is_none(), |h| {
                                h.child(
                                    div()
                                        .flex_none()
                                        .text_color(c(theme::GREEN))
                                        .child(crate::i18n::tr("new")),
                                )
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(c(theme::FG_DIM))
                                    .child(dir),
                            ),
                    )
                    .child(if ch.counted {
                        counts(ch.added, ch.removed).into_any_element()
                    } else {
                        div()
                            .flex_none()
                            .text_color(c(theme::FG_DIM))
                            .child("…")
                            .into_any_element()
                    })
                    .child(
                        div()
                            .id(("ag-ch-diff", i))
                            .flex_none()
                            .size(theme::u(22.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .cursor_pointer()
                            .text_color(c(theme::FG_DIM))
                            .hover(|s| s.bg(c(theme::BG_ELEVATED)).text_color(c(theme::FG_STRONG)))
                            .tooltip(|w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr(
                                    "Open the file",
                                ))
                                .build(w, cx)
                            })
                            .on_click(cx.listener(move |this, _, w, cx| {
                                this.jump_to_file_smooth(path.clone(), None, w, cx)
                            }))
                            .child(Icon::new(IconName::FileText).size(theme::u(13.))),
                    )
                    .child(
                        div()
                            .id(("ag-ch-undo", i))
                            .flex_none()
                            .size(theme::u(22.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .cursor_pointer()
                            .text_color(c(theme::FG_DIM))
                            .hover(|s| s.bg(c(theme::BG_ELEVATED)).text_color(c(theme::FG_STRONG)))
                            .tooltip(|w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr(
                                    "Undo this file",
                                ))
                                .build(w, cx)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| this.agent_undo(i, cx)))
                            .child(
                                Icon::new(gpui_kit::assets::IconName::Undo2).size(theme::u(13.)),
                            ),
                    )
            });
            v_flex()
                .mx_3()
                .mb_2()
                .rounded(px(4.))
                .border_1()
                .border_color(c(theme::BORDER))
                .bg(c(theme::BG_ELEVATED))
                .text_xs()
                .overflow_hidden()
                .child(
                    h_flex()
                        .px_2()
                        .h(theme::u(30.))
                        .gap_2()
                        .when(!folded, |h| h.border_b_1())
                        .border_color(c(theme::BORDER))
                        .child(
                            h_flex()
                                .id("ag-ch-fold")
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .gap_2()
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.agent.changes_folded = !this.agent.changes_folded;
                                    cx.notify();
                                }))
                                .child(
                                    Icon::new(if folded {
                                        IconName::ChevronRight
                                    } else {
                                        IconName::ChevronDown
                                    })
                                    .flex_none()
                                    .size(theme::u(12.))
                                    .text_color(c(theme::FG_DIM)),
                                )
                                .child(
                                    Icon::new(gpui_kit::assets::IconName::FileDiff)
                                        .flex_none()
                                        .size(theme::u(13.))
                                        .text_color(c(theme::FG_MUTED)),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(theme::FG_STRONG))
                                        .child(crate::i18n::tr("Changes")),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_color(c(theme::FG_DIM))
                                        .child(files),
                                )
                                .child(counts(add, del))
                                .child(div().flex_1()),
                        )
                        .child(
                            change_btn(
                                "ag-undo-all",
                                gpui_kit::assets::IconName::Undo2,
                                crate::i18n::tr("Undo all"),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                for i in (0..this.agent.changes.len()).rev() {
                                    this.agent_undo(i, cx);
                                }
                            })),
                        )
                        .child(
                            change_btn("ag-keep-all", IconName::Check, tr("Keep all")).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.agent.changes.clear();
                                    cx.notify();
                                }),
                            ),
                        ),
                )
                .when(!folded, |v| {
                    v.child(
                        v_flex()
                            .id("ag-changes")
                            .max_h(theme::u(156.))
                            .overflow_y_scroll()
                            .py_0p5()
                            .children(rows),
                    )
                })
        });

        v_flex()
            .id("agent-panel")
            .size_full()
            .when(centered_empty, |v| v.justify_center())
            .drag_over::<ExternalPaths>(|s, _, _, _| s.bg(c(theme::BG_HOVER)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                cx.stop_propagation();
                this.agent_attach(paths.paths().to_vec(), cx);
            }))
            .child(
                div()
                    .when(centered_empty, |d| d.absolute().top_0().left_0().right_0())
                    .child(header),
            )
            .children(self.render_chat_find(cx))
            .child(
                div()
                    .when(!centered_empty, |v| v.flex_1())
                    .min_h_0()
                    .relative()
                    .child(log),
            )
            .children(self.render_agent_ask(cx))
            .when_some(permission, |v, p| v.child(p))
            .children(changes)
            .children(self.render_queue(cx))
            .children(self.render_slash_popup(window, cx))
            .children(self.render_edit_strip(cx))
            .children(self.render_mention_popup(window, cx))
            .children(self.render_limit_banner(cx))
            .children(self.render_install_strip(window))
            .child(self.render_composer(window, cx))
            .into_any_element()
    }

    fn render_agent_auth_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let a = &self.agent;
        if a.auth_required.is_none() && !a.auth_picker_open {
            return None;
        }
        let id = agent_id();
        let name = agent_name();
        let fam = worktree::family(&id);
        let identity = self.agent_active_identity();
        let profile_label = identity
            .as_ref()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| tr("Default").to_string());
        let is_secondary = self.agent_account().is_some();
        let needs_logout = a.auth_required.is_none() && identity.as_ref().is_some_and(|p| p.synced);
        let has_saved_key = fam.is_some_and(|f| {
            let dir = self
                .agent_account()
                .map(|acc| acc.dir)
                .unwrap_or_else(|| worktree::default_profile_dir(f));
            worktree::load_profile_api_key(&dir).is_some()
        });

        let methods: Vec<AuthMethod> = if fam == Some("opencode") {
            let mut list = vec![AuthMethod {
                id: "opencode-api-key".into(),
                name: tr("OpenCode API key").into(),
                description: "OPENCODE_API_KEY".into(),
            }];
            if a.auth_methods.iter().any(|m| m.id == "opencode-login") {
                list.push(AuthMethod {
                    id: "opencode-login".into(),
                    name: tr("OpenCode CLI login").into(),
                    description: "opencode auth login".into(),
                });
            }
            list
        } else if !a.auth_methods.is_empty() {
            a.auth_methods.clone()
        } else if fam == Some("antigravity") {
            vec![
                AuthMethod {
                    id: "oauth-personal".into(),
                    name: tr("Log in with Google").into(),
                    description: String::new(),
                },
                AuthMethod {
                    id: "oauth-business".into(),
                    name: tr("Log in with Gemini Enterprise").into(),
                    description: String::new(),
                },
                AuthMethod {
                    id: "gemini-api-key".into(),
                    name: tr("Gemini API key").into(),
                    description: "GEMINI_API_KEY".into(),
                },
                AuthMethod {
                    id: "agent-platform".into(),
                    name: tr("Gemini Enterprise Agent Platform").into(),
                    description: "ADC".into(),
                },
            ]
        } else {
            vec![AuthMethod {
                id: "default".into(),
                name: tr("Sign in").into(),
                description: String::new(),
            }]
        };

        let sub_text = match identity
            .as_ref()
            .and_then(|p| p.email.clone().or_else(|| p.key_mask.clone()))
        {
            Some(detail) => format!("{profile_label} · {detail}"),
            None => profile_label,
        };
        let title_text = if fam == Some("opencode") {
            tr("OpenCode API key").to_string()
        } else {
            crate::trf!("Sign in to {name}"; name => name)
        };

        let mut card = v_flex()
            .id("ag-auth-card")
            .relative()
            .mx_3()
            .mb_2()
            .p_2p5()
            .gap_1p5()
            .glass_pop()
            .overflow_hidden()
            .child(crate::ui::liquid::fresnel_top_sheen())
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(c(theme::FG_STRONG))
                                    .truncate()
                                    .child(title_text),
                            )
                            .child(
                                div()
                                    .text_size(theme::u(11.))
                                    .text_color(c(theme::FG_DIM))
                                    .truncate()
                                    .child(sub_text),
                            ),
                    )
                    .when(a.auth_picker_open && a.auth_required.is_none(), |h| {
                        h.child(
                            Button::new("ag-auth-close")
                                .icon(IconName::Close)
                                .xsmall()
                                .ghost()
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.agent_close_auth_picker(cx)),
                                ),
                        )
                    }),
            );

        if let Some(msg) = &a.auth_required {
            card = card.child(
                div()
                    .px_2()
                    .py_1()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(c(theme::WARN).opacity(0.42))
                    .bg(c(theme::WARN).opacity(0.10))
                    .text_xs()
                    .text_color(c(theme::FG_STRONG))
                    .child(msg.clone()),
            );
        }

        if a.auth_busy {
            card = card.child(
                h_flex()
                    .px_2()
                    .py_1p5()
                    .gap_2()
                    .items_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(c(theme::ACCENT).opacity(0.35))
                    .bg(c(theme::ACCENT).opacity(0.08))
                    .child(
                        gpui_kit::component::spinner::Spinner::new()
                            .icon(gpui_kit::assets::IconName::LoaderCircle)
                            .xsmall()
                            .color(c(theme::ACCENT_TEXT)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(c(theme::FG_STRONG))
                            .child(tr("Signing in…")),
                    ),
            );
        } else if fam != Some("opencode") || !a.auth_api_key_mode || methods.len() > 1 {
            let mut opts = v_flex().gap_1();
            for (ix, m) in methods.into_iter().enumerate() {
                let mid = m.id.clone();
                let click_mid = mid.clone();
                let is_oauth = mid.starts_with("oauth-");
                let is_key = matches!(mid.as_str(), "gemini-api-key" | "opencode-api-key");
                let logout_first = needs_logout && is_oauth;
                let selected_key = is_key && a.auth_api_key_mode;
                let primary = selected_key || (ix == 0 && !a.auth_api_key_mode);
                opts = opts.child(
                    h_flex()
                        .id(("ag-auth-m", ix))
                        .px_2()
                        .py_1()
                        .gap_2()
                        .items_center()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(if primary {
                            c(theme::ACCENT).opacity(0.45)
                        } else {
                            c(theme::BORDER)
                        })
                        .bg(if primary {
                            c(theme::ACCENT).opacity(0.10)
                        } else {
                            c(theme::BG_ELEVATED).opacity(0.55)
                        })
                        .cursor_pointer()
                        .hover(|s| {
                            s.bg(c(theme::BG_HOVER))
                                .border_color(c(theme::ACCENT).opacity(0.60))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.agent_start_auth_method(click_mid.clone(), logout_first, cx);
                        }))
                        .child(
                            Icon::new(if is_key {
                                gpui_kit::assets::IconName::KeyRound
                            } else if is_oauth {
                                gpui_kit::assets::IconName::Globe
                            } else {
                                gpui_kit::assets::IconName::ShieldCheck
                            })
                            .size(theme::u(13.))
                            .flex_none()
                            .text_color(c(if primary {
                                theme::ACCENT_TEXT
                            } else {
                                theme::FG_MUTED
                            })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c(theme::FG_STRONG))
                                .child(m.name),
                        )
                        .when(!m.description.is_empty(), |h| {
                            h.child(
                                div()
                                    .flex_none()
                                    .text_size(theme::u(10.5))
                                    .text_color(c(theme::FG_DIM))
                                    .child(m.description),
                            )
                        }),
                );
            }
            card = card.child(opts);
        }

        if a.auth_api_key_mode {
            card = card.child(
                h_flex()
                    .pt_0p5()
                    .gap_1p5()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(crate::ui::McInput::new(&a.auth_key_input).small()),
                    )
                    .child(
                        Button::new("ag-auth-key-save")
                            .label(tr("Save key"))
                            .small()
                            .primary()
                            .on_click(
                                cx.listener(|this, _, w, cx| this.agent_submit_api_key(w, cx)),
                            ),
                    )
                    .when(has_saved_key, |h| {
                        h.child(
                            Button::new("ag-auth-key-clear")
                                .label(tr("Remove"))
                                .small()
                                .ghost()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.agent_clear_api_key(cx);
                                })),
                        )
                    }),
            );
        }

        if is_secondary {
            card = card.child(
                h_flex().pt_0p5().justify_end().child(
                    Button::new("ag-auth-def")
                        .label(tr("Use default account"))
                        .xsmall()
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| this.agent_use_account(None, cx))),
                ),
            );
        }

        Some(if cx.reduce_motion() {
            card.into_any_element()
        } else {
            card.with_animation(
                "ag-auth-glass-in",
                Animation::new(std::time::Duration::from_millis(170)),
                |el, t| {
                    let pose = crate::ui::liquid::spring_glass_pose(t, 10.5, 7.0);
                    el.opacity(pose.opacity).mt(px(pose.offset_px))
                },
            )
            .into_any_element()
        })
    }

    fn render_install_strip(&self, window: &mut Window) -> Option<AnyElement> {
        if self.agent.items.is_empty() {
            return None;
        }
        let (id, tracker, _) = self.agent.installing.as_ref()?;
        let snap = tracker.get();
        window.request_animation_frame();
        let frac = snap.fraction().filter(|_| {
            matches!(
                snap.phase,
                crate::acp::Phase::Download | crate::acp::Phase::Unpack
            )
        });
        let bar = div()
            .relative()
            .w_full()
            .h(px(3.))
            .rounded(px(2.))
            .bg(c(theme::BG_HOVER))
            .overflow_hidden()
            .child(match frac {
                Some(f) => div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .rounded(px(2.))
                    .bg(c(theme::ACCENT))
                    .w(relative(f))
                    .into_any_element(),
                None => div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(relative(0.3))
                    .rounded(px(2.))
                    .bg(c(theme::ACCENT))
                    .with_animation(
                        "ag-inst-slide",
                        Animation::new(std::time::Duration::from_millis(1300)).repeat(),
                        |d, t| d.left(relative(-0.3 + 1.3 * t)),
                    )
                    .into_any_element(),
            });
        Some(
            v_flex()
                .mx_3()
                .mb_2()
                .px_3()
                .py_2()
                .gap_1p5()
                .glass()
                .child(
                    h_flex()
                        .gap_2()
                        .text_sm()
                        .child(div().flex_none().size(theme::u(16.)).flex().items_center().justify_center().child(agent_glyph(id, 14.)))
                        .child(div().flex_none().font_weight(FontWeight::MEDIUM).text_color(c(theme::FG_STRONG)).child(crate::trf!("Installing {name}"; name => crate::acp::display_name(id))))
                        .child(div().flex_1().min_w_0().truncate().text_xs().text_color(c(theme::FG_DIM)).child(crate::flux_anim::detail(&snap))),
                )
                .child(bar)
                .into_any_element(),
        )
    }

    fn render_agent_item(
        &mut self,
        i: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let a = &self.agent;
        let Some(item) = a.items.get(i) else {
            return div().into_any_element();
        };
        let speaker = |who: &str, icon: Icon| {
            h_flex()
                .pt_1()
                .gap_1p5()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(theme::FG_MUTED))
                .child(icon.size(theme::u(13.)))
                .child(who.to_string())
        };
        let busy = a.status == Status::Busy;
        let run_of = |k: usize| self.agent_run_of(k);
        let joined_up = |k: usize| {
            is_step(k.checked_sub(1).and_then(|j| a.items.get(j)))
                || run_of(k).is_some_and(|r| r.0 == k)
        };
        let last_item = i + 1 == a.items.len();
        let mut col = v_flex()
            .w_full()
            .min_w_0()
            .px_3()
            .pt_2()
            .when(
                a.find.as_ref().and_then(find::Find::selected) == Some(i),
                |v| v.bg(c(theme::ACCENT).opacity(0.12)),
            )
            .when(last_item, |v| v.pb_3());
        let top = a.view_start.get();
        let mut is_group_head = false;
        if let Some((first, last)) = run_of(i) {
            let head = first.max(top);
            let open = a.open_groups.contains(&first);
            let live_tail = busy && last + 1 == a.items.len();
            if i == head {
                is_group_head = true;
                let members = &a.items[first..=last];
                let thoughts = members
                    .iter()
                    .filter(|m| matches!(m, Item::Thought(_)))
                    .count();
                let tools = members.len() - thoughts;
                let total: std::time::Duration = (first..=last)
                    .filter_map(|k| {
                        let key = match &a.items[k] {
                            Item::Tool { id, .. } => id.clone(),
                            _ => format!("think-{k}"),
                        };
                        a.times.get(&key).and_then(|t| t.1)
                    })
                    .sum();
                col = col.child(self.render_step_group(
                    activity::Group {
                        first,
                        last,
                        thoughts,
                        tools,
                        running: live_tail,
                        open,
                        total: (!total.is_zero()).then_some(total),
                        joined_down: open || live_tail,
                    },
                    cx,
                ));
            }
            if !open && !(live_tail && i == last) {
                return if i == head {
                    col.into_any_element()
                } else {
                    div().into_any_element()
                };
            }
        }
        let pull_up = joined_up(i) && !is_group_head;
        let render_md = |id: SharedString, body: String| {
            let linked = crate::smart_link::autolink_markdown(&body);
            markdown::view(id, linked, self.root.clone(), cx.entity().downgrade(), a.table_sorts.clone())
                .text_sm()
                .style(chat_text_style())
                .on_link_click(move |url, _, _window, cx| {
                    let u = url.as_ref();
                    if !crate::smart_link::open_in_browser(u, cx) {
                        if let Some(p) = u
                            .strip_prefix("file:///")
                            .or_else(|| u.strip_prefix("file://"))
                        {
                            cx.open_with_system(std::path::Path::new(p));
                        } else {
                            cx.open_url(u);
                        }
                    }
                })
                .code_block_actions(|block, _, _| {
                    let (copy, insert) = (block.code().to_string(), block.code().to_string());
                    h_flex()
                        .gap_px()
                        .p_px()
                        .rounded(px(4.))
                        .bg(c(theme::BG_ELEVATED))
                        .border_1()
                        .border_color(c(theme::BORDER))
                        .child(
                            Button::new("cb-copy")
                                .icon(IconName::Copy)
                                .ghost()
                                .xsmall()
                                .tooltip(tr("Copy"))
                                .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))),
                        )
                        .child(
                            Button::new("cb-insert")
                                .icon(Icon::new(gpui_kit::assets::IconName::TextCursorInput))
                                .ghost()
                                .xsmall()
                                .tooltip(tr("Insert at the cursor in the open file (replaces the selection)"))
                                .on_click(move |_, w, cx| {
                                    if let Ok(mut p) = PENDING_INSERT.lock() {
                                        *p = Some(insert.clone());
                                    }
                                    w.dispatch_action(Box::new(crate::workbench::AgentInsertCode), cx);
                                }),
                        )
                })
                .into_any_element()
        };
        col.child(match item {
            Item::User(t) => {
                let group = SharedString::from(format!("ag-user-{i}"));
                let editing = a.editing == Some(i);
                let has_links = crate::smart_link::has_detectable_link(t);
                let user_links = if has_links {
                    crate::smart_link::extract_unique_urls(t, false)
                } else {
                    Vec::new()
                };
                let has_markdown = t.contains(['`', '*', '|'])
                    || t.lines().any(|line| {
                        ["# ", "## ", "~~~", "- ", "> "]
                            .iter()
                            .any(|&prefix| line.starts_with(prefix))
                    });
                let body: AnyElement = if has_markdown {
                    let linked = crate::smart_link::autolink_markdown(t);
                    markdown::view(
                        SharedString::from(format!("ag-user-md-{}-{i}", a.key)),
                        linked,
                        self.root.clone(),
                        cx.entity().downgrade(),
                        a.table_sorts.clone(),
                    )
                    .text_sm()
                    .style(chat_text_style())
                    .on_link_click(move |url, _, _window, cx| {
                        let u = url.as_ref();
                        if !crate::smart_link::open_in_browser(u, cx) {
                            cx.open_url(u);
                        }
                    })
                    .into_any_element()
                } else if has_links {
                    crate::smart_link::render_rich_text_with_links(
                        &format!("ag-ul-{i}"),
                        t,
                        &a.link_previews,
                    )
                } else {
                    div().child(t.clone()).into_any_element()
                };
                let strip = crate::smart_link::render_link_strip(
                    &format!("ag-u-pill-{i}"),
                    &user_links,
                    &a.link_previews,
                );
                let cards: Vec<AnyElement> = user_links
                    .into_iter()
                    .filter(|l| {
                        !a.link_previews.dismissed.contains(&l.url)
                            && crate::smart_link::has_rich_preview(
                                l,
                                a.link_previews.get(&l.url),
                            )
                    })
                    .take(2)
                    .enumerate()
                    .map(|(k, link)| {
                        let st = a.link_previews.get(&link.url);
                        crate::smart_link::render_preview_card(
                            SharedString::from(format!("ag-u-card-{i}-{k}")),
                            &link,
                            st,
                            None,
                        )
                    })
                    .collect();
                v_flex()
                    .items_end()
                    .gap_1()
                    .pt_1()
                    .child(speaker(crate::i18n::tr("You"), Icon::new(IconName::User)))
                    .child(
                        h_flex()
                            .group(group.clone())
                            .w_full()
                            .justify_end()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .id(("ag-edit", i))
                                    .flex_none()
                                    .size(theme::u(22.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(4.))
                                    .cursor_pointer()
                                    .text_color(c(theme::FG_DIM))
                                    .when(editing, |d| d.text_color(c(theme::ACCENT_TEXT)))
                                    .hover(|s| {
                                        s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG))
                                    })
                                    .tooltip(|w, cx| {
                                        gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr(
                                            "Edit this message",
                                        ))
                                        .build(w, cx)
                                    })
                                    .on_click(
                                        cx.listener(move |this, _, w, cx| {
                                            this.agent_edit(i, w, cx)
                                        }),
                                    )
                                    .child(
                                        Icon::new(gpui_kit::assets::IconName::Pencil)
                                            .size(theme::u(13.)),
                                    ),
                            )
                            .child(
                                div()
                                    .max_w(relative(0.88))
                                    .px_2p5()
                                    .py_1p5()
                                    .rounded(px(4.))
                                    .bg(c(theme::BG_ELEVATED))
                                    .border_1()
                                    .border_color(c(theme::BORDER_STRONG))
                                    .text_sm()
                                    .text_color(c(theme::FG_STRONG))
                                    .child(body),
                            ),
                    )
                    .when_some(strip, |v, s| {
                        v.child(div().w_full().max_w(relative(0.88)).child(s))
                    })
                    .when(!cards.is_empty(), |v| {
                        v.child(
                            v_flex()
                                .w_full()
                                .max_w(relative(0.88))
                                .gap_1()
                                .children(cards),
                        )
                    })
                    .into_any_element()
            }
            Item::Text(t) => {
                let cleaned = tidy::answer(t);
                let md_el = render_md(
                    SharedString::from(format!("ag-md-{}-{i}", a.key)),
                    cleaned.to_string(),
                );
                let extracted_links = if !(busy && last_item) {
                    crate::smart_link::extract_unique_urls(&cleaned, true)
                } else {
                    Vec::new()
                };
                let strip = crate::smart_link::render_link_strip(
                    &format!("ag-a-pill-{i}"),
                    &extracted_links,
                    &a.link_previews,
                );
                let cards: Vec<AnyElement> = extracted_links
                    .into_iter()
                    .filter(|l| {
                        !a.link_previews.dismissed.contains(&l.url)
                            && crate::smart_link::has_rich_preview(
                                l,
                                a.link_previews.get(&l.url),
                            )
                    })
                    .take(2)
                    .enumerate()
                    .map(|(k, link)| {
                        let st = a.link_previews.get(&link.url);
                        crate::smart_link::render_preview_card(
                            SharedString::from(format!("ag-a-card-{i}-{k}")),
                            &link,
                            st,
                            None,
                        )
                    })
                    .collect();
                if strip.is_none() && cards.is_empty() {
                    md_el
                } else {
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .gap_1()
                        .child(md_el)
                        .children(strip)
                        .children(cards)
                        .into_any_element()
                }
            }
            Item::Thought(t) => {
                let open = a.open_thoughts.contains(&i);
                let last = t
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .last()
                    .unwrap_or("")
                    .to_string();
                let step = activity::Step {
                    key: format!("think-{i}"),
                    kind: "think",
                    title: "",
                    status: if a.open_thought.as_deref() == Some(format!("think-{i}").as_str())
                        && a.status == Status::Busy
                    {
                        "in_progress"
                    } else {
                        "completed"
                    },
                    joined_up: joined_up(i),
                    pull_up,
                    joined_down: is_step(a.items.get(i + 1)),
                    live: a.status == Status::Busy,
                    note: (!open).then_some(last),
                    open,
                    detail: open.then(|| tidy::thought(t)),
                };
                let toggle: Box<dyn Fn(&mut Workbench, &mut Context<Workbench>)> =
                    Box::new(move |this, cx| {
                        if !this.agent.open_thoughts.remove(&i) {
                            this.agent.open_thoughts.insert(i);
                        }
                        this.agent.remeasure.borrow_mut().push(i..i + 1);
                        cx.notify();
                    });
                self.render_step(step, Some(toggle), cx)
            }
            Item::Branch(t) => h_flex()
                .py_1()
                .gap_2()
                .text_xs()
                .text_color(c(theme::FG_DIM))
                .child(div().flex_1().h(px(1.)).bg(c(theme::BORDER)))
                .child(
                    Icon::new(gpui_kit::assets::IconName::GitBranch)
                        .size(theme::u(12.))
                        .flex_none(),
                )
                .child(div().max_w(relative(0.75)).text_center().child(t.clone()))
                .child(div().flex_1().h(px(1.)).bg(c(theme::BORDER)))
                .into_any_element(),
            Item::Web(w) => self.render_web_item(i, w, cx),
            Item::Images { shots, hidden, .. } => self.render_shots(i, shots, *hidden, cx),
            Item::Tool {
                id,
                title,
                status,
                kind,
            } => self.render_step(
                activity::Step {
                    key: id.clone(),
                    kind,
                    title,
                    status,
                    joined_up: joined_up(i),
                    pull_up,
                    joined_down: is_step(a.items.get(i + 1)),
                    live: a.status == Status::Busy,
                    note: None,
                    open: false,
                    detail: None,
                },
                None,
                cx,
            ),
            Item::Plan(entries) => v_flex()
                .gap_1()
                .p_2()
                .rounded(px(4.))
                .border_1()
                .border_color(c(theme::BORDER))
                .text_xs()
                .children(entries.iter().map(|(t, st)| {
                    let (icon, col) = match st.as_str() {
                        "completed" => (IconName::CircleCheck, theme::GREEN),
                        "in_progress" => (IconName::LoaderCircle, theme::BLUE),
                        _ => (IconName::Dash, theme::FG_DIM),
                    };
                    h_flex()
                        .gap_1p5()
                        .child(Icon::new(icon).size(theme::u(12.)).text_color(c(col)))
                        .child(
                            div()
                                .text_color(c(if st == "completed" {
                                    theme::FG_DIM
                                } else {
                                    theme::FG
                                }))
                                .child(t.clone()),
                        )
                }))
                .into_any_element(),
            Item::Note(t, err) => h_flex()
                .items_start()
                .gap_1p5()
                .text_xs()
                .line_height(theme::u(18.))
                .text_color(c(if *err { theme::DANGER } else { theme::FG_DIM }))
                .child(line_icon(Icon::new(if *err {
                    IconName::CircleX
                } else {
                    IconName::Info
                })))
                .child(div().flex_1().min_w_0().child(t.clone()))
                .into_any_element(),
        })
        .into_any_element()
    }

    pub(crate) fn agent_attach(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        for p in paths {
            if p.exists() && !self.agent.attachments.contains(&p) {
                self.agent.attachments.push(p);
            }
        }
        cx.notify();
    }

    fn agent_pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach files".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let picked = paths.await.ok()?.ok()??;
            this.update(cx, |this, cx| this.agent_attach(picked, cx))
                .ok()
        })
        .detach();
    }

    fn agent_attachment_blocks(&self, files: &[PathBuf]) -> Vec<Value> {
        use base64::Engine;
        let mut out = Vec::new();
        for p in files {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            if p.is_dir() {
                let names: Vec<String> = std::fs::read_dir(p)
                    .map(|rd| {
                        rd.flatten()
                            .take(300)
                            .map(|e| e.file_name().to_string_lossy().into_owned())
                            .collect()
                    })
                    .unwrap_or_default();
                out.push(json!({ "type": "text", "text": format!("The user attached the folder {} ({}). It contains:\n{}", name, p.display(), names.join("\n")) }));
                continue;
            }
            let link = json!({ "type": "resource_link", "uri": crate::docs::file_uri(p), "name": name, "mimeType": crate::docs::mime(p) });
            match crate::docs::kind(p) {
                crate::docs::Kind::Image if self.agent.can_image && size <= 5 * 1024 * 1024 => {
                    if let Ok(bytes) = std::fs::read(p) {
                        out.push(json!({ "type": "image", "mimeType": crate::docs::mime(p), "data": base64::engine::general_purpose::STANDARD.encode(bytes) }));
                        continue;
                    }
                    out.push(link);
                }
                crate::docs::Kind::Text if size <= 400_000 => match std::fs::read(p).ok().and_then(|b| String::from_utf8(b).ok()) {
                    Some(text) => out.push(json!({ "type": "resource", "resource": { "uri": crate::docs::file_uri(p), "text": text, "mimeType": crate::docs::mime(p) } })),
                    None => out.push(link),
                },
                crate::docs::Kind::Office => {
                    match crate::docs::office_text(p) {
                        Ok(text) => out.push(json!({ "type": "text", "text": format!("Text of the attached file {name} (read by FluxCode; layout and images are not included):\n```\n{text}\n```") })),
                        Err(e) => out.push(json!({ "type": "text", "text": format!("FluxCode couldn't read the text of {name}: {e}.") })),
                    }
                    out.push(link);
                }
                _ => {
                    out.push(json!({ "type": "text", "text": format!("The user attached {name} ({}). It is at {}; open it with your tools if you need its content.", crate::docs::mime(p), p.display()) }));
                    out.push(link);
                }
            }
        }
        out
    }

    fn render_queue(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let a = &self.agent;
        if a.queue.is_empty() && a.pending_steer.is_none() {
            return None;
        }
        let name = agent_name();
        let busy = a.status == Status::Busy;
        let paused = a.queue_paused;
        let total = a.queue.len();
        let (dot_col, state_label): (theme::Tok, String) = if a.pending_steer.is_some() {
            (
                theme::ACCENT,
                tr("Interrupting for priority task…").to_string(),
            )
        } else if paused {
            (theme::WARN, tr("Paused").to_string())
        } else {
            match &a.status {
                Status::Busy => (
                    theme::BLUE,
                    crate::trf!("Runs next after {name} finishes"; name => name),
                ),
                Status::Starting => (
                    theme::FG_MUTED,
                    crate::trf!("Starts when {name} is ready"; name => name),
                ),
                Status::Error(_) if a.auth_required.is_some() => (
                    theme::WARN,
                    tr("Sign in above to run queued messages").to_string(),
                ),
                Status::Error(_) => (
                    theme::DANGER,
                    crate::trf!("{name} couldn't start"; name => name),
                ),
                _ if a.auth_required.is_some() => (
                    theme::WARN,
                    tr("Sign in above to run queued messages").to_string(),
                ),
                _ => (theme::FG_DIM, tr("Ready").to_string()),
            }
        };

        let q_btn = |id: ElementId, icon: Icon, tip: &'static str| {
            div()
                .id(id)
                .flex_none()
                .size(theme::u(20.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.))
                .cursor_pointer()
                .text_color(c(theme::FG_DIM))
                .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(w, cx))
                .child(icon.size(theme::u(12.)))
        };

        let mut panel = v_flex()
            .id("ag-queue-panel")
            .mx_3()
            .mb_1p5()
            .rounded(px(6.))
            .border_1()
            .border_color(if paused {
                c(theme::WARN).opacity(0.55)
            } else if theme::glass() {
                theme::glass_edge()
            } else {
                c(theme::BORDER_STRONG)
            })
            .bg(if theme::glass() {
                theme::glass_pop_fill()
            } else {
                c(theme::BG_ELEVATED).into()
            })
            .overflow_hidden()
            .child(
                h_flex()
                    .h(theme::u(26.))
                    .px_2()
                    .gap_2()
                    .items_center()
                    .bg(c(theme::BG_SIDE))
                    .border_b_1()
                    .border_color(c(theme::BORDER))
                    .text_xs()
                    .child(div().flex_none().size(px(6.)).rounded_full().bg(c(dot_col)))
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(theme::FG_STRONG))
                            .child(if total > 0 {
                                crate::trf!("Queue ({n})"; n => total)
                            } else {
                                tr("Priority").to_string()
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(c(theme::FG_DIM))
                            .child(state_label),
                    )
                    .when(total > 0 && (busy || paused), |h| {
                        h.child(
                            h_flex()
                                .id("ag-q-pause")
                                .flex_none()
                                .h(theme::u(18.))
                                .px_1p5()
                                .gap_1()
                                .items_center()
                                .rounded(px(3.))
                                .cursor_pointer()
                                .text_color(c(if paused {
                                    theme::ACCENT_TEXT
                                } else {
                                    theme::FG_MUTED
                                }))
                                .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
                                .tooltip(move |w, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(if paused {
                                        tr("Resume automatic queue")
                                    } else {
                                        tr("Pause automatic queue after the current turn")
                                    })
                                    .build(w, cx)
                                })
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.agent_queue_toggle_pause(cx)),
                                )
                                .child(if paused { tr("Resume") } else { tr("Pause") }),
                        )
                    })
                    .when(total > 1, |h| {
                        h.child(
                            div()
                                .id("ag-q-clear")
                                .flex_none()
                                .h(theme::u(18.))
                                .px_1p5()
                                .flex()
                                .items_center()
                                .rounded(px(3.))
                                .cursor_pointer()
                                .text_color(c(theme::FG_DIM))
                                .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::DANGER)))
                                .tooltip(|w, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(tr(
                                        "Clear all queued messages",
                                    ))
                                    .build(w, cx)
                                })
                                .on_click(cx.listener(|this, _, _, cx| this.agent_queue_clear(cx)))
                                .child(tr("Clear")),
                        )
                    }),
            );

        let mut rows = v_flex()
            .id("ag-queue-rows")
            .max_h(theme::u(152.))
            .overflow_y_scroll();
        if let Some(steer) = &a.pending_steer {
            let preview = steer
                .item
                .text
                .lines()
                .next()
                .unwrap_or("(attachments)")
                .to_string();
            rows = rows.child(
                h_flex()
                    .id("ag-q-steering")
                    .px_2()
                    .h(theme::u(26.))
                    .gap_2()
                    .items_center()
                    .bg(c(theme::ACCENT).opacity(0.08))
                    .text_xs()
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(theme::ACCENT_TEXT))
                            .child(tr("NOW")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(c(theme::FG_STRONG))
                            .child(preview),
                    ),
            );
        }
        for (i, q) in a.queue.iter().enumerate() {
            let preview = if q.text.trim().is_empty() {
                "(attachments)".to_string()
            } else {
                q.text
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let is_first = i == 0;
            let is_last = i + 1 == total;
            let show_divider = i > 0 || a.pending_steer.is_some();
            rows = rows.child(
                h_flex()
                    .id(("ag-queued", i))
                    .px_2()
                    .h(theme::u(28.))
                    .gap_1p5()
                    .items_center()
                    .when(show_divider, |h| h.border_t_1().border_color(c(theme::BORDER)))
                    .hover(|s| s.bg(c(theme::BG_HOVER).opacity(0.55)))
                    .text_xs()
                    .child(
                        div()
                            .flex_none()
                            .min_w(theme::u(18.))
                            .font_family("Cascadia Code")
                            .text_color(c(if is_first && !paused { theme::ACCENT_TEXT } else { theme::FG_DIM }))
                            .child(format!("#{}", i + 1)),
                    )
                    .child(div().flex_1().min_w_0().truncate().text_color(c(theme::FG)).child(preview))
                    .when(!q.files.is_empty(), |h| {
                        h.child(
                            div()
                                .flex_none()
                                .px_1()
                                .rounded(px(2.))
                                .bg(c(theme::BG_SIDE))
                                .border_1()
                                .border_color(c(theme::BORDER))
                                .text_color(c(theme::FG_DIM))
                                .child(format!("+{}", q.files.len())),
                        )
                    })
                    .child(
                        h_flex()
                            .id(("ag-steer", i))
                            .flex_none()
                            .h(theme::u(20.))
                            .px_1p5()
                            .gap_1()
                            .items_center()
                            .rounded(px(3.))
                            .border_1()
                            .border_color(c(theme::ACCENT).opacity(if is_first { 0.45 } else { 0.25 }))
                            .bg(c(theme::ACCENT).opacity(if is_first { 0.12 } else { 0.05 }))
                            .cursor_pointer()
                            .text_color(c(theme::ACCENT_TEXT))
                            .hover(|s| s.bg(c(theme::ACCENT).opacity(0.22)).border_color(c(theme::ACCENT)))
                            .tooltip(move |w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(if busy {
                                    tr("Force send now: pause current task, handle this first, then continue if unfinished")
                                } else {
                                    tr("Send this message now")
                                })
                                .build(w, cx)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| this.agent_force_send_queued(i, cx)))
                            .child(Icon::new(IconName::Play).size(theme::u(10.)))
                            .when(is_first, |h| h.child(tr("Now"))),
                    )
                    .when(!is_first, |h| {
                        h.child(
                            q_btn(("ag-q-up", i).into(), Icon::new(IconName::ChevronUp), tr("Move up"))
                                .on_click(cx.listener(move |this, _, _, cx| this.agent_queue_move(i, i - 1, cx))),
                        )
                    })
                    .when(!is_last, |h| {
                        h.child(
                            q_btn(("ag-q-dn", i).into(), Icon::new(IconName::ChevronDown), tr("Move down"))
                                .on_click(cx.listener(move |this, _, _, cx| this.agent_queue_move(i, i + 1, cx))),
                        )
                    })
                    .child(
                        q_btn(("ag-q-edit", i).into(), Icon::new(gpui_kit::assets::IconName::Pencil), tr("Edit in input"))
                            .on_click(cx.listener(move |this, _, w, cx| this.agent_queue_edit(i, w, cx))),
                    )
                    .child(
                        q_btn(("ag-unqueue", i).into(), Icon::new(IconName::Close), tr("Remove from the queue"))
                            .on_click(cx.listener(move |this, _, _, cx| this.agent_queue_remove(i, cx))),
                    ),
            );
        }
        panel = panel.child(rows);
        Some(panel.into_any_element())
    }

    fn render_composer(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let a = &self.agent;
        let view = self.agent_config_view();
        let busy = a.status == Status::Busy;
        let has_text = !a.input.read(cx).value().trim().is_empty() || !a.attachments.is_empty();
        let weak = cx.entity().downgrade();
        let attachments = a.attachments.iter().enumerate().map(|(i, p)| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let path = p.clone();
            let image = crate::files::is_image(p) && !name.to_lowercase().ends_with(".svg");
            let name_tip: SharedString =
                crate::trf!("{name} · click to open"; name => name.clone()).into();
            let preview = p.clone();
            let lead = if image {
                img(p.clone())
                    .flex_none()
                    .size(theme::u(16.))
                    .rounded(px(3.))
                    .object_fit(ObjectFit::Cover)
                    .into_any_element()
            } else {
                crate::files::file_icon_el(&name, theme::u(12.))
            };
            chip_shell(SharedString::from(format!("ag-att-{i}")), true)
                .child(
                    h_flex()
                        .id(SharedString::from(format!("ag-att-open-{i}")))
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .items_center()
                        .pl_1p5()
                        .gap_1()
                        .cursor_pointer()
                        .hover(|s| s.text_color(c(theme::FG_STRONG)))
                        .tooltip(move |w, cx| {
                            if image {
                                let (p, label) = (preview.clone(), name_tip.clone());
                                gpui_kit::component::tooltip::Tooltip::element(move |_, _| {
                                    v_flex()
                                        .gap_1()
                                        .child(
                                            img(p.clone())
                                                .max_w(px(260.))
                                                .max_h(px(200.))
                                                .rounded(px(4.))
                                                .object_fit(ObjectFit::Contain),
                                        )
                                        .child(div().text_xs().child(label.clone()))
                                })
                                .build(w, cx)
                            } else {
                                gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr(
                                    "Open the file",
                                ))
                                .build(w, cx)
                            }
                        })
                        .on_click(cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            if path.is_file() {
                                this.jump_to_file_smooth(path.clone(), None, w, cx);
                            }
                        }))
                        .child(lead)
                        .child(div().min_w_0().truncate().child(name)),
                )
                .child(chip_x(
                    SharedString::from(format!("ag-att-x-{i}")),
                    IconName::Close,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if i < this.agent.attachments.len() {
                            this.agent.attachments.remove(i);
                        }
                        cx.notify();
                    }),
                ))
                .into_any_element()
        });
        let mut chips: Vec<AnyElement> = attachments.collect();
        chips.extend(self.render_context_chips(cx));
        let input_text = a.input.read(cx).value().to_string();
        let composer_links: Vec<_> = crate::smart_link::extract_unique_urls(&input_text, false)
            .into_iter()
            .filter(|l| !a.link_previews.dismissed.contains(&l.url))
            .take(4)
            .collect();
        for (li, link) in composer_links.iter().enumerate() {
            let dismiss_url = link.url.clone();
            let st = a.link_previews.get(&link.url);
            chips.push(crate::smart_link::render_composer_chip(
                SharedString::from(format!("ag-link-chip-{li}")),
                link,
                st,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.agent.link_previews.dismiss(&dismiss_url);
                    cx.notify();
                }),
            ));
        }
        let menu = self.render_agent_menu(false, window, cx);
        let geom = self.agent.geom.clone();
        let width = self.agent.compose_w.clone();
        let eid = cx.entity_id();
        let box_probe = canvas(
            move |b, _, cx| {
                let y = f32::from(b.origin.y);
                let w = f32::from(b.size.width);
                let (top, box_top) = geom.get();
                let moved = (box_top - y).abs() > 0.5;
                let resized = (width.get() - w).abs() > 0.5;
                if moved {
                    geom.set((top, y));
                }
                if resized {
                    width.set(w);
                }
                if moved || resized {
                    cx.defer(move |cx| cx.notify(eid));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();
        let w = a.compose_w.get();
        let narrow = w > 0. && w < f32::from(theme::u(NARROW));
        let tight = w > 0. && w < f32::from(theme::u(TIGHT));
        let model = view
            .iter()
            .find(|o| o.category == "model")
            .map(|m| self.render_model_menu(m, narrow, cx).into_any_element());
        let (model_row, inline_model) = if w > 0. && w < f32::from(theme::u(280.)) {
            (model, None)
        } else {
            (None, model)
        };
        let boxed = v_flex()
            .id("ag-composer")
            .relative()
            .rounded(px(8.))
            .border_1()
            .border_color(if a.input.focus_handle(cx).is_focused(window) {
                c(theme::ACCENT)
            } else {
                c(theme::BORDER_STRONG)
            })
            .bg(c(theme::BG_ELEVATED).alpha(1.))
            .cursor_text()
            .on_click(cx.listener(|this, _, w, cx| {
                let h = this.agent.input.focus_handle(cx);
                if !h.is_focused(w) {
                    h.focus(w, cx);
                }
            }))
            .when(!chips.is_empty(), |v| {
                let h = a.chips_scroll.clone();
                v.child(
                    h_flex()
                        .id("ag-chips")
                        .gap_1()
                        .mx_2()
                        .mt_2()
                        .min_w_0()
                        .overflow_x_scroll()
                        .track_scroll(&a.chips_scroll)
                        .on_scroll(move |ev: &ScrollEvent, _, cx| {
                            let d = ev.delta.pixel_delta(px(24.));
                            if d.x != px(0.) || d.y == px(0.) {
                                return;
                            }
                            let (off, max) = (h.offset(), h.max_offset());
                            if max.x <= px(0.) {
                                return;
                            }
                            h.set_offset(point((off.x + d.y).clamp(-max.x, px(0.)), off.y));
                            cx.stop_propagation();
                        })
                        .children(chips),
                )
            })
            .child(
                div().px_2().pt_2().key_context("AgentInput").child(
                    Textarea::new(&a.input).appearance(false).on_paste(move |item, _, cx| {
                        let mut files: Vec<PathBuf> = Vec::new();
                        for entry in item.entries() {
                            match entry {
                                ClipboardEntry::Image(img) => {
                                    let ext = match img.format {
                                        ImageFormat::Jpeg => "jpg",
                                        ImageFormat::Gif => "gif",
                                        ImageFormat::Webp => "webp",
                                        ImageFormat::Bmp => "bmp",
                                        _ => "png",
                                    };
                                    let dir = std::env::temp_dir().join("fluxcode-paste");
                                    let _ = std::fs::create_dir_all(&dir);
                                    let p = dir.join(format!("pasted-{}.{ext}", now_ms()));
                                    if std::fs::write(&p, &img.bytes).is_ok() {
                                        files.push(p);
                                    }
                                }
                                ClipboardEntry::ExternalPaths(paths) => files.extend(paths.paths().iter().cloned()),
                                _ => {}
                            }
                        }
                        if files.is_empty() {
                            return false;
                        }
                        _ = weak.update(cx, |this, cx| this.agent_attach(files, cx));
                        true
                    }),
                ),
            )
            .children(model_row.map(|model| h_flex().min_w_0().px_2().child(model)))
            .child(
                h_flex()
                    .h(theme::u(36.))
                    .when(tight, |h| h.px_1().gap_0())
                    .when(!tight, |h| h.px_1p5().gap_0p5())
                    .items_center()
                    .min_w_0()
                    .overflow_hidden()
                    .child(
                        icon_btn("ag-attach", Icon::new(gpui_kit::assets::IconName::Paperclip), tr("Attach files: images, PDF, Word, Excel, PowerPoint, code… (or drop / paste them)"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                cx.stop_propagation();
                                this.agent_pick_files(w, cx)
                            })),
                    )
                    .child(
                        icon_btn("ag-at", Icon::new(gpui_kit::assets::IconName::AtSign), tr("Mention a file in the project"))
                            .on_click(cx.listener(|this, _, w, cx| {
                                cx.stop_propagation();
                                this.agent.input.update(cx, |s, cx| {
                                    let v = s.value().to_string();
                                    let new = if v.is_empty() || v.ends_with(char::is_whitespace) { format!("{v}@") } else { format!("{v} @") };
                                    let end = new.len();
                                    s.set_value(new, w, cx);
                                    s.set_selected_range(end..end, cx);
                                });
                                let h = this.agent.input.focus_handle(cx);
                                h.focus(w, cx);
                                this.agent_update_mention(cx);
                            })),
                    )
                    .when(self.root.is_some(), |h| {
                        let ws_on = !self.agent.off_ctx.contains("ws");
                        h.child(
                            icon_btn(
                                "ag-ws",
                                Icon::new(if ws_on { gpui_kit::assets::IconName::FolderCheck } else { gpui_kit::assets::IconName::Folder }),
                                if ws_on { tr("Workspace overview: on. The agent gets the folders and open files with your message. Click to leave it out.") } else { tr("Workspace overview: off. Click to send the folders and open files with your message.") },
                            )
                            .when(ws_on, |d| d.text_color(c(theme::ACCENT_TEXT)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if !this.agent.off_ctx.remove("ws") {
                                    this.agent.off_ctx.insert("ws".into());
                                }
                                cx.notify();
                            })),
                        )
                    })
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .children(inline_model),
                    )
                    .when_some(self.agent_status_line(), |h, (dot, label)| {
                        let tip: SharedString = label.clone().into();
                        h.child(
                            h_flex()
                                .id("ag-status")
                                .flex_none()
                                .px_1()
                                .gap_1p5()
                                .text_xs()
                                .text_color(c(if dot == theme::WARN { theme::WARN } else { theme::FG_DIM }))
                                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
                                .child(div().flex_none().size(px(6.)).rounded_full().bg(c(dot)))
                                .when(!narrow, |h| h.child(div().whitespace_nowrap().child(label))),
                        )
                    })
                    .child(self.render_access_menu(narrow, cx))
                    .child(self.render_saver_button(cx))
                    .children(self.render_context_meter(tight, cx))
                    .when(busy && has_text, |h| {
                        h.child(
                            div()
                                .id("ag-force-send")
                                .flex_none()
                                .h(theme::u(24.))
                                .px_1p5()
                                .flex()
                                .items_center()
                                .gap_1()
                                .rounded(px(3.))
                                .border_1()
                                .border_color(c(theme::ACCENT).opacity(0.55))
                                .bg(c(theme::ACCENT).opacity(0.12))
                                .text_xs()
                                .text_color(c(theme::ACCENT_TEXT))
                                .cursor_pointer()
                                .hover(|s| s.bg(c(theme::ACCENT).opacity(0.22)).border_color(c(theme::ACCENT)))
                                .tooltip(|w, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(tr(
                                        "Force send now (Ctrl+Enter): pause current task, handle this first, then continue if unfinished",
                                    ))
                                    .build(w, cx)
                                })
                                .on_click(cx.listener(|this, _, w, cx| {
                                    cx.stop_propagation();
                                    this.agent_force_send_input(w, cx);
                                }))
                                .child(Icon::new(IconName::Play).size(theme::u(11.)))
                                .when(!tight, |d| d.child(tr("Now"))),
                        )
                    })
                    .child(if busy && !has_text {
                        send_btn("ag-stop", true, tr("Stop the answer"))
                            .child(div().size(theme::u(8.)).rounded(px(1.5)).bg(c(theme::ON_ACCENT)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.agent_cancel(cx)
                            }))
                            .into_any_element()
                    } else {
                        send_btn("ag-send", has_text, if busy { crate::i18n::tr("Queue (Enter): runs next in order · Ctrl+Enter force send now") } else { crate::i18n::tr("Send (Enter) · Shift+Enter new line") })
                            .child(Icon::new(IconName::ArrowUp).size(theme::u(14.)).text_color(c(if has_text { theme::ON_ACCENT } else { theme::FG_DIM })))
                            .on_click(cx.listener(|this, _, w, cx| {
                                cx.stop_propagation();
                                this.agent_send(w, cx)
                            }))
                            .into_any_element()
                    }),
            );
        div()
            .relative()
            .mx_3()
            .mb_3()
            .child(boxed.child(box_probe))
            .when_some(menu, |d, m| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_full()
                        .mb_1p5()
                        .child(deferred(m)),
                )
            })
    }

    fn render_browser_setting(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::browser::State;
        let setting = self.settings.agent_browser.clone();
        let state = crate::browser::state(&setting);
        let current = match &state {
            State::Off => "off",
            _ => crate::browser::chosen(&setting)
                .map(|b| b.id)
                .unwrap_or("off"),
        };
        let mut choices: Vec<(&'static str, String)> = crate::browser::browsers()
            .iter()
            .map(|b| (b.id, b.name.to_string()))
            .collect();
        choices.push(("off", crate::i18n::tr("Off").to_string()));
        let buttons = h_flex()
            .gap_1()
            .flex_wrap()
            .children(choices.into_iter().map(|(id, name)| {
                let label = if id == "chrome" {
                    format!("{name} ({})", crate::i18n::tr("recommended"))
                } else {
                    name
                };
                Button::new(SharedString::from(format!("ag-opt-browser-{id}")))
                    .label(label)
                    .xsmall()
                    .when(current == id, |b| b.primary())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.agent_browser = id.to_string();
                        this.settings.save();
                        this.agent_browser_setup(cx);
                        cx.notify();
                    }))
            }));
        let (note, install): (String, bool) = match &state {
            State::Off => (crate::i18n::tr("Agents have no browser.").into(), false),
            State::NoBrowser => (
                crate::i18n::tr("No Chrome, Brave, Edge or Chromium found on this PC.").into(),
                false,
            ),
            State::NoNode(e) => (e.clone(), false),
            State::NotInstalled(b) => (
                crate::trf!("{name} is found; its tools for agents ({pkg}, about 15 MB) aren't installed yet."; name => b.name, pkg => crate::browser::PACKAGE),
                true,
            ),
            State::Installing(b) => (
                crate::trf!("Installing the tools for {name}…"; name => b.name),
                false,
            ),
            State::Ready(b, v) => (
                crate::trf!("Agents open pages in {name} (its own profile, not yours) through {pkg} {v}. Applies from the next session."; name => b.name, pkg => crate::browser::PACKAGE, v => v),
                false,
            ),
        };
        let headless = self.settings.agent_browser_headless;
        v_flex()
            .gap_1()
            .child(buttons)
            .child(div().text_xs().text_color(c(theme::FG_DIM)).child(note))
            .child(
                h_flex()
                    .gap_2()
                    .when(install, |h| {
                        h.child(Button::new("ag-opt-browser-install").label(crate::i18n::tr("Install")).xsmall().primary().on_click(cx.listener(|this, _, _, cx| this.agent_browser_setup(cx))))
                    })
                    .when(current != "off", |h| {
                        h.child(
                            Button::new("ag-opt-browser-headless")
                                .label(if headless { crate::i18n::tr("No window") } else { crate::i18n::tr("With a window") })
                                .xsmall()
                                .ghost()
                                .tooltip(crate::i18n::tr("Show the browser while the agent uses it, or run it out of sight"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.settings.agent_browser_headless = !this.settings.agent_browser_headless;
                                    this.settings.save();
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_edit_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.agent.editing?;
        Some(
            h_flex()
                .mx_3()
                .mb_1()
                .px_2()
                .py_1()
                .gap_2()
                .rounded(px(4.))
                .bg(c(theme::BG_ELEVATED))
                .text_xs()
                .text_color(c(theme::FG_MUTED))
                .child(Icon::new(gpui_kit::assets::IconName::Pencil).xsmall().text_color(c(theme::ACCENT_TEXT)))
                .child(div().flex_1().min_w_0().child(crate::i18n::tr("Editing your message. Enter sends it and the answer starts over from there. Esc cancels.")))
                .child(Button::new("ag-edit-cancel").icon(IconName::Close).xsmall().ghost().on_click(cx.listener(|this, _, w, cx| this.agent_cancel_edit(w, cx))))
                .into_any_element(),
        )
    }

    fn render_permission(&self, p: &Permission, cx: &mut Context<Self>) -> AnyElement {
        let name = agent_name();
        let lu = gpui_kit::assets::IconName::ShieldAlert;
        let what: &'static str = match p.kind.as_str() {
            "execute" => "Run a command",
            "edit" => "Change a file",
            "delete" => "Delete a file",
            "move" => "Move or rename a file",
            "read" | "search" => "Read files",
            "fetch" => "Open a web page",
            _ => "Use a tool",
        };
        let (kind_icon, mono) = match p.kind.as_str() {
            "execute" => (gpui_kit::assets::IconName::SquareTerminal, true),
            "edit" | "delete" | "move" => (gpui_kit::assets::IconName::FilePen, true),
            "read" | "search" => (gpui_kit::assets::IconName::FolderOpen, true),
            "fetch" => (gpui_kit::assets::IconName::Globe, false),
            _ => (gpui_kit::assets::IconName::Wrench, false),
        };
        let exact = p.detail.clone();
        let mut options: Vec<(usize, String, String, String)> = p
            .options
            .iter()
            .enumerate()
            .map(|(i, (o, n, k))| (i, o.clone(), n.clone(), k.clone()))
            .collect();
        options.sort_by_key(|o| match o.3.as_str() {
            "allow_once" => 0,
            "allow_always" => 1,
            "reject_once" => 2,
            _ => 3,
        });
        let buttons = options.into_iter().map(|(i, oid, label, kind)| {
            let label: String = match kind.as_str() {
                "allow_once" => tr("Allow once").into(),
                "allow_always" => tr("Always allow").into(),
                "reject_once" => tr("Reject").into(),
                "reject_always" => tr("Always reject").into(),
                _ => label,
            };
            let b = Button::new(("perm", i)).label(label).small();
            let b = match kind.as_str() {
                "allow_once" => b.primary(),
                k if k.starts_with("reject") => b.ghost(),
                _ => b,
            };
            b.on_click(cx.listener(move |this, _, _, cx| {
                this.agent_answer_permission(Some(oid.clone()), cx)
            }))
        });
        v_flex()
            .id("ag-permission")
            .mx_3()
            .mb_2()
            .rounded(px(4.))
            .border_1()
            .border_color(c(theme::WARN).opacity(0.55))
            .bg(c(theme::BG_ELEVATED))
            .overflow_hidden()
            .child(
                h_flex()
                    .px_3()
                    .pt_2p5()
                    .gap_2()
                    .child(Icon::new(lu).size(theme::u(15.)).text_color(c(theme::WARN)).flex_none())
                    .child(div().flex_1().min_w_0().truncate().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(c(theme::FG_STRONG)).child(crate::trf!("{name} is waiting for you"; name => name)))
                    .child(div().flex_none().text_xs().text_color(c(theme::FG_DIM)).child(match self.agent.perm_queue.len() {
                        0 => tr("Paused").to_string(),
                        n => crate::trf!("Paused · {n} more after this"; n => n),
                    })),
            )
            .child(
                v_flex()
                    .px_3()
                    .pt_2()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .gap_1p5()
                            .text_xs()
                            .text_color(c(theme::FG_MUTED))
                            .child(Icon::new(kind_icon).size(theme::u(13.)).flex_none())
                            .child(div().min_w_0().child(tr(what))),
                    )
                    .child(div().text_sm().text_color(c(theme::FG)).child(p.title.clone()))
                    .when_some(exact, |v, d| {
                        v.child(
                            div()
                                .id("ag-perm-exact")
                                .px_2()
                                .py_1p5()
                                .rounded(px(3.))
                                .bg(c(theme::BG_EDITOR))
                                .border_1()
                                .border_color(c(theme::BORDER))
                                .text_xs()
                                .text_color(c(theme::FG_STRONG))
                                .when(mono, |d| d.font_family("Cascadia Code"))
                                .max_h(theme::u(96.))
                                .overflow_y_scroll()
                                .child(d),
                        )
                    }),
            )
            .child(h_flex().px_3().pt_2p5().gap_1p5().flex_wrap().children(buttons))
            .child(
                h_flex()
                    .mt_2p5()
                    .px_2()
                    .py_1()
                    .gap_1()
                    .border_t_1()
                    .border_color(c(theme::BORDER))
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(
                        Button::new("ag-perm-full")
                            .icon(Icon::new(gpui_kit::assets::IconName::ShieldCheck))
                            .label(tr("Turn on full access"))
                            .xsmall()
                            .ghost()
                            .flex_none()
                            .tooltip(tr("Allows this request and every next one: commands and any file on this PC, without asking. Switch it off in the agent's settings."))
                            .on_click(cx.listener(|this, _, _, cx| this.agent_toggle_full(true, cx))),
                    )

            )
            .into_any_element()
    }
}

impl Workbench {
    fn render_model_menu(
        &self,
        m: &ConfigOpt,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current = m.current_name();
        let mut short = current.rsplit('/').next().unwrap_or(current).to_string();
        if let Some(s) = short.strip_suffix(" Free") {
            short = s.to_string();
        }
        if m.current == crate::acp::FLAG_DEFAULT && m.id.starts_with(FLAG_PREFIX) {
            short = tr("Model").to_string();
        }
        if let Some(s) = short.strip_suffix(" (recommended)") {
            short = s.to_string();
        }
        let effort = self
            .agent_config_view()
            .into_iter()
            .find(|o| o.category == "thought_level")
            .filter(|e| e.current != "default")
            .map(|e| e.current_name().to_string());
        let tip: SharedString = match &effort {
            Some(e) => crate::trf!("Model: {m} · effort {e}"; m => current, e => e).into(),
            None => crate::trf!("Model: {m}"; m => current).into(),
        };
        chip_button(
            "ag-model-btn",
            self.agent.menu.open == Some(Menu::Model),
            tip,
        )
        .px_1()
        .flex_shrink(1.)
        .min_w_0()
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(c(theme::FG))
                .child(short),
        )
        .when_some(effort.filter(|_| !narrow), |h, e| {
            h.child(div().flex_none().text_color(c(theme::FG_DIM)).child(e))
        })
        .child(chevron())
        .on_click(cx.listener(|this, _, w, cx| {
            cx.stop_propagation();
            this.agent_menu_toggle(Menu::Model, w, cx)
        }))
    }

    fn render_access_menu(&self, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let level = self.settings.access().to_string();
        let (icon, label) = menu::ACCESS
            .iter()
            .find(|l| l.0 == level)
            .map(|l| (l.1, l.2))
            .unwrap_or((gpui_kit::assets::IconName::PencilLine, "Edit files"));
        let short = match level.as_str() {
            "read" => tr("Read only"),
            "full" => tr("Full access"),
            _ => tr("Asks first"),
        };
        let full = level == "full";
        let tip: SharedString = crate::trf!("Permissions: {level}"; level => tr(label)).into();
        chip_button("ag-access", self.agent.menu.open == Some(Menu::Access), tip)
            .flex_none()
            .child(
                Icon::new(icon)
                    .size(theme::u(13.))
                    .flex_none()
                    .text_color(c(if full { theme::WARN } else { theme::FG_MUTED })),
            )
            .when(!narrow, |h| {
                h.child(
                    div()
                        .whitespace_nowrap()
                        .text_color(c(if full { theme::WARN } else { theme::FG_MUTED }))
                        .child(short),
                )
            })
            .on_click(cx.listener(|this, _, w, cx| {
                cx.stop_propagation();
                this.agent_menu_toggle(Menu::Access, w, cx)
            }))
    }

    fn render_agent_welcome(&self, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let name = agent_name();
        let id = agent_id();
        let installed = crate::acp::locate(&id).is_some();
        let any = !crate::acp::installed().is_empty();
        let mut col = v_flex()
            .size_full()
            .min_h(theme::u(240.))
            .items_center()
            .justify_center()
            .gap_2()
            .px_4();
        if let Some((_, _, anim)) = &self.agent.installing {
            return col.child(anim.clone()).into_any_element();
        }
        if let Some((who, why, Some(anim))) = &self.agent.install_err {
            let retry = who.clone();
            let err_card = v_flex()
                .items_center()
                .gap_2()
                .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(c(theme::FG_STRONG)).child(crate::trf!("{name} wasn't installed"; name => crate::acp::display_name(who))))
                .child(div().max_w(theme::u(320.)).text_xs().text_center().text_color(c(theme::DANGER)).child(why.clone()))
                .child(
                    h_flex()
                        .pt_2()
                        .gap_2()
                        .child(Button::new("ag-retry").label(tr("Try again")).small().primary().on_click(cx.listener(move |this, _, w, cx| this.agent_install(retry.clone(), w, cx))))
                        .child(Button::new("ag-retry-no").label(tr("Back")).small().ghost().on_click(cx.listener(|this, _, _, cx| {
                            this.agent.install_err = None;
                            cx.notify();
                        }))),
                );
            let err_el: AnyElement = if cx.reduce_motion() {
                err_card.into_any_element()
            } else {
                err_card
                    .with_animation(
                        SharedString::from(format!("ag-err-in-{who}")),
                        Animation::new(std::time::Duration::from_millis(200))
                            .with_easing(gpui_kit::ease_out_quint()),
                        |el, t| el.opacity(t).mt(px((1. - t) * 8.)),
                    )
                    .into_any_element()
            };
            return col.child(anim.clone()).child(err_el).into_any_element();
        }
        col = col.child(crate::ui::meander(36., c(theme::FG_DIM), c(theme::ACCENT_TEXT)).mb_2());
        let err_box = self.agent.install_err.as_ref().map(|(i, e, _)| {
            div()
                .w_full()
                .p_2()
                .rounded(px(4.))
                .border_1()
                .border_color(c(theme::DANGER))
                .text_xs()
                .text_color(c(theme::DANGER))
                .child(crate::trf!("{name} wasn't installed. {why}"; name => crate::acp::display_name(i), why => e))
        });
        if installed {
            let hint = if on {
                tr("Type @ to add a file. Your open file, selection and last error go along when they help.")
            } else {
                tr("Off for now. Your first message turns it on. Type @ to add a file.")
            };
            let skills: Vec<SlashCmd> = self
                .agent
                .commands
                .iter()
                .filter(|c| !c.builtin)
                .take(12)
                .cloned()
                .collect();
            let chips = (!skills.is_empty()).then(|| {
                v_flex()
                    .w_full()
                    .max_w(theme::u(340.))
                    .pt_3()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::FG_MUTED))
                            .child(crate::trf!("Skills and commands from {name}"; name => name)),
                    )
                    .child(h_flex().flex_wrap().gap_1().children(
                        skills.into_iter().enumerate().map(|(i, s)| {
                            let fill = format!("/{} ", s.name);
                            let desc: SharedString = s.desc.clone().into();
                            div()
                                .id(("ag-skill", i))
                                .px_2()
                                .py_0p5()
                                .rounded(px(4.))
                                .border_1()
                                .border_color(c(theme::BORDER))
                                .cursor_pointer()
                                .text_xs()
                                .text_color(c(theme::FG))
                                .hover(|st| {
                                    st.border_color(c(theme::BORDER_STRONG))
                                        .bg(c(theme::BG_HOVER))
                                })
                                .tooltip(move |w, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(desc.clone())
                                        .build(w, cx)
                                })
                                .child(format!("/{}", s.name))
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    let f = fill.clone();
                                    this.agent.input.update(cx, |st, cx| {
                                        let end = f.len();
                                        st.set_value(f.clone(), w, cx);
                                        st.set_selected_range(end..end, cx);
                                    });
                                    let h = this.agent.input.focus_handle(cx);
                                    h.focus(w, cx);
                                }))
                        }),
                    ))
            });
            let room = (!self.settings.agent_right).then(|| {
                let link = |id: &'static str, icon: IconName, label: &'static str| {
                    h_flex()
                        .id(id)
                        .gap_1()
                        .px_2()
                        .py_0p5()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(c(theme::BORDER))
                        .cursor_pointer()
                        .text_xs()
                        .text_color(c(theme::FG))
                        .hover(|st| {
                            st.border_color(c(theme::BORDER_STRONG))
                                .bg(c(theme::BG_HOVER))
                        })
                        .child(
                            Icon::new(icon)
                                .size(theme::u(12.))
                                .text_color(c(theme::FG_MUTED)),
                        )
                        .child(tr(label))
                };
                v_flex()
                    .pt_3()
                    .gap_1p5()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::FG_MUTED))
                            .child(tr("Need more room?")),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .justify_center()
                            .gap_1()
                            .child(
                                link("ag-room-full", IconName::Maximize, "Fill the window")
                                    .on_click(
                                        cx.listener(|this, _, w, cx| this.agent_fill_window(w, cx)),
                                    ),
                            )
                            .child(
                                link("ag-room-right", IconName::PanelRight, "Move to the right")
                                    .on_click(
                                        cx.listener(|this, _, w, cx| this.agent_move_dock(w, cx)),
                                    ),
                            ),
                    )
            });
            return col
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(theme::FG_STRONG))
                        .child(crate::trf!("Ask {name}"; name => name)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_center()
                        .text_color(c(theme::FG_DIM))
                        .child(hint),
                )
                .children(room)
                .children(chips)
                .children(err_box)
                .into_any_element();
        }
        let mut ids: Vec<&'static str> = Vec::new();
        if let Some(k) = crate::acp::known(&id) {
            ids.push(k.id);
        }
        ids.extend(
            crate::acp::KNOWN
                .iter()
                .map(|k| k.id)
                .filter(|k| *k != id && crate::acp::locate(k).is_none())
                .take(if any { 0 } else { 3 }),
        );
        let title = if any {
            crate::trf!("{name} isn't installed"; name => name)
        } else {
            tr("Pick an agent to start").into()
        };
        let note = if any {
            tr("Download it, or pick an agent you have in the menu above.")
        } else {
            tr("Every agent here speaks the Agent Client Protocol. FluxCode downloads it into its own folder and starts it only while you use it.")
        };
        let list = v_flex()
            .w_full()
            .max_w(theme::u(300.))
            .pt_2()
            .gap_1()
            .children(ids.into_iter().map(|k| {
                let known = crate::acp::known(k).expect("a known agent");
                let kid = k.to_string();
                h_flex()
                    .id(SharedString::from(format!("ag-get-{k}")))
                    .w_full()
                    .px_2()
                    .py_1()
                    .gap_2p5()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(c(theme::BORDER))
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(c(theme::BG_HOVER))
                            .border_color(c(theme::BORDER_STRONG))
                    })
                    .child(agent_glyph(k, 20.))
                    .child(two_line(known.name, known.by))
                    .child(
                        h_flex()
                            .gap_1()
                            .text_xs()
                            .text_color(c(theme::FG_MUTED))
                            .child(
                                Icon::new(gpui_kit::assets::IconName::Download).size(theme::u(14.)),
                            )
                            .child(if k == "commandcode" {
                                tr("Get")
                            } else {
                                tr("Download")
                            }),
                    )
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.agent_install(kid.clone(), w, cx)),
                    )
            }));
        let missing_env = crate::acp::missing_runtime_for(&id);
        col.child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(c(theme::FG_STRONG)).child(title))
            .child(div().text_xs().text_center().text_color(c(theme::FG_DIM)).child(note))
            .when_some(missing_env, |v, rt| {
                v.child(
                    div()
                        .max_w(theme::u(300.))
                        .px_2p5()
                        .py_1()
                        .rounded(px(6.))
                        .bg(c(theme::BG_ELEVATED))
                        .border_1()
                        .border_color(c(theme::BORDER))
                        .text_xs()
                        .text_center()
                        .text_color(c(theme::ACCENT_TEXT))
                        .child(crate::trf!(
                            "{env} isn't installed on this PC yet. FluxCode will install it safely when you download.";
                            env => rt.name()
                        )),
                )
            })
            .child(list)
            .when(!any, |v| v.child(div().pt_1().text_xs().text_color(c(theme::FG_DIM)).child(tr("The menu above lists every agent in the ACP registry."))))
            .children(err_box)
            .into_any_element()
    }
}

pub(crate) fn agent_glyph(id: &str, size: f32) -> AnyElement {
    let s = theme::u(size);
    match crate::acp::icon_asset(id) {
        Some(path) => svg()
            .path(SharedString::from(path))
            .flex_none()
            .size(s)
            .text_color(c(theme::FG))
            .into_any_element(),
        None => {
            let letter: String = crate::acp::display_name(id)
                .chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .collect();
            div()
                .flex_none()
                .size(s)
                .rounded(px(4.))
                .border_1()
                .border_color(c(theme::BORDER_STRONG))
                .flex()
                .items_center()
                .justify_center()
                .text_size(s * 0.6)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(theme::FG_MUTED))
                .child(letter)
                .into_any_element()
        }
    }
}

fn is_step(item: Option<&Item>) -> bool {
    matches!(item, Some(Item::Thought(_) | Item::Tool { .. }))
}

const NARROW: f32 = 500.;
const TIGHT: f32 = 360.;

fn chip_button(id: &'static str, open: bool, tip: SharedString) -> Stateful<Div> {
    h_flex()
        .id(id)
        .h(theme::u(24.))
        .min_w_0()
        .px_1p5()
        .gap_1()
        .rounded(px(3.))
        .overflow_hidden()
        .cursor_pointer()
        .text_xs()
        .when(open, |d| d.bg(c(theme::BG_HOVER)))
        .hover(|s| s.bg(c(theme::BG_HOVER)))
        .active(|s| s.opacity(0.85))
        .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
}

fn chevron() -> Icon {
    Icon::new(IconName::ChevronDown)
        .size(theme::u(12.))
        .flex_none()
        .text_color(c(theme::FG_DIM))
}

fn two_line(title: impl Into<SharedString>, sub: impl Into<SharedString>) -> Div {
    let sub: SharedString = sub.into();
    v_flex()
        .flex_1()
        .min_w_0()
        .child(div().truncate().child(title.into()))
        .when(!sub.is_empty(), |v| {
            v.child(div().text_xs().text_color(c(theme::FG_DIM)).child(sub))
        })
}

fn line_icon(icon: Icon) -> Div {
    div()
        .flex_none()
        .h(theme::u(18.))
        .flex()
        .items_center()
        .child(icon.size(theme::u(12.)))
}

fn icon_btn(id: &'static str, icon: Icon, tip: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(theme::u(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .cursor_pointer()
        .text_color(c(theme::FG_MUTED))
        .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
        .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(w, cx))
        .child(icon.size(theme::u(14.)))
}

fn send_btn(id: &'static str, active: bool, tip: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(theme::u(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .cursor_pointer()
        .when(active, |d| d.bg(c(theme::ACCENT)).hover(|s| s.opacity(0.9)))
        .when(!active, |d| {
            d.border_1()
                .border_color(c(theme::BORDER_STRONG))
                .hover(|s| s.bg(c(theme::BG_HOVER)))
        })
        .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(w, cx))
}

fn chip_shell(id: SharedString, on: bool) -> Stateful<Div> {
    h_flex()
        .id(id)
        .group("ag-chip")
        .flex_none()
        .max_w(theme::u(180.))
        .h(theme::u(22.))
        .pr_0p5()
        .gap_0p5()
        .rounded(px(3.))
        .border_1()
        .text_xs()
        .border_color(c(theme::BORDER))
        .bg(if on {
            c(theme::BG_SIDE)
        } else {
            gpui_kit::transparent_black()
        })
        .text_color(c(if on { theme::FG } else { theme::FG_DIM }))
        .hover(|s| {
            s.bg(c(theme::BG_HOVER))
                .border_color(c(theme::BORDER_STRONG))
                .text_color(c(theme::FG_STRONG))
        })
        .active(|s| s.opacity(0.84))
}

fn chip_x(
    id: SharedString,
    icon: IconName,
    f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(theme::u(16.))
        .ml_px()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(2.))
        .opacity(0.)
        .group_hover("ag-chip", |s| s.opacity(1.))
        .cursor_pointer()
        .text_color(c(theme::FG_DIM))
        .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
        .on_click(f)
        .child(Icon::new(icon).size(theme::u(11.)))
}

fn change_btn(id: &'static str, icon: impl Into<Icon>, tip: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(theme::u(22.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .cursor_pointer()
        .text_color(c(theme::FG_DIM))
        .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
        .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(w, cx))
        .child(icon.into().size(theme::u(13.)))
}

pub(crate) const CHAT_SCROLL_KEY: u64 = u64::MAX - 1;

fn chat_text_style() -> gpui_kit::component::text::TextViewStyle {
    gpui_kit::component::text::TextViewStyle::default()
        .paragraph_gap(rems(0.6))
        .heading_font_size(|level, _| match level {
            1 => px(17.),
            2 => px(16.),
            3 => px(15.),
            _ => px(14.),
        })
}

impl Workbench {
    fn agent_follow(&self) {}

    pub(crate) fn agent_to_end(&self) {
        self.agent.list.set_follow_mode(FollowMode::Tail);
        self.agent.list.scroll_to_end();
    }

    fn agent_sync_list(&self) {
        let a = &self.agent;
        let items = &a.items;
        let n = items.len();
        let busy = a.status == Status::Busy;
        let mut seen = a.list_seen.borrow_mut();
        let ptr = items.as_ptr() as usize;
        const TAIL: usize = 16;
        let tail: Vec<u64> = items[n.saturating_sub(TAIL)..]
            .iter()
            .map(item_size_sig)
            .collect();
        let replaced = n < seen.len
            || (ptr != seen.ptr
                && seen.len > 0
                && n > 0
                && items.first().map(item_size_sig) != Some(seen.first));
        let mut start = a.view_start.get().min(n);
        if replaced || seen.len == 0 {
            start = n.saturating_sub(WINDOW);
        } else if a.list.is_following_tail() && n - start > WINDOW + PAGE {
            start = n - WINDOW;
        }
        a.view_start.set(start);
        let pager = (start > 0) as usize;
        let row = |abs: usize| abs.saturating_sub(start) + pager;
        let rows = n - start + pager;
        let mut from = usize::MAX;
        if replaced || start != seen.start || seen.len == 0 {
            a.list.reset(rows);
            if replaced {
                seen.run_start.clear();
                seen.run_end.clear();
                from = 0;
            } else {
                from = seen.len.saturating_sub(2);
            }
            if start < seen.start && !replaced {
                a.list.scroll_to(ListOffset {
                    item_ix: row(seen.start),
                    offset_in_item: px(0.),
                });
            } else if a.list.is_following_tail() || replaced {
                a.list.scroll_to_end();
            }
        } else {
            if n > seen.len {
                let old_rows = row(seen.len);
                a.list.splice(old_rows..old_rows, n - seen.len);
                from = seen.len.saturating_sub(2);
            }
            let base = n.saturating_sub(TAIL);
            for (k, sig) in tail.iter().enumerate() {
                let ix = base + k;
                let old = ix
                    .checked_sub(seen.len.saturating_sub(seen.tail.len()))
                    .and_then(|o| seen.tail.get(o));
                if ix < seen.len && old != Some(sig) {
                    from = from.min(ix);
                    break;
                }
            }
            if busy != seen.busy {
                from = from.min(n.saturating_sub(TAIL));
            }
            let upto = seen.len.min(n);
            if from < upto {
                a.list.remeasure_items(row(from.max(start))..row(upto));
            }
            for r in a.remeasure.borrow_mut().drain(..) {
                let (lo, hi) = (r.start.max(start).min(n), r.end.min(n));
                if lo < hi {
                    a.list.remeasure_items(row(lo)..row(hi));
                }
            }
        }
        a.remeasure.borrow_mut().clear();
        let from = from.min(seen.run_start.len()).min(n);
        seen.run_start.truncate(from);
        seen.run_end.retain(|&f, _| f < from);
        if let Some(&f) = from
            .checked_sub(1)
            .and_then(|k| seen.run_start.get(k))
            .filter(|f| **f != usize::MAX)
        {
            seen.run_end.insert(f, from - 1);
        }
        for i in from..n {
            let first = if !is_step(items.get(i)) {
                usize::MAX
            } else if i > 0 && is_step(items.get(i - 1)) {
                seen.run_start[i - 1]
            } else {
                i
            };
            seen.run_start.push(first);
            if first != usize::MAX {
                seen.run_end.insert(first, i);
            }
        }
        seen.len = n;
        seen.start = start;
        seen.ptr = ptr;
        seen.first = items.first().map(item_size_sig).unwrap_or(0);
        seen.tail = tail;
        seen.busy = busy;
    }

    fn render_agent_pager(&mut self, start: usize, cx: &mut Context<Self>) -> AnyElement {
        let more = start.min(PAGE);
        h_flex()
            .w_full()
            .px_3()
            .pt_2()
            .justify_center()
            .child(
                h_flex()
                    .id("ag-pager")
                    .px_2p5()
                    .h(theme::u(24.))
                    .gap_1p5()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(c(theme::BORDER))
                    .bg(c(theme::BG_ELEVATED))
                    .text_xs()
                    .text_color(c(theme::FG_MUTED))
                    .cursor_pointer()
                    .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
                    .child(Icon::new(IconName::ChevronUp).size(theme::u(12.)))
                    .child(crate::trf!("Show {n} earlier"; n => more))
                    .child(
                        div()
                            .text_color(c(theme::FG_DIM))
                            .child(crate::trf!("· {n} hidden"; n => start)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.agent.list.pause_following_tail();
                        this.agent
                            .view_start
                            .set(this.agent.view_start.get().saturating_sub(PAGE));
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn agent_run_of(&self, i: usize) -> Option<(usize, usize)> {
        let seen = self.agent.list_seen.borrow();
        let f = *seen.run_start.get(i)?;
        let l = *seen.run_end.get(&f)?;
        (f != usize::MAX && l > f).then_some((f, l))
    }
}

const WINDOW: usize = 40;
const PAGE: usize = 20;

fn before_edit(disk: Option<String>, old: Option<&str>, new: &str) -> Option<String> {
    let d = disk?;
    match old {
        None if d == new => None,
        Some(o) if !new.is_empty() && !o.is_empty() && d.contains(new) && !d.contains(o) => {
            Some(d.replacen(new, o, 1))
        }
        _ => Some(d),
    }
}

#[derive(Default)]
pub(crate) struct ListSeen {
    len: usize,
    start: usize,
    ptr: usize,
    first: u64,
    busy: bool,
    tail: Vec<u64>,
    run_start: Vec<usize>,
    run_end: HashMap<usize, usize>,
}

fn item_size_sig(item: &Item) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    std::mem::discriminant(item).hash(&mut h);
    match item {
        Item::User(t) | Item::Text(t) | Item::Thought(t) | Item::Branch(t) => t.len().hash(&mut h),
        Item::Note(t, e) => (t.len(), *e).hash(&mut h),
        Item::Tool {
            title,
            status,
            kind,
            ..
        } => (title.len(), status, kind).hash(&mut h),
        Item::Plan(e) => (e.len(), e.iter().filter(|x| x.1 == "completed").count()).hash(&mut h),
        Item::Web(w) => (w.results.len(), &w.status, w.query.len()).hash(&mut h),
        Item::Images { shots, hidden, .. } => (shots.len(), *hidden).hash(&mut h),
    }
    h.finish()
}

fn opencode_config_file() -> Option<PathBuf> {
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(|home| PathBuf::from(home).join(".config"))
        })?;
    opencode_config_at(&config_home.join("opencode"))
}

fn opencode_config_at(dir: &Path) -> Option<PathBuf> {
    ["opencode.jsonc", "opencode.json"]
        .into_iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
}

fn opencode_project_config(cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors()
        .find_map(|dir| opencode_config_at(&dir.join(".opencode")))
        .or_else(|| cwd.ancestors().find_map(opencode_config_at))
}

static PENDING_INSERT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn truncate_chars(s: &str, max: usize) -> String {
    let mut out: String = s.chars().take(max).collect();
    if s.chars().count() > max {
        out.push_str("...");
    }
    out
}

fn summarize_turn_progress(items: &[Item], changes: &[Change]) -> String {
    let mut lines = Vec::new();
    for item in items.iter().rev() {
        if let Item::Plan(entries) = item {
            if !entries.is_empty() {
                lines.push("Plan state:".to_string());
                for (step, st) in entries.iter().take(12) {
                    let mark = match st.as_str() {
                        "completed" => "done",
                        "in_progress" => "in_progress",
                        _ => "pending",
                    };
                    lines.push(format!("  - [{mark}] {}", truncate_chars(step.trim(), 140)));
                }
            }
            break;
        }
    }
    let tools: Vec<String> = items
        .iter()
        .filter_map(|i| match i {
            Item::Tool { title, status, .. } => Some(format!(
                "  - [{status}] {}",
                truncate_chars(title.trim(), 120)
            )),
            _ => None,
        })
        .collect();
    if !tools.is_empty() {
        lines.push("Tool actions so far:".to_string());
        for t in tools.iter().rev().take(10).rev() {
            lines.push(t.clone());
        }
    }
    if !changes.is_empty() {
        let names: Vec<String> = changes
            .iter()
            .take(12)
            .map(|ch| {
                let n = ch
                    .path
                    .file_name()
                    .map(|x| x.to_string_lossy().into_owned())
                    .unwrap_or_default();
                format!("{n} (+{}/-{})", ch.added, ch.removed)
            })
            .collect();
        lines.push(format!("Modified files: {}", names.join(", ")));
    }
    if let Some(partial) = items.iter().rev().find_map(|i| match i {
        Item::Text(t) if !t.trim().is_empty() => Some(t.trim()),
        _ => None,
    }) {
        lines.push(format!(
            "Last assistant output before pause: {}",
            truncate_chars(partial, 500)
        ));
    }
    if lines.is_empty() {
        "Started analyzing the request; no tool calls or edits completed yet.".to_string()
    } else {
        lines.join("\n")
    }
}

fn build_steer_prompt(new_text: &str, interrupted: Option<&InterruptedTask>) -> String {
    let Some(prev) = interrupted else {
        return new_text.to_string();
    };
    format!(
        "[Priority interruption]\n\
         The user force-sent a new message while you were still working on an earlier task.\n\
         1. First, answer or complete the user's NEW request below.\n\
         2. Next, check the paused task context below:\n\
            - If that earlier task is still unfinished and not replaced by the new request, resume it from the completed progress below and finish it completely.\n\
            - If that earlier task was already finished or is no longer needed, do not redo or continue it.\n\n\
         <paused_task>\n\
         Original request: {}\n\
         Progress before pause:\n\
         {}\n\
         </paused_task>\n\n\
         <new_request>\n\
         {}\n\
         </new_request>",
        prev.user_prompt, prev.progress, new_text
    )
}

fn path_within_roots(path: &Path, roots: &[PathBuf]) -> bool {
    // Resolve via the nearest existing ancestor so new files inside the workspace pass while `..` escapes fail.
    let mut cur = path;
    let mut tail: Vec<&std::ffi::OsStr> = Vec::new();
    let resolved = loop {
        if cur.exists() {
            let Ok(mut base) = std::fs::canonicalize(cur) else {
                return false;
            };
            for part in tail.into_iter().rev() {
                if part == ".." {
                    return false;
                }
                base.push(part);
            }
            break base;
        }
        let Some(name) = cur.file_name() else {
            return false;
        };
        tail.push(name);
        let Some(parent) = cur.parent() else {
            return false;
        };
        cur = parent;
    };
    roots
        .iter()
        .any(|r| std::fs::canonicalize(r).is_ok_and(|cr| resolved.starts_with(&cr)))
}

#[cfg(test)]
mod tests {
    use super::{build_steer_prompt, model_groups, summarize_turn_progress, InterruptedTask, Item};

    #[test]
    fn opens_the_highest_priority_opencode_project_config() {
        let root = std::env::temp_dir().join(format!("fluxcode-config-{}", std::process::id()));
        let child = root.join("packages").join("app");
        let local_settings = child.join(".opencode");
        std::fs::create_dir_all(&local_settings).unwrap();
        let parent_settings = root.join(".opencode");
        std::fs::create_dir_all(&parent_settings).unwrap();
        let direct = child.join("opencode.jsonc");
        let parent = parent_settings.join("opencode.json");
        let closest = local_settings.join("opencode.jsonc");
        std::fs::write(&direct, "{}").unwrap();
        std::fs::write(&parent, "{}").unwrap();
        assert_eq!(super::opencode_project_config(&child), Some(parent));
        std::fs::write(&closest, "{}").unwrap();
        assert_eq!(super::opencode_project_config(&child), Some(closest));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn parses_boolean_config_and_sends_typed_value() {
        let option = super::ConfigOpt::from_acp(&serde_json::json!({
            "id": "brave_mode", "type": "boolean", "currentValue": false
        }))
        .unwrap();
        assert!(option.boolean);
        assert_eq!(option.name, "brave_mode");
        assert_eq!(
            super::config_option_params("s", &option.id, "true", option.boolean),
            serde_json::json!({"sessionId":"s","configId":"brave_mode","type":"boolean","value":true})
        );
        assert_eq!(
            super::config_option_params("s", "model", "true", false)["value"],
            "true"
        );
    }

    #[test]
    fn parses_model_specific_effort_and_grouped_reasoning_choices() {
        let gemini = super::ConfigOpt::from_acp(&serde_json::json!({
            "id": "effort", "category": "thought_level", "currentValue": "default",
            "options": [{"value": "none", "name": "None"}, {"value": "max", "name": "Max"},
                        {"value": "default", "name": "Default"}]
        }))
        .unwrap();
        assert_eq!(gemini.current_name(), "Default");
        assert_eq!(gemini.choices.len(), 3);
        assert!(!gemini.choices.iter().any(|choice| choice.0 == "medium"));

        let external = super::ConfigOpt::from_acp(&serde_json::json!({
            "id": "reasoningEffort", "type": "select", "currentValue": "high",
            "options": [{"group": "Reasoning", "options": [
                {"value": "low", "name": "Low"}, {"value": "high", "description": "Think longer"}
            ]}]
        }))
        .unwrap();
        assert_eq!(external.category, "thought_level");
        assert_eq!(external.id, "reasoningEffort");
        assert_eq!(external.current_name(), "high");
        assert_eq!(external.choices[1].2, "Think longer");
    }

    #[test]
    fn steer_prompt_wraps_only_unfinished_interrupted_task() {
        assert_eq!(build_steer_prompt("cek browser", None), "cek browser");
        let prev = InterruptedTask {
            user_prompt: "obfuscate script.js".into(),
            progress: summarize_turn_progress(
                &[
                    Item::User("obfuscate script.js".into()),
                    Item::Tool {
                        id: "1".into(),
                        title: "Read script.js".into(),
                        status: "completed".into(),
                        kind: "read".into(),
                    },
                    Item::Text("Checking JS parser availability.".into()),
                ],
                &[],
            ),
        };
        let out = build_steer_prompt("buat kontrol browser ga?", Some(&prev));
        assert!(out.contains("<paused_task>"));
        assert!(out.contains("obfuscate script.js"));
        assert!(out.contains("[completed] Read script.js"));
        assert!(out.contains("buat kontrol browser ga?"));
        assert!(out.contains("do not redo or continue it"));
    }

    #[test]
    fn before_an_edit() {
        use super::before_edit;
        assert_eq!(
            before_edit(Some("a\nold\nb".into()), Some("old"), "new").as_deref(),
            Some("a\nold\nb")
        );
        assert_eq!(
            before_edit(Some("a\nnew\nb".into()), Some("old"), "new").as_deref(),
            Some("a\nold\nb")
        );
        assert_eq!(before_edit(Some("x".into()), None, "x"), None);
        assert_eq!(before_edit(None, None, "x"), None);
    }

    #[test]
    fn groups_free_models_first() {
        let c = |v: &str, n: &str| (v.to_string(), n.to_string(), String::new());
        let g = model_groups(&[
            c("claude-agent/sonnet", "claude-agent/Sonnet 5.5"),
            c("my-ai-gweh/SigmaBoy", "my-ai-gweh/SigmaBoy"),
            c("opencode/big-pickle", "opencode/Big Pickle"),
            c("opencode/glm-5.3-flash-free", "opencode/GLM-5.3-Flash Free"),
        ]);
        assert_eq!(g[0].0, "free");
        assert_eq!(
            g[0].1,
            vec![(
                "opencode/glm-5.3-flash-free".to_string(),
                "GLM-5.3-Flash".to_string()
            )]
        );
        assert_eq!(
            g.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(),
            vec!["free", "claude-agent", "my-ai-gweh", "opencode"]
        );
        assert_eq!(g[1].1[0].1, "Sonnet 5.5");
    }

    #[test]
    fn agent_path_containment_blocks_escape_and_allows_new_files_in_root() {
        let base = std::env::temp_dir().join(format!("fx-agent-contain-{}", std::process::id()));
        let ws = base.join("workspace");
        let outside = base.join("outside.txt");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(ws.join("src")).unwrap();
        std::fs::write(&outside, "secret").unwrap();
        let roots = vec![ws.clone()];

        assert!(super::path_within_roots(
            &ws.join("src/new_file.rs"),
            &roots
        ));
        assert!(!super::path_within_roots(&outside, &roots));
        assert!(!super::path_within_roots(
            &ws.join("../outside.txt"),
            &roots
        ));
        assert!(!super::path_within_roots(
            &ws.join("src/../../outside.txt"),
            &roots
        ));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn prompt_watchdog_recovers_once_after_idle() {
        use super::{prompt_watchdog_action as action, PromptWatchdogAction::*};
        use std::time::Duration;

        let before_timeout = Duration::from_secs(29);
        let timeout = Duration::from_secs(30);
        assert_eq!(action(false, true, before_timeout, false, false, 0), Wait);
        assert_eq!(action(false, true, timeout, false, false, 0), Retry);
        assert_eq!(action(false, false, before_timeout, false, false, 1), Wait);
        assert_eq!(action(false, false, timeout, false, false, 1), Stop);
        assert_eq!(action(false, false, timeout, false, false, 0), Wait);
        assert_eq!(action(false, true, timeout, false, true, 0), Wait);
        assert_eq!(action(false, true, timeout, true, false, 0), Wait);
        assert_eq!(action(true, true, timeout, true, false, 0), Stop);
    }

    #[test]
    fn send_routing_handles_cold_start_missing_session_and_dead_idle_process() {
        use super::{route_send, startup_opts_advance, SendRoute, Status};
        assert_eq!(
            route_send(&Status::Off, false, false, false, false),
            SendRoute::StartFresh
        );
        assert_eq!(
            route_send(&Status::Error("boom".into()), false, false, false, false),
            SendRoute::StartFresh
        );
        assert_eq!(
            route_send(&Status::Ready, true, true, true, false),
            SendRoute::DispatchNow
        );
        assert_eq!(
            route_send(&Status::Ready, true, true, false, false),
            SendRoute::RecoverAndStart
        );
        assert_eq!(
            route_send(&Status::Ready, false, true, true, false),
            SendRoute::NewSessionOnLiveProc
        );
        assert_eq!(
            route_send(&Status::Ready, false, true, false, false),
            SendRoute::RecoverAndStart
        );
        // Preflight phase has no proc_id yet and must keep waiting instead of double-starting.
        assert_eq!(
            route_send(&Status::Starting, false, false, false, false),
            SendRoute::WaitInQueue
        );
        assert_eq!(
            route_send(&Status::Starting, false, true, false, false),
            SendRoute::RecoverAndStart
        );
        assert_eq!(
            route_send(&Status::Busy, true, true, true, false),
            SendRoute::WaitInQueue
        );
        assert_eq!(
            route_send(&Status::Busy, true, true, true, true),
            SendRoute::SteerBusy
        );
        assert_eq!(
            route_send(&Status::Busy, true, true, false, false),
            SendRoute::RecoverAndStart
        );

        let mut pending = 2u8;
        pending = startup_opts_advance(pending, false);
        assert_eq!(pending, 1);
        pending = startup_opts_advance(pending, true);
        assert_eq!(pending, 1);
        pending = startup_opts_advance(pending, false);
        assert_eq!(pending, 0);
    }
}
