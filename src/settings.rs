use crate::i18n::tr;
use crate::scene::Scene;
use crate::theme::{self, c, GlassExt, UiSize, Visibility, PALETTES};
use crate::workbench::{ScrollTarget, Workbench};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    popover::Popover,
    v_flex, Icon, Selectable, Sizable,
};
use gpui_kit::{prelude::FluentBuilder, *};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

const REPO_URL: &str = "https://github.com/JashanSingla/tavrynecode";
const ISSUES_URL: &str = "https://github.com/JashanSingla/tavrynecode/issues/new/choose";
pub(crate) const CHANGELOG_URL: &str = "https://github.com/JashanSingla/tavrynecode/blob/main/CHANGELOG.md";

pub(crate) fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("TavryneCode-GPUI")
}

pub(crate) fn load_json<T: for<'a> Deserialize<'a> + Default>(name: &str) -> T {
    std::fs::read_to_string(config_dir().join(name))
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

pub(crate) fn save_json<T: Serialize>(name: &str, value: &T) {
    let dir = config_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(s) = serde_json::to_string_pretty(value) {
        let _ = std::fs::write(dir.join(name), s);
    }
}

pub(crate) const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];

const SETTINGS_REV: u32 = 3;

fn deserialize_scene<'de, D: serde::Deserializer<'de>>(de: D) -> Result<String, D::Error> {
    let id = String::deserialize(de)?;
    match id.as_str() {
        "sky" | "ocean" | "river" | "beach" | "mountains" | "anime" | "aurora" | "rain"
        | "snow" | "desert" | "forest" | "space" => Ok(Scene::DEFAULT.id().into()),
        _ => Ok(id),
    }
}

fn default_true() -> bool {
    true
}

fn default_line_height() -> f32 {
    1.5
}

fn default_flow_browser() -> String {
    "auto".into()
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub font_size: f32,
    pub font_family: SharedString,
    pub tab_size: usize,
    pub word_wrap: bool,
    pub show_whitespace: bool,
    pub auto_save: bool,
    pub agent_auto_approve: bool,
    pub theme: String,
    pub icon_theme: String,
    pub bg_image: Option<PathBuf>,
    pub bg_visibility: Visibility,
    pub ui_size: UiSize,
    pub agent_right: bool,
    #[serde(default)]
    pub sidebar_right: bool,
    #[serde(default = "default_true")]
    pub show_status_bar: bool,
    #[serde(default = "default_true")]
    pub show_breadcrumbs: bool,
    #[serde(default = "default_true")]
    pub show_tab_close_button: bool,
    #[serde(default = "default_line_height")]
    pub editor_line_height: f32,
    #[serde(default = "default_true")]
    pub show_activity_bar: bool,
    #[serde(default)]
    pub compact_mode: bool,
    pub right_views: Vec<String>,
    #[serde(default)]
    pub left_views: Vec<String>,
    pub glass: bool,
    pub saver_packs: Vec<String>,
    pub saver_level: String,
    pub saver_compact: bool,
    pub saver_compact_at: u8,
    pub resume_at_reset: bool,
    #[serde(deserialize_with = "deserialize_scene")]
    pub bg_scene: String,
    pub agent_follow_edits: bool,
    pub agent_accounts: Vec<crate::agent::worktree::Account>,
    pub agent_account: std::collections::HashMap<String, String>,
    pub agent_cli: String,
    pub agent_idle_min: u32,
    pub language: String,
    pub agent_options: std::collections::HashMap<String, String>,
    pub agent_access: String,
    pub agent_access_off: String,
    pub agent_notify: bool,
    pub agent_browser: String,
    pub agent_browser_headless: bool,
    pub extensions: Vec<String>,
    pub open_vsx: bool,
    pub agent_hint: u8,
    pub chat_view: String,
    pub full_left_w: f32,
    pub full_right_w: f32,
    pub chat_show_all: bool,
    pub chat_collapsed: Vec<String>,
    pub update_check: bool,
    pub wsl_helper: bool,
    #[cfg(feature = "embedded-preview")]
    #[serde(default = "default_true")]
    pub preview_webview_notice: bool,
    pub line_numbers: bool,
    pub folding: bool,
    pub auto_close: bool,
    pub smart_indent: bool,
    pub cursor_padding: u32,
    pub scroll_past_end: bool,
    pub scroll_sensitivity: f32,
    #[serde(default = "default_true")]
    pub copilot: bool,
    #[serde(default = "default_true")]
    pub agent_gflow_mcp: bool,
    #[serde(default = "default_true")]
    pub agent_gflow_sync: bool,
    #[serde(default = "default_flow_browser")]
    pub agent_gflow_browser: String,
    pub last_build: String,
    #[serde(default)]
    pub rev: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            font_size: 15.,
            font_family: "Cascadia Code".into(),
            tab_size: 4,
            word_wrap: false,
            show_whitespace: false,
            auto_save: true,
            agent_auto_approve: false,
            theme: PALETTES[0].id.into(),
            icon_theme: crate::ext::vsx_icons::MATERIAL_ID.into(),
            bg_image: None,
            bg_visibility: Visibility::default(),
            ui_size: UiSize::default(),
            agent_right: true,
            sidebar_right: false,
            show_status_bar: true,
            show_breadcrumbs: true,
            show_tab_close_button: true,
            editor_line_height: default_line_height(),
            show_activity_bar: true,
            compact_mode: false,
            right_views: Vec::new(),
            left_views: Vec::new(),
            glass: false,
            saver_packs: Vec::new(),
            saver_level: "full".into(),
            saver_compact: true,
            saver_compact_at: 70,
            resume_at_reset: false,
            bg_scene: Scene::DEFAULT.id().into(),
            agent_follow_edits: true,
            agent_accounts: Vec::new(),
            agent_account: Default::default(),
            agent_cli: "auto".into(),
            agent_idle_min: 0,
            language: "auto".into(),
            agent_options: Default::default(),
            agent_access: String::new(),
            agent_access_off: "write".into(),
            agent_notify: true,
            agent_browser: "auto".into(),
            agent_browser_headless: false,
            extensions: crate::ext::default_installed(),
            open_vsx: false,
            agent_hint: 0,
            chat_view: String::new(),
            full_left_w: 0.,
            full_right_w: 0.,
            chat_show_all: false,
            chat_collapsed: Vec::new(),
            update_check: true,
            wsl_helper: false,
            #[cfg(feature = "embedded-preview")]
            preview_webview_notice: true,
            line_numbers: true,
            folding: true,
            auto_close: true,
            smart_indent: true,
            cursor_padding: 0,
            scroll_past_end: true,
            scroll_sensitivity: 1.,
            copilot: true,
            agent_gflow_mcp: true,
            agent_gflow_sync: true,
            agent_gflow_browser: default_flow_browser(),
            last_build: String::new(),
            rev: SETTINGS_REV,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        EXISTED.get_or_init(|| config_dir().join("settings.json").is_file());
        let mut s: Self = load_json("settings.json");
        if s.rev < 1 {
            s.show_whitespace = false;
        }
        if s.rev < 2 && s.agent_idle_min == 10 {
            // Replaced auto-stop default with non-destructive idle Working Set cooling + EcoQoS.
            s.agent_idle_min = 0;
        }
        if s.agent_cli == "opencode" {
            s.agent_cli = "opencode-v2".into();
            s.agent_options = std::mem::take(&mut s.agent_options)
                .into_iter()
                .map(|(k, v)| match k.strip_prefix("opencode:") {
                    Some(rest) => (format!("opencode-v2:{rest}"), v),
                    None => (k, v),
                })
                .collect();
            s.save();
        }
        let normalized_icon = crate::ext::vsx_icons::normalize_id(&s.icon_theme).to_string();
        if s.icon_theme != normalized_icon {
            s.icon_theme = normalized_icon;
            s.save();
        }
        if s.rev < SETTINGS_REV {
            s.rev = SETTINGS_REV;
            s.save();
        }
        s
    }
    pub fn save(&self) {
        save_json("settings.json", self);
    }
    pub fn access(&self) -> &str {
        match self.agent_access.as_str() {
            "read" | "write" | "full" => &self.agent_access,
            _ if self.agent_auto_approve => "full",
            _ => "write",
        }
    }

    pub fn access_off(&self) -> &'static str {
        if self.agent_access_off == "read" {
            "read"
        } else {
            "write"
        }
    }

    /// A hand-edited settings.json can hold anything; NaN falls back to the default step.
    pub fn scroll_speed(&self) -> f32 {
        if self.scroll_sensitivity.is_finite() {
            self.scroll_sensitivity.clamp(0.5, 3.0)
        } else {
            1.
        }
    }

    pub fn background(&self) -> Option<&Path> {
        self.bg_image.as_deref().filter(|p| p.is_file())
    }

    pub fn scene(&self) -> Option<crate::scene::Scene> {
        if self.background().is_some() {
            return None;
        }
        crate::scene::Scene::from_id(&self.bg_scene)
    }

    pub fn backdrop_visibility(&self) -> Option<Visibility> {
        (self.background().is_some() || self.scene().is_some()).then_some(self.bg_visibility)
    }

    pub fn apply_backdrop(&self) {
        crate::theme::set(&self.theme, self.backdrop_visibility());
        crate::theme::set_glass(self.glass);
        crate::scene::set(self.scene());
        crate::theme::set_scene_backdrop(self.scene().is_some());
        let _ = crate::ext::vsx_icons::set_active(&self.icon_theme);
    }

    pub fn reset_appearance(&mut self) {
        let def = Self::default();
        self.theme = def.theme;
        self.icon_theme = def.icon_theme;
        self.language = def.language;
        self.ui_size = def.ui_size;
        self.sidebar_right = def.sidebar_right;
        self.show_status_bar = def.show_status_bar;
        self.show_breadcrumbs = def.show_breadcrumbs;
        self.show_tab_close_button = def.show_tab_close_button;
        self.show_activity_bar = def.show_activity_bar;
        self.compact_mode = def.compact_mode;
        self.bg_image = def.bg_image;
        self.bg_visibility = def.bg_visibility;
        self.glass = def.glass;
        self.bg_scene = def.bg_scene;
    }

    pub fn reset_editor(&mut self) {
        let def = Self::default();
        self.font_size = def.font_size;
        self.editor_line_height = def.editor_line_height;
        self.font_family = def.font_family;
        self.tab_size = def.tab_size;
        self.word_wrap = def.word_wrap;
        self.show_whitespace = def.show_whitespace;
        self.auto_save = def.auto_save;
        self.line_numbers = def.line_numbers;
        self.folding = def.folding;
        self.auto_close = def.auto_close;
        self.smart_indent = def.smart_indent;
        self.cursor_padding = def.cursor_padding;
        self.scroll_past_end = def.scroll_past_end;
        self.scroll_sensitivity = def.scroll_sensitivity;
        self.copilot = def.copilot;
        self.open_vsx = def.open_vsx;
    }
}

static EXISTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

pub fn existed_before_start() -> bool {
    EXISTED.get().copied().unwrap_or(false)
}

#[derive(Clone, Copy)]
pub struct EditorOpts {
    pub line_numbers: bool,
    folding: bool,
    auto_close: bool,
    smart_indent: bool,
    cursor_padding: u32,
    scroll_past_end: bool,
}

impl EditorOpts {
    pub fn of(s: &Settings) -> Self {
        Self {
            line_numbers: s.line_numbers,
            folding: s.folding,
            auto_close: s.auto_close,
            smart_indent: s.smart_indent,
            cursor_padding: s.cursor_padding,
            scroll_past_end: s.scroll_past_end,
        }
    }

