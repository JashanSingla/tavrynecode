use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use tavryne_coderun::{
    CodeRunInstall, RunRequest, WorkingDirectory as CodeRunWorkingDirectory, discover, resolve,
};
use tavryne_editor::EditorSettings as EngineEditorSettings;
use tavryne_filesystem::{SearchOptions, TreeOptions};
use tavryne_formatter::FormatOptions;
use tavryne_indent::IndentOptions;
use tavryne_terminal::{TerminalOptions, TerminalSize};

use crate::error::{ConfigError, Result};
use crate::paths::{ConfigPaths, PortableMode};

/// All user settings, loaded from `settings.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub workbench: WorkbenchSettings,
    pub editor: EditorSettings,
    pub appearance: AppearanceSettings,
    pub files: FileSettings,
    pub search: SearchSettings,
    pub terminal: TerminalSettings,
    pub tools: ToolsSettings,
    pub session: SessionSettings,
    pub updates: UpdateSettings,
    pub wsl: WslSettings,
}

impl Settings {
    /// Load settings from `path`.
    ///
    /// A missing file is not an error: it means "use defaults", which keeps a
    /// first launch free of setup steps.
    pub fn load(path: &Path) -> Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse_at(&text, path),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(ConfigError::Read {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    /// Parse settings from a TOML string and normalize them.
    pub fn parse(text: &str) -> Result<Self> {
        Self::parse_at(text, Path::new("<memory>"))
    }

    fn parse_at(text: &str, path: &Path) -> Result<Self> {
        let mut settings: Self = toml::from_str(text).map_err(|error| ConfigError::Parse {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
        settings.normalize();
        Ok(settings)
    }

    /// Serialize settings as pretty TOML.
    pub fn to_toml(&self) -> Result<String> {
        toml::to_string_pretty(self).map_err(|error| ConfigError::Serialize(error.to_string()))
    }

    /// Atomically write settings to `path`, creating parent directories.
    pub fn save(&self, path: &Path) -> Result<()> {
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|source| ConfigError::Write {
            path: parent.to_path_buf(),
            source,
        })?;
        let text = self.to_toml()?;
        let mut temporary = NamedTempFile::new_in(parent).map_err(|source| ConfigError::Write {
            path: path.to_path_buf(),
            source,
        })?;
        temporary
            .write_all(text.as_bytes())
            .and_then(|_| temporary.flush())
            .map_err(|source| ConfigError::Write {
                path: path.to_path_buf(),
                source,
            })?;
        temporary
            .persist(path)
            .map_err(|error| ConfigError::Write {
                path: path.to_path_buf(),
                source: error.error,
            })?;
        Ok(())
    }

    /// Clamp values into ranges the application can render and edit.
    pub fn normalize(&mut self) {
        self.editor.normalize();
        self.appearance.normalize();
        self.files.normalize();
        self.search.normalize();
        self.terminal.normalize();
        self.tools.normalize();
        self.session.normalize();
        self.wsl.normalize();
    }
}

/// Workbench-level preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkbenchSettings {
    /// Open the Welcome tab when a window starts without a workspace or files.
    pub show_welcome_on_startup: bool,
    /// Dock the compact agent chat on the right edge.
    pub agent_docked: bool,
}

impl Default for WorkbenchSettings {
    fn default() -> Self {
        Self {
            show_welcome_on_startup: true,
            agent_docked: false,
        }
    }
}

/// Editor behaviour and typography.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorSettings {
    pub tab_size: usize,
    pub insert_spaces: bool,
    pub auto_indent: bool,
    pub auto_indent_pasted_blocks: bool,
    pub auto_close_brackets: bool,
    pub auto_close_quotes: bool,
    pub format_on_save: bool,
    pub trim_trailing_whitespace: bool,
    pub insert_final_newline: bool,
    pub word_wrap: bool,
    pub line_numbers: bool,
    pub highlight_current_line: bool,
    pub bracket_matching: bool,
    pub cursor_blink: bool,
    /// Draw a faint dot for every space and an arrow for every tab.
    pub show_whitespace: bool,
    /// Show fold arrows in the gutter for indented blocks.
    pub folding: bool,
    /// Lines kept visible above and below the caret while scrolling.
    pub cursor_padding: usize,
    /// Leave room below the last line so it can sit mid-screen.
    pub scroll_past_end: bool,
    /// Ask GitHub Copilot for inline suggestions at the caret.
    pub copilot: bool,
    pub font_size: f32,
    pub font_family: String,
    pub max_width: usize,
    pub line_ending: LineEndingSetting,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            tab_size: 4,
            insert_spaces: true,
            auto_indent: true,
            auto_indent_pasted_blocks: true,
            auto_close_brackets: true,
            auto_close_quotes: true,
            format_on_save: false,
            trim_trailing_whitespace: false,
            insert_final_newline: true,
            word_wrap: false,
            line_numbers: true,
            highlight_current_line: false,
            bracket_matching: true,
            cursor_blink: true,
            show_whitespace: false,
            folding: true,
            cursor_padding: 0,
            scroll_past_end: false,
            copilot: true,
            font_size: 15.0,
            font_family: "monospace".to_string(),
            max_width: 100,
            line_ending: LineEndingSetting::Auto,
        }
    }
}