    pub fn apply(
        self,
        e: &mut gpui_kit::component::input::EditorState,
        window: &mut Window,
        cx: &mut Context<gpui_kit::component::input::EditorState>,
    ) {
        e.set_line_number(self.line_numbers, window, cx);
        e.set_scrollbar_renderer(if self.line_numbers {
            Some(std::rc::Rc::new(theme::editor_scrollbar))
        } else {
            None
        });
        e.set_folding(self.folding, window, cx);
        e.set_auto_close(self.auto_close, window, cx);
        e.set_smart_indent(self.smart_indent, window, cx);
        e.set_cursor_surrounding_lines(
            (self.cursor_padding > 0).then_some(self.cursor_padding as usize),
            window,
            cx,
        );
        e.set_scroll_beyond_last_line(
            if self.scroll_past_end { None } else { Some(0) },
            window,
            cx,
        );
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Session {
    pub root: Option<PathBuf>,
    pub extra: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
    pub active: Option<usize>,
    pub agent_open: bool,
    pub agent_full: bool,
    pub active_chat_id: Option<u64>,
    pub agent_draft: String,
}

impl Session {
    pub fn load() -> Self {
        load_json("session.json")
    }
    pub fn save(&self) {
        save_json("session.json", self);
    }
}

const UPDATE_RESUME_FILE: &str = "update-resume.json";
const UPDATE_RESUME_MAX_AGE_MS: u64 = 10 * 60 * 1000;

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct DirtyDocDraft {
    pub path: PathBuf,
    pub text: String,
    pub line: u32,
    pub col: u32,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct UpdateResume {
    pub created_ms: u64,
    pub agent_open: bool,
    pub agent_full: bool,
    pub sidebar_open: bool,
    pub panel_open: bool,
    pub active_chat_id: Option<u64>,
    pub agent_draft: String,
    pub agent_attachments: Vec<PathBuf>,
    pub agent_queue: Vec<(String, Vec<PathBuf>)>,
    pub resume_prompt: Option<String>,
    pub dirty_docs: Vec<DirtyDocDraft>,
    pub local_servers: Vec<crate::local_server::SavedServer>,
}

fn unix_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl UpdateResume {
    pub fn save(&self) {
        save_json(UPDATE_RESUME_FILE, self);
    }

    pub fn clear() {
        let _ = std::fs::remove_file(config_dir().join(UPDATE_RESUME_FILE));
    }

    pub fn take() -> Option<Self> {
        Self::take_in(&config_dir(), unix_now_ms())
    }

    fn take_in(dir: &Path, now_ms: u64) -> Option<Self> {
        let path = dir.join(UPDATE_RESUME_FILE);
        let raw = std::fs::read_to_string(&path).ok()?;
        let _ = std::fs::remove_file(&path);
        let parsed: Self = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
        if parsed.created_ms == 0 || now_ms.saturating_sub(parsed.created_ms) > UPDATE_RESUME_MAX_AGE_MS {
            return None;
        }
        Some(parsed)
    }
}

const SETTINGS_SCROLL_KEY: u64 = 0x5E77_1A65;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ThemeSnapshot {
    pub theme: String,
}

fn step_theme_sel(cur: usize, len: usize, delta: isize) -> usize {
    if len == 0 {
        return 0;
    }
    (cur as isize + delta).rem_euclid(len as isize) as usize
}

fn matches_query(query: &str, haystack: &[&str]) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    q.split_whitespace()
        .all(|tok| haystack.iter().any(|h| h.to_lowercase().contains(tok)))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavGroup {
    Workspace,
    Ai,
    System,
    App,
}

impl NavGroup {
    const ALL: [Self; 4] = [Self::Workspace, Self::Ai, Self::System, Self::App];

    fn label(self) -> &'static str {
        match self {
            Self::Workspace => "Workspace",
            Self::Ai => "AI & accounts",
            Self::System => "System",
            Self::App => "Application",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsSection {
    Appearance,
    Editor,
    Wsl,
    Windows,
    Agents,
    SoulFiles,
    Shortcuts,
    Updates,
    About,
}

impl SettingsSection {
    pub(crate) const ALL: [SettingsSection; 9] = [
        SettingsSection::Appearance,
        SettingsSection::Editor,
        SettingsSection::Agents,
        SettingsSection::SoulFiles,
        SettingsSection::Wsl,
        SettingsSection::Windows,
        SettingsSection::Shortcuts,
        SettingsSection::Updates,
        SettingsSection::About,
    ];

    fn group(self) -> NavGroup {
        match self {
            Self::Appearance | Self::Editor => NavGroup::Workspace,
            Self::Agents | Self::SoulFiles => NavGroup::Ai,
            Self::Wsl | Self::Windows => NavGroup::System,
            Self::Shortcuts | Self::Updates | Self::About => NavGroup::App,
        }
    }

    fn icon(self) -> Icon {
        use gpui_kit::{assets::IconName as A, component::IconName as C};
        match self {
            Self::Appearance => Icon::new(C::Eye),
            Self::Editor => Icon::new(C::FileText),
            Self::Agents => Icon::new(C::Bot),
            Self::SoulFiles => Icon::new(A::ScrollText),
            Self::Wsl => Icon::new(C::SquareTerminal),
            Self::Windows => Icon::new(C::WindowMaximize),
            Self::Shortcuts => Icon::new(A::TextCursorInput),
            Self::Updates => Icon::new(C::RefreshCw),
            Self::About => Icon::new(C::Info),
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "Appearance",
            SettingsSection::Editor => "Editor",
            SettingsSection::Wsl => "WSL",
            SettingsSection::Windows => "Windows",
            SettingsSection::Agents => "AI agents and GitHub",
            SettingsSection::SoulFiles => "Agent instructions (soul files)",
            SettingsSection::Shortcuts => "Keyboard shortcuts",
            SettingsSection::Updates => "Updates",
            SettingsSection::About => "About Tavryne Code",
        }
    }

    pub(crate) fn nav_label(self) -> &'static str {
        match self {
            SettingsSection::SoulFiles => "Agent instructions",
            s => s.title(),
        }
    }

    pub(crate) fn description(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "Theme, language, interface size, and the picture behind the panels.",
            SettingsSection::Editor => "Font, wrapping, line numbers, and the Copilot suggestions the editor shows as you type.",
            SettingsSection::Wsl => "Read folders inside a WSL distro through a helper, instead of the slow Windows share.",
            SettingsSection::Windows => "How Tavryne Code shows up in Windows Explorer.",
            SettingsSection::Agents => "What the agent may do, how it docks, and the GitHub and Copilot sign-ins.",
            SettingsSection::SoulFiles => "The files each installed agent reads for its standing instructions and character. Open one to read or edit it; a missing one can be created empty.",
            SettingsSection::Shortcuts => "VS Code's keys. Ctrl+Shift+P (or F1) opens every command with its keys; type to filter.",
            SettingsSection::Updates => "Check for new pre-release builds and whether Tavryne Code looks for them.",
            SettingsSection::About => "What Tavryne Code is, where its code lives, and how to report a problem.",
        }
    }

    pub(crate) fn modified(self, w: &Workbench) -> bool {
        let s = &w.settings;
        let def = Settings::default();
        match self {
            SettingsSection::Appearance => {
                s.theme != def.theme
                    || s.icon_theme != def.icon_theme
                    || s.language != def.language
                    || s.ui_size != def.ui_size
                    || s.sidebar_right != def.sidebar_right
                    || s.show_status_bar != def.show_status_bar
                    || s.show_breadcrumbs != def.show_breadcrumbs
                    || s.show_tab_close_button != def.show_tab_close_button
                    || s.show_activity_bar != def.show_activity_bar
                    || s.compact_mode != def.compact_mode
                    || s.bg_image.is_some()
                    || s.bg_visibility != def.bg_visibility
                    || s.glass != def.glass
                    || s.bg_scene != def.bg_scene
            }
            SettingsSection::Editor => {
                s.font_size != def.font_size
                    || s.editor_line_height != def.editor_line_height
                    || s.tab_size != def.tab_size
                    || s.word_wrap != def.word_wrap
                    || s.show_whitespace != def.show_whitespace
                    || s.auto_save != def.auto_save
                    || s.font_family != def.font_family
                    || s.line_numbers != def.line_numbers
                    || s.folding != def.folding
                    || s.auto_close != def.auto_close
                    || s.smart_indent != def.smart_indent
                    || s.cursor_padding != def.cursor_padding
                    || s.scroll_past_end != def.scroll_past_end
                    || s.scroll_sensitivity != def.scroll_sensitivity
                    || s.copilot != def.copilot
                    || s.open_vsx != def.open_vsx
            }
            SettingsSection::Wsl => s.wsl_helper,
            SettingsSection::Agents => {
                !s.agent_access.is_empty()
                    || s.agent_auto_approve
                    || s.agent_access_off != "write"
                    || s.agent_idle_min != 0
                    || !s.agent_right
                    || !s.agent_follow_edits
                    || w.github.is_some()
            }
            SettingsSection::Windows
            | SettingsSection::SoulFiles
            | SettingsSection::Shortcuts
            | SettingsSection::About => false,
            SettingsSection::Updates => !s.update_check,
        }
    }
}

struct SettingEntry {
    group: &'static str,
    title: &'static str,
    desc: SharedString,
    keywords: &'static str,
    stacked: bool,
    control: AnyElement,
}

impl SettingEntry {
    fn inline(
        group: &'static str,
        title: &'static str,
        desc: SharedString,
        keywords: &'static str,
        control: AnyElement,
    ) -> Self {
        Self {
            group,
            title,
            desc,
            keywords,
            stacked: false,
            control,
        }
    }

    fn stacked(
        group: &'static str,
        title: &'static str,
        desc: SharedString,
        keywords: &'static str,
        control: AnyElement,
    ) -> Self {
        Self {
            group,
            title,
            desc,
            keywords,
            stacked: true,
            control,
        }
    }

    fn render(self, compact: bool) -> AnyElement {
        if self.stacked || compact {
            settings_row_stacked(tr(self.title), self.desc, self.control)
        } else {
            settings_row_inline(tr(self.title), self.desc, self.control)
        }
    }
}

fn settings_row_inline(title: &'static str, desc: SharedString, control: AnyElement) -> AnyElement {
    h_flex()
        .w_full()
        .min_w_0()
        .py_3()
        .px_4()
        .gap_4()
        .items_center()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(theme::FG_STRONG))
                        .child(title),
                )
                .child(div().text_xs().text_color(c(theme::FG_MUTED)).child(desc)),
        )
        .child(div().flex_none().max_w_full().child(control))
        .into_any_element()
}

fn settings_row_stacked(
    title: &'static str,
    desc: SharedString,
    control: AnyElement,
) -> AnyElement {
    v_flex()
        .w_full()
        .py_3()
        .px_4()
        .gap_2p5()
        .child(
            v_flex()
                .w_full()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(theme::FG_STRONG))
                        .child(title),
                )
                .child(div().text_xs().text_color(c(theme::FG_MUTED)).child(desc)),
        )
        .child(h_flex().w_full().child(control))
        .into_any_element()
}

fn settings_card(rows: Vec<AnyElement>) -> AnyElement {
    let n = rows.len();
    v_flex()
        .w_full()
        .rounded(theme::u(8.))
        .border_1()
        .border_color(c(theme::BORDER))
        .bg(c(theme::BG_ELEVATED))
        .overflow_hidden()
        .children(rows.into_iter().enumerate().map(|(i, row)| {
            div()
                .when(i + 1 < n, |d| d.border_b_1().border_color(c(theme::BORDER)))
                .child(row)
        }))
        .into_any_element()
}

fn settings_group(label: &'static str, rows: Vec<AnyElement>) -> AnyElement {
    v_flex()
        .w_full()
        .gap_2()
        .child(
            div()
                .px_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(theme::FG_MUTED))
                .child(tr(label)),
        )
        .child(settings_card(rows))
        .into_any_element()
}

fn settings_segmented(
    id: &'static str,
    items: impl IntoIterator<Item = crate::ui::SegItem>,
) -> AnyElement {
    crate::ui::SegmentedControl::new(id, items).into_any_element()
}

fn settings_pill(
    id: SharedString,
    label: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> crate::ui::SegItem {
    crate::ui::SegItem::new(id, label, active, on_click)
}

fn settings_switch(
    id: &'static str,
    label: &'static str,
    on: bool,
    cx: &mut Context<Workbench>,
    toggle: impl Fn(&mut Workbench, &mut Window, &mut Context<Workbench>) + 'static,
) -> AnyElement {
    crate::ui::McToggle::new(id)
        .checked(on)
        .accessibility_label(tr(label))
        .on_click(cx.listener(move |this, _: &bool, w, cx| toggle(this, w, cx)))
        .into_any_element()
}

fn settings_toggle(
    id: &'static str,
    label: &'static str,
    on: bool,
    cx: &mut Context<Workbench>,
    flip: fn(&mut Workbench),
) -> AnyElement {
    crate::ui::McToggle::new(id)
        .checked(on)
        .accessibility_label(tr(label))
        .on_click(cx.listener(move |this, _: &bool, w, cx| {
            flip(this);
            this.apply_settings(w, cx);
        }))
        .into_any_element()
}

fn settings_stepper(
    id: &'static str,
    value: String,
    can_dec: bool,
    can_inc: bool,
    cx: &mut Context<Workbench>,
    step: fn(&mut Workbench, i32),
) -> AnyElement {
    let step_btn = |ix: usize, lbl: &'static str, enabled: bool, delta: i32| {
        div()
            .id((id, ix))
            .flex_none()
            .size(theme::u(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::u(5.))
            .bg(c(theme::BG_ELEVATED))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(theme::FG_STRONG))
            .when(!enabled, |d| d.opacity(0.4).cursor_not_allowed())
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(c(theme::BG_HOVER)))
                    .active(|s| s.opacity(0.8))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        step(this, delta);
                        this.apply_settings(w, cx);
                    }))
            })
            .child(lbl)
    };
    h_flex()
        .flex_none()
        .items_center()
        .p(px(2.))
        .gap(px(2.))
        .rounded(theme::u(7.))
        .border_1()
        .border_color(c(theme::BORDER))
        .bg(c(theme::BG_SIDE))
        .child(step_btn(0, "-", can_dec, -1))
        .child(
            div()
                .min_w(theme::u(48.))
                .px_1p5()
                .text_center()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(theme::FG_STRONG))
                .child(value),
        )
        .child(step_btn(1, "+", can_inc, 1))
        .into_any_element()
}

fn scene_cards(content_w: f32, current: &str, cx: &mut Context<Workbench>) -> AnyElement {
    let preview_height = if content_w / theme::scale() < 290. {
        128.
    } else {
        172.
    };
    scene_card(Scene::DEFAULT, current, preview_height, cx).into_any_element()
}

fn scene_card(
    scene: Scene,
    current: &str,
    preview_height: f32,
    cx: &mut Context<Workbench>,
) -> Stateful<Div> {
    let label = tr(scene.label());
    let selected = current == scene.id();
    let select = move |this: &mut Workbench, w: &mut Window, cx: &mut Context<Workbench>| {
        this.settings.bg_scene = scene.id().into();
        this.apply_appearance(w, cx);
    };
    v_flex()
        .id(SharedString::from(format!("sc-{}", scene.id())))
        .w_full()
        .min_w_0()
        .rounded(theme::u(8.))
        .overflow_hidden()
        .cursor_pointer()
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(label)
        .aria_toggled(if selected {
            Toggled::True
        } else {
            Toggled::False
        })
        .border_2()
        .border_color(c(if selected {
            theme::ACCENT
        } else {
            theme::BORDER
        }))
        .bg(c(theme::BG_ELEVATED))
        .hover(|st| {
            st.border_color(c(theme::BORDER_STRONG))
                .bg(c(theme::BG_HOVER))
        })
        .active(|st| st.border_color(c(theme::ACCENT)).bg(c(theme::Tok::Select)))
        .focus_visible(|st| {
            st.border_color(c(theme::ACCENT_TEXT))
                .bg(c(theme::BG_HOVER))
        })
        .on_click(cx.listener(move |this, _, w, cx| select(this, w, cx)))
        .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, w, cx| {
            if matches!(ev.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                select(this, w, cx);
            }
        }))
        .child(
            div()
                .h(theme::u(preview_height))
                .w_full()
                .overflow_hidden()
                .child(crate::scene::preview(scene)),
        )
        .child(
            h_flex()
                .min_h(theme::u(42.))
                .px_2p5()
                .gap_2()
                .text_size(theme::u(14.))
                .text_color(c(theme::FG_STRONG))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(label),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(c(theme::FG_MUTED))
                        .child(tr("Default")),
                )
                .child(div().flex_1())
                .when(selected, |h| {
                    h.child(
                        Icon::new(gpui_kit::assets::IconName::Check)
                            .size(theme::u(14.))
                            .text_color(c(theme::ACCENT_TEXT)),
                    )
                }),
        )
}

pub(crate) fn theme_swatch(p: &theme::Palette) -> Div {
    let [surface, _, accent, _] = p.swatches();
    h_flex()
        .flex_none()
        .w(theme::u(22.))
        .h(theme::u(14.))
        .rounded(px(4.))
        .overflow_hidden()
        .border_1()
        .border_color(c(theme::BORDER_STRONG))
        .child(div().flex_1().h_full().bg(c(surface)))
        .child(div().w(theme::u(7.)).h_full().bg(c(accent)))
}

static THEME_FADE_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn start_theme_fade(weak: WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
    let gen = THEME_FADE_GEN
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        .wrapping_add(1);
    step_theme_fade(gen, weak, window, cx);
}

fn step_theme_fade(gen: u64, weak: WeakEntity<Workbench>, window: &mut Window, _cx: &mut App) {
    window.on_next_frame(move |window, cx| {
        if THEME_FADE_GEN.load(std::sync::atomic::Ordering::Relaxed) != gen
            || weak.upgrade().is_none()
        {
            return;
        }
        let more = theme::fading();
        theme::apply(cx);
        window.refresh();
        _ = weak.update(cx, |_, cx| cx.notify());
        if more {
            step_theme_fade(gen, weak, window, cx);
        }
    });
}

impl Workbench {
    pub(crate) fn apply_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.save();
        self.copilot.set_enabled(self.settings.copilot);
        self.kick_copilot(cx);
        crate::remote::set_helper_enabled(self.settings.wsl_helper);
        let m = &self.ext.market;
        if m.shown
            .as_ref()
            .is_some_and(|q| q.open_vsx != self.settings.open_vsx)
        {
            // The list on screen came from the other store: search again the next time it shows.
            m.kicked.set(false);
        }
        if self.settings.wsl_helper {
            if let Some(t) = &self.wsl {
                crate::remote::warm(&t.distro);
            }
        } else {
            crate::remote::drop_client();
        }
        if self.settings.agent_right && self.view == crate::workbench::SideView::Agent {
            self.view = crate::workbench::SideView::Explorer;
            self.agent_open = true;
            self.right_view = crate::workbench::SideView::Agent;
        }
        let (wrap, dots) = (self.settings.word_wrap, self.settings.show_whitespace);
        let opts = EditorOpts::of(&self.settings);
        for d in &self.docs {
            let Some(ed) = &d.editor else { continue };
            let wrap = if d.wrap_override.is_none() && d.complex {
                false
            } else {
                d.wraps(wrap)
            };
            let complex_or_ro = d.complex || d.read_only;
            ed.update(cx, |s, cx| {
                s.set_soft_wrap(wrap, window, cx);
                s.set_show_whitespaces(dots && !d.read_only, window, cx);
                opts.apply(s, window, cx);
                if complex_or_ro {
                    s.set_folding(false, window, cx);
                }
            });
        }
        cx.notify();
    }

    pub(crate) fn apply_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.save();
        theme::set_ui_size(self.settings.ui_size);
        self.settings.apply_backdrop();
        theme::apply(cx);
        let p = theme::palette();
        self.native_webviews.set_background_rgb(p.side);
        self.ext_host
            .host
            .update_theme_css(crate::ext::webview_bridge::theme_css(p));
        self.ext_host
            .host
            .update_workspace(&self.roots(), p.dark, None);
        window.refresh();
        cx.notify();
    }

    pub(crate) fn committed_theme_id(&self) -> &str {
        self.theme_preview_origin
            .as_ref()
            .map(|o| o.theme.as_str())
            .unwrap_or(self.settings.theme.as_str())
    }

    pub(crate) fn begin_theme_preview(&mut self) {
        if self.theme_preview_origin.is_none() {
            self.theme_preview_origin = Some(ThemeSnapshot {
                theme: self.settings.theme.clone(),
            });
        }
        let current = theme::palette().id;
        self.settings_theme_sel = theme::all()
            .iter()
            .position(|p| p.id == current)
            .unwrap_or(0);
        self.settings_theme_anim = self.settings_theme_anim.wrapping_add(1);
    }

    pub(crate) fn preview_theme(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.theme_preview_origin.is_none() {
            self.begin_theme_preview();
        }
        let old = theme::palette();
        if old.id == id {
            return;
        }
        let snap = theme::snapshot_live();
        self.settings.theme = id.into();
        self.settings.apply_backdrop();
        if !cx.reduce_motion() {
            theme::fade_from_snapshot(snap, theme::HOVER_FADE, true);
            start_theme_fade(cx.entity().downgrade(), window, cx);
        }
        theme::apply(cx);
        window.refresh();
        cx.notify();
    }

    pub(crate) fn cancel_theme_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(orig) = self.theme_preview_origin.take() else {
            return;
        };
        if self.settings.theme == orig.theme {
            return;
        }
        let snap = theme::snapshot_live();
        self.settings.theme = orig.theme;
        self.settings.apply_backdrop();
        if !cx.reduce_motion() {
            theme::fade_from_snapshot(snap, theme::HOVER_FADE, true);
            start_theme_fade(cx.entity().downgrade(), window, cx);
        }
        theme::apply(cx);
        window.refresh();
        cx.notify();
    }

    pub(crate) fn commit_theme(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_preview_origin = None;
        if theme::palette().id == id && self.settings.theme == id {
            self.settings.save();
            let name = theme::find(id).map_or("", |p| p.name);
            self.status = crate::trf!("Color theme: {name}"; name => name).into();
            cx.notify();
            return;
        }
        self.set_theme(id, window, cx);
    }

    pub(crate) fn set_theme(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_preview_origin = None;
        let old = theme::palette();
        let snap = theme::snapshot_live();
        self.settings.theme = id.into();
        if old.id != id && !cx.reduce_motion() {
            theme::fade_from_snapshot(snap, theme::FADE, false);
            start_theme_fade(cx.entity().downgrade(), window, cx);
        }
        self.apply_appearance(window, cx);
        let name = theme::find(id).map_or("", |p| p.name);
        self.status = crate::trf!("Color theme: {name}"; name => name).into();
    }

    pub(crate) fn set_icon_theme(&mut self, id: &str, cx: &mut Context<Self>) {
        let label = match crate::ext::vsx_icons::set_active(id) {
            Ok(Some(label)) => {
                self.settings.icon_theme = crate::ext::vsx_icons::active_id();
                label
            }
            Ok(None) => {
                self.settings.icon_theme = crate::ext::vsx_icons::active_id();
                crate::ext::vsx_icons::active_label()
            }
            Err(e) => {
                self.settings.icon_theme = crate::ext::vsx_icons::active_id();
                self.settings.save();
                self.status = e.into();
                cx.notify();
                return;
            }
        };
        self.settings.save();
        self.status = crate::trf!("File icon theme: {name}"; name => label).into();
        cx.notify();
    }

    fn render_theme_dropdown(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let active = theme::palette();
        let committed = self.committed_theme_id().to_string();
        let open = self.settings_theme_open;
        let anim_seq = self.settings_theme_anim;
        let sel = self.settings_theme_sel;
        let focus = self.settings_theme_focus.clone();
        let weak_open = cx.entity().downgrade();
        let weak_content = cx.entity().downgrade();
        let trigger = Button::new("settings-theme-trigger")
            .outline()
            .small()
            .dropdown_caret(true)
            .selected(open)
            .when(compact, |b| b.w_full())
            .when(!compact, |b| b.w(theme::u(220.)))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .child(theme_swatch(active))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_left()
                            .font_weight(FontWeight::MEDIUM)
                            .child(active.name),
                    ),
            );
        Popover::new("settings-theme-dd")
            .anchor(if compact {
                Anchor::TopLeft
            } else {
                Anchor::TopRight
            })
            .open(open)
            .track_focus(&focus)
            .appearance(false)
            .when(compact, |p| {
                p.trigger_style(StyleRefinement::default().w_full())
            })
            .on_open_change(move |next_open, window, cx| {
                _ = weak_open.update(cx, |this, cx| {
                    this.settings_theme_open = *next_open;
                    if *next_open {
                        this.begin_theme_preview();
                    } else {
                        this.cancel_theme_preview(window, cx);
                    }
                    cx.notify();
                });
            })
            .trigger(trigger)
            .content(move |pop_state, _, cx| {
                let palettes = theme::all();
                let current_live = theme::palette().id;
                let pop_entity = cx.entity().downgrade();
                let weak_key = weak_content.clone();
                let pop_key = pop_entity.clone();
                let _ = pop_state;
                let mut list = v_flex()
                    .id("settings-theme-list")
                    .max_h(theme::u(340.))
                    .overflow_y_scroll()
                    .gap_0p5();
                for (i, p) in palettes.iter().enumerate() {
                    let id = p.id;
                    let is_committed = p.id == committed.as_str();
                    let is_live = p.id == current_live;
                    let is_sel = i == sel;
                    let weak_hov = weak_content.clone();
                    let weak_clk = weak_content.clone();
                    let pop_clk = pop_entity.clone();
                    list = list.child(
                        h_flex()
                            .id(("settings-theme-opt", i))
                            .w_full()
                            .min_w_0()
                            .h(theme::u(34.))
                            .px_2()
                            .gap_2p5()
                            .items_center()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .when(is_live || is_sel, |d| d.bg(c(theme::BG_HOVER)))
                            .hover(|d| d.bg(c(theme::BG_HOVER)))
                            .on_hover(move |entered: &bool, window, cx| {
                                if *entered {
                                    _ = weak_hov.update(cx, |this, cx| {
                                        this.settings_theme_sel = i;
                                        this.preview_theme(id, window, cx);
                                    });
                                }
                            })
                            .on_click(move |_, window, cx| {
                                _ = weak_clk.update(cx, |this, cx| {
                                    this.settings_theme_open = false;
                                    this.commit_theme(id, window, cx);
                                });
                                _ = pop_clk.update(cx, |st, cx| st.dismiss(window, cx));
                            })
                            .child(theme_swatch(p))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_sm()
                                            .font_weight(if is_committed {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(c(theme::FG_STRONG))
                                            .child(p.name),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_xs()
                                            .text_color(c(theme::FG_DIM))
                                            .child(tr(p.note)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .w(theme::u(14.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(is_committed, |d| {
                                        d.child(
                                            Icon::new(gpui_kit::assets::IconName::Check)
                                                .size(theme::u(13.))
                                                .text_color(c(theme::ACCENT_TEXT)),
                                        )
                                    }),
                            ),
                    );
                }
                let panel = v_flex()
                    .id("settings-theme-pop")
                    .key_context("ThemeDropdown")
                    .track_focus(&focus)
                    .w(theme::u(264.))
                    .max_w(relative(0.92))
                    .p_1p5()
                    .gap_1()
                    .glass_pop()
                    .occlude()
                    .on_key_down(move |e: &KeyDownEvent, window, cx| {
                        let list = theme::all();
                        match e.keystroke.key.as_str() {
                            "down" | "up" => {
                                cx.stop_propagation();
                                let delta = if e.keystroke.key == "down" { 1 } else { -1 };
                                _ = weak_key.update(cx, |this, cx| {
                                    let next =
                                        step_theme_sel(this.settings_theme_sel, list.len(), delta);
                                    this.settings_theme_sel = next;
                                    if let Some(p) = list.get(next) {
                                        this.preview_theme(p.id, window, cx);
                                    }
                                });
                            }
                            "enter" | "space" => {
                                cx.stop_propagation();
                                _ = weak_key.update(cx, |this, cx| {
                                    this.settings_theme_open = false;
                                    if let Some(p) = list.get(this.settings_theme_sel) {
                                        this.commit_theme(p.id, window, cx);
                                    }
                                });
                                _ = pop_key.update(cx, |st, cx| st.dismiss(window, cx));
                            }
                            "escape" => {
                                cx.stop_propagation();
                                _ = weak_key.update(cx, |this, cx| {
                                    this.settings_theme_open = false;
                                    this.cancel_theme_preview(window, cx);
                                });
                                _ = pop_key.update(cx, |st, cx| st.dismiss(window, cx));
                            }
                            _ => {}
                        }
                    })
                    .child(
                        div()
                            .px_2()
                            .pt_0p5()
                            .pb_0p5()
                            .text_xs()
                            .text_color(c(theme::FG_DIM))
                            .child(tr("Hover to preview")),
                    )
                    .child(list);
                if cx.reduce_motion() {
                    panel.into_any_element()
                } else {
                    panel
                        .with_animation(
                            SharedString::from(format!("settings-theme-in-{anim_seq}")),
                            Animation::new(Duration::from_millis(150))
                                .with_easing(gpui_kit::ease_out_quint()),
                            |el, t| el.opacity(0.2 + 0.8 * t).mt(px((1. - t) * -6.)),
                        )
                        .into_any_element()
                }
            })
            .into_any_element()
    }

    fn theme_setting_entry(&self, compact: bool, cx: &mut Context<Self>) -> SettingEntry {
        let active = theme::palette();
        let previewing = self
            .theme_preview_origin
            .as_ref()
            .is_some_and(|o| o.theme != active.id);
        let desc: SharedString = if previewing {
            crate::trf!("Previewing {name} · {note}"; name => active.name, note => tr(active.note))
                .into()
        } else {
            tr(active.note).into()
        };
        SettingEntry::inline(
            "Theme",
            "Color theme",
            desc,
            "theme color palette dark light TavryneDark TavryneCream TavryneMono TavryneRed TavryneBlue TavryneSky",
            self.render_theme_dropdown(compact, cx),
        )
    }

    fn render_icon_theme_dropdown(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let active_id = crate::ext::vsx_icons::active_id();
        let active_label = crate::ext::vsx_icons::active_label();
        let display: SharedString = active_label.into();
        let open = self.settings_icon_open;
        let focus = self.settings_icon_focus.clone();
        let weak_open = cx.entity().downgrade();
        let weak_content = cx.entity().downgrade();
        let trigger = Button::new("settings-icon-trigger")
            .outline()
            .small()
            .dropdown_caret(true)
            .selected(open)
            .when(compact, |b| b.w_full())
            .when(!compact, |b| b.w(theme::u(220.)))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .child(crate::files::folder_icon_el("", true, false, theme::u(14.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_left()
                            .font_weight(FontWeight::MEDIUM)
                            .child(display),
                    ),
            );
        Popover::new("settings-icon-dd")
            .anchor(if compact {
                Anchor::TopLeft
            } else {
                Anchor::TopRight
            })
            .open(open)
            .track_focus(&focus)
            .appearance(false)
            .when(compact, |p| {
                p.trigger_style(StyleRefinement::default().w_full())
            })
            .on_open_change(move |next_open, _, cx| {
                _ = weak_open.update(cx, |this, cx| {
                    this.settings_icon_open = *next_open;
                    cx.notify();
                });
            })
            .trigger(trigger)
            .content(move |_, _, cx| {
                let installed = crate::ext::vsx_icons::list();
                let pop_entity = cx.entity().downgrade();
                let mut list = v_flex()
                    .id("settings-icon-list")
                    .max_h(theme::u(300.))
                    .overflow_y_scroll()
                    .gap_0p5();
                for (i, m) in installed.iter().enumerate() {
                    let on = m.id == active_id;
                    let tid = m.id.clone();
                    let weak_clk = weak_content.clone();
                    let pop_clk = pop_entity.clone();
                    list = list.child(
                        h_flex()
                            .id(("settings-icon-opt", i))
                            .w_full()
                            .min_w_0()
                            .h(theme::u(34.))
                            .px_2()
                            .gap_2()
                            .items_center()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .when(on, |d| d.bg(c(theme::BG_HOVER)))
                            .hover(|d| d.bg(c(theme::BG_HOVER)))
                            .on_click(move |_, window, cx| {
                                _ = weak_clk.update(cx, |this, cx| {
                                    this.settings_icon_open = false;
                                    this.set_icon_theme(&tid, cx);
                                });
                                _ = pop_clk.update(cx, |st, cx| st.dismiss(window, cx));
                            })
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_sm()
                                            .font_weight(if on {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(c(theme::FG_STRONG))
                                            .child(m.label.clone()),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_xs()
                                            .text_color(c(theme::FG_DIM))
                                            .child(m.ext_display.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .w(theme::u(14.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(on, |d| {
                                        d.child(
                                            Icon::new(gpui_kit::assets::IconName::Check)
                                                .size(theme::u(13.))
                                                .text_color(c(theme::ACCENT_TEXT)),
                                        )
                                    }),
                            ),
                    );
                }
                let weak_browse = weak_content.clone();
                let pop_browse = pop_entity.clone();
                v_flex()
                    .id("settings-icon-pop")
                    .key_context("ThemeDropdown")
                    .track_focus(&focus)
                    .w(theme::u(264.))
                    .max_w(relative(0.92))
                    .p_1p5()
                    .gap_1()
                    .glass_pop()
                    .occlude()
                    .child(list)
                    .child(
                        h_flex()
                            .id("settings-icon-browse")
                            .mt_0p5()
                            .pt_1p5()
                            .px_2()
                            .pb_0p5()
                            .gap_2()
                            .items_center()
                            .border_t_1()
                            .border_color(c(theme::BORDER))
                            .rounded(px(5.))
                            .cursor_pointer()
                            .text_xs()
                            .text_color(c(theme::FG_MUTED))
                            .hover(|d| d.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
                            .on_click(move |_, window, cx| {
                                _ = weak_browse.update(cx, |this, cx| {
                                    this.settings_icon_open = false;
                                    this.settings_open = false;
                                    this.view = crate::workbench::SideView::Extensions;
                                    this.sidebar_open = true;
                                    this.ext.filter = crate::ext::Filter::Market;
                                    this.ext
                                        .query
                                        .update(cx, |s, cx| s.set_value("icon theme", window, cx));
                                    this.market_search(0, cx);
                                });
                                _ = pop_browse.update(cx, |st, cx| st.dismiss(window, cx));
                            })
                            .child(
                                Icon::new(gpui_kit::assets::IconName::Search).size(theme::u(12.)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(tr("Browse icon themes in Extensions")),
                            ),
                    )
                    .into_any_element()
            })
            .into_any_element()
    }

    fn icon_theme_setting_entry(&self, compact: bool, cx: &mut Context<Self>) -> SettingEntry {
        SettingEntry::inline(
            "Theme",
            "File icon theme",
            tr("Icons shown next to files and folders in Explorer, tabs and lists.").into(),
            "icon file icons explorer theme pack vsx",
            self.render_icon_theme_dropdown(compact, cx),
        )
    }

    pub(crate) fn choose_background(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose Background Image".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = paths.await.ok()?.ok()??.into_iter().next()?;
            this.update_in(cx, |this, window, cx| {
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                if !IMAGE_EXTENSIONS.contains(&ext.as_str()) {
                    this.status = crate::trf!("{0} is not an image Tavryne Code can show (PNG, JPEG, WebP, GIF or BMP)."; 0 => path.display()).into();
                    cx.notify();
                    return;
                }
                this.settings.bg_image = Some(path);
                this.apply_appearance(window, cx);
                this.status = tr("Background image set").into();
            })
            .ok()
        })
        .detach();
    }

    fn settings_sections() -> Vec<SettingsSection> {
        SettingsSection::ALL
            .iter()
            .copied()
            .filter(|s| cfg!(windows) || *s != SettingsSection::Windows)
            .collect()
    }

    pub(crate) fn render_settings(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let vp_w = f32::from(window.viewport_size().width);
        let stacked_nav = vp_w < 640.;
        let narrow_nav = vp_w < 820.;
        let nav_w = if stacked_nav {
            0.
        } else if narrow_nav {
            188. * theme::scale()
        } else {
            240. * theme::scale()
        };
        let pad_x = if vp_w < 920. { 40. } else { 64. };
        let content_w =
            (vp_w - 44. * theme::scale() - nav_w - pad_x).clamp(260., 780. * theme::scale());
        let compact = content_w < 540.;

        let sections = Self::settings_sections();
        let active = if sections.contains(&self.settings_section) {
            self.settings_section
        } else {
            SettingsSection::Appearance
        };
        let query = self.settings_search.read(cx).value().trim().to_string();
        let searching = !query.is_empty();

        let (prev_sec, mut sec_gen) = self.settings_sec_anim.get();
        if prev_sec != active {
            sec_gen += 1;
            self.settings_sec_anim.set((active, sec_gen));
        }

        let body: AnyElement = if searching {
            self.render_settings_search(&sections, &query, compact, cx)
        } else {
            self.render_settings_category(active, content_w, compact, sec_gen, cx)
        };

        let scroll_area = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .size_full()
            .child(
                v_flex()
                    .id("settings-content")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll)
                    .when(vp_w < 920., |d| d.px_4())
                    .when(vp_w >= 920., |d| d.px_8())
                    .pt_6()
                    .pb(theme::u(120.))
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(theme::u(780.))
                            .mx_auto()
                            .child(body),
                    ),
            )
            .child(self.smooth_scroll_layer(
                ScrollTarget::Handle(SETTINGS_SCROLL_KEY, self.settings_scroll.clone()),
                cx,
            ));

        let root = if stacked_nav { v_flex() } else { h_flex() };
        root.id("settings")
            .key_context("Settings")
            .track_focus(&self.settings_focus)
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .bg(c(theme::BG_EDITOR))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    if this.settings_theme_open
                        || this.settings_icon_open
                        || this.settings_lang_open
                        || this.settings_font_open
                    {
                        this.settings_theme_open = false;
                        this.settings_icon_open = false;
                        this.settings_lang_open = false;
                        this.settings_font_open = false;
                        this.cancel_theme_preview(w, cx);
                    } else if !this.settings_search.read(cx).value().trim().is_empty() {
                        this.settings_search
                            .update(cx, |s, cx| s.set_value("", w, cx));
                        this.settings_focus.focus(w, cx);
                    } else {
                        this.cancel_theme_preview(w, cx);
                        this.settings_open = false;
                        this.focus.focus(w, cx);
                    }
                    cx.notify();
                }
            }))
            .child(if stacked_nav {
                self.render_settings_top_nav(&sections, active, searching, window, cx)
            } else {
                self.render_settings_nav(&sections, active, searching, narrow_nav, window, cx)
            })
            .child(scroll_area)
            .into_any_element()
    }

    fn render_settings_category(
        &self,
        active: SettingsSection,
        content_w: f32,
        compact: bool,
        sec_gen: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let modified = active.modified(self);
        let reset_btn = match active {
            SettingsSection::Appearance if modified => Some(
                Button::new("settings-reset-appearance")
                    .label(tr("Reset defaults"))
                    .icon(gpui_kit::assets::IconName::Undo2)
                    .xsmall()
                    .ghost()
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.settings.reset_appearance();
                        crate::i18n::set(&this.settings.language);
                        this.apply_language(w, cx);
                        this.apply_appearance(w, cx);
                        this.status = tr("Appearance settings reset to defaults").into();
                    }))
                    .into_any_element(),
            ),
            SettingsSection::Editor if modified => Some(
                Button::new("settings-reset-editor")
                    .label(tr("Reset defaults"))
                    .icon(gpui_kit::assets::IconName::Undo2)
                    .xsmall()
                    .ghost()
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.settings.reset_editor();
                        this.apply_settings(w, cx);
                        this.status = tr("Editor settings reset to defaults").into();
                    }))
                    .into_any_element(),
            ),
            _ => None,
        };
        let header = h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap_3()
            .items_start()
            .pb_4()
            .border_b_1()
            .border_color(c(theme::BORDER))
            .child(
                v_flex()
                    .flex_1()
                    .min_w(theme::u(160.))
                    .gap_1()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(theme::FG_STRONG))
                            .child(tr(active.title())),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::FG_MUTED))
                            .child(tr(active.description())),
                    ),
            )
            .children(reset_btn);
        let col = v_flex()
            .w_full()
            .gap_5()
            .child(header)
            .child(self.settings_section_content(active, content_w, compact, cx));
        if sec_gen > 0 && !cx.reduce_motion() {
            col.with_animation(
                SharedString::from(format!("settings-sec-{sec_gen}")),
                Animation::new(Duration::from_millis(150)).with_easing(gpui_kit::ease_out_quint()),
                |el, t| el.opacity(0.25 + 0.75 * t).mt(px((1. - t) * 6.)),
            )
            .into_any_element()
        } else {
            col.into_any_element()
        }
    }

    fn render_settings_top_nav(
        &self,
        sections: &[SettingsSection],
        active: SettingsSection,
        searching: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let motion = crate::ui::liquid::motion(cx);
        let view_id = window.current_view();
        let pill_h = f32::from(theme::u(28.));
        let top_liq = crate::ui::liquid::keyed_state("settings-top-liq", window, cx);
        let active_ix = if searching {
            None
        } else {
            sections.iter().position(|&s| s == active)
        };
        let (frame, has_liq) = crate::ui::liquid::keyed_sync_and_sample(
            &top_liq,
            false,
            sections.len(),
            active_ix,
            pill_h,
            190,
            motion,
        );
        let origin_probe = crate::ui::liquid::keyed_origin_probe(top_liq.clone(), view_id);
        let liq_layer = frame.map(|fr| {
            let st = crate::ui::liquid::LiquidStyle {
                inset_a: 0.0,
                inset_b: 0.0,
                cross_base: pill_h,
                max_squeeze: 2.0,
                radius: f32::from(theme::u(6.)),
                capillary: 20.0,
                active_bg: c(theme::ACCENT).opacity(0.18),
                active_border: c(theme::ACCENT).opacity(0.55),
                hover_bg: c(theme::BG_HOVER).opacity(0.75),
                hover_border: c(theme::BORDER_STRONG).opacity(0.78),
                union_border: c(theme::ACCENT).opacity(0.58),
                bridge_bg: c(theme::ACCENT).opacity(0.18),
            };
            crate::ui::liquid::render_coalesced_layer("settings-top-liq-l", false, st, fr)
        });
        let close_btn = Button::new("settings-close-top")
            .icon(gpui_kit::component::IconName::Close)
            .xsmall()
            .ghost()
            .tooltip(tr("Close"))
            .on_click(cx.listener(|this, _, w, cx| {
                this.settings_theme_open = false;
                this.settings_icon_open = false;
                this.settings_lang_open = false;
                this.settings_font_open = false;
                this.cancel_theme_preview(w, cx);
                this.settings_open = false;
                this.focus.focus(w, cx);
                cx.notify();
            }));
        let pills_inner = h_flex()
            .id("settings-top-pills-inner")
            .relative()
            .flex_none()
            .gap_1()
            .on_hover({
                let h = top_liq.clone();
                move |entered: &bool, _, cx| {
                    if !*entered && motion {
                        crate::ui::liquid::keyed_hover_leave(&h, view_id, cx);
                    }
                }
            })
            .child(origin_probe)
            .children(liq_layer)
            .children(sections.iter().copied().enumerate().map(|(i, sec)| {
                let on = !searching && sec == active;
                let probe = crate::ui::liquid::keyed_item_probe(top_liq.clone(), i, view_id);
                let h_hov = top_liq.clone();
                h_flex()
                    .id(SharedString::from(format!("settings-top-{}", sec.title())))
                    .relative()
                    .flex_none()
                    .whitespace_nowrap()
                    .h(theme::u(28.))
                    .px_2p5()
                    .gap_1p5()
                    .rounded(theme::u(6.))
                    .cursor_pointer()
                    .text_xs()
                    .when(on, |d| {
                        d.when(!has_liq, |d| d.bg(c(theme::SELECT)))
                            .text_color(c(theme::FG_STRONG))
                            .font_weight(FontWeight::MEDIUM)
                    })
                    .when(!on, |d| {
                        d.text_color(c(theme::FG_MUTED))
                            .when(!motion, |d| {
                                d.hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG)))
                            })
                            .when(motion, |d| d.hover(|s| s.text_color(c(theme::FG))))
                    })
                    .on_hover(move |entered: &bool, _, cx| {
                        if *entered && motion {
                            crate::ui::liquid::keyed_hover_enter(
                                &h_hov, i, false, pill_h, 150, view_id, cx,
                            );
                        }
                    })
                    .child(probe)
                    .child(sec.icon().size(theme::u(12.)).text_color(c(if on {
                        theme::ACCENT_TEXT
                    } else {
                        theme::FG_MUTED
                    })))
                    .child(tr(sec.nav_label()))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.settings_section = sec;
                        if !this.settings_search.read(cx).value().is_empty() {
                            this.settings_search
                                .update(cx, |s, cx| s.set_value("", w, cx));
                        }
                        this.settings_scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }))
            }));
        let pills = h_flex()
            .id("settings-top-pills")
            .w_full()
            .min_w_0()
            .overflow_x_scroll()
            .pb_1()
            .child(pills_inner);
        v_flex()
            .w_full()
            .flex_none()
            .bg(c(theme::BG_SIDE))
            .border_b_1()
            .border_color(c(theme::BORDER))
            .px_3()
            .pt_2p5()
            .pb_1p5()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_none()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(theme::FG_STRONG))
                            .child(tr("Settings")),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            crate::ui::McInput::new(&self.settings_search)
                                .small()
                                .cleanable(true)
                                .prefix(
                                    Icon::new(gpui_kit::component::IconName::Search)
                                        .xsmall()
                                        .text_color(c(theme::FG_MUTED)),
                                ),
                        ),
                    )
                    .child(close_btn),
            )
            .child(pills)
            .into_any_element()
    }

    fn render_settings_nav(
        &self,
        sections: &[SettingsSection],
        active: SettingsSection,
        searching: bool,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let motion = crate::ui::liquid::motion(cx);
        let view_id = window.current_view();
        let nav_w = f32::from(theme::u(if narrow { 188. } else { 240. }));
        let nav_cross = (nav_w - 20.).max(100.);
        let row_h = f32::from(theme::u(32.));
        let nav_liq = crate::ui::liquid::keyed_state("settings-nav-liq", window, cx);
        let ordered_secs: Vec<SettingsSection> = NavGroup::ALL
            .into_iter()
            .flat_map(|grp| sections.iter().copied().filter(move |s| s.group() == grp))
            .collect();
        let active_ix = if searching {
            None
        } else {
            ordered_secs.iter().position(|&s| s == active)
        };
        let (frame, has_liq) = crate::ui::liquid::keyed_sync_and_sample(
            &nav_liq,
            true,
            ordered_secs.len(),
            active_ix,
            nav_cross,
            200,
            motion,
        );
        let origin_probe = crate::ui::liquid::keyed_origin_probe(nav_liq.clone(), view_id);
        let liq_layer = frame.map(|fr| {
            let st = crate::ui::liquid::LiquidStyle {
                inset_a: 0.0,
                inset_b: 0.0,
                cross_base: nav_cross,
                max_squeeze: 3.5,
                radius: f32::from(theme::u(6.)),
                capillary: row_h * 1.15,
                active_bg: c(theme::ACCENT).opacity(0.18),
                active_border: c(theme::ACCENT).opacity(0.55),
                hover_bg: c(theme::BG_HOVER).opacity(0.75),
                hover_border: c(theme::BORDER_STRONG).opacity(0.78),
                union_border: c(theme::ACCENT).opacity(0.58),
                bridge_bg: c(theme::ACCENT).opacity(0.16),
            };
            crate::ui::liquid::render_coalesced_layer("settings-nav-liq-l", true, st, fr)
        });
        let close_btn = Button::new("settings-close")
            .icon(gpui_kit::component::IconName::Close)
            .xsmall()
            .ghost()
            .tooltip(tr("Close"))
            .on_click(cx.listener(|this, _, w, cx| {
                this.settings_theme_open = false;
                this.settings_icon_open = false;
                this.settings_lang_open = false;
                this.settings_font_open = false;
                this.cancel_theme_preview(w, cx);
                this.settings_open = false;
                this.focus.focus(w, cx);
                cx.notify();
            }));
        let mut nav = v_flex()
            .w(theme::u(if narrow { 188. } else { 240. }))
            .h_full()
            .flex_shrink_0()
            .bg(c(theme::BG_SIDE))
            .border_r_1()
            .border_color(c(theme::BORDER))
            .py_3()
            .px_2p5()
            .gap_1()
            .child(
                h_flex()
                    .pl_2()
                    .pr_1()
                    .pb_1()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(theme::FG_STRONG))
                            .child(tr("Settings")),
                    )
                    .child(close_btn),
            )
            .child(
                div().px_1().pb_2().child(
                    crate::ui::McInput::new(&self.settings_search)
                        .small()
                        .cleanable(true)
                        .prefix(
                            Icon::new(gpui_kit::component::IconName::Search)
                                .xsmall()
                                .text_color(c(theme::FG_MUTED)),
                        ),
                ),
            );
        let mut inner = v_flex()
            .id("settings-nav-inner")
            .relative()
            .w_full()
            .gap(px(2.))
            .on_hover({
                let h = nav_liq.clone();
                move |entered: &bool, _, cx| {
                    if !*entered && motion {
                        crate::ui::liquid::keyed_hover_leave(&h, view_id, cx);
                    }
                }
            })
            .child(origin_probe)
            .children(liq_layer);
        let mut item_ix = 0usize;
        for (gi, grp) in NavGroup::ALL.into_iter().enumerate() {
            let group_secs: Vec<SettingsSection> = sections
                .iter()
                .copied()
                .filter(|s| s.group() == grp)
                .collect();
            if group_secs.is_empty() {
                continue;
            }
            inner = inner.child(
                div()
                    .px_2p5()
                    .when(gi > 0, |d| d.pt_3())
                    .pb_1()
                    .text_size(theme::u(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(theme::FG_DIM))
                    .child(tr(grp.label())),
            );
            for sec in group_secs {
                let i = item_ix;
                item_ix += 1;
                let on = !searching && sec == active;
                let modified = sec.modified(self);
                let probe = crate::ui::liquid::keyed_item_probe(nav_liq.clone(), i, view_id);
                let h_hov = nav_liq.clone();
                inner = inner.child(
                    div()
                        .relative()
                        .id(SharedString::from(format!("settings-nav-{}", sec.title())))
                        .h(theme::u(32.))
                        .px_2p5()
                        .rounded(theme::u(6.))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(on && !has_liq, |d| d.bg(c(theme::SELECT)))
                        .when(!on && !motion, |d| d.hover(|s| s.bg(c(theme::BG_HOVER))))
                        .on_hover(move |entered: &bool, _, cx| {
                            if *entered && motion {
                                crate::ui::liquid::keyed_hover_enter(
                                    &h_hov, i, true, nav_cross, 150, view_id, cx,
                                );
                            }
                        })
                        .child(probe)
                        .child(sec.icon().size(theme::u(14.)).text_color(c(if on {
                            theme::ACCENT_TEXT
                        } else {
                            theme::FG_MUTED
                        })))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .text_color(c(if on { theme::FG_STRONG } else { theme::FG }))
                                .child(tr(sec.nav_label())),
                        )
                        .when(modified, |d| {
                            d.child(div().size(px(6.)).rounded_full().bg(c(theme::WARN)))
                        })
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.settings_section = sec;
                            if !this.settings_search.read(cx).value().is_empty() {
                                this.settings_search
                                    .update(cx, |s, cx| s.set_value("", w, cx));
                            }
                            this.settings_scroll.set_offset(point(px(0.), px(0.)));
                            cx.notify();
                        })),
                );
            }
        }
        let list = v_flex()
            .id("settings-nav-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(inner);
        nav = nav.child(list);
        nav.into_any_element()
    }

    fn settings_entries(
        &self,
        section: SettingsSection,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Vec<SettingEntry> {
        let s = &self.settings;
        match section {
            SettingsSection::Appearance => self.appearance_entries(s, compact, cx),
            SettingsSection::Editor => self.editor_entries(s, compact, cx),
            SettingsSection::Agents => self.agent_entries(s, cx),
            SettingsSection::Wsl => vec![SettingEntry::inline(
                "WSL",
                "Read WSL folders through a helper in the distro",
                tr("Faster: the helper reads the distro's own disk instead of Windows' 9p share. It is Tavryne Code itself, built for Linux, taken from this build's release and installed once in ~/.tavrynecode/helper. Off: folders are read through \\\\wsl.localhost, which works but is slower.").into(),
                "wsl linux distro helper 9p share",
                settings_toggle("wslh", "Read WSL folders through a helper in the distro", s.wsl_helper, cx, |w| w.settings.wsl_helper = !w.settings.wsl_helper),
            )],
            SettingsSection::Windows => {
                let on = crate::shell::is_registered();
                let controls = h_flex()
                    .gap_2()
                    .items_center()
                    .when(on, |h| {
                        h.child(Button::new("shell-defaults").label(tr("Default apps…")).xsmall().ghost().on_click(|_, _, cx| cx.open_url("ms-settings:defaultapps")))
                    })
                    .child(settings_switch("shell-open-with", "Open with Tavryne Code", on, cx, move |this, _, cx| {
                        let r = if on { crate::shell::unregister() } else { crate::shell::register() };
                        this.status = match (r, on) {
                            (Ok(()), false) => tr("Tavryne Code is in Explorer's right-click menu and in Open with").into(),
                            (Ok(()), true) => tr("Removed Tavryne Code from Explorer's right-click menu and Open with").into(),
                            (Err(e), _) => crate::trf!("Could not change the Explorer entries: {0}"; 0 => e).into(),
                        };
                        cx.notify();
                    }))
                    .into_any_element();
                vec![SettingEntry::inline(
                    "Windows",
                    "Open with Tavryne Code",
                    tr("Adds \"Open with Tavryne Code\" to the right-click menu of files and folders, and Tavryne Code to Open with for code and text files (.js, .ts, .json, .html, .css, .py and more). Types no app opens yet open in Tavryne Code on a double-click. For the rest, Windows asks you: pick Tavryne Code once in Open with, tick Always, or set it in Default apps. A file opened this way joins the Tavryne Code window that is already open.").into(),
                    "windows explorer context menu open with default apps",
                    controls,
                )]
            }
            SettingsSection::Updates => {
                let update_controls = h_flex()
                    .gap_2()
                    .items_center()
                    .child(Button::new("upd-now").label(tr("Check now")).xsmall().ghost().on_click(cx.listener(|this, _, _, cx| this.check_updates_now(cx))))
                    .child(settings_toggle("upd", "Check for new builds", s.update_check, cx, |w| w.settings.update_check = !w.settings.update_check))
                    .into_any_element();
                vec![SettingEntry::inline(
                    "Updates",
                    "Check for new builds",
                    crate::trf!("Tavryne Code asks github.com for its list of releases at start and every 6 hours. Nothing about you, this PC or your files is sent. This is {0}."; 0 => crate::update::BUILD).into(),
                    "updates releases build check github",
                    update_controls,
                )]
            }
            _ => Vec::new(),
        }
    }

    fn render_language_dropdown(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let langs: [(&'static str, SharedString); 7] = [
            ("auto", tr("Automatic").into()),
            ("en", "English".into()),
            ("id", "Bahasa Indonesia".into()),
            ("fr", "Français".into()),
            ("ms", "Bahasa Melayu".into()),
            ("vi", "Tiếng Việt".into()),
            ("zh", "简体中文".into()),
        ];
        let active = self.settings.language.clone();
        let display = langs
            .iter()
            .find(|(id, _)| *id == active)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| tr("Automatic").into());
        let open = self.settings_lang_open;
        let focus = self.settings_lang_focus.clone();
        let weak_open = cx.entity().downgrade();
        let weak_content = cx.entity().downgrade();
        let trigger = Button::new("settings-lang-trigger")
            .outline()
            .small()
            .dropdown_caret(true)
            .selected(open)
            .when(compact, |b| b.w_full())
            .when(!compact, |b| b.w(theme::u(220.)))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .child(
                        Icon::new(gpui_kit::component::IconName::Globe)
                            .flex_none()
                            .size(theme::u(14.))
                            .text_color(c(theme::FG_MUTED)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_left()
                            .font_weight(FontWeight::MEDIUM)
                            .child(display),
                    ),
            );
        Popover::new("settings-lang-dd")
            .anchor(if compact {
                Anchor::TopLeft
            } else {
                Anchor::TopRight
            })
            .open(open)
            .track_focus(&focus)
            .appearance(false)
            .when(compact, |p| {
                p.trigger_style(StyleRefinement::default().w_full())
            })
            .on_open_change(move |next_open, _, cx| {
                _ = weak_open.update(cx, |this, cx| {
                    this.settings_lang_open = *next_open;
                    cx.notify();
                });
            })
            .trigger(trigger)
            .content(move |_, _, cx| {
                let pop_entity = cx.entity().downgrade();
                let mut list = v_flex().id("settings-lang-list").gap_0p5();
                for (i, (id, name)) in langs.iter().enumerate() {
                    let on = *id == active;
                    let lang_id = *id;
                    let weak_clk = weak_content.clone();
                    let pop_clk = pop_entity.clone();
                    list = list.child(
                        h_flex()
                            .id(("settings-lang-opt", i))
                            .w_full()
                            .min_w_0()
                            .h(theme::u(30.))
                            .px_2()
                            .gap_2()
                            .items_center()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .when(on, |d| d.bg(c(theme::BG_HOVER)))
                            .hover(|d| d.bg(c(theme::BG_HOVER)))
                            .on_click(move |_, window, cx| {
                                _ = weak_clk.update(cx, |this, cx| {
                                    this.settings_lang_open = false;
                                    this.settings.language = lang_id.into();
                                    crate::i18n::set(lang_id);
                                    this.apply_language(window, cx);
                                    this.apply_settings(window, cx);
                                });
                                _ = pop_clk.update(cx, |st, cx| st.dismiss(window, cx));
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(if on {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(c(theme::FG_STRONG))
                                    .child(name.clone()),
                            )
                            .when(on, |h| {
                                h.child(
                                    Icon::new(gpui_kit::assets::IconName::Check)
                                        .flex_none()
                                        .size(theme::u(13.))
                                        .text_color(c(theme::ACCENT_TEXT)),
                                )
                            }),
                    );
                }
                v_flex()
                    .id("settings-lang-pop")
                    .track_focus(&focus)
                    .w(theme::u(220.))
                    .max_w(relative(0.92))
                    .p_1p5()
                    .glass_pop()
                    .occlude()
                    .child(list)
                    .into_any_element()
            })
            .into_any_element()
    }

    fn render_font_dropdown(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let fonts: &'static [&'static str] = if cfg!(windows) {
            &["Cascadia Code", "Cascadia Mono", "Consolas", "Courier New"]
        } else {
            &[
                "DejaVu Sans Mono",
                "Liberation Mono",
                "Noto Sans Mono",
                "Ubuntu Mono",
            ]
        };
        let active = self.settings.font_family.clone();
        let open = self.settings_font_open;
        let focus = self.settings_font_focus.clone();
        let weak_open = cx.entity().downgrade();
        let weak_content = cx.entity().downgrade();
        let trigger = Button::new("settings-font-trigger")
            .outline()
            .small()
            .dropdown_caret(true)
            .selected(open)
            .when(compact, |b| b.w_full())
            .when(!compact, |b| b.w(theme::u(220.)))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .child(
                        Icon::new(gpui_kit::assets::IconName::FileType)
                            .flex_none()
                            .size(theme::u(14.))
                            .text_color(c(theme::FG_MUTED)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_left()
                            .font_weight(FontWeight::MEDIUM)
                            .child(active.clone()),
                    ),
            );
        Popover::new("settings-font-dd")
            .anchor(if compact {
                Anchor::TopLeft
            } else {
                Anchor::TopRight
            })
            .open(open)
            .track_focus(&focus)
            .appearance(false)
            .when(compact, |p| {
                p.trigger_style(StyleRefinement::default().w_full())
            })
            .on_open_change(move |next_open, _, cx| {
                _ = weak_open.update(cx, |this, cx| {
                    this.settings_font_open = *next_open;
                    cx.notify();
                });
            })
            .trigger(trigger)
            .content(move |_, _, cx| {
                let pop_entity = cx.entity().downgrade();
                let mut list = v_flex().id("settings-font-list").gap_0p5();
                for (i, &font) in fonts.iter().enumerate() {
                    let on = active.as_ref() == font;
                    let weak_clk = weak_content.clone();
                    let pop_clk = pop_entity.clone();
                    list = list.child(
                        h_flex()
                            .id(("settings-font-opt", i))
                            .w_full()
                            .min_w_0()
                            .h(theme::u(32.))
                            .px_2()
                            .gap_2()
                            .items_center()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .when(on, |d| d.bg(c(theme::BG_HOVER)))
                            .hover(|d| d.bg(c(theme::BG_HOVER)))
                            .on_click(move |_, window, cx| {
                                _ = weak_clk.update(cx, |this, cx| {
                                    this.settings_font_open = false;
                                    this.settings.font_family = font.into();
                                    this.apply_settings(window, cx);
                                });
                                _ = pop_clk.update(cx, |st, cx| st.dismiss(window, cx));
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_family(font)
                                    .text_sm()
                                    .font_weight(if on {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(c(theme::FG_STRONG))
                                    .child(font),
                            )
                            .when(on, |h| {
                                h.child(
                                    Icon::new(gpui_kit::assets::IconName::Check)
                                        .flex_none()
                                        .size(theme::u(13.))
                                        .text_color(c(theme::ACCENT_TEXT)),
                                )
                            }),
                    );
                }
                v_flex()
                    .id("settings-font-pop")
                    .track_focus(&focus)
                    .w(theme::u(220.))
                    .max_w(relative(0.92))
                    .p_1p5()
                    .glass_pop()
                    .occlude()
                    .child(list)
                    .into_any_element()
            })
            .into_any_element()
    }

    fn appearance_entries(
        &self,
        s: &Settings,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Vec<SettingEntry> {
        let lang_controls = self.render_language_dropdown(compact, cx);
        let size = s.ui_size;
        let size_controls = settings_segmented(
            "seg-ui-size",
            UiSize::ALL.iter().map(|z| {
                let z = *z;
                settings_pill(
                    SharedString::from(format!("ui-size-{}", z.label())),
                    tr(z.label()),
                    z == size,
                    cx.listener(move |this, _, w, cx| {
                        this.settings.ui_size = z;
                        this.apply_appearance(w, cx);
                    }),
                )
            }),
        );
        let bg_state: (SharedString, bool) = match (&s.bg_image, s.background()) {
            (None, _) => (tr("No image. Panels use the theme's solid colors.").into(), false),
            (Some(p), None) => (crate::trf!("{0} was not found. Choose another image or remove it."; 0 => p.display()).into(), true),
            (Some(p), Some(_)) => (p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().into(), false),
        };
        let bg_controls = h_flex()
            .gap_2()
            .items_center()
            .child(
                Button::new("bg-choose")
                    .label(if s.bg_image.is_some() {
                        tr("Change image…")
                    } else {
                        tr("Choose image…")
                    })
                    .xsmall()
                    .on_click(cx.listener(|this, _, w, cx| this.choose_background(w, cx))),
            )
            .when(s.bg_image.is_some(), |h| {
                h.child(
                    Button::new("bg-remove")
                        .label(tr("Remove"))
                        .xsmall()
                        .ghost()
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.settings.bg_image = None;
                            this.apply_appearance(w, cx);
                            this.status = tr("Background image removed").into();
                        })),
                )
            })
            .into_any_element();
        let vis = s.bg_visibility;
        let vis_controls = settings_segmented(
            "seg-bg-vis",
            Visibility::ALL.iter().map(|v| {
                let v = *v;
                settings_pill(
                    SharedString::from(format!("bg-vis-{}", v.label())),
                    tr(v.label()),
                    v == vis,
                    cx.listener(move |this, _, w, cx| {
                        this.settings.bg_visibility = v;
                        this.apply_appearance(w, cx);
                    }),
                )
            }),
        );
        let vis_desc: SharedString = match vis {
            Visibility::Strong => tr("Strong: the picture shows clearly. Over very bright pictures, dim text (line numbers, hints) can drop below comfortable contrast.").into(),
            _ => tr("How much of the picture shows through the panels. The code side of the editor always gets less of it than the right edge.").into(),
        };
        let none_btn = Button::new("sc-none")
            .label(tr("None"))
            .xsmall()
            .when(s.bg_scene == "none", |b| b.primary())
            .on_click(cx.listener(|this, _, w, cx| {
                this.settings.bg_scene = "none".into();
                this.apply_appearance(w, cx);
            }))
            .into_any_element();
        let scene_desc: SharedString = if s.background().is_some() {
            tr("Your background image shows instead. Remove it to see the built-in wallpaper.").into()
        } else {
            tr("Halftone screentone wallpaper that adapts to light and dark themes.").into()
        };
        let mut out = vec![
            SettingEntry::inline("Display & language", "Sidebar on the right", tr("Place the primary sidebar on the right side of the window.").into(), "sidebar right position", settings_toggle("sr", "Sidebar on the right", s.sidebar_right, cx, |w| w.settings.sidebar_right = !w.settings.sidebar_right)),
            SettingEntry::inline("Display & language", "Show status bar", tr("Show the bottom status bar.").into(), "status bar bottom visibility", settings_toggle("sb", "Show status bar", s.show_status_bar, cx, |w| w.settings.show_status_bar = !w.settings.show_status_bar)),
            SettingEntry::inline("Display & language", "Show breadcrumbs", tr("Show the file path breadcrumbs above the editor.").into(), "breadcrumbs path editor header", settings_toggle("bc", "Show breadcrumbs", s.show_breadcrumbs, cx, |w| w.settings.show_breadcrumbs = !w.settings.show_breadcrumbs)),
            SettingEntry::inline("Display & language", "Show tab close button", tr("Show the close button on inactive tabs.").into(), "tab close button", settings_toggle("tcb", "Show tab close button", s.show_tab_close_button, cx, |w| w.settings.show_tab_close_button = !w.settings.show_tab_close_button)),
            SettingEntry::inline("Display & language", "Show activity bar", tr("Show the side activity bar.").into(), "activity bar side visibility", settings_toggle("ab", "Show activity bar", s.show_activity_bar, cx, |w| w.settings.show_activity_bar = !w.settings.show_activity_bar)),
            SettingEntry::inline("Display & language", "Compact mode", tr("Hide the activity bar, status bar, and breadcrumbs for more editor space.").into(), "compact mode minimal zen", settings_toggle("cm", "Compact mode", s.compact_mode, cx, |w| w.settings.compact_mode = !w.settings.compact_mode)),
            SettingEntry::inline(
                "Display & language",
                "Language",
                tr("Menus, panels and messages. Automatic follows Windows.").into(),
                "language locale indonesia english french malay vietnamese tieng viet chinese simplified mandarin zhongwen 中文 简体",
                lang_controls,
            ),
            SettingEntry::inline("Display & language", "Interface size", tr("Menus, tabs, the explorer, panels and icons. The editor font has its own size below.").into(), "ui scale zoom size compact comfortable", size_controls),
            SettingEntry::inline(
                "Display & language",
                "Liquid glass",
                tr("Translucent panels over a blurred window, floating cards and a gliding highlight. Off gives solid panels and a still highlight (lighter on the GPU).").into(),
                "glass acrylic blur transparency animation motion",
                settings_switch("glass", "Liquid glass", s.glass, cx, |this, w, cx| {
                    this.settings.glass = !this.settings.glass;
                    this.apply_appearance(w, cx);
                }),
            ),
            SettingEntry::inline(
                "Wallpaper",
                "Background image",
                if bg_state.1 { bg_state.0.clone() } else { crate::trf!("A picture of your own behind the panels. Stays on your PC. Current: {0}"; 0 => bg_state.0).into() },
                "wallpaper photo image background",
                bg_controls,
            ),
            SettingEntry::inline(
                "Wallpaper",
                "Built-in wallpaper",
                scene_desc,
                "wallpaper screentone halftone backdrop background",
                none_btn,
            ),
        ];
        if s.backdrop_visibility().is_some() {
            out.push(SettingEntry::inline(
                "Wallpaper",
                "Background visibility",
                vis_desc,
                "opacity visibility soft balanced strong",
                vis_controls,
            ));
        }
        out
    }

    fn editor_entries(
        &self,
        s: &Settings,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Vec<SettingEntry> {
        let font_controls = self.render_font_dropdown(compact, cx);
        let store_controls = settings_segmented(
            "seg-ext-store",
            [("Visual Studio Marketplace", false), ("Open VSX", true)].map(|(label, on)| {
                settings_pill(
                    SharedString::from(format!("ext-store-{on}")),
                    label,
                    s.open_vsx == on,
                    cx.listener(move |this, _, w, cx| {
                        this.settings.open_vsx = on;
                        this.apply_settings(w, cx);
                    }),
                )
            }),
        );
        vec![
            SettingEntry::inline(
                "Typography & layout",
                "Font",
                tr("The editor and terminal font. Fonts that are not installed fall back to the system's monospace font.").into(),
                "font family typeface monospace",
                font_controls,
            ),
            SettingEntry::inline("Typography & layout", "Font size", tr("Font size of the editor and terminal, in pixels.").into(), "font size zoom px", settings_stepper("fs", format!("{} px", s.font_size), s.font_size > 8., s.font_size < 32., cx, |w, d| {
                w.settings.font_size = (w.settings.font_size + d as f32).clamp(8., 32.)
            })),
            SettingEntry::inline("Typography & layout", "Line height", tr("Line height multiplier of the editor.").into(), "line height spacing editor", settings_stepper("lh", format!("{:.1}", s.editor_line_height), s.editor_line_height > 1.0, s.editor_line_height < 2.5, cx, |w, d| {
                w.settings.editor_line_height = ((w.settings.editor_line_height + d as f32 * 0.1) * 10.0).round() / 10.0;
                w.settings.editor_line_height = w.settings.editor_line_height.clamp(1.0, 2.5);
            })),
            SettingEntry::inline("Typography & layout", "Tab size", tr("Spaces per indentation level (applies to newly opened files).").into(), "tab indent spaces", settings_stepper("ts", s.tab_size.to_string(), s.tab_size > 1, s.tab_size < 8, cx, |w, d| {
                w.settings.tab_size = (w.settings.tab_size as i32 + d).clamp(1, 8) as usize
            })),
            SettingEntry::inline("Typography & layout", "Word wrap", tr("Wrap long lines at the edge of the editor.").into(), "wrap soft line", settings_toggle("ww", "Word wrap", s.word_wrap, cx, |w| w.settings.word_wrap = !w.settings.word_wrap)),
            SettingEntry::inline("Typography & layout", "Line numbers", tr("Numbers in the gutter left of the code.").into(), "gutter line numbers", settings_toggle("ln", "Line numbers", s.line_numbers, cx, |w| w.settings.line_numbers = !w.settings.line_numbers)),
            SettingEntry::inline("Typography & layout", "Code folding", tr("Arrows in the gutter that fold a block away.").into(), "fold collapse gutter", settings_toggle("fold", "Code folding", s.folding, cx, |w| w.settings.folding = !w.settings.folding)),
            SettingEntry::inline("Typography & layout", "Whitespace dots", tr("Show each space as a faint dot, next to the guide lines that mark how far each block reaches.").into(), "spaces dots indent guides", settings_toggle("wsd", "Whitespace dots", s.show_whitespace, cx, |w| w.settings.show_whitespace = !w.settings.show_whitespace)),
            SettingEntry::inline("Editing & scrolling", "Auto save", tr("Save a file shortly after you stop typing.").into(), "save autosave", settings_toggle("as", "Auto save", s.auto_save, cx, |w| w.settings.auto_save = !w.settings.auto_save)),
            SettingEntry::inline("Editing & scrolling", "Close brackets and quotes", tr("Typing ( [ { or a quote adds its closing pair.").into(), "brackets quotes autopair", settings_toggle("acl", "Close brackets and quotes", s.auto_close, cx, |w| w.settings.auto_close = !w.settings.auto_close)),
            SettingEntry::inline("Editing & scrolling", "Smart indent", tr("A new line keeps the indentation, and indents one more level after { or :.").into(), "indent smart auto", settings_toggle("si", "Smart indent", s.smart_indent, cx, |w| w.settings.smart_indent = !w.settings.smart_indent)),
            SettingEntry::inline("Editing & scrolling", "Cursor padding", tr("Lines kept visible above and below the cursor as it moves (0: the editor's default).").into(), "scrolloff cursor padding", settings_stepper("cp", s.cursor_padding.to_string(), s.cursor_padding > 0, s.cursor_padding < 12, cx, |w, d| {
                w.settings.cursor_padding = (w.settings.cursor_padding as i32 + d).clamp(0, 12) as u32
            })),
            SettingEntry::inline("Editing & scrolling", "Scroll past the last line", tr("Leave room below the end of a file, so its last lines can sit mid-screen.").into(), "scroll beyond last line", settings_toggle("spe", "Scroll past the last line", s.scroll_past_end, cx, |w| w.settings.scroll_past_end = !w.settings.scroll_past_end)),
            SettingEntry::inline("Editing & scrolling", "Wheel scroll speed", tr("How far one notch of the mouse wheel scrolls (100%: the step the mouse sends).").into(), "mouse wheel scroll speed sensitivity", settings_stepper("wss", format!("{}%", (s.scroll_speed() * 100.).round() as i32), s.scroll_speed() > 0.5, s.scroll_speed() < 3., cx, |w, d| {
                w.settings.scroll_sensitivity = ((w.settings.scroll_speed() * 100.).round() as i32 + d * 10).clamp(50, 300) as f32 / 100.
            })),
            SettingEntry::inline("Completions", "Copilot suggestions", tr("Ghost-text completions from GitHub Copilot, a moment after you stop typing. Tab accepts, Esc dismisses. The Copilot language server does the work in its own process, so the editor stays light.").into(), "copilot ai autocomplete ghost", settings_toggle("cpl", "Copilot suggestions", s.copilot, cx, |w| w.settings.copilot = !w.settings.copilot)),
            SettingEntry::inline("Extensions", "Extension store", tr("Where Extensions > Marketplace searches and downloads from. Open VSX is the open registry run by the Eclipse Foundation. Some extensions are only in one of the two.").into(), "marketplace open vsx openvsx registry store gallery", store_controls),
            SettingEntry::inline(
                "Import",
                "Settings from VS Code",
                tr("Copies font, tab size, wrapping, line numbers, auto save, layout and the color theme from VS Code, Cursor or VSCodium on this computer, whichever you saved last. Settings Tavryne Code does not have are left out.").into(),
                "import vscode vs code cursor vscodium migrate",
                Button::new("import-vscode")
                    .label(tr("Import"))
                    .xsmall()
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.on_import_vscode_settings(&crate::workbench::ImportVsCodeSettings, w, cx)
                    }))
                    .into_any_element(),
            ),
        ]
    }

    fn agent_entries(&self, s: &Settings, cx: &mut Context<Self>) -> Vec<SettingEntry> {
        let access = s.access().to_string();
        let access_controls = settings_segmented(
            "seg-access",
            [
                ("read", tr("Read only")),
                ("write", tr("Read & write")),
                ("full", tr("Full access")),
            ]
            .into_iter()
            .map(|(id, name)| {
                settings_pill(
                    SharedString::from(format!("access-{id}")),
                    name,
                    access == id,
                    cx.listener(move |this, _, w, cx| {
                        this.settings.agent_access = id.into();
                        this.apply_settings(w, cx);
                    }),
                )
            }),
        );
        vec![
            SettingEntry::inline("Permissions & behavior", "AI agent: access", tr("Read only: it reads and explains, edits and commands are refused. Read & write: it edits files (Undo is under the chat), commands ask first. Full access: nothing asks.").into(), "agent access permissions", access_controls),
            SettingEntry::inline("Permissions & behavior", "AI agent: turn off when idle", tr("Tavryne Code already cools idle agent RAM and CPU automatically without disconnecting it. Turn this on only if you also want the agent process stopped after 10 quiet minutes.").into(), "idle memory agent timeout", settings_toggle("idle", "AI agent: turn off when idle", s.agent_idle_min > 0, cx, |w| w.settings.agent_idle_min = if w.settings.agent_idle_min == 0 { 10 } else { 0 })),
            SettingEntry::inline("Permissions & behavior", "Agent panel on the right", tr("Dock the agent chat beside the editor instead of in the side bar. The arrow button in its header does the same.").into(), "agent dock right panel", settings_toggle("ar", "Agent panel on the right", s.agent_right, cx, |w| w.settings.agent_right = !w.settings.agent_right)),
            SettingEntry::inline("Permissions & behavior", "Follow the agent's edits", tr("When the agent changes a file, it opens in the editor and the change is typed in line by line while the view follows it. Takes under a second and never slows the agent.").into(), "agent follow edits typing", settings_toggle("follow", "Follow the agent's edits", s.agent_follow_edits, cx, |w| w.settings.agent_follow_edits = !w.settings.agent_follow_edits)),
            SettingEntry::stacked("Accounts", "GitHub", tr("Sign in so gh, git and OpenCode inside Tavryne Code can use your account (GH_TOKEN).").into(), "github token cli account login", self.render_github(cx)),
            SettingEntry::stacked("Accounts", "GitHub Copilot", tr("Sign in so the editor can suggest the next lines of code. Needs the Copilot language server installed once, and a Copilot plan (a free plan exists).").into(), "copilot github login server", self.render_copilot(cx)),
            SettingEntry::stacked("Accounts", "Antigravity & Google Flow", tr("Manage isolated Windows sessions for Antigravity and Google Flow, switch Sticky / Auto Rotate / Highest Credits mode, and check Flow credits.").into(), "antigravity gflow flow accounts rotate sticky credits video", self.render_gflow_panel(cx)),
        ]
    }

    fn settings_section_content(
        &self,
        section: SettingsSection,
        content_w: f32,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = &self.settings;
        match section {
            SettingsSection::Appearance => {
                let mut entries = self.appearance_entries(s, compact, cx);
                let idx_wallpaper = entries
                    .iter()
                    .position(|e| e.group == "Wallpaper")
                    .unwrap_or(entries.len());
                let display_rows: Vec<AnyElement> = entries
                    .drain(..idx_wallpaper)
                    .map(|e| e.render(compact))
                    .collect();
                let mut wallpaper_rows: Vec<AnyElement> = Vec::new();
                for e in entries {
                    let is_builtin = e.title == "Built-in wallpaper";
                    wallpaper_rows.push(e.render(compact));
                    if is_builtin {
                        wallpaper_rows.push(
                            div()
                                .px_4()
                                .pb_4()
                                .child(scene_cards(content_w, &s.bg_scene, cx))
                                .into_any_element(),
                        );
                    }
                }
                v_flex()
                    .w_full()
                    .gap_5()
                    .child(settings_group(
                        "Theme",
                        vec![
                            self.theme_setting_entry(compact, cx).render(compact),
                            self.icon_theme_setting_entry(compact, cx).render(compact),
                        ],
                    ))
                    .child(settings_group("Display & language", display_rows))
                    .child(settings_group("Wallpaper", wallpaper_rows))
                    .into_any_element()
            }
            SettingsSection::Editor | SettingsSection::Agents => {
                self.grouped_entries(self.settings_entries(section, compact, cx), compact)
            }
            SettingsSection::Wsl | SettingsSection::Windows | SettingsSection::Updates => {
                let rows = self
                    .settings_entries(section, compact, cx)
                    .into_iter()
                    .map(|e| e.render(compact))
                    .collect();
                settings_card(rows)
            }
            SettingsSection::SoulFiles => settings_card(vec![div()
                .p_4()
                .child(self.render_soul_files(cx))
                .into_any_element()]),
            SettingsSection::Shortcuts => self.render_shortcuts_card(None),
            SettingsSection::About => self.render_about_section(),
        }
    }

    fn grouped_entries(&self, entries: Vec<SettingEntry>, compact: bool) -> AnyElement {
        let mut groups: Vec<(&'static str, Vec<AnyElement>)> = Vec::new();
        for e in entries {
            let grp = e.group;
            let row = e.render(compact);
            if let Some(last) = groups.last_mut().filter(|g| g.0 == grp) {
                last.1.push(row);
            } else {
                groups.push((grp, vec![row]));
            }
        }
        v_flex()
            .w_full()
            .gap_5()
            .children(groups.into_iter().map(|(g, rows)| settings_group(g, rows)))
            .into_any_element()
    }

    fn render_shortcuts_card(&self, filter: Option<&str>) -> AnyElement {
        let list: Vec<_> = crate::commands::commands()
            .into_iter()
            .filter(|k| !k.keys.is_empty())
            .filter(|k| filter.is_none_or(|q| matches_query(q, &[k.label, tr(k.label), k.keys])))
            .collect();
        if list.is_empty() {
            return div().into_any_element();
        }
        let rows = list
            .into_iter()
            .enumerate()
            .map(|(i, k)| {
                h_flex()
                    .w_full()
                    .px_4()
                    .py_2p5()
                    .gap_3()
                    .when(i % 2 == 1, |h| h.bg(c(theme::BG_SIDE).opacity(0.4)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .text_color(c(theme::FG))
                            .child(tr(k.label)),
                    )
                    .child(crate::quick::keys_chips(k.keys))
                    .into_any_element()
            })
            .collect();
        settings_card(rows)
    }

    fn render_about_section(&self) -> AnyElement {
        let engine = if crate::accel::zig_enabled() {
            tr("Rust + Zig SIMD")
        } else {
            tr("Pure Rust")
        };
        v_flex()
            .w_full()
            .gap_4()
            .child(settings_card(vec![
                div()
                    .p_4()
                    .child(
                        v_flex()
                            .w_full()
                            .gap_2p5()
                            .text_xs()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(c(theme::FG_STRONG))
                                    .child(tr("Tavryne Code is open source under the GPL-3.0 license (pre-release). Ready for daily use, with regular updates on GitHub.")),
                            )
                            .child(div().text_color(c(theme::FG_MUTED)).child(tr("A Jashan Singla project. Copyright (C) 2026 Jashan Singla and contributors.")))
                            .child(
                                h_flex()
                                    .pt_1()
                                    .gap_2()
                                    .flex_wrap()
                                    .child(Button::new("about-repo").label(tr("Open the repository")).xsmall().on_click(|_, _, cx| cx.open_url(REPO_URL)))
                                    .child(Button::new("about-issue").label(tr("Report a problem")).xsmall().ghost().on_click(|_, _, cx| cx.open_url(ISSUES_URL)))
                                    .child(Button::new("about-changes").label(tr("What changed")).xsmall().ghost().on_click(|_, w, cx| w.dispatch_action(Box::new(crate::workbench::ShowWhatsNew), cx))),
                            )
                            .child(div().text_color(c(theme::FG_DIM)).child(format!("github.com/JashanSingla/tavrynecode · {}", crate::update::BUILD))),
                    )
                    .into_any_element(),
                settings_row_inline(
                    tr("Engine"),
                    tr("Native GPU UI with SIMD acceleration for large files and search.").into(),
                    div().px_2p5().py_1().rounded(theme::u(6.)).border_1().border_color(c(theme::BORDER)).bg(c(theme::BG_SIDE)).text_xs().font_weight(FontWeight::MEDIUM).text_color(c(theme::FG_STRONG)).child(engine).into_any_element(),
                ),
            ]))
            .child(div().px_1().text_xs().text_color(c(theme::FG_DIM)).child(crate::trf!("Stored in {0}"; 0 => config_dir().join("settings.json").display())))
            .into_any_element()
    }

    fn render_settings_search(
        &self,
        sections: &[SettingsSection],
        query: &str,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut results = v_flex().w_full().gap_5();
        let mut total = 0usize;
        let open_btn = |sec: SettingsSection, cx: &mut Context<Self>| {
            Button::new(SharedString::from(format!("sr-open-{}", sec.title())))
                .label(tr("Open section"))
                .xsmall()
                .ghost()
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.settings_section = sec;
                    this.settings_search
                        .update(cx, |s, cx| s.set_value("", w, cx));
                    this.settings_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                }))
        };
        for &sec in sections {
            let mut rows: Vec<AnyElement> = Vec::new();
            for entry in self.settings_entries(sec, compact, cx) {
                if matches_query(
                    query,
                    &[
                        sec.title(),
                        tr(sec.title()),
                        entry.group,
                        tr(entry.group),
                        entry.title,
                        tr(entry.title),
                        &entry.desc,
                        entry.keywords,
                    ],
                ) {
                    rows.push(entry.render(compact));
                }
            }
            let color_hit = sec == SettingsSection::Appearance
                && matches_query(query, &["theme color palette dark light TavryneDark TavryneCream TavryneMono TavryneRed TavryneBlue TavryneSky", tr("Theme"), tr("Color theme")]);
            if color_hit {
                rows.insert(0, self.theme_setting_entry(compact, cx).render(compact));
            }
            if sec == SettingsSection::Appearance
                && matches_query(
                    query,
                    &[
                        "icon file icons explorer theme pack vsx",
                        tr("Theme"),
                        tr("File icon theme"),
                    ],
                )
            {
                rows.insert(
                    usize::from(color_hit),
                    self.icon_theme_setting_entry(compact, cx).render(compact),
                );
            }
            if sec == SettingsSection::SoulFiles
                && matches_query(
                    query,
                    &[
                        sec.title(),
                        tr(sec.title()),
                        sec.description(),
                        tr(sec.description()),
                        "claude codex opencode gemini soul",
                    ],
                )
            {
                rows.push(
                    div()
                        .p_4()
                        .child(self.render_soul_files(cx))
                        .into_any_element(),
                );
            }
            if sec == SettingsSection::About
                && matches_query(
                    query,
                    &[
                        sec.title(),
                        tr(sec.title()),
                        "version license github engine rust zig simd",
                        crate::update::BUILD,
                    ],
                )
            {
                rows.push(settings_row_inline(
                    tr("About Tavryne Code"),
                    tr(sec.description()).into(),
                    open_btn(SettingsSection::About, cx).into_any_element(),
                ));
            }
            if !rows.is_empty() {
                total += rows.len();
                results = results.child(
                    v_flex()
                        .w_full()
                        .gap_2()
                        .child(
                            h_flex()
                                .px_1()
                                .gap_2()
                                .items_center()
                                .child(
                                    sec.icon()
                                        .size(theme::u(13.))
                                        .text_color(c(theme::FG_MUTED)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(theme::FG_MUTED))
                                        .child(tr(sec.title())),
                                )
                                .child(open_btn(sec, cx)),
                        )
                        .child(settings_card(rows)),
                );
            }
            if sec == SettingsSection::Shortcuts {
                let has_keys = crate::commands::commands().into_iter().any(|k| {
                    !k.keys.is_empty() && matches_query(query, &[k.label, tr(k.label), k.keys])
                });
                if has_keys {
                    total += 1;
                    results = results.child(
                        v_flex()
                            .w_full()
                            .gap_2()
                            .child(
                                h_flex()
                                    .px_1()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        sec.icon()
                                            .size(theme::u(13.))
                                            .text_color(c(theme::FG_MUTED)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(c(theme::FG_MUTED))
                                            .child(tr(sec.title())),
                                    )
                                    .child(open_btn(sec, cx)),
                            )
                            .child(self.render_shortcuts_card(Some(query))),
                    );
                }
            }
        }
        if total == 0 {
            return settings_card(vec![v_flex()
                .w_full()
                .py_8()
                .px_4()
                .gap_3()
                .items_center()
                .child(
                    Icon::new(gpui_kit::component::IconName::Search)
                        .size(theme::u(20.))
                        .text_color(c(theme::FG_DIM)),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(c(theme::FG_MUTED))
                        .child(crate::trf!("No settings match \"{q}\""; q => query)),
                )
                .child(
                    Button::new("sr-clear")
                        .label(tr("Clear search"))
                        .xsmall()
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.settings_search
                                .update(cx, |s, cx| s.set_value("", w, cx));
                            this.settings_focus.focus(w, cx);
                            cx.notify();
                        })),
                )
                .into_any_element()]);
        }
        v_flex()
            .w_full()
            .gap_5()
            .child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .pb_3()
                    .border_b_1()
                    .border_color(c(theme::BORDER))
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(theme::FG_STRONG))
                            .child(tr("Search results")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::FG_MUTED))
                            .child(crate::trf!("Showing matches for \"{q}\""; q => query)),
                    ),
            )
            .child(results)
            .into_any_element()
    }
}