impl EditorSettings {
    fn normalize(&mut self) {
        self.tab_size = self.tab_size.clamp(1, 16);
        self.max_width = self.max_width.clamp(20, 500);
        self.cursor_padding = self.cursor_padding.min(12);
        self.font_size = finite(self.font_size, 15.0).clamp(6.0, 72.0);
        self.font_family = non_empty(&self.font_family, "monospace");
    }

    /// Indentation engine options derived from these settings.
    pub fn indent_options(&self) -> IndentOptions {
        IndentOptions {
            tab_size: self.tab_size,
            insert_spaces: self.insert_spaces,
            auto_indent: self.auto_indent,
            auto_indent_pasted_blocks: self.auto_indent_pasted_blocks,
        }
    }

    /// Editor engine settings derived from these settings.
    pub fn engine_settings(&self) -> EngineEditorSettings {
        EngineEditorSettings {
            auto_close_brackets: self.auto_close_brackets,
            auto_close_quotes: self.auto_close_quotes,
            cursor_padding: self.cursor_padding,
            scroll_past_end: self.scroll_past_end,
        }
    }

    /// Formatter options derived from these settings.
    pub fn format_options(&self) -> FormatOptions {
        FormatOptions {
            tab_size: self.tab_size,
            use_tabs: !self.insert_spaces,
            max_width: self.max_width,
            trailing_newline: self.insert_final_newline,
            trim_trailing_whitespace: self.trim_trailing_whitespace,
        }
    }
}

/// Which line ending new files should use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineEndingSetting {
    /// Keep the line ending detected in the file.
    #[default]
    Auto,
    /// Unix `\n`.
    Lf,
    /// Windows `\r\n`.
    Crlf,
}

/// Window chrome and theme selection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub theme: String,
    pub ui_scale: f32,
    pub show_status_bar: bool,
    pub show_sidebar: bool,
    /// Animated backdrop drawn behind the editor surface.
    pub background_scene: String,
    pub background_motion: bool,
    /// A PNG, JPEG or WebP picture behind the panels. Empty means no picture.
    pub background_image: Option<String>,
    /// How much of the picture shows through the surfaces.
    pub background_visibility: BackgroundVisibility,
    /// Scrim opacity over the backdrop (0 = none, 1 = opaque editor).
    pub background_dim: f32,
    /// Translucent panels over a blurred backdrop.
    pub glass: bool,
    /// Interface language tag: `auto`, `en`, `fr` or `ms`.
    pub language: String,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: "obsidian".to_string(),
            ui_scale: 1.0,
            show_status_bar: true,
            show_sidebar: true,
            background_scene: "sky".to_string(),
            background_motion: false,
            background_image: None,
            background_visibility: BackgroundVisibility::Balanced,
            background_dim: 0.35,
            glass: false,
            language: "en".to_string(),
        }
    }
}

impl AppearanceSettings {
    fn normalize(&mut self) {
        self.theme = non_empty(&self.theme, "obsidian");
        self.ui_scale = finite(self.ui_scale, 1.0).clamp(0.5, 3.0);
        self.background_scene = non_empty(&self.background_scene, "sky");
        self.background_image = self
            .background_image
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .map(ToOwned::to_owned);
        // Older builds stored a 0..1 dim instead of a named visibility. Keep
        // those files useful by translating the value once.
        let old_dim = finite(self.background_dim, 0.35).clamp(0.0, 1.0);
        if self.background_visibility == BackgroundVisibility::Balanced
            && (old_dim - BackgroundVisibility::Balanced.dim()).abs() > 0.001
        {
            self.background_visibility = BackgroundVisibility::from_dim(old_dim);
        }
        self.background_dim = self.background_visibility.dim();
        self.language = match self.language.trim().to_ascii_lowercase().as_str() {
            "auto" | "system" | "automatic" => "auto".to_string(),
            "fr" | "fr-fr" | "french" => "fr".to_string(),
            "ms" | "id" | "malay" | "indonesian" => "ms".to_string(),
            _ => "en".to_string(),
        };
    }

    /// The language to hand to the translation layer. `auto` follows the
    /// desktop locale and falls back to English.
    pub fn resolved_language(&self) -> &'static str {
        if self.language == "auto" {
            for key in ["LC_ALL", "LANG", "LC_MESSAGES"] {
                let Ok(value) = std::env::var(key) else {
                    continue;
                };
                let base = value
                    .split(['.', '@'])
                    .next()
                    .unwrap_or("")
                    .split(['_', '-'])
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                match base.as_str() {
                    "fr" => return "fr",
                    "ms" | "id" => return "ms",
                    _ => {}
                }
            }
            "en"
        } else {
            match self.language.as_str() {
                "fr" => "fr",
                "ms" => "ms",
                _ => "en",
            }
        }
    }

    /// Whether a backdrop (scene or picture) should be drawn.
    pub fn has_backdrop(&self) -> bool {
        self.background_image.is_some() || scene_id_is_valid(&self.background_scene)
    }
}

/// How strongly a background picture shows through the editor surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackgroundVisibility {
    /// Quiet: the picture is a hint behind the text.
    Subtle,
    /// The reference default.
    #[default]
    Balanced,
    /// The picture is clearly visible.
    Strong,
}

impl BackgroundVisibility {
    pub const ALL: [BackgroundVisibility; 3] = [
        BackgroundVisibility::Subtle,
        BackgroundVisibility::Balanced,
        BackgroundVisibility::Strong,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BackgroundVisibility::Subtle => "Subtle",
            BackgroundVisibility::Balanced => "Balanced",
            BackgroundVisibility::Strong => "Strong",
        }
    }

    /// Scrim opacity over the picture.
    pub fn dim(self) -> f32 {
        match self {
            BackgroundVisibility::Subtle => 0.55,
            BackgroundVisibility::Balanced => 0.35,
            BackgroundVisibility::Strong => 0.15,
        }
    }

    /// Alpha of the editor fill over the picture. Higher is more opaque.
    pub fn surface_alpha(self) -> u8 {
        match self {
            BackgroundVisibility::Subtle => 246,
            BackgroundVisibility::Balanced => 226,
            BackgroundVisibility::Strong => 190,
        }
    }

    fn from_dim(dim: f32) -> Self {
        if dim >= 0.45 {
            BackgroundVisibility::Subtle
        } else if dim <= 0.25 {
            BackgroundVisibility::Strong
        } else {
            BackgroundVisibility::Balanced
        }
    }
}

fn scene_id_is_valid(id: &str) -> bool {
    const SCENES: [&str; 12] = [
        "sky",
        "ocean",
        "mountains",
        "aurora",
        "forest",
        "river",
        "beach",
        "desert",
        "anime",
        "rain",
        "snow",
        "space",
    ];
    SCENES.contains(&id)
}

/// Explorer and document lifecycle settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileSettings {
    pub show_hidden: bool,
    pub respect_gitignore: bool,
    pub excludes: Vec<String>,
    pub auto_save: bool,
    pub auto_save_delay_ms: u64,
    pub watch_files: bool,
    pub max_file_size: u64,
}

impl Default for FileSettings {
    fn default() -> Self {
        Self {
            show_hidden: false,
            respect_gitignore: true,
            excludes: Vec::new(),
            auto_save: true,
            auto_save_delay_ms: 1_000,
            watch_files: true,
            max_file_size: 50 * 1024 * 1024,
        }
    }
}

impl FileSettings {
    fn normalize(&mut self) {
        self.auto_save_delay_ms = self.auto_save_delay_ms.clamp(100, 60_000);
        self.max_file_size = self.max_file_size.max(1024);
        self.excludes = normalized_list(&self.excludes);
    }

    /// Explorer options derived from these settings.
    pub fn tree_options(&self) -> TreeOptions {
        TreeOptions {
            show_hidden: self.show_hidden,
            respect_gitignore: self.respect_gitignore,
            excludes: self.excludes.clone(),
        }
    }
}