impl Workbench {
    fn render_soul_files(&self, cx: &mut Context<Self>) -> AnyElement {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from);
        let installed = crate::acp::installed();
        if installed.is_empty() {
            return div()
                .w_full()
                .max_w(theme::u(760.))
                .py_2()
                .text_xs()
                .text_color(c(theme::FG_DIM))
                .child(tr(
                    "No agent installed yet. The agent panel (Ctrl+L) lists agents to download.",
                ))
                .into_any_element();
        }
        let mut list = v_flex().w_full().max_w(theme::u(760.));
        for id in installed {
            let mut files = v_flex().gap_1();
            for (k, place) in crate::acp::instruction_files(&id).iter().enumerate() {
                let (label, path) = match *place {
                    crate::acp::Place::Home(rel) => (
                        format!("~/{rel}"),
                        home.as_ref()
                            .map(|h| rel.split('/').fold(h.clone(), |p, s| p.join(s))),
                    ),
                    crate::acp::Place::Project(rel) => (
                        format!("{}/{rel}", tr("project")),
                        self.root
                            .as_ref()
                            .map(|r| rel.split('/').fold(r.clone(), |p, s| p.join(s))),
                    ),
                };
                let exists = path.as_ref().is_some_and(|p| p.is_file());
                let key = SharedString::from(format!("soul-{id}-{k}"));
                files = files.child(
                    h_flex()
                        .gap_2()
                        .child(
                            gpui_kit::component::Icon::new(gpui_kit::assets::IconName::ScrollText)
                                .size(theme::u(13.))
                                .text_color(c(if exists {
                                    theme::FG_MUTED
                                } else {
                                    theme::FG_DIM
                                })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(c(if exists { theme::FG } else { theme::FG_DIM }))
                                .child(label),
                        )
                        .when_some(path, |h, p| {
                            h.child(
                                Button::new(key)
                                    .label(if exists { tr("Open") } else { tr("Create") })
                                    .xsmall()
                                    .ghost()
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        if !p.is_file() {
                                            if let Some(d) = p.parent() {
                                                let _ = std::fs::create_dir_all(d);
                                            }
                                            let _ = std::fs::write(&p, "");
                                        }
                                        this.settings_open = false;
                                        this.open_file(p.clone(), w, cx);
                                    })),
                            )
                        }),
                );
            }
            list = list.child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .py_2()
                    .gap_x_4()
                    .gap_y_1p5()
                    .items_start()
                    .border_b_1()
                    .border_color(c(theme::BORDER))
                    .child(
                        div()
                            .w(theme::u(140.))
                            .flex_none()
                            .text_sm()
                            .text_color(c(theme::FG_STRONG))
                            .child(crate::acp::display_name(&id)),
                    )
                    .child(div().flex_1().min_w(theme::u(180.)).child(files)),
            );
        }
        list.into_any_element()
    }

    fn github_result(&mut self, r: Result<crate::github::Account, String>, cx: &mut Context<Self>) {
        match r {
            Ok(a) => {
                self.github = Some(a);
                self.status = tr("Signed in to GitHub").into();
            }
            Err(e) => self.status = e.into(),
        }
        cx.notify();
    }

    fn copilot_signin_result(&mut self, r: Result<String, String>, cx: &mut Context<Self>) {
        match r {
            Ok(code) if code.is_empty() => self.status = tr("Signed in to Copilot").into(),
            Ok(code) => {
                cx.write_to_clipboard(ClipboardItem::new_string(code));
                self.status = tr("Sign-in code copied: paste it on the GitHub page that opened, then click Authorize.").into();
            }
            Err(e) => self.status = e.into(),
        }
        cx.notify();
    }

    #[allow(clippy::too_many_lines)]
    fn render_copilot(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::copilot::Status;
        let (text, show_signin, show_signout): (SharedString, bool, bool) = match self.copilot.status() {
            Status::Off => (tr("Off. Turn Copilot suggestions on in the Editor section.").into(), false, false),
            Status::Starting => (tr("Checking Copilot…").into(), false, false),
            Status::NotInstalled => (
                tr("Not installed. Install it once with: npm install -g @github/copilot-language-server (Node.js 20.8 or later).").into(),
                false,
                false,
            ),
            Status::Ready => (
                match self.copilot.user() {
                    Some(u) => crate::trf!("Ready, signed in as {user}. Suggestions appear as ghost text a moment after you stop typing; Tab accepts."; user => u).into(),
                    None => tr("Ready. Suggestions appear as ghost text a moment after you stop typing.").into(),
                },
                false,
                true,
            ),
            Status::NotSignedIn(m) => (
                if m.is_empty() { tr("Not signed in to Copilot yet.").into() } else { m.into() },
                true,
                false,
            ),
            Status::Warning(m) => (
                if m.is_empty() { tr("Copilot has a temporary problem.").into() } else { m.into() },
                false,
                false,
            ),
            Status::Inactive => (tr("Copilot ignores this file.").into(), false, false),
            Status::Error(e) => (e.into(), true, false),
        };
        let code = self.copilot.user_code();
        let mut col = v_flex()
            .w_full()
            .max_w(theme::u(360.))
            .min_w_0()
            .gap_1()
            .text_sm()
            .child(div().child(text));
        if matches!(self.copilot.status(), Status::NotInstalled) || self.copilot_installing {
            if self.copilot_installing {
                col = col.child(install_progress(!cx.reduce_motion()));
            } else if crate::copilot::npm_present() {
                col = col.child(
                    Button::new("cpl-install")
                        .label(tr("Install server"))
                        .xsmall()
                        .loading(self.copilot_installing)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.copilot_installing {
                                return;
                            }
                            this.copilot_installing = true;
                            cx.notify();
                            cx.spawn(async move |this, cx| {
                                let r = cx
                                    .background_spawn(async move {
                                        #[cfg(windows)]
                                        let out = crate::proc::shell_command(
                                            "npm install -g @github/copilot-language-server",
                                        )
                                        .output();
                                        #[cfg(not(windows))]
                                        let out = std::process::Command::new("npm")
                                            .args([
                                                "install",
                                                "-g",
                                                "@github/copilot-language-server",
                                            ])
                                            .output();
                                        match out {
                                            Ok(o) if o.status.success() => Ok(()),
                                            Ok(o) => Err(crate::copilot::npm_install_error(
                                                &String::from_utf8_lossy(&o.stderr),
                                                &o.status.to_string(),
                                            )),
                                            Err(e) => Err(e.to_string()),
                                        }
                                    })
                                    .await;
                                let installed = this
                                    .update(cx, |this, cx| {
                                        this.copilot_installing = false;
                                        cx.notify();
                                        match r {
                                            Ok(()) => {
                                                this.copilot.retry();
                                                this.status =
                                                    tr("Copilot server installed.").into();
                                                Some(this.copilot.clone())
                                            }
                                            Err(e) => {
                                                this.status =
                                                    crate::trf!("Install failed: {e}"; e => e)
                                                        .into();
                                                None
                                            }
                                        }
                                    })
                                    .ok()
                                    .flatten();
                                if let Some(copilot) = installed {
                                    let started =
                                        cx.background_spawn(async move { copilot.start() }).await;
                                    _ = this.update(cx, |this, cx| {
                                        if let Err(e) = started {
                                            this.status = e.into();
                                        }
                                        cx.notify();
                                    });
                                }
                            })
                            .detach();
                        })),
                );
            } else {
                col = col.child(
                    Button::new("cpl-node")
                        .label(tr("Get Node.js"))
                        .xsmall()
                        .on_click(|_, _, cx| cx.open_url("https://nodejs.org")),
                );
            }
        }
        if let Some(notice) = self.copilot.notice() {
            col = col.child(div().text_xs().text_color(c(theme::FG_MUTED)).child(notice));
        }
        if let Some(code) = code {
            let copy = code.clone();
            col = col.child(
                v_flex()
                    .gap_1()
                    .child(div().child(crate::trf!("Your sign-in code: {code}"; code => code)))
                    .child(div().text_xs().text_color(c(theme::FG_MUTED)).child(tr("Paste it on github.com/login/device and click Authorize; this page updates by itself.")))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                Button::new("cpl-copy")
                                    .label(tr("Copy code"))
                                    .xsmall()
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                                    }),
                            )
                            .child(Button::new("cpl-open").label(tr("Open GitHub")).xsmall().on_click(|_, _, cx| cx.open_url("https://github.com/login/device"))),
                    ),
            );
        }
        col = col.child(
            h_flex()
                .gap_1()
                .when(show_signin, |row| {
                    row.child(
                        Button::new("cpl-in")
                            .label(tr("Sign in"))
                            .xsmall()
                            .primary()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let copilot = this.copilot.clone();
                                cx.spawn(async move |this, cx| {
                                    let r =
                                        cx.background_spawn(async move { copilot.sign_in() }).await;
                                    _ = this
                                        .update(cx, |this, cx| this.copilot_signin_result(r, cx));
                                })
                                .detach();
                            })),
                    )
                })
                .when(show_signout, |row| {
                    row.child(
                        Button::new("cpl-out")
                            .label(tr("Sign out"))
                            .xsmall()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let copilot = this.copilot.clone();
                                cx.spawn(async move |this, cx| {
                                    cx.background_spawn(async move { copilot.sign_out() }).await;
                                    _ = this.update(cx, |this, cx| {
                                        this.status = tr("Signed out of Copilot").into();
                                        cx.notify();
                                    });
                                })
                                .detach();
                            })),
                    )
                }),
        );
        col.into_any_element()
    }

    fn render_github(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(a) = &self.github {
            return h_flex()
                .gap_2()
                .text_sm()
                .child(format!(
                    "{} ({})",
                    a.login,
                    if a.source == "gh" {
                        "GitHub CLI"
                    } else {
                        "token"
                    }
                ))
                .child(
                    Button::new("gh-out")
                        .label(tr("Sign out"))
                        .xsmall()
                        .on_click(cx.listener(|this, _, _, cx| {
                            let _ = crate::github::logout();
                            this.github = None;
                            cx.notify();
                        })),
                )
                .into_any_element();
        }
        v_flex()
            .w_full()
            .max_w(px(360.))
            .gap_1p5()
            .child(crate::ui::McInput::new(&self.github_input).small())
            .child(
                h_flex()
                    .gap_1p5()
                    .flex_wrap()
                    .child(
                        Button::new("gh-token")
                            .label(tr("Sign in with token"))
                            .xsmall()
                            .primary()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let t = this.github_input.read(cx).value().to_string();
                                cx.spawn(async move |this, cx| {
                                    let r = cx
                                        .background_spawn(
                                            async move { crate::github::login_token(&t) },
                                        )
                                        .await;
                                    _ = this.update(cx, |this, cx| this.github_result(r, cx));
                                })
                                .detach();
                            })),
                    )
                    .child(
                        Button::new("gh-cli")
                            .label(tr("Use GitHub CLI login"))
                            .xsmall()
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.spawn(async move |this, cx| {
                                    let r = cx
                                        .background_spawn(async move { crate::github::login_cli() })
                                        .await;
                                    _ = this.update(cx, |this, cx| this.github_result(r, cx));
                                })
                                .detach();
                            })),
                    ),
            )
            .into_any_element()
    }
}