/// Workspace search defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchSettings {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub respect_gitignore: bool,
    pub include_hidden: bool,
    pub excludes: Vec<String>,
    pub max_results: usize,
    pub max_file_size: u64,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            case_sensitive: false,
            whole_word: false,
            regex: false,
            respect_gitignore: true,
            include_hidden: false,
            excludes: Vec::new(),
            max_results: 2_000,
            max_file_size: 2 * 1024 * 1024,
        }
    }
}

impl SearchSettings {
    fn normalize(&mut self) {
        self.max_results = self.max_results.max(1);
        self.max_file_size = self.max_file_size.max(1024);
        self.excludes = normalized_list(&self.excludes);
    }

    /// Search options for a query, using the configured defaults.
    pub fn search_options(&self, query: impl Into<String>) -> SearchOptions {
        SearchOptions {
            query: query.into(),
            case_sensitive: self.case_sensitive,
            whole_word: self.whole_word,
            regex: self.regex,
            respect_gitignore: self.respect_gitignore,
            include_hidden: self.include_hidden,
            excludes: self.excludes.clone(),
            max_results: self.max_results,
            max_file_size: self.max_file_size,
        }
    }
}

/// Integrated terminal settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    pub args: Vec<String>,
    pub environment: BTreeMap<String, String>,
    pub font_size: f32,
    pub scrollback: usize,
    pub cursor_blink: bool,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            shell: None,
            args: Vec::new(),
            environment: BTreeMap::new(),
            font_size: 13.0,
            scrollback: 10_000,
            cursor_blink: true,
        }
    }
}

impl TerminalSettings {
    fn normalize(&mut self) {
        self.font_size = finite(self.font_size, 13.0).clamp(6.0, 72.0);
        self.scrollback = self.scrollback.clamp(100, 1_000_000);
        self.shell = self
            .shell
            .as_deref()
            .map(str::trim)
            .filter(|shell| !shell.is_empty())
            .map(ToOwned::to_owned);
        self.environment.retain(|key, _| !key.trim().is_empty());
    }

    /// Terminal options derived from these settings.
    pub fn terminal_options(&self, working_directory: Option<PathBuf>) -> TerminalOptions {
        TerminalOptions {
            shell: self.shell.as_ref().map(PathBuf::from),
            args: self.args.clone(),
            working_directory,
            size: TerminalSize::default(),
            scrollback: self.scrollback,
            env: self
                .environment
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        }
    }
}

/// Windows Subsystem for Linux preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WslSettings {
    /// Read WSL folders through a helper inside the distribution instead of
    /// Windows' slower `\\wsl.localhost` share.
    pub helper: bool,
}

impl WslSettings {
    fn normalize(&mut self) {}
}

/// Settings for external tools.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ToolsSettings {
    pub coderun: CodeRunSettings,
    pub formatter: FormatterSettings,
}

impl ToolsSettings {
    fn normalize(&mut self) {
        self.coderun.normalize();
    }
}

/// CodeRun discovery and execution settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CodeRunSettings {
    pub enabled: bool,
    pub executable: String,
    pub auto_detect: bool,
    /// Install CodeRun from the latest GitHub release when it is missing.
    pub auto_install: bool,
    pub run_in_terminal: bool,
    pub working_directory: DirectorySetting,
    pub arguments: Vec<String>,
    pub environment: BTreeMap<String, String>,
    pub quiet: bool,
    pub time: bool,
}

impl Default for CodeRunSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            executable: "coderun".to_string(),
            auto_detect: true,
            auto_install: true,
            run_in_terminal: true,
            working_directory: DirectorySetting::default(),
            arguments: Vec::new(),
            environment: BTreeMap::new(),
            quiet: false,
            time: false,
        }
    }
}

impl CodeRunSettings {
    fn normalize(&mut self) {
        self.executable = non_empty(&self.executable, "coderun");
        self.environment.retain(|key, _| !key.trim().is_empty());
    }

    /// Locate CodeRun using auto-detection first, then the configured path.
    pub fn install(&self) -> tavryne_coderun::Result<CodeRunInstall> {
        if self.auto_detect {
            if let Some(install) = discover() {
                return Ok(install);
            }
        }
        resolve(&self.executable)
    }