fn install_progress(animate: bool) -> AnyElement {
    let bar = div()
        .absolute()
        .top_0()
        .h_full()
        .w(relative(0.35))
        .rounded_full()
        .bg(c(theme::ACCENT));
    let bar_el = if animate {
        bar.with_animation(
            "cpl-install-bar",
            Animation::new(Duration::from_millis(1300))
                .repeat()
                .with_easing(gpui_kit::ease_in_out),
            |d, t| d.left(relative(-0.35 + 1.35 * t)),
        )
        .into_any_element()
    } else {
        bar.left(relative(0.32)).into_any_element()
    };
    v_flex()
        .w_full()
        .gap_1p5()
        .child(
            h_flex()
                .gap_2()
                .text_sm()
                .text_color(c(theme::FG_STRONG))
                .child(gpui_kit::component::spinner::Spinner::new().icon(gpui_kit::assets::IconName::LoaderCircle).small().color(c(theme::ACCENT_TEXT)))
                .child(tr("Installing the Copilot server…")),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(3.))
                .rounded_full()
                .overflow_hidden()
                .bg(c(theme::BG_HOVER))
                .child(bar_el),
        )
        .child(div().text_xs().text_color(c(theme::FG_DIM)).child(tr("npm is downloading @github/copilot-language-server; this usually takes a minute or two. You can keep working.")))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{matches_query, step_theme_sel, Settings};

    #[test]
    #[cfg(feature = "embedded-preview")]
    fn webview_notice_is_on_by_default() {
        assert!(Settings::default().preview_webview_notice);
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(old.preview_webview_notice);
        let off: Settings = serde_json::from_str("{\"preview_webview_notice\":false}").unwrap();
        assert!(!off.preview_webview_notice);
    }

    #[test]
    fn saved_wallpapers_migrate_retired_scenes_to_screentone() {
        for (saved, expected) in [
            ("sky", "screentone"),
            ("ocean", "screentone"),
            ("river", "screentone"),
            ("beach", "screentone"),
            ("mountains", "screentone"),
            ("anime", "screentone"),
            ("aurora", "screentone"),
            ("rain", "screentone"),
            ("snow", "screentone"),
            ("desert", "screentone"),
            ("forest", "screentone"),
            ("space", "screentone"),
            ("screentone", "screentone"),
            ("none", "none"),
            ("", ""),
        ] {
            let s: Settings = serde_json::from_value(serde_json::json!({
                "bg_scene": saved, "bg_motion": true
            }))
            .unwrap();
            assert_eq!(s.bg_scene, expected);
        }
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.scene(), Some(crate::scene::Scene::Screentone));
    }

    #[test]
    fn theme_dropdown_selection_wraps_around() {
        assert_eq!(step_theme_sel(0, 7, -1), 6);
        assert_eq!(step_theme_sel(6, 7, 1), 0);
        assert_eq!(step_theme_sel(2, 7, 1), 3);
        assert_eq!(step_theme_sel(0, 0, 1), 0);
    }

    #[test]
    fn search_matches_multi_word_queries() {
        assert!(matches_query("", &["anything"]));
        assert!(matches_query(
            "font size",
            &["Font size", "Pixels in editor"]
        ));
        assert!(matches_query(
            "liquid glass",
            &["Appearance", "Translucent Liquid Glass panel"]
        ));
        assert!(!matches_query(
            "font missingword",
            &["Font size", "Pixels in editor"]
        ));
    }

    #[test]
    fn scroll_speed_clamps_hand_edited_values() {
        let mut s = Settings::default();
        assert_eq!(s.scroll_speed(), 1.);
        s.scroll_sensitivity = 0.1;
        assert_eq!(s.scroll_speed(), 0.5);
        s.scroll_sensitivity = 9.;
        assert_eq!(s.scroll_speed(), 3.);
        s.scroll_sensitivity = f32::NAN;
        assert_eq!(s.scroll_speed(), 1.);
    }

    #[test]
    fn reset_defaults_restores_section_fields() {
        let mut s = Settings::default();
        s.theme = "tavryne-sky".into();
        s.glass = true;
        s.bg_scene = "none".into();
        s.font_size = 20.;
        s.copilot = false;
        s.open_vsx = true;

        s.reset_appearance();
        assert_eq!(s.theme, Settings::default().theme);
        assert!(!s.glass);
        assert_eq!(s.bg_scene, "screentone");
        assert_eq!(s.font_size, 20.);

        s.reset_editor();
        assert_eq!(s.font_size, Settings::default().font_size);
        assert!(s.copilot);
        assert!(!s.open_vsx);
        let old: Settings = serde_json::from_str(r#"{"font_size":14}"#).unwrap();
        assert!(
            !old.open_vsx,
            "settings saved before the store option keep the VS Code Marketplace"
        );
    }

    #[test]
    fn update_resume_round_trips_and_consumes_once() {
        use std::path::PathBuf;
        let dir = std::env::temp_dir().join(format!("fx-upd-resume-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let now = super::unix_now_ms();
        let snap = super::UpdateResume {
            created_ms: now,
            agent_open: true,
            agent_full: true,
            sidebar_open: false,
            panel_open: true,
            active_chat_id: Some(42),
            agent_draft: "tolong cek endpoint".into(),
            agent_attachments: vec![PathBuf::from("routes/web.php")],
            agent_queue: vec![("lanjutin test".into(), vec![])],
            resume_prompt: Some("Continue".into()),
            dirty_docs: vec![super::DirtyDocDraft {
                path: PathBuf::from("app.php"),
                text: "<?php echo 1;".into(),
                line: 1,
                col: 5,
            }],
            local_servers: vec![crate::local_server::SavedServer {
                id: "srv-1".into(),
                name: "laravel".into(),
                command: "php artisan serve".into(),
                cwd: PathBuf::from("."),
                pid: 12345,
                urls: vec!["http://127.0.0.1:8000".into()],
                started_ms: now,
            }],
        };
        let path = dir.join(super::UPDATE_RESUME_FILE);
        std::fs::write(&path, serde_json::to_string_pretty(&snap).unwrap()).unwrap();
        let loaded = super::UpdateResume::take_in(&dir, now + 5_000).expect("resume present");
        assert_eq!(loaded.active_chat_id, Some(42));
        assert_eq!(loaded.agent_draft, "tolong cek endpoint");
        assert_eq!(loaded.dirty_docs.len(), 1);
        assert_eq!(loaded.local_servers.len(), 1);
        assert!(super::UpdateResume::take_in(&dir, now + 5_000).is_none());

        // Stale snapshot (>10 min) is rejected.
        std::fs::write(&path, serde_json::to_string_pretty(&snap).unwrap()).unwrap();
        assert!(super::UpdateResume::take_in(&dir, now + super::UPDATE_RESUME_MAX_AGE_MS + 1).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