    /// Build a run request from these defaults.
    pub fn run_request(
        &self,
        source: impl Into<PathBuf>,
        workspace: Option<PathBuf>,
    ) -> RunRequest {
        let mut request = RunRequest::new(source)
            .with_arguments(self.arguments.clone())
            .with_working_directory(self.working_directory.to_working_directory())
            .with_environment(
                self.environment
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone())),
            )
            .with_quiet(self.quiet)
            .with_timing(self.time);
        if let Some(workspace) = workspace {
            request = request.with_workspace(workspace);
        }
        request
    }
}

/// Where CodeRun runs the program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DirectorySetting {
    /// A named preset.
    Preset(WorkingDirectoryPreset),
    /// An explicit directory.
    Custom(PathBuf),
}

impl Default for DirectorySetting {
    fn default() -> Self {
        Self::Preset(WorkingDirectoryPreset::Workspace)
    }
}

impl DirectorySetting {
    pub fn to_working_directory(&self) -> CodeRunWorkingDirectory {
        match self {
            Self::Preset(WorkingDirectoryPreset::Workspace) => CodeRunWorkingDirectory::Workspace,
            Self::Preset(WorkingDirectoryPreset::Source) => CodeRunWorkingDirectory::SourceParent,
            Self::Custom(path) => CodeRunWorkingDirectory::Custom(path.clone()),
        }
    }
}

/// Named working-directory presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkingDirectoryPreset {
    Workspace,
    Source,
}

/// Optional external formatter adapters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatterSettings {
    /// Whether installed tools such as `rustfmt` may be used.
    pub external: bool,
}

impl Default for FormatterSettings {
    fn default() -> Self {
        Self { external: true }
    }
}

/// Session restoration settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionSettings {
    pub restore_workspace: bool,
    pub restore_open_files: bool,
    pub recent_limit: usize,
}

impl Default for SessionSettings {
    fn default() -> Self {
        Self {
            restore_workspace: true,
            restore_open_files: true,
            // Keep more history than Welcome shows so "More..." has entries.
            recent_limit: 50,
        }
    }
}

impl SessionSettings {
    fn normalize(&mut self) {
        self.recent_limit = self.recent_limit.clamp(1, 50);
    }
}

/// In-app update preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// Check GitHub Releases for a newer version after launch.
    pub check_on_startup: bool,
    /// Version whose release notes have already been shown.
    pub last_seen_version: String,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            check_on_startup: true,
            last_seen_version: String::new(),
        }
    }
}

/// Paths plus the settings loaded from them.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub paths: ConfigPaths,
    pub settings: Settings,
}

impl Config {
    /// Resolve paths and load settings for the current executable.
    pub fn load(mode: PortableMode) -> Result<Self> {
        Self::with_paths(ConfigPaths::resolve(mode)?)
    }

    /// Load settings from an existing set of paths.
    pub fn with_paths(paths: ConfigPaths) -> Result<Self> {
        let settings = Settings::load(&paths.settings_file())?;
        Ok(Self { paths, settings })
    }

    /// Reload settings from disk.
    pub fn reload(&mut self) -> Result<()> {
        self.settings = Settings::load(&self.paths.settings_file())?;
        Ok(())
    }

    /// Save settings to the resolved settings file.
    pub fn save(&self) -> Result<()> {
        self.paths.ensure_dirs()?;
        self.settings.save(&self.paths.settings_file())
    }
}

fn non_empty(value: &str, fallback: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

fn finite(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

fn normalized_list(values: &[String]) -> Vec<String> {
    values
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_blueprint() {
        let settings = Settings::default();
        assert_eq!(settings.editor.tab_size, 4);
        assert!(settings.editor.insert_spaces);
        assert!(settings.editor.auto_indent);
        assert!(settings.editor.auto_close_brackets);
        assert!(settings.editor.auto_close_quotes);
        assert!(!settings.editor.format_on_save);
        assert!(!settings.editor.word_wrap);
        assert!(settings.editor.line_numbers);
        assert!(!settings.editor.show_whitespace);
        assert!(settings.editor.folding);
        assert_eq!(settings.editor.cursor_padding, 0);
        assert!(!settings.editor.scroll_past_end);
        assert_eq!(settings.appearance.theme, "obsidian");
        assert_eq!(
            settings.appearance.background_visibility,
            BackgroundVisibility::Balanced
        );
        assert!(!settings.appearance.glass);
        assert!(!settings.workbench.agent_docked);
        assert!(!settings.wsl.helper);
        assert!(settings.tools.coderun.enabled);
        assert!(settings.files.auto_save);
        assert_eq!(settings.tools.coderun.executable, "coderun");
        assert!(settings.tools.coderun.auto_detect);
        assert!(settings.tools.coderun.auto_install);
        assert!(settings.tools.coderun.run_in_terminal);
        assert_eq!(
            settings.tools.coderun.working_directory,
            DirectorySetting::Preset(WorkingDirectoryPreset::Workspace)
        );
        assert!(settings.tools.formatter.external);
        assert!(settings.updates.check_on_startup);
    }

    #[test]
    fn updates_default_to_checking_on_startup() {
        let settings = Settings::parse("").unwrap();
        assert!(settings.updates.check_on_startup);

        let settings = Settings::parse("[updates]\ncheck_on_startup = false\n").unwrap();
        assert!(!settings.updates.check_on_startup);
    }

    #[test]
    fn parses_the_blueprint_editor_example() {
        let settings = Settings::parse(
            r#"
[editor]
tab_size = 2
insert_spaces = false
auto_indent = false
auto_close_brackets = false
auto_close_quotes = false
format_on_save = true
word_wrap = true
line_numbers = false
"#,
        )
        .unwrap();
        assert_eq!(settings.editor.tab_size, 2);
        assert!(!settings.editor.insert_spaces);
        assert!(!settings.editor.auto_indent);
        assert!(!settings.editor.auto_close_brackets);
        assert!(!settings.editor.auto_close_quotes);
        assert!(settings.editor.format_on_save);
        assert!(settings.editor.word_wrap);
        assert!(!settings.editor.line_numbers);
    }

    #[test]
    fn parses_the_blueprint_coderun_section() {
        let settings = Settings::parse(
            r#"
[tools.coderun]
enabled = true
executable = "/opt/coderun/bin/coderun"
auto_detect = false
run_in_terminal = true
working_directory = "source"
"#,
        )
        .unwrap();
        let coderun = &settings.tools.coderun;
        assert!(coderun.enabled);
        assert_eq!(coderun.executable, "/opt/coderun/bin/coderun");
        assert!(!coderun.auto_detect);
        assert!(coderun.run_in_terminal);
        assert_eq!(
            coderun.working_directory,
            DirectorySetting::Preset(WorkingDirectoryPreset::Source)
        );
    }

    #[test]
    fn autosave_can_be_disabled_in_settings() {
        let settings = Settings::parse("[files]\nauto_save = false\n").unwrap();
        assert!(!settings.files.auto_save);
    }

    #[test]
    fn partial_settings_keep_defaults() {
        let settings = Settings::parse("[editor]\ntab_size = 8\n").unwrap();
        assert_eq!(settings.editor.tab_size, 8);
        assert!(settings.editor.auto_close_brackets);
        assert_eq!(settings.appearance, AppearanceSettings::default());
        assert_eq!(settings.terminal, TerminalSettings::default());
    }

    #[test]
    fn unknown_keys_are_ignored_for_forward_compatibility() {
        let settings = Settings::parse(
            r#"
[editor]
future_option = true

[future]
enabled = true
"#,
        )
        .unwrap();
        assert_eq!(settings.editor, EditorSettings::default());
    }

    #[test]
    fn parses_the_new_editor_and_appearance_controls() {
        let settings = Settings::parse(
            r#"
[workbench]
agent_docked = true

[editor]
show_whitespace = true
folding = false
cursor_padding = 4
scroll_past_end = true

[appearance]
background_image = " /tmp/wall.png "
background_visibility = "strong"
glass = true
language = "system"

[wsl]
helper = true
"#,
        )
        .unwrap();
        assert!(settings.workbench.agent_docked);
        assert!(settings.editor.show_whitespace);
        assert!(!settings.editor.folding);
        assert_eq!(settings.editor.cursor_padding, 4);
        assert!(settings.editor.scroll_past_end);
        assert_eq!(
            settings.appearance.background_image.as_deref(),
            Some("/tmp/wall.png")
        );
        assert_eq!(
            settings.appearance.background_visibility,
            BackgroundVisibility::Strong
        );
        assert!((settings.appearance.background_dim - 0.15).abs() < 0.001);
        assert!(settings.appearance.glass);
        assert_eq!(settings.appearance.language, "auto");
        assert!(settings.wsl.helper);
    }

    #[test]
    fn maps_the_legacy_background_dim_to_a_visibility_name() {
        let settings = Settings::parse("[appearance]\nbackground_dim = 0.8\n").unwrap();
        assert_eq!(
            settings.appearance.background_visibility,
            BackgroundVisibility::Subtle
        );
        assert!((settings.appearance.background_dim - 0.55).abs() < 0.001);
    }

    #[test]
    fn cursor_padding_is_clamped() {
        let settings = Settings::parse("[editor]\ncursor_padding = 99\n").unwrap();
        assert_eq!(settings.editor.cursor_padding, 12);
    }

    #[test]
    fn normalizes_out_of_range_values() {
        let settings = Settings::parse(
            r#"
[editor]
tab_size = 0
max_width = 1
font_size = nan
font_family = "   "

[appearance]
theme = "  "
ui_scale = 99.0

[files]
auto_save_delay_ms = 1
excludes = ["  ", "target", " "]

[search]
max_results = 0

[terminal]
scrollback = 0

[tools.coderun]
executable = "   "

[session]
recent_limit = 0
"#,
        )
        .unwrap();

        assert_eq!(settings.editor.tab_size, 1);
        assert_eq!(settings.editor.max_width, 20);
        assert_eq!(settings.editor.font_size, 15.0);
        assert_eq!(settings.editor.font_family, "monospace");
        assert_eq!(settings.appearance.theme, "obsidian");
        assert_eq!(settings.appearance.ui_scale, 3.0);
        assert_eq!(settings.files.auto_save_delay_ms, 100);
        assert_eq!(settings.files.excludes, vec!["target".to_string()]);
        assert_eq!(settings.search.max_results, 1);
        assert_eq!(settings.terminal.scrollback, 100);
        assert_eq!(settings.tools.coderun.executable, "coderun");
        assert_eq!(settings.session.recent_limit, 1);
    }

    #[test]
    fn roundtrips_through_toml() {
        let settings = Settings::default();
        let text = settings.to_toml().unwrap();
        let parsed = Settings::parse(&text).unwrap();
        assert_eq!(parsed, settings);
        assert!(text.contains("[editor]"));
        assert!(text.contains("[tools.coderun]"));
        assert!(text.contains("[workbench]"));
        assert!(text.contains("show_welcome_on_startup = true"));
    }

    #[test]
    fn welcome_startup_preference_defaults_to_enabled() {
        assert!(Settings::default().workbench.show_welcome_on_startup);

        let settings = Settings::parse(
            r#"
[workbench]
show_welcome_on_startup = false
"#,
        )
        .unwrap();
        assert!(!settings.workbench.show_welcome_on_startup);
    }

    #[test]
    fn saves_and_loads_from_disk() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.toml");
        let mut settings = Settings::default();
        settings.editor.tab_size = 2;
        settings.appearance.theme = "ocean".to_string();
        settings.save(&path).unwrap();

        let loaded = Settings::load(&path).unwrap();
        assert_eq!(loaded.editor.tab_size, 2);
        assert_eq!(loaded.appearance.theme, "ocean");
    }

    #[test]
    fn a_missing_file_uses_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let loaded = Settings::load(&directory.path().join("missing.toml")).unwrap();
        assert_eq!(loaded, Settings::default());
    }

    #[test]
    fn invalid_toml_reports_the_path() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.toml");
        fs::write(&path, "this is not toml = = =").unwrap();
        let error = Settings::load(&path).unwrap_err();
        assert!(matches!(error, ConfigError::Parse { .. }));
        assert!(error.to_string().contains("settings.toml"));
    }

    #[test]
    fn config_loads_and_saves_through_paths() {
        let directory = tempfile::tempdir().unwrap();
        let paths = ConfigPaths::portable(directory.path().join("portable"));
        let mut config = Config::with_paths(paths).unwrap();
        assert_eq!(config.settings, Settings::default());

        config.settings.editor.tab_size = 2;
        config.save().unwrap();
        assert!(config.paths.settings_file().is_file());

        let reloaded = Config::with_paths(config.paths.clone()).unwrap();
        assert_eq!(reloaded.settings.editor.tab_size, 2);
    }

    #[test]
    fn directory_setting_parses_presets_and_custom_paths() {
        #[derive(Deserialize)]
        struct Holder {
            working_directory: DirectorySetting,
        }

        let workspace: Holder = toml::from_str("working_directory = \"workspace\"").unwrap();
        assert_eq!(
            workspace.working_directory,
            DirectorySetting::Preset(WorkingDirectoryPreset::Workspace)
        );

        let source: Holder = toml::from_str("working_directory = \"source\"").unwrap();
        assert_eq!(
            source.working_directory,
            DirectorySetting::Preset(WorkingDirectoryPreset::Source)
        );

        let custom: Holder = toml::from_str("working_directory = \"/tmp/build\"").unwrap();
        assert_eq!(
            custom.working_directory,
            DirectorySetting::Custom(PathBuf::from("/tmp/build"))
        );
    }

    #[test]
    fn line_ending_setting_parses() {
        let settings = Settings::parse("[editor]\nline_ending = \"lf\"\n").unwrap();
        assert_eq!(settings.editor.line_ending, LineEndingSetting::Lf);
        let settings = Settings::parse("[editor]\nline_ending = \"crlf\"\n").unwrap();
        assert_eq!(settings.editor.line_ending, LineEndingSetting::Crlf);
        let settings = Settings::parse("[editor]\nline_ending = \"auto\"\n").unwrap();
        assert_eq!(settings.editor.line_ending, LineEndingSetting::Auto);
    }

    #[test]
    fn editor_settings_convert_to_engine_options() {
        let mut settings = EditorSettings {
            tab_size: 2,
            insert_spaces: false,
            max_width: 88,
            ..EditorSettings::default()
        };
        settings.normalize();

        let indent = settings.indent_options();
        assert_eq!(indent.tab_size, 2);
        assert!(!indent.insert_spaces);
        assert!(indent.auto_indent);

        let engine = settings.engine_settings();
        assert!(engine.auto_close_brackets);
        assert!(engine.auto_close_quotes);

        let format = settings.format_options();
        assert_eq!(format.tab_size, 2);
        assert!(format.use_tabs);
        assert_eq!(format.max_width, 88);
        assert!(format.trailing_newline);
    }

    #[test]
    fn search_and_file_settings_convert_to_filesystem_options() {
        let settings = Settings::default();
        let search = settings.search.search_options("needle");
        assert_eq!(search.query, "needle");
        assert!(!search.case_sensitive);
        assert!(search.respect_gitignore);
        assert_eq!(search.max_results, 2_000);

        let tree = settings.files.tree_options();
        assert!(!tree.show_hidden);
        assert!(tree.respect_gitignore);
        assert!(tree.excludes.is_empty());
    }

    #[test]
    fn terminal_settings_convert_to_terminal_options() {
        let mut settings = TerminalSettings {
            shell: Some("/bin/zsh".to_string()),
            args: vec!["-l".to_string()],
            ..TerminalSettings::default()
        };
        settings
            .environment
            .insert("APP_ENV".to_string(), "test".to_string());
        settings.normalize();

        let options = settings.terminal_options(Some(PathBuf::from("/work")));
        assert_eq!(options.shell, Some(PathBuf::from("/bin/zsh")));
        assert_eq!(options.args, vec!["-l".to_string()]);
        assert_eq!(options.working_directory, Some(PathBuf::from("/work")));
        assert_eq!(options.scrollback, 10_000);
        assert_eq!(
            options.env,
            vec![("APP_ENV".to_string(), "test".to_string())]
        );
    }

    #[test]
    fn coderun_settings_build_run_requests() {
        let mut settings = CodeRunSettings {
            arguments: vec!["--flag".to_string()],
            quiet: true,
            time: true,
            ..CodeRunSettings::default()
        };
        settings
            .environment
            .insert("APP_ENV".to_string(), "test".to_string());
        settings.working_directory = DirectorySetting::Custom(PathBuf::from("/tmp/build"));

        let request = settings.run_request("main.py", Some(PathBuf::from("/work")));
        assert_eq!(request.source, PathBuf::from("main.py"));
        assert_eq!(request.arguments, vec!["--flag".to_string()]);
        assert_eq!(request.workspace, Some(PathBuf::from("/work")));
        assert_eq!(
            request.working_directory,
            CodeRunWorkingDirectory::Custom(PathBuf::from("/tmp/build"))
        );
        assert_eq!(
            request.environment,
            vec![("APP_ENV".to_string(), "test".to_string())]
        );
        assert!(request.quiet);
        assert!(request.time);
    }
}
