//! The eframe application shell.
//!
//! This module owns the window, the panels and all desktop side effects. The
//! [`Application`] core remains toolkit-independent: every file dialog,
//! clipboard write, URL launch and window close is requested through
//! [`AppRequest`] and handled here.
//!
//! Rendering is a projection of application state. Widgets may mutate the
//! editor through the core, but they never touch the filesystem directly.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{
    Align, Align2, Color32, Context, CornerRadius, Frame, Key, Layout, Margin, Modifiers, Order,
    Pos2, Rect, RichText, Sense, Stroke, Ui, UiBuilder, Vec2, ViewportCommand,
};
use tavryne_app::{AppRequest, Application, Focus, KeyHandling, Overlay, Pane, SidebarView, TabId};
use tavryne_commands::{Command, KeyChord, KeyName};
use tavryne_config::{Config, EditorSettings as EditorOptions, Settings};
use tavryne_editor::Motion;
use tavryne_terminal::{KeyModifiers, TerminalKey};
use tavryne_theme::Theme;

use crate::activity::{self, ActivityAction};
use crate::agent_settings_view::{self, AgentSettingsAction};
use crate::agent_view::{self, AgentUi};
use crate::command_palette::{self, PaletteAction, PaletteState};
use crate::design;
use crate::dialogs::{self, FindUiState, PromptAction, PromptKind, PromptState, SettingsAction};
use crate::editor_widget::{self, EditorUiState};
use crate::extensions_view::{self, ExtensionsAction, ExtensionsUi};
use crate::git::{self, GitUiAction};
use crate::github_view::{self, GithubAction};
use crate::keymap;
use crate::liveshare_view::{self, LiveShareAction, LiveShareUi};
use crate::minimap;
use crate::preview_view::{self, PreviewAction};
use crate::remote_view::{self, RemoteAction};
use crate::run_view::RunAction;
use crate::sidebar::{self, SidebarAction};
use crate::statusbar::{self, StatusAction};
use crate::style;
use crate::tabs::{self, TabAction};
use crate::terminal_view::{self, TerminalUiState};
use crate::theme_menu::{self, ThemeMenuAction};
use crate::titlebar::{self, TitleAction};
use crate::util::{color32, open_external, relative_display, text_edit_focused};
use crate::walkthrough::{self, WalkthroughUiAction};
use crate::welcome::{self, WelcomeAction};
use crate::whats_new_view::{self, WhatsNewAction};
use crate::worktree_view::{self, WorktreeAction};

/// Transient view state that is not owned by the application core.
struct UiState {
    editors: HashMap<TabId, EditorUiState>,
    terminal: TerminalUiState,
    /// Last usable width of the primary sidebar, restored when it reopens.
    sidebar_width: f32,
    /// A view moved to the right side of the workbench.
    right_view: Option<SidebarView>,
    /// Whether the right dock is currently shown.
    right_visible: bool,
    /// Last usable width of the right dock.
    right_width: f32,
    palette: PaletteState,
    prompt: PromptState,
    find: FindUiState,
    git: git::GitUiState,
    scm: sidebar::SourceControlUiState,
    agent: AgentUi,
    extensions: ExtensionsUi,
    liveshare: LiveShareUi,
    background: crate::background::Background,
    /// Path of the picture currently loaded behind the workbench.
    background_image_path: String,
    background_image: Option<egui::TextureHandle>,
    background_image_failed: bool,
    /// A configured picture being read and decoded on a worker thread.
    background_image_load: Option<BackgroundImageLoad>,
    fluxdoc: crate::fluxdoc_view::FluxdocUi,
    viewer: crate::viewer_view::ViewerUi,
    settings_draft: Option<Settings>,
    theme: Theme,
    editor_options: EditorOptions,
    applied_theme: String,
    applied_language: String,
    applied_scale: f32,
    applied_font_size: f32,
    last_overlay: Overlay,
    last_title: String,
    /// Screen rectangle of the active code pane, used to place the find bar.
    find_anchor: Rect,
    /// Whether the floating theme picker above the status bar is open.
    theme_menu: bool,
    /// Screen rectangle of the status bar, used to anchor the theme picker.
    theme_anchor: Rect,
    /// Palette cross-fade in flight after a theme change.
    theme_fade: Option<ThemeFade>,
}

/// A background picture being read and decoded off the UI thread.
struct BackgroundImageLoad {
    receiver: std::sync::mpsc::Receiver<Option<egui::ColorImage>>,
}

/// A theme change eased over a few frames instead of snapping.
struct ThemeFade {
    from: Theme,
    to: Theme,
    started: Instant,
}

/// Duration of the palette cross-fade in seconds.
const THEME_FADE_SECONDS: f32 = 0.28;

/// Whether an egui key event should be encoded for the terminal.
///
/// Printable characters arrive through `Event::Text`; using both paths wrote
/// every letter twice. Key events are reserved for non-text keys and for
/// Ctrl/Alt/Meta chords that carry meaning of their own.
fn terminal_key_event(key: Key, modifiers: Modifiers) -> bool {
    modifiers.ctrl || modifiers.alt || modifiers.command || keymap::key_char(key).is_none()
}

/// Whether an `Event::Text` should be written to the terminal.
///
/// Modified text is either handled as a key chord or belongs to an application
/// shortcut; writing it here as well would duplicate input.
fn terminal_text_event(modifiers: Modifiers) -> bool {
    !(modifiers.ctrl || modifiers.alt || modifiers.command)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TerminalClipboardAction {
    CopySelection,
    SendCtrl(char),
    Ignore,
}

/// Decide what a platform copy/cut event means for the terminal.
///
/// A selection always wins. With no selection, only the platform's real
/// Ctrl+C/Ctrl+X shortcut is forwarded as a control byte; Cmd+C on macOS must
/// not interrupt the shell.
fn terminal_clipboard_action(
    has_selection: bool,
    modifiers: Modifiers,
    cut: bool,
) -> TerminalClipboardAction {
    if has_selection {
        return TerminalClipboardAction::CopySelection;
    }
    let control = if cfg!(target_os = "macos") {
        modifiers.ctrl && !modifiers.command
    } else {
        modifiers.ctrl || modifiers.command
    };
    if control && !modifiers.shift {
        TerminalClipboardAction::SendCtrl(if cut { 'X' } else { 'C' })
    } else {
        TerminalClipboardAction::Ignore
    }
}

/// The Tavryne Code window.
pub struct TavryneApp {
    app: Application,
    ui: UiState,
    /// Set once the window may actually close.
    quitting: bool,
    last_tick: Instant,
    /// Command-line paths that have not been opened yet.
    startup_paths: Vec<PathBuf>,
    startup_run_file: Option<PathBuf>,
    startup_focus_pending: bool,
    /// The first frame is painted before any startup work begins.
    startup_started: bool,
    /// Set once the deferred profile state (chats, extensions) is loaded.
    startup_loaded: bool,
    /// Set once session restore and command-line paths have been applied.
    startup_finished: bool,
    /// Set once a diagnostic screenshot has been requested.
    screenshot_requested: bool,
    /// Set once the frame has been written, so it is captured only once.
    screenshot_done: bool,
}

impl TavryneApp {
    /// Build the shell around a loaded configuration.
    pub fn new(config: Config) -> Self {
        let mut app = Application::new_deferred(config);
        let theme = app.themes().active().clone();
        let editor_options = app.settings().editor.clone();
        let appearance = app.settings().appearance.clone();
        let mut background = crate::background::Background::default();
        background.animate = appearance.background_motion;
        background.dim = appearance.background_dim;
        if let Some(scene) = crate::background::Scene::from_id(&appearance.background_scene) {
            background.set_scene(scene);
        }
        tavryne_i18n::set_language(appearance.resolved_language());
        let last_overlay = app.overlay();
        // `TAVRYNE_OPEN_SETTINGS=1` opens the Settings surface on the first
        // frame, for the screenshot diagnostic below.
        if std::env::var_os("TAVRYNE_OPEN_SETTINGS").is_some() {
            app.set_overlay(Overlay::Settings);
        }
        Self {
            app,
            ui: UiState {
                editors: HashMap::new(),
                terminal: TerminalUiState::default(),
                sidebar_width: design::EXPLORER_WIDTH,
                right_view: None,
                right_visible: false,
                right_width: 340.0,
                palette: PaletteState::default(),
                prompt: PromptState::default(),
                find: FindUiState::default(),
                git: git::GitUiState::default(),
                scm: sidebar::SourceControlUiState::default(),
                agent: AgentUi::new(),
                extensions: ExtensionsUi::default(),
                liveshare: LiveShareUi::default(),
                background,
                background_image_path: String::new(),
                background_image: None,
                background_image_failed: false,
                background_image_load: None,
                fluxdoc: crate::fluxdoc_view::FluxdocUi::default(),
                viewer: crate::viewer_view::ViewerUi::default(),
                settings_draft: None,
                theme,
                editor_options,
                applied_theme: String::new(),
                applied_language: appearance.resolved_language().to_string(),
                applied_scale: f32::NAN,
                applied_font_size: f32::NAN,
                last_overlay,
                last_title: String::new(),
                find_anchor: Rect::NOTHING,
                theme_menu: false,
                theme_anchor: Rect::NOTHING,
                theme_fade: None,
            },
            quitting: false,
            last_tick: Instant::now(),
            startup_paths: Vec::new(),
            startup_run_file: None,
            startup_focus_pending: false,
            startup_started: false,
            startup_loaded: false,
            startup_finished: false,
            screenshot_requested: false,
            screenshot_done: false,
        }
    }

    /// The application core, exposed for headless tests.
    pub fn application(&self) -> &Application {
        &self.app
    }

    /// Mutable access to the application core, exposed for headless tests.
    pub fn application_mut(&mut self) -> &mut Application {
        &mut self.app
    }

    /// Open the files and folders passed on the command line.
    ///
    /// `run_file`, when set, is opened and then handed to CodeRun after the
    /// queued session and paths have been applied. Nothing is opened here: the
    /// shell applies one item per frame so the window paints before any disk
    /// work begins.
    pub fn open_startup(&mut self, paths: &[PathBuf], run_file: Option<PathBuf>) {
        self.startup_paths.extend(paths.iter().cloned());
        self.startup_run_file = run_file;
        self.startup_focus_pending = !self.startup_paths.is_empty();
    }

    // Frame plumbing ------------------------------------------------------

    /// Apply one startup item after the first frame has been painted.
    ///
    /// Session restore and command-line paths are deliberately incremental:
    /// opening a folder with hundreds of files used to run before the window
    /// was mapped, which made desktop environments report the app as "not
    /// responding" during launch.
    fn advance_startup(&mut self, ctx: &Context) {
        if !self.startup_started {
            self.startup_started = true;
            // Paint the first frame before any disk work, then finish on the
            // next frame even when there is nothing to restore.
            ctx.request_repaint();
            return;
        }
        if !self.startup_loaded {
            // Chat history, installed extension manifests and the seen-release
            // marker are small on a fresh profile but can be large after
            // months of use. They are not needed to paint the window.
            self.startup_loaded = true;
            self.app.init_agent();
            self.app.init_extensions();
            self.app.init_github();
            self.app.init_whats_new();
            ctx.request_repaint();
            return;
        }

        let mut worked = false;
        if self.app.session_restore_pending() {
            self.app.restore_session_step();
            worked = true;
        } else if !self.startup_paths.is_empty() {
            let path = self.startup_paths.remove(0);
            if let Err(error) = self.app.open_path(&path) {
                self.app
                    .notify_error(format!("Could not open {}: {error}", path.display()));
            }
            worked = true;
        } else if self.startup_focus_pending {
            self.app.set_focus(Focus::Editor);
            self.startup_focus_pending = false;
            worked = true;
        } else if let Some(file) = self.startup_run_file.take() {
            if let Err(error) = self.app.open_file(&file) {
                self.app
                    .notify_error(format!("Could not open {}: {error}", file.display()));
            } else if let Err(error) = self.app.run_with_arguments(&file, Vec::new()) {
                self.app
                    .notify_error(format!("Could not run {}: {error}", file.display()));
            }
            worked = true;
        }
        if worked {
            ctx.request_repaint();
            return;
        }
        if !self.startup_finished {
            self.startup_finished = true;
            // Welcome opens on every launch, including restored sessions and
            // folders opened from the command line or "Open with".
            self.app.finish_startup();
            // The check runs on a worker, so it never delays the first frame.
            self.app.auto_check_for_updates();
            ctx.request_repaint();
        }
    }

    fn pump(&mut self, ctx: &Context) {
        let interval = if self.app.terminal_visible() {
            if self.ui.terminal.recently_active() {
                Duration::from_millis(16)
            } else {
                // Idle terminals do not need 60 fps. Output wakes the shell
                // through `terminal_wakeup`, which requests an immediate frame.
                Duration::from_millis(150)
            }
        } else if self.app.is_busy() {
            Duration::from_millis(40)
        } else {
            Duration::from_millis(200)
        };
        if self.last_tick.elapsed() >= interval {
            self.app.tick();
            self.last_tick = Instant::now();
        }
        if self.app.terminal_wakeup() {
            self.ui.terminal.note_wakeup();
            ctx.request_repaint();
        }
        if self.app.take_terminal_bells() > 0 {
            self.ui.terminal.ring_bell();
            ctx.request_repaint();
        }
        self.refresh_caches(ctx);
        self.handle_requests(ctx);
    }

    /// Push the current draft into the application. Used by controls that
    /// preview a change without closing the Settings surface.
    fn apply_settings_draft(&mut self) {
        if let Some(settings) = self.ui.settings_draft.clone() {
            self.app.apply_settings(settings);
        }
    }

    fn refresh_caches(&mut self, ctx: &Context) {
        // Read only the handful of values this pass needs. Cloning the whole
        // `Settings` tree every frame was measurable during animated scenes.
        let (scene, motion, dim, scale, font_size, language, editor_options) = {
            let settings = self.app.settings();
            (
                crate::background::Scene::from_id(&settings.appearance.background_scene),
                settings.appearance.background_motion,
                settings.appearance.background_dim,
                settings.appearance.ui_scale,
                settings.editor.font_size,
                settings.appearance.resolved_language(),
                (self.ui.editor_options != settings.editor).then(|| settings.editor.clone()),
            )
        };
        if let Some(scene) = scene {
            if self.ui.background.scene() != scene {
                self.ui.background.set_scene(scene);
            }
        }
        self.ui.background.animate = motion;
        self.ui.background.dim = dim;
        self.refresh_background_image(ctx);
        if language != self.ui.applied_language {
            tavryne_i18n::set_language(language);
            self.ui.applied_language = language.to_string();
        }
        if let Some(options) = editor_options {
            self.ui.editor_options = options;
        }

        let theme_name = self.app.themes().active_name();
        if theme_name != self.ui.applied_theme {
            let target = self.app.themes().active().clone();
            self.ui.theme_fade = Some(ThemeFade {
                from: self.ui.theme.clone(),
                to: target,
                started: Instant::now(),
            });
            self.ui.applied_theme = theme_name.to_string();
        }
        // Palette changes cross-fade. The frame in flight keeps the active
        // theme's name and note, while its colours ease from the old palette.
        let mut animating = false;
        if let Some(fade) = self.ui.theme_fade.take() {
            let t = (fade.started.elapsed().as_secs_f32() / THEME_FADE_SECONDS).clamp(0.0, 1.0);
            if t >= 1.0 {
                self.ui.theme = fade.to;
            } else {
                let eased = 1.0 - (1.0 - t).powi(3);
                let mut blended = fade.from.blend(&fade.to, eased);
                blended.meta = fade.to.meta.clone();
                self.ui.theme = blended;
                self.ui.theme_fade = Some(fade);
                animating = true;
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }
        if animating
            || (scale - self.ui.applied_scale).abs() > 0.001
            || (font_size - self.ui.applied_font_size).abs() > 0.001
        {
            style::apply(ctx, &self.ui.theme, scale, font_size);
            self.ui.applied_scale = scale;
            self.ui.applied_font_size = font_size;
        }
    }

    fn handle_requests(&mut self, ctx: &Context) {
        for _ in 0..64 {
            let requests = self.app.take_requests();
            if requests.is_empty() {
                break;
            }
            for request in requests {
                self.handle_request(ctx, request);
            }
        }
    }

    fn handle_request(&mut self, ctx: &Context, request: AppRequest) {
        match request {
            AppRequest::OpenFileDialog => {
                if let Some(path) = rfd::FileDialog::new().set_title("Open File").pick_file() {
                    self.open_path(path);
                }
            }
            AppRequest::OpenFolderDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Open Folder")
                    .pick_folder()
                {
                    if let Err(error) = self.app.open_workspace(&path) {
                        self.app
                            .notify_error(format!("Could not open {}: {error}", path.display()));
                    }
                }
            }
            AppRequest::OpenWorkspaceInNewWindow { path } => {
                self.open_workspace_in_new_window(&path);
            }
            AppRequest::CloneRepository => {
                if self
                    .app
                    .clone_state()
                    .is_some_and(|state| state.is_running())
                {
                    self.app.notify_info("A repository is already being cloned");
                } else {
                    self.ui
                        .prompt
                        .open(PromptKind::CloneRepository { url: String::new() });
                }
            }
            AppRequest::SaveAsDialog { tab } => {
                let suggested = self
                    .app
                    .tab(tab)
                    .and_then(|tab| tab.path().and_then(Path::file_name))
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "untitled.txt".to_string());
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Save As")
                    .set_file_name(suggested)
                    .save_file()
                {
                    if let Err(error) = self.app.save_as_tab(tab, &path) {
                        self.app
                            .notify_error(format!("Could not save {}: {error}", path.display()));
                    }
                }
            }
            AppRequest::CopyToClipboard(text) => set_clipboard(text),
            AppRequest::PasteFromClipboard => {
                if let Some(text) = clipboard_text() {
                    if self.app.focus() == Focus::Terminal {
                        self.app.terminal_paste(&text);
                    } else {
                        self.app.paste_text(&text);
                    }
                }
            }
            AppRequest::ConfirmClose { tab, title } => {
                self.ui.prompt.open(PromptKind::ConfirmClose { tab, title });
            }
            AppRequest::ConfirmExit => {
                self.ui.prompt.open(PromptKind::ConfirmExit);
            }
            AppRequest::RunWithArgs { source } => {
                self.ui.prompt.open(PromptKind::RunWithArgs { source });
            }
            AppRequest::OpenUrl(url) => open_external(&url),
            AppRequest::Restart { program, args } => {
                match std::process::Command::new(&program).args(&args).spawn() {
                    Ok(_) => {
                        self.quitting = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    Err(error) => self.app.notify_error(format!(
                        "Tavryne Code was updated but could not restart: {error}"
                    )),
                }
            }
            AppRequest::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn handle_close_request(&mut self, ctx: &Context) {
        if self.quitting {
            return;
        }
        if ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.app.execute(Command::Exit);
        }
    }

    fn sync_overlay(&mut self, ctx: &Context) {
        let current = self.app.overlay();
        if current == self.ui.last_overlay {
            return;
        }
        match current {
            Overlay::CommandPalette | Overlay::QuickOpen | Overlay::GoToLine => {
                self.ui.palette.reset(current);
            }
            Overlay::Find | Overlay::Replace => self.ui.find.request_focus(),
            Overlay::Settings => {
                // Diagnostic deep link: `TAVRYNE_OPEN_SETTINGS=updates`
                // opens the surface on that page for screenshot review.
                if let Ok(name) = std::env::var("TAVRYNE_OPEN_SETTINGS")
                    && let Some(page) = dialogs::settings_page_from_name(&name)
                {
                    dialogs::request_settings_page(ctx, page);
                }
                self.ui.settings_draft = Some(self.app.settings().clone());
            }
            _ => {}
        }
        if current == Overlay::None {
            self.ui.settings_draft = None;
            ctx.memory_mut(|memory| memory.stop_text_input());
        }
        self.ui.last_overlay = current;
    }

    fn update_title(&mut self, ctx: &Context) {
        let active_id = self.app.active_tab_id();
        let tab = self.app.active_tab();
        let virtual_name = if active_id.is_some() && active_id == self.app.welcome_tab_id() {
            Some("Welcome")
        } else if active_id.is_some() && active_id == self.app.walkthrough_tab_id() {
            Some("Walkthroughs")
        } else {
            None
        };
        let name = if let Some(name) = virtual_name {
            name.to_string()
        } else if let Some(tab) = tab {
            match tab.path().and_then(|path| path.file_name()) {
                Some(file) => file.to_string_lossy().into_owned(),
                None => tab.title(),
            }
        } else {
            "Tavryne Code".to_string()
        };
        let marker = if tab.is_some_and(|tab| tab.is_dirty()) {
            "\u{25CF} "
        } else {
            ""
        };
        let title = if virtual_name.is_some() || tab.is_some() {
            format!("{marker}{name} \u{2014} Tavryne Code")
        } else {
            "Tavryne Code".to_string()
        };
        if title != self.ui.last_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.ui.last_title = title;
        }
    }

    fn schedule_repaint(&self, ctx: &Context) {
        let interval = if self.app.terminal_visible() {
            if self.ui.terminal.recently_active() {
                Duration::from_millis(16)
            } else {
                Duration::from_millis(150)
            }
        } else if self.app.is_busy()
            || self.app.agent_is_busy()
            || self.app.search_state().is_running()
            || !self.app.notifications().is_empty()
            || self.app.copilot_needs_repaint()
        {
            Duration::from_millis(60)
        } else {
            Duration::from_millis(500)
        };
        ctx.request_repaint_after(interval);
    }

    fn open_path(&mut self, path: PathBuf) {
        if let Err(error) = self.app.open_file(&path) {
            self.app
                .notify_error(format!("Could not open {}: {error}", path.display()));
        } else {
            self.app.set_focus(Focus::Editor);
        }
    }

    fn open_workspace_in_new_window(&mut self, path: &Path) {
        let executable = match std::env::current_exe() {
            Ok(executable) => executable,
            Err(error) => {
                self.app
                    .notify_error(format!("Could not open a new window: {error}"));
                return;
            }
        };
        let mut command = std::process::Command::new(executable);
        command.arg(if self.app.config().paths.is_portable() {
            "--portable"
        } else {
            "--no-portable"
        });
        command.arg("--new-window").arg(path);
        if let Err(error) = command.spawn() {
            self.app.notify_error(format!(
                "Could not open {} in a new window: {error}",
                path.display()
            ));
        }
    }

    fn apply_welcome_action(&mut self, action: WelcomeAction) {
        match action {
            WelcomeAction::OpenFile => self.app.execute(Command::OpenFile),
            WelcomeAction::OpenFolder => self.app.execute(Command::OpenFolder),
            WelcomeAction::RetryClone(url) => {
                self.ui.prompt.open(PromptKind::CloneRepository { url });
            }
            WelcomeAction::DismissClone => self.app.dismiss_clone_state(),
            WelcomeAction::OpenWalkthrough(guide) => {
                self.app.open_walkthrough(guide);
            }
            WelcomeAction::OpenRecent(path) => {
                if let Err(error) = self.app.open_workspace(&path) {
                    self.app
                        .notify_error(format!("Could not open {}: {error}", path.display()));
                } else {
                    self.app.set_focus(Focus::Editor);
                }
            }
            WelcomeAction::OpenRecentInNewWindow(path) => {
                self.app.open_workspace_in_new_window(&path);
            }
            WelcomeAction::RemoveRecent(path) => self.app.remove_recent_workspace(&path),
            WelcomeAction::SetShowOnStartup(enabled) => {
                self.app.set_show_welcome_on_startup(enabled);
            }
        }
    }

    fn apply_walkthrough_action(&mut self, action: WalkthroughUiAction) {
        match action {
            WalkthroughUiAction::SelectGuide(guide) => self.app.select_walkthrough(guide),
            WalkthroughUiAction::Previous => {
                self.app.walkthrough_previous();
            }
            WalkthroughUiAction::Next => {
                self.app.walkthrough_next();
            }
            WalkthroughUiAction::ToggleStep => self.app.toggle_walkthrough_step(),
            WalkthroughUiAction::Reset => self.app.reset_walkthrough(),
            WalkthroughUiAction::Run(action) => self.app.execute(action.command()),
            WalkthroughUiAction::Close => {
                if let Some(id) = self.app.walkthrough_tab_id() {
                    self.app.close_tab(id);
                }
            }
        }
    }

    // Input ---------------------------------------------------------------

    fn handle_input(&mut self, ctx: &Context) {
        let prompt_open = self.ui.prompt.is_open();
        let terminal_focused = self.app.focus() == Focus::Terminal;
        let editor_focused = self.app.focus() == Focus::Editor;
        let modal_open = self.app.overlay().is_modal() || prompt_open;
        let modifiers = ctx.input(|input| input.modifiers);
        let events = ctx.input(|input| input.events.clone());

        let focused = ctx.memory(|memory| memory.focused());
        let text_focused = text_edit_focused(ctx);
        let terminal_anchor_focused = focused == Some(terminal_view::focus_id());
        let welcome_row_id = ctx.data(|data| data.get_temp::<egui::Id>(welcome::row_focus_id()));
        let welcome_row_focused = focused.is_some_and(|id| Some(id) == welcome_row_id);
        let other_widget_focused = focused.is_some() && !text_focused && !terminal_anchor_focused;
        let terminal_owns_keyboard = terminal_anchor_focused || focused.is_none();
        let terminal_selection = self
            .app
            .active_terminal_id()
            .and_then(|id| self.ui.terminal.selection(id));

        for event in events {
            match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if key == Key::Escape {
                        if !prompt_open
                            && !modal_open
                            && !text_focused
                            && self.app.dismiss_inline_completion()
                        {
                            continue;
                        }
                        if prompt_open {
                            self.ui.prompt.close();
                            ctx.memory_mut(|memory| memory.stop_text_input());
                        } else if self.app.overlay() == Overlay::Settings {
                            // Escape keeps the edits: there is no cancel path in
                            // the settings surface, so closing applies the draft.
                            if !egui::Popup::is_any_open(ctx) {
                                self.apply_settings_draft();
                                self.app.close_overlay();
                            }
                        } else if self.app.overlay() != Overlay::None
                            || !self.app.pending_chords().is_empty()
                        {
                            self.app.handle_key(KeyChord::new(KeyName::Escape));
                        } else if terminal_focused {
                            if terminal_owns_keyboard {
                                self.app
                                    .terminal_key(TerminalKey::Escape, KeyModifiers::default());
                            } else {
                                // Escape first leaves a focused widget, then a
                                // later Escape returns focus to the editor.
                                ctx.memory_mut(|memory| memory.stop_text_input());
                                self.app.set_focus(Focus::Editor);
                            }
                        } else if self.app.focus() != Focus::Editor {
                            self.app.set_focus(Focus::Editor);
                        }
                        continue;
                    }
                    if prompt_open || modal_open || text_focused {
                        continue;
                    }
                    if terminal_focused && terminal_owns_keyboard {
                        // Printable text is delivered through `Event::Text`.
                        // Key events are only for non-text keys and modified
                        // chords, so a plain `a` cannot be written twice.
                        if terminal_key_event(key, modifiers) {
                            self.terminal_key(key, modifiers);
                        }
                        continue;
                    }
                    if other_widget_focused && matches!(key, Key::Enter | Key::Space | Key::Tab) {
                        // A focused row or tab strip owns activation and focus
                        // traversal. Without this, Tab would both move focus
                        // and insert indentation into the editor.
                        continue;
                    }
                    if welcome_row_focused {
                        // Typing or indenting returns keyboard ownership to
                        // the editor instead of leaving a stale row focus.
                        ctx.memory_mut(|memory| memory.stop_text_input());
                    }
                    if !editor_focused && !terminal_focused {
                        continue;
                    }
                    if terminal_focused && !editor_focused {
                        // The terminal is the visible panel, but a widget
                        // owns the keyboard. The next editor key takes focus
                        // back instead of disappearing into the PTY.
                        self.app.set_focus(Focus::Editor);
                    }
                    if let Some(chord) = keymap::chord(key, modifiers) {
                        if keymap::is_command_chord(chord) || !self.app.pending_chords().is_empty()
                        {
                            match self.app.handle_key(chord) {
                                KeyHandling::None => {}
                                _ => continue,
                            }
                        }
                    }
                    self.editor_key(key, modifiers);
                }
                egui::Event::Text(text) => {
                    if modal_open || text_focused {
                        continue;
                    }
                    if terminal_focused {
                        if terminal_owns_keyboard {
                            // Alt/Ctrl text is handled as a key chord; winit
                            // also emits Text for some Alt combinations.
                            if !terminal_text_event(modifiers) {
                                continue;
                            }
                            self.app.terminal_write(&text);
                            continue;
                        }
                        // Space activates a focused row or button. Do not also
                        // insert the space into the editor behind it.
                        if other_widget_focused
                            && text == " "
                            && ctx.input(|input| input.key_pressed(Key::Space))
                        {
                            continue;
                        }
                        ctx.memory_mut(|memory| memory.stop_text_input());
                        self.app.set_focus(Focus::Editor);
                        self.app.insert_text(&text);
                        continue;
                    }
                    if editor_focused {
                        if other_widget_focused {
                            if text == " " && ctx.input(|input| input.key_pressed(Key::Space)) {
                                continue;
                            }
                            ctx.memory_mut(|memory| memory.stop_text_input());
                        }
                        self.app.insert_text(&text);
                    }
                }
                egui::Event::Copy => {
                    if modal_open || text_focused {
                        continue;
                    }
                    if terminal_focused {
                        if terminal_owns_keyboard {
                            match terminal_clipboard_action(
                                terminal_selection.is_some(),
                                modifiers,
                                false,
                            ) {
                                TerminalClipboardAction::CopySelection => {
                                    self.copy_terminal_selection();
                                }
                                TerminalClipboardAction::SendCtrl(ch) => self.terminal_ctrl(ch),
                                TerminalClipboardAction::Ignore => {}
                            }
                        }
                    } else if editor_focused {
                        self.app.copy();
                    }
                }
                egui::Event::Cut => {
                    if modal_open || text_focused {
                        continue;
                    }
                    if terminal_focused {
                        if terminal_owns_keyboard {
                            match terminal_clipboard_action(
                                terminal_selection.is_some(),
                                modifiers,
                                true,
                            ) {
                                TerminalClipboardAction::CopySelection => {
                                    self.copy_terminal_selection();
                                }
                                TerminalClipboardAction::SendCtrl(ch) => self.terminal_ctrl(ch),
                                TerminalClipboardAction::Ignore => {}
                            }
                        }
                    } else if editor_focused {
                        self.app.cut();
                    }
                }
                egui::Event::Paste(text) => {
                    if modal_open || text_focused {
                        continue;
                    }
                    if terminal_focused {
                        if terminal_owns_keyboard {
                            self.app.terminal_paste(&text);
                        }
                    } else if editor_focused {
                        self.app.paste_text(&text);
                    }
                }
                _ => {}
            }
        }
    }

    fn editor_key(&mut self, key: Key, modifiers: Modifiers) {
        let shift = modifiers.shift;
        let word = modifiers.ctrl || modifiers.alt;
        let motion = match key {
            Key::ArrowLeft if word => Some(Motion::WordLeft),
            Key::ArrowRight if word => Some(Motion::WordRight),
            Key::ArrowLeft => Some(Motion::Left),
            Key::ArrowRight => Some(Motion::Right),
            Key::ArrowUp if modifiers.command => Some(Motion::DocumentStart),
            Key::ArrowDown if modifiers.command => Some(Motion::DocumentEnd),
            Key::ArrowUp => Some(Motion::Up),
            Key::ArrowDown => Some(Motion::Down),
            Key::Home if modifiers.command => Some(Motion::DocumentStart),
            Key::Home => Some(Motion::SmartLineStart),
            Key::End if modifiers.command => Some(Motion::DocumentEnd),
            Key::End => Some(Motion::LineEnd),
            Key::PageUp => Some(Motion::PageUp),
            Key::PageDown => Some(Motion::PageDown),
            _ => None,
        };
        if let Some(motion) = motion {
            self.app.move_cursor(motion, shift);
            return;
        }

        match key {
            Key::Enter => {
                self.app.insert_newline();
            }
            Key::Tab => {
                if shift {
                    self.app.outdent_lines();
                } else if !self.app.accept_inline_completion() {
                    self.app.insert_tab();
                }
            }
            Key::Backspace => {
                if word {
                    self.app.move_cursor(Motion::WordLeft, true);
                    self.app.backspace();
                } else {
                    self.app.backspace();
                }
            }
            Key::Delete => {
                if word {
                    self.app.move_cursor(Motion::WordRight, true);
                    self.app.delete_forward();
                } else {
                    self.app.delete_forward();
                }
            }
            _ => {}
        }
    }

    fn terminal_key(&mut self, key: Key, modifiers: Modifiers) {
        if let Some(chord) = keymap::chord(key, modifiers) {
            if keymap::terminal_shortcut(chord) {
                match self.app.handle_key(chord) {
                    KeyHandling::None => {}
                    _ => return,
                }
            }
        }
        if let Some(mut key) = keymap::terminal_key(key) {
            // egui exposes the unshifted key name. Alt+letter should send
            // ESC followed by the lower-case character unless Shift is held.
            if let TerminalKey::Char(ch) = &mut key {
                if modifiers.alt && !modifiers.shift && ch.is_ascii_uppercase() {
                    *ch = ch.to_ascii_lowercase();
                }
            }
            self.app
                .terminal_key(key, keymap::terminal_modifiers(modifiers));
        }
    }

    fn terminal_ctrl(&mut self, ch: char) {
        self.app.terminal_key(
            TerminalKey::Char(ch),
            KeyModifiers {
                ctrl: true,
                ..KeyModifiers::default()
            },
        );
    }

    fn copy_terminal_selection(&mut self) {
        let Some(session) = self.app.active_terminal_id() else {
            return;
        };
        let Some(selection) = self.ui.terminal.selection(session) else {
            return;
        };
        let Some(snapshot) = self.app.terminal_snapshot() else {
            return;
        };
        if let Some(text) = terminal_view::selection_text(&snapshot, selection) {
            if !text.is_empty() {
                self.app.push_request(AppRequest::CopyToClipboard(text));
            }
        }
    }

    // Actions -------------------------------------------------------------

    fn apply_palette_action(&mut self, ctx: &Context, action: PaletteAction) {
        match action {
            PaletteAction::Command(command) => {
                self.app.close_overlay();
                if command == Command::CheckForUpdates {
                    dialogs::request_settings_page(ctx, dialogs::SettingsPage::Updates);
                }
                self.app.execute(command);
            }
            PaletteAction::OpenFile(path) => {
                self.app.close_overlay();
                self.open_path(path);
            }
            PaletteAction::GoToLine(line) => {
                self.app.close_overlay();
                self.app.go_to_line(line);
            }
            PaletteAction::Close => self.app.close_overlay(),
        }
    }

    fn apply_tab_action(&mut self, action: TabAction) {
        match action {
            TabAction::Select(id) => self.app.reveal_tab(id),
            TabAction::Close(id) => {
                self.app.close_tab(id);
            }
            TabAction::CloseOthers(id) => {
                self.app.close_others(id);
            }
            TabAction::OpenInOtherPane(id) => self.open_in_other_pane(id),
            TabAction::ViewDiff { path, staged } => self.app.git_view_diff(path, staged),
            TabAction::ViewBlame(path) => self.app.git_view_blame(path),
            TabAction::ViewHistory => self.app.open_git_history(),
            TabAction::PreviewDocument(id) => {
                self.app.reveal_tab(id);
                self.app.execute(Command::PreviewDocument);
            }
        }
    }

    fn open_in_other_pane(&mut self, id: TabId) {
        match self.app.focused_pane() {
            Pane::Primary => {
                if self.app.secondary_tab_id() != Some(id) {
                    if let Some(previous) = self.app.secondary_tab_id() {
                        self.app.set_primary_tab(previous);
                    }
                    self.app.set_secondary_tab(id);
                }
                self.app.set_focused_pane(Pane::Secondary);
            }
            Pane::Secondary => {
                let previous = self.app.primary_tab_id();
                self.app.set_primary_tab(id);
                if let Some(previous) = previous {
                    if previous != id {
                        self.app.set_secondary_tab(previous);
                    }
                }
                self.app.set_focused_pane(Pane::Primary);
            }
        }
        self.app.set_focus(Focus::Editor);
    }

    fn apply_sidebar_action(&mut self, action: SidebarAction) {
        match action {
            SidebarAction::OpenFile(path) => self.open_path(path),
            SidebarAction::CloneRepository => {
                self.app.execute(Command::CloneRepository);
            }
            SidebarAction::Git(action) => self.apply_git_action(action),
            SidebarAction::CreatePullRequest => self.app.github_pull_request(true),
            SidebarAction::OpenPullRequest => self.app.github_pull_request(false),
            SidebarAction::GithubAccount => {
                self.app.set_overlay(Overlay::Github);
            }
            SidebarAction::Worktrees => self.app.open_worktrees(),
            SidebarAction::OpenFolder => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Open Folder")
                    .pick_folder()
                {
                    if let Err(error) = self.app.open_workspace(&path) {
                        self.app
                            .notify_error(format!("Could not open {}: {error}", path.display()));
                    }
                }
            }
            SidebarAction::NewFile(parent) => {
                self.ui.prompt.open(PromptKind::NewFile {
                    parent: self.resolve_parent(parent),
                });
            }
            SidebarAction::NewFolder(parent) => {
                self.ui.prompt.open(PromptKind::NewFolder {
                    parent: self.resolve_parent(parent),
                });
            }
            SidebarAction::Rename(path) => {
                self.ui.prompt.open(PromptKind::Rename { path });
            }
            SidebarAction::Delete(path) => {
                self.ui.prompt.open(PromptKind::Delete { path });
            }
            SidebarAction::Refresh => {
                if let Some(workspace) = self.app.workspace_mut() {
                    workspace.refresh();
                }
            }
            SidebarAction::RefreshGit => self.app.refresh_git_status_now(),
            SidebarAction::RefreshSearch => {
                if let Err(error) = self.app.restart_search() {
                    log::debug!("search refresh was skipped: {error}");
                }
            }
            SidebarAction::ClearSearchResults => self.app.cancel_search(),
            SidebarAction::SetSearchHidden(value) => {
                self.app.search_state_mut().include_hidden = value;
                if !self.app.search_state().query.trim().is_empty() {
                    if let Err(error) = self.app.restart_search() {
                        log::debug!("search options were not applied: {error}");
                    }
                }
            }
            SidebarAction::SetSearchIgnore(value) => {
                self.app.search_state_mut().respect_gitignore = value;
                if !self.app.search_state().query.trim().is_empty() {
                    if let Err(error) = self.app.restart_search() {
                        log::debug!("search options were not applied: {error}");
                    }
                }
            }
            SidebarAction::CopyPath(path) => {
                set_clipboard(path.display().to_string());
            }
            SidebarAction::ReplaceAll => {
                let results = self.app.search_state().results.clone();
                let matches = results.as_ref().map(|results| results.len()).unwrap_or(0);
                if matches > 0 {
                    let replacement = self.app.search_state().replacement.clone();
                    let root = self
                        .app
                        .workspace()
                        .map(|workspace| workspace.root().to_path_buf());
                    let files = results
                        .map(|results| {
                            results
                                .by_file()
                                .into_iter()
                                .map(|(path, found)| {
                                    let label = root
                                        .as_deref()
                                        .map(|root| relative_display(root, &path))
                                        .unwrap_or_else(|| path.display().to_string());
                                    (label, found.len())
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    self.ui
                        .prompt
                        .open(PromptKind::ReplaceAll { replacement, files });
                }
            }
            SidebarAction::OpenMatch(found) => {
                self.app.open_search_match(&found);
            }
            SidebarAction::Agent(action) => self.apply_agent_action(action),
            SidebarAction::Extensions(action) => self.apply_extensions_action(action),
            SidebarAction::Run(action) => self.apply_run_action(action),
            SidebarAction::CloseDock => {
                self.ui.right_visible = false;
            }
            SidebarAction::MoveDockLeft => {
                if let Some(view) = self.ui.right_view.take() {
                    self.app.set_sidebar(view);
                }
                self.ui.right_visible = false;
            }
        }
    }

    fn apply_agent_action(&mut self, action: agent_view::AgentAction) {
        use tavryne_app::AgentCommand;
        match action {
            agent_view::AgentAction::OpenFull => self.ui.agent.full = true,
            agent_view::AgentAction::CloseFull => {
                self.ui.agent.full = false;
                self.app.set_focus(Focus::Editor);
            }
            agent_view::AgentAction::CloseDock => {
                self.app.execute(Command::ToggleAgentDock);
            }
            agent_view::AgentAction::NewChat => {
                self.app.agent_command(AgentCommand::NewChat);
            }
            agent_view::AgentAction::Settings => {
                self.app.execute(Command::AgentSettings);
            }
            agent_view::AgentAction::Select(id) => {
                self.app.agent_command(AgentCommand::Select(id));
            }
            agent_view::AgentAction::Send => {
                let draft = std::mem::take(&mut self.ui.agent.draft);
                self.app.agent_command(AgentCommand::Send(draft));
            }
            agent_view::AgentAction::ToggleWorkspace => {
                let enabled = !self.app.agent().workspace_context;
                self.app
                    .agent_command(AgentCommand::SetWorkspaceContext(enabled));
            }
            agent_view::AgentAction::Cancel => {
                self.app.agent_command(AgentCommand::Cancel);
            }
            agent_view::AgentAction::Permission(allow) => {
                self.app.agent_command(AgentCommand::Permission(allow));
            }
            agent_view::AgentAction::Archive(id, archived) => {
                self.app.agent_command(AgentCommand::Archive(id, archived));
            }
            agent_view::AgentAction::Pin(id, pinned) => {
                self.app.agent_command(AgentCommand::Pin(id, pinned));
            }
            agent_view::AgentAction::Delete(id) => {
                self.app.agent_command(AgentCommand::Delete(id));
            }
            agent_view::AgentAction::Rename(id, title) => {
                self.app.agent_command(AgentCommand::Rename(id, title));
            }
            agent_view::AgentAction::SetView(view) => {
                self.app.agent_command(AgentCommand::SetView(view));
            }
        }
    }

    fn apply_extensions_action(&mut self, action: ExtensionsAction) {
        let state = self.app.extensions();
        let query = state.query.clone();
        let sort = state.sort;
        let category = state.category.clone();
        match action {
            ExtensionsAction::Search(query) => {
                self.app.extension_search(query, sort, category, 1);
            }
            ExtensionsAction::SetSort(sort) => {
                self.app.extension_search(query, sort, category, 1);
            }
            ExtensionsAction::SetCategory(category) => {
                self.app.extension_search(query, sort, category, 1);
            }
            ExtensionsAction::Install(item) => self.app.extension_install(item),
            ExtensionsAction::Uninstall(id) => {
                self.app.extension_uninstall(&id);
            }
            ExtensionsAction::Detail(item) => self.app.extension_detail(item),
            ExtensionsAction::CloseDetail => self.app.extension_close_detail(),
            ExtensionsAction::OpenMarketplace(url) => {
                self.app.push_request(AppRequest::OpenUrl(url));
            }
            ExtensionsAction::Refresh => self.app.refresh_installed_extensions(),
        }
    }

    fn apply_run_action(&mut self, action: RunAction) {
        match action {
            RunAction::Run => {
                if let Err(error) = self.app.run_active_file() {
                    log::debug!("run request was not started: {error}");
                }
            }
            RunAction::Stop => {
                if let Err(error) = self.app.stop_run() {
                    log::debug!("stop request was not started: {error}");
                }
            }
            RunAction::Install => self.app.install_coderun(),
            RunAction::OpenOutput => {
                self.app.show_output();
            }
            RunAction::OpenProblem(index) => {
                if let Err(error) = self.app.open_problem(index) {
                    self.app.notify_error(error.to_string());
                }
            }
            RunAction::ClearProblems => self.app.clear_problems(),
        }
    }

    fn resolve_parent(&self, parent: PathBuf) -> PathBuf {
        if !parent.as_os_str().is_empty() {
            return parent;
        }
        self.app
            .workspace()
            .map(|workspace| workspace.root().to_path_buf())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default()
    }

    fn apply_status_action(&mut self, action: StatusAction) {
        match action {
            StatusAction::GoToLine => self.app.set_overlay(Overlay::GoToLine),
            StatusAction::GoToProblem => {
                if let Err(error) = self.app.open_problem(0) {
                    self.app.notify_error(error.to_string());
                }
            }
            StatusAction::ShowGit => self.app.set_sidebar(SidebarView::Git),
            StatusAction::Sync => self.app.git_sync(),
            StatusAction::Agent => self.app.toggle_agent_dock(),
            StatusAction::OpenTheme => self.ui.theme_menu = !self.ui.theme_menu,
        }
    }

    fn apply_git_action(&mut self, action: GitUiAction) {
        match action {
            GitUiAction::Stage(paths) => self.app.git_stage(paths),
            GitUiAction::Unstage(paths) => self.app.git_unstage(paths),
            GitUiAction::StageAll => self.app.git_stage_all(),
            GitUiAction::UnstageAll => self.app.git_unstage_all(),
            GitUiAction::Discard(paths) => {
                if !paths.is_empty() {
                    self.ui.prompt.open(PromptKind::DiscardGit { paths });
                }
            }
            GitUiAction::Commit => self.app.git_commit(),
            GitUiAction::CommitAmend => self.app.git_commit_amend(),
            GitUiAction::CommitAfter(after) => self.app.git_commit_after(after),
            GitUiAction::SetAmend(amend) => self.app.set_git_amend(amend),
            GitUiAction::Init => self.app.git_init(),
            GitUiAction::Fetch => self.app.git_fetch(),
            GitUiAction::Pull => self.app.git_pull(),
            GitUiAction::Push => self.app.git_push(),
            GitUiAction::Sync => self.app.git_sync(),
            GitUiAction::RemoveRepository => self.ui.prompt.open(PromptKind::RemoveGit {
                root: self
                    .app
                    .git_root()
                    .map(Path::to_path_buf)
                    .unwrap_or_default(),
            }),
            GitUiAction::Ignore(path) => self.app.git_ignore_path(path),
            GitUiAction::OpenBranches => self.app.open_git_branches(),
            GitUiAction::OpenHistory => self.app.open_git_history(),
            GitUiAction::ViewDiff { path, staged } => self.app.git_view_diff(path, staged),
            GitUiAction::ViewBlame(path) => self.app.git_view_blame(path),
            GitUiAction::CheckoutBranch(name) => self.app.git_checkout_branch(name),
            GitUiAction::CreateBranch { name, checkout } => {
                self.app.git_create_branch(name, checkout);
            }
            GitUiAction::DeleteBranch(name) => {
                self.ui.prompt.open(PromptKind::DeleteBranch { name });
            }
            GitUiAction::MergeBranch(name) => self.app.git_merge_branch(name),
            GitUiAction::Resolve { paths, resolution } => {
                self.app.git_resolve_conflicts(paths, resolution);
            }
            GitUiAction::RefreshBranches => self.app.refresh_git_branches(),
            GitUiAction::RefreshHistory => {
                if self.app.git_history_incoming() {
                    self.app.refresh_git_incoming();
                } else {
                    self.app.refresh_git_history();
                }
            }
            GitUiAction::SetHistoryAll(all) => self.app.set_git_history_all(all),
            GitUiAction::SetHistoryIncoming(incoming) => {
                self.app.set_git_history_incoming(incoming);
            }
            GitUiAction::CloseOverlay => self.app.close_overlay(),
        }
    }

    fn apply_prompt_action(&mut self, ctx: &Context, action: PromptAction) {
        match action {
            PromptAction::Cancel => {
                self.ui.prompt.close();
                ctx.memory_mut(|memory| memory.stop_text_input());
            }
            PromptAction::NewFile { parent, name } => {
                let path = parent.join(&name);
                let result = self
                    .app
                    .workspace()
                    .ok_or_else(|| "Open a folder before creating files".to_string())
                    .and_then(|workspace| {
                        workspace
                            .create_file(&path)
                            .map_err(|error| error.to_string())
                    });
                match result {
                    Ok(path) => {
                        self.ui.prompt.close();
                        if let Some(parent) = path.parent() {
                            if let Some(workspace) = self.app.workspace_mut() {
                                workspace.refresh_dir(parent);
                            }
                        }
                        self.app.files_changed();
                        self.open_path(path);
                    }
                    Err(error) => self.ui.prompt.error = Some(error),
                }
            }
            PromptAction::NewFolder { parent, name } => {
                let path = parent.join(&name);
                let result = self
                    .app
                    .workspace()
                    .ok_or_else(|| "Open a folder before creating folders".to_string())
                    .and_then(|workspace| {
                        workspace
                            .create_directory(&path)
                            .map_err(|error| error.to_string())
                    });
                match result {
                    Ok(path) => {
                        self.ui.prompt.close();
                        if let Some(parent) = path.parent() {
                            if let Some(workspace) = self.app.workspace_mut() {
                                workspace.refresh_dir(parent);
                            }
                        }
                        self.app.files_changed();
                    }
                    Err(error) => self.ui.prompt.error = Some(error),
                }
            }
            PromptAction::Rename { from, to } => {
                let result = self
                    .app
                    .workspace()
                    .ok_or_else(|| "Open a folder before renaming files".to_string())
                    .and_then(|workspace| {
                        workspace
                            .rename(&from, &to)
                            .map_err(|error| error.to_string())
                    });
                match result {
                    Ok(path) => {
                        self.ui.prompt.close();
                        self.app.update_tab_path(&from, &path);
                        if let Some(parent) = path.parent() {
                            if let Some(workspace) = self.app.workspace_mut() {
                                workspace.refresh_dir(parent);
                                workspace.refresh_quick_open();
                            }
                        }
                        self.app.files_changed();
                    }
                    Err(error) => self.ui.prompt.error = Some(error),
                }
            }
            PromptAction::Delete { path } => {
                let result = self
                    .app
                    .workspace()
                    .ok_or_else(|| "Open a folder before deleting files".to_string())
                    .and_then(|workspace| {
                        workspace.delete(&path).map_err(|error| error.to_string())
                    });
                match result {
                    Ok(()) => {
                        self.ui.prompt.close();
                        if let Some(id) = self.app.tab_id_for_path(&path) {
                            self.app.close_tab(id);
                        }
                        if let Some(parent) = path.parent() {
                            if let Some(workspace) = self.app.workspace_mut() {
                                workspace.refresh_dir(parent);
                                workspace.refresh_quick_open();
                            }
                        }
                        self.app.files_changed();
                    }
                    Err(error) => self.ui.prompt.error = Some(error),
                }
            }
            PromptAction::ReplaceAll { replacement } => {
                self.ui.prompt.close();
                if let Err(error) = self.app.replace_in_workspace(&replacement) {
                    self.app.notify_error(error.to_string());
                }
            }
            PromptAction::RunWithArgs { source, arguments } => {
                self.ui.prompt.close();
                if let Err(error) = self.app.run_with_arguments(source, arguments) {
                    self.app.notify_error(error.to_string());
                }
            }
            PromptAction::CloneRepository { url } => {
                let Some(destination) = rfd::FileDialog::new()
                    .set_title("Choose a folder for the cloned repository")
                    .pick_folder()
                else {
                    return;
                };
                self.ui.prompt.close();
                if let Err(error) = self.app.start_clone(&url, &destination) {
                    self.app.notify_error(error.to_string());
                }
            }
            PromptAction::DiscardGit { paths } => {
                self.ui.prompt.close();
                self.app.git_discard(paths);
            }
            PromptAction::RemoveGit => {
                self.ui.prompt.close();
                self.app.git_remove_repository();
            }
            PromptAction::DeleteBranch { name } => {
                self.ui.prompt.close();
                self.app.git_delete_branch(name);
            }
            PromptAction::SaveClose(tab) => match self.app.save_tab(tab) {
                Ok(()) => {
                    self.ui.prompt.close();
                    self.app.confirm_close(tab);
                }
                Err(error) => self.ui.prompt.error = Some(error.to_string()),
            },
            PromptAction::DiscardClose(tab) => {
                self.ui.prompt.close();
                self.app.confirm_close(tab);
            }
            PromptAction::SaveAllAndExit => match self.app.save_all() {
                Ok(_) if !self.app.any_dirty() => {
                    self.ui.prompt.close();
                    self.app.confirm_exit();
                }
                Ok(_) => {
                    self.ui.prompt.close();
                    self.app
                        .notify_warning("Some files still need a name before the editor can exit");
                }
                Err(error) => self.ui.prompt.error = Some(error.to_string()),
            },
            PromptAction::DiscardAndExit => {
                self.ui.prompt.close();
                self.app.confirm_exit();
            }
        }
    }

    // Panels --------------------------------------------------------------

    fn edge_resize(&mut self, ctx: &Context) {
        let Some(pointer) = ctx.input(|input| input.pointer.hover_pos()) else {
            return;
        };
        let rect = ctx.screen_rect();
        let edge = 5.0;
        let west = pointer.x <= rect.left() + edge;
        let east = pointer.x >= rect.right() - edge;
        let north = pointer.y <= rect.top() + edge;
        let south = pointer.y >= rect.bottom() - edge;
        let direction = match (north, south, west, east) {
            (true, _, true, _) => Some(egui::ResizeDirection::NorthWest),
            (true, _, _, true) => Some(egui::ResizeDirection::NorthEast),
            (_, true, true, _) => Some(egui::ResizeDirection::SouthWest),
            (_, true, _, true) => Some(egui::ResizeDirection::SouthEast),
            (true, _, _, _) => Some(egui::ResizeDirection::North),
            (_, true, _, _) => Some(egui::ResizeDirection::South),
            (_, _, true, _) => Some(egui::ResizeDirection::West),
            (_, _, _, true) => Some(egui::ResizeDirection::East),
            _ => None,
        };
        let Some(direction) = direction else {
            return;
        };
        ctx.set_cursor_icon(match direction {
            egui::ResizeDirection::North | egui::ResizeDirection::South => {
                egui::CursorIcon::ResizeVertical
            }
            egui::ResizeDirection::East | egui::ResizeDirection::West => {
                egui::CursorIcon::ResizeHorizontal
            }
            egui::ResizeDirection::NorthEast | egui::ResizeDirection::SouthWest => {
                egui::CursorIcon::ResizeNeSw
            }
            egui::ResizeDirection::NorthWest | egui::ResizeDirection::SouthEast => {
                egui::CursorIcon::ResizeNwSe
            }
        });
        if ctx.input(|input| input.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }

    fn title_bar(&mut self, ctx: &Context) {
        let theme = &self.ui.theme;
        let mut action = None;
        egui::TopBottomPanel::top("title-bar")
            .exact_height(design::TITLEBAR_HEIGHT)
            .frame(Frame::new().fill(color32(theme.colors.panel)))
            .show(ctx, |ui| {
                action = titlebar::show(ui, ctx, &self.app, theme);
            });
        match action {
            Some(TitleAction::Minimize) => {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            Some(TitleAction::ToggleMaximize) => {
                let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            }
            Some(TitleAction::Close) => self.app.execute(Command::Exit),
            Some(TitleAction::InstallUpdate) => self.app.install_update(),
            Some(TitleAction::Command(command)) => {
                if command == Command::CheckForUpdates {
                    dialogs::request_settings_page(ctx, dialogs::SettingsPage::Updates);
                }
                self.app.execute(command);
            }
            None => {}
        }
    }

    fn find_overlay(&mut self, ctx: &Context) {
        if !matches!(self.app.overlay(), Overlay::Find | Overlay::Replace) {
            return;
        }
        let anchor = self.ui.find_anchor;
        if anchor.width() <= 1.0 || anchor.height() <= 1.0 {
            return;
        }
        let position = Pos2::new(
            anchor.right() - design::FIND_RIGHT,
            anchor.top() + design::FIND_TOP,
        );
        let app = &mut self.app;
        let state = &mut self.ui.find;
        let theme = &self.ui.theme;
        egui::Area::new(egui::Id::new("find-overlay"))
            .order(Order::Foreground)
            .fixed_pos(position)
            .pivot(Align2::RIGHT_TOP)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(color32(theme.colors.panel2))
                    .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(Margin::symmetric(7, 5))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: Color32::from_black_alpha(90),
                    })
                    .show(ui, |ui| {
                        dialogs::find_bar(ui, app, theme, state);
                    });
            });
    }

    fn activity_rail(&mut self, ctx: &Context) {
        let theme = &self.ui.theme;
        let mut action = None;
        egui::SidePanel::left("activity-rail")
            .exact_width(design::RAIL_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(color32(theme.colors.panel)))
            .show(ctx, |ui| {
                action = activity::show(
                    ui,
                    &self.app,
                    theme,
                    self.ui.right_view,
                    self.ui.right_visible,
                );
            });
        match action {
            Some(ActivityAction::ShowView(view)) => {
                if self.ui.right_visible && self.ui.right_view == Some(view) {
                    self.ui.right_visible = false;
                } else if self.app.sidebar_visible() && self.app.sidebar() == view {
                    // VS Code toggles the primary sidebar when its active
                    // activity icon is clicked again.
                    self.app.toggle_sidebar();
                } else {
                    if self.ui.right_view == Some(view) {
                        self.ui.right_view = None;
                        self.ui.right_visible = false;
                    }
                    self.app.set_sidebar(view);
                }
            }
            Some(ActivityAction::MoveView { view, right }) => {
                if right {
                    if self.app.sidebar_visible() && self.app.sidebar() == view {
                        self.app.toggle_sidebar();
                    }
                    self.ui.right_view = Some(view);
                    self.ui.right_visible = true;
                } else {
                    self.app.set_sidebar(view);
                    self.ui.right_view = None;
                    self.ui.right_visible = false;
                }
            }
            Some(ActivityAction::Settings) => self.app.set_overlay(Overlay::Settings),
            Some(ActivityAction::LiveShare) => {
                if self.app.overlay() == Overlay::LiveShare {
                    self.app.close_overlay();
                } else {
                    self.app.set_overlay(Overlay::LiveShare);
                }
            }
            None => {}
        }
    }

    fn sidebar_panel(&mut self, ctx: &Context) {
        if !self.app.sidebar_visible() || self.ui.agent.full {
            return;
        }
        let theme = &self.ui.theme;
        let (min_width, max_width) = sidebar_width_bounds(ctx.available_rect().width());
        let width = self.ui.sidebar_width.clamp(min_width, max_width);
        let panel_id = egui::Id::new("explorer-panel");
        let mut action = None;
        let panel = egui::SidePanel::left("explorer-panel")
            .default_width(width)
            .width_range(min_width..=max_width)
            .resizable(true)
            .show_separator_line(false)
            .frame(Frame::new().fill(color32(theme.colors.sidebar)))
            .show(ctx, |ui| {
                action = sidebar::show(
                    ui,
                    &mut self.app,
                    theme,
                    &mut self.ui.scm,
                    &mut self.ui.agent,
                    &mut self.ui.extensions,
                );
            });

        let rect = panel.response.rect;
        let resize = ctx.read_response(panel_id.with("__resize"));
        let dragged_below_min = resize.as_ref().is_some_and(|response| {
            response.dragged()
                && response
                    .interact_pointer_pos()
                    .is_some_and(|pointer| pointer.x < rect.left() + min_width)
        });
        if dragged_below_min {
            // Dragging the sash past the minimum collapses the sidebar, like
            // VS Code. Forget the clamped width so reopening restores the
            // last usable size instead of snapping back to the minimum.
            ctx.data_mut(|data| {
                data.remove::<egui::containers::panel::PanelState>(panel_id);
            });
            self.app.toggle_sidebar();
            return;
        }

        self.ui.sidebar_width = rect.width().clamp(min_width, max_width);

        let hovering = resize
            .as_ref()
            .is_some_and(|response| response.hovered() || response.dragged());
        let line = if hovering {
            theme.colors.muted
        } else {
            theme.colors.border
        };
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new("explorer-panel-resize-line"),
        ))
        .vline(
            rect.right() - 0.5,
            rect.y_range(),
            Stroke::new(1.0_f32, color32(line)),
        );

        if let Some(action) = action {
            self.apply_sidebar_action(action);
        }
    }

    /// A secondary sidebar on the right edge, mirroring the reference's
    /// movable views. Search or Extensions can stay open on the right while
    /// the explorer stays on the left.
    fn right_dock(&mut self, ctx: &Context) {
        if !self.ui.right_visible || self.ui.agent.full {
            return;
        }
        let Some(view) = self.ui.right_view else {
            return;
        };
        let theme = self.ui.theme.clone();
        let available = ctx.available_rect().width();
        let min_width = 220.0_f32.min((available * 0.5).max(160.0));
        let max_width = (available * 0.55).max(min_width);
        let width = self.ui.right_width.clamp(min_width, max_width);
        let mut action = None;
        let panel = egui::SidePanel::right("right-dock")
            .default_width(width)
            .width_range(min_width..=max_width)
            .resizable(true)
            .show_separator_line(false)
            .frame(Frame::new().fill(color32(theme.colors.sidebar)))
            .show(ctx, |ui| {
                action = sidebar::show_view(
                    ui,
                    &mut self.app,
                    &theme,
                    &mut self.ui.scm,
                    &mut self.ui.agent,
                    &mut self.ui.extensions,
                    view,
                    true,
                );
            });
        self.ui.right_width = panel.response.rect.width().clamp(min_width, max_width);
        if let Some(action) = action {
            self.apply_sidebar_action(action);
        }
    }

    /// The compact agent chat docked on the right edge (Ctrl+L).
    fn agent_dock(&mut self, ctx: &Context) {
        if !self.app.agent_docked() || self.ui.agent.full {
            return;
        }
        let theme = self.ui.theme.clone();
        let mut action = None;
        egui::SidePanel::right("agent-dock")
            .default_width(design::AGENT_DOCK_WIDTH)
            .width_range(260.0..=620.0)
            .resizable(true)
            .show_separator_line(false)
            .frame(Frame::new().fill(color32(theme.colors.sidebar)))
            .show(ctx, |ui| {
                action = agent_view::show_dock(ui, &self.app, &mut self.ui.agent, &theme);
            });
        if let Some(action) = action {
            self.apply_agent_action(action);
        }
    }

    fn status_bar(&mut self, ctx: &Context) {
        if !self.app.settings().appearance.show_status_bar {
            return;
        }
        let theme = &self.ui.theme;
        let mut action = None;
        let panel = egui::TopBottomPanel::bottom("status-bar")
            .exact_height(design::STATUS_HEIGHT)
            .frame(Frame::new().fill(color32(theme.colors.panel)))
            .show(ctx, |ui| {
                action = statusbar::show(ui, &self.app, theme);
            });
        self.ui.theme_anchor = panel.response.rect;
        if let Some(action) = action {
            self.apply_status_action(action);
        }
    }

    /// Floating palette picker anchored above the status bar.
    fn theme_picker(&mut self, ctx: &Context) {
        if !self.ui.theme_menu {
            return;
        }
        if self.app.overlay() != Overlay::None {
            self.ui.theme_menu = false;
            return;
        }
        let anchor = self.ui.theme_anchor;
        match theme_menu::show(ctx, anchor, &self.app, &self.ui.theme) {
            Some(ThemeMenuAction::Close) => self.ui.theme_menu = false,
            Some(ThemeMenuAction::Select(name)) => {
                self.ui.theme_menu = false;
                if let Err(error) = self.app.set_theme(&name) {
                    self.app
                        .notify_error(format!("Could not switch theme: {error}"));
                }
            }
            Some(ThemeMenuAction::OpenSettings) => {
                self.ui.theme_menu = false;
                self.app.set_overlay(Overlay::Settings);
                dialogs::request_settings_page(ctx, dialogs::SettingsPage::Appearance);
            }
            None => {}
        }
    }

    fn terminal_panel(&mut self, ui: &mut Ui) {
        if !self.app.terminal_visible() {
            return;
        }
        let focused = self.app.focus() == Focus::Terminal;
        let font_size = self.app.settings().terminal.font_size;
        let cursor_blink = self.app.settings().terminal.cursor_blink;
        // The panel lives inside the central editor area, so it can never
        // overlap the activity rail or the explorer.
        let (default_height, min_height, max_height) =
            terminal_height_bounds(ui.available_rect_before_wrap().height());
        let app = &mut self.app;
        let theme = &self.ui.theme;
        let state = &mut self.ui.terminal;
        let mut response = None;

        // A wider invisible grab band makes the edge easy to catch without
        // changing the spacing or the rest of the window.
        let previous_grab = ui.style().interaction.resize_grab_radius_side;
        ui.style_mut().interaction.resize_grab_radius_side = previous_grab.max(8.0);
        let panel = egui::TopBottomPanel::bottom("terminal-panel")
            .resizable(true)
            .default_height(default_height)
            .height_range(min_height..=max_height)
            .show_separator_line(false)
            .frame(Frame::new().fill(color32(theme.colors.panel)))
            .show_inside(ui, |ui| {
                response = Some(terminal_view::show(
                    ui,
                    app,
                    theme,
                    font_size,
                    cursor_blink,
                    state,
                    focused,
                    true,
                ));
            });
        ui.style_mut().interaction.resize_grab_radius_side = previous_grab;

        if response.is_some_and(|response| response.focus_requested) {
            app.set_focus(Focus::Terminal);
        }

        // Keep a visible grip on the top edge so resizing is discoverable.
        let rect = panel.response.rect;
        let hovered = ui.rect_contains_pointer(Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() - 8.0),
            Pos2::new(rect.right(), rect.top() + 8.0),
        ));
        let line = if hovered {
            theme.colors.muted
        } else {
            theme.colors.border
        };
        let grip = if hovered {
            theme.colors.foreground
        } else {
            theme.colors.muted
        };
        let painter = ui.painter();
        painter.hline(
            rect.x_range(),
            rect.top(),
            Stroke::new(1.0_f32, color32(line)),
        );
        painter.rect_filled(
            Rect::from_center_size(
                Pos2::new(rect.center().x, rect.top()),
                Vec2::new(
                    design::TERMINAL_HANDLE_WIDTH,
                    design::TERMINAL_HANDLE_HEIGHT,
                ),
            ),
            CornerRadius::same(2),
            color32(grip),
        );
    }

    fn central_panel(&mut self, ctx: &Context) {
        let welcome_visible = [self.app.primary_tab_id(), self.app.secondary_tab_id()]
            .into_iter()
            .flatten()
            .any(|id| self.app.welcome_tab_id() == Some(id));
        if !welcome_visible {
            ctx.data_mut(|data| data.remove::<egui::Id>(welcome::row_focus_id()));
        }

        let fill = color32(self.ui.theme.colors.editor);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(fill))
            .show(ctx, |ui| {
                if self.ui.agent.full {
                    let theme = self.ui.theme.clone();
                    let action = agent_view::show_full(ui, &self.app, &mut self.ui.agent, &theme);
                    if let Some(action) = action {
                        self.apply_agent_action(action);
                    }
                    return;
                }

                if self.app.extensions().detail.is_some() {
                    let theme = self.ui.theme.clone();
                    if let Some(action) = extensions_view::detail(ui, &self.app, &theme) {
                        self.apply_extensions_action(action);
                    }
                    return;
                }

                self.terminal_panel(ui);

                let tabs_rect = {
                    let available = ui.available_rect_before_wrap();
                    Rect::from_min_size(
                        available.min,
                        Vec2::new(available.width(), design::TABS_HEIGHT),
                    )
                };
                ui.allocate_rect(tabs_rect, Sense::hover());
                let mut tabs_ui = ui.new_child(
                    UiBuilder::new()
                        .id_salt("tab-strip")
                        .max_rect(tabs_rect)
                        .layout(Layout::top_down(Align::Min)),
                );
                if let Some(action) = tabs::show(&mut tabs_ui, &self.app, &self.ui.theme) {
                    self.apply_tab_action(action);
                }

                let content = ui.available_rect_before_wrap();
                if content.width() <= 1.0 || content.height() <= 1.0 {
                    return;
                }
                if self.app.is_split() {
                    let gap = 1.0;
                    let half = ((content.width() - gap) * 0.5).max(80.0);
                    let left = Rect::from_min_size(content.min, Vec2::new(half, content.height()));
                    let divider = Rect::from_min_size(
                        Pos2::new(content.left() + half, content.top()),
                        Vec2::new(gap, content.height()),
                    );
                    let right =
                        Rect::from_min_max(Pos2::new(divider.right(), content.top()), content.max);
                    self.show_pane(ui, left, Pane::Primary);
                    ui.painter()
                        .rect_filled(divider, 0.0, color32(self.ui.theme.colors.border));
                    self.show_pane(ui, right, Pane::Secondary);
                } else {
                    self.show_pane(ui, content, Pane::Primary);
                }
            });
    }

    fn show_pane(&mut self, parent: &mut Ui, rect: Rect, pane: Pane) {
        let id = match pane {
            Pane::Primary => self.app.primary_tab_id(),
            Pane::Secondary => self.app.secondary_tab_id(),
        };
        let Some(id) = id else {
            let mut empty = parent.new_child(
                UiBuilder::new()
                    .id_salt(("empty-pane", pane as u8))
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            self.empty_pane(&mut empty, pane);
            return;
        };

        if self.app.welcome_tab_id() == Some(id) {
            self.paint_backdrop(parent.painter(), rect);
            let mut welcome_ui = parent.new_child(
                UiBuilder::new()
                    .id_salt(("welcome-pane", pane as u8))
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            if let Some(action) = welcome::show(&mut welcome_ui, &self.app, &self.ui.theme) {
                self.apply_welcome_action(action);
            }
            return;
        }

        if self.app.walkthrough_tab_id() == Some(id) {
            let mut walkthrough_ui = parent.new_child(
                UiBuilder::new()
                    .id_salt(("walkthrough-pane", pane as u8))
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            if let Some(action) = walkthrough::show(&mut walkthrough_ui, &self.app, &self.ui.theme)
            {
                self.apply_walkthrough_action(action);
            }
            return;
        }

        // Breadcrumbs.
        let crumbs_rect =
            Rect::from_min_size(rect.min, Vec2::new(rect.width(), design::CRUMBS_HEIGHT));
        let mut crumbs_ui = parent.new_child(
            UiBuilder::new()
                .id_salt(("crumbs", pane as u8))
                .max_rect(crumbs_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        crate::breadcrumbs::show(&mut crumbs_ui, &mut self.app, &self.ui.theme, pane);

        // Code and minimap.
        let code_rect = Rect::from_min_max(Pos2::new(rect.left(), crumbs_rect.bottom()), rect.max);
        if code_rect.width() <= 1.0 || code_rect.height() <= 1.0 {
            return;
        }
        let minimap_width = if code_rect.width() > 360.0 {
            design::MINIMAP_WIDTH
        } else {
            0.0
        };
        let editor_rect = Rect::from_min_max(
            code_rect.min,
            Pos2::new(code_rect.right() - minimap_width, code_rect.bottom()),
        );
        let focused = self.app.focused_pane() == pane && self.app.focus() == Focus::Editor;
        if focused || !self.app.is_split() {
            self.ui.find_anchor = code_rect;
        }

        self.paint_backdrop(parent.painter(), editor_rect);
        let surface_alpha = self.editor_surface_alpha();
        let theme = &self.ui.theme;
        let options = &self.ui.editor_options;
        let state = self.ui.editors.entry(id).or_default();
        let mut editor_ui = parent.new_child(
            UiBuilder::new()
                .id_salt(("editor-pane", pane as u8))
                .max_rect(editor_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        let ghost = self.app.inline_completion(id).map(str::to_string);
        let response = match self.app.tab_mut(id) {
            Some(tab) => editor_widget::show(
                &mut editor_ui,
                tab,
                theme,
                options,
                state,
                focused,
                true,
                ghost.as_deref(),
                surface_alpha,
            ),
            None => return,
        };
        if response.clicked {
            self.app.set_focused_pane(pane);
            self.app.set_focus(Focus::Editor);
        }
        if let Some(offset) = response.add_cursor {
            self.app.add_cursor_at(offset);
        }

        if minimap_width > 0.0 {
            let minimap_rect = Rect::from_min_max(
                Pos2::new(code_rect.right() - minimap_width, code_rect.top()),
                code_rect.max,
            );
            let mut minimap_ui = parent.new_child(
                UiBuilder::new()
                    .id_salt(("minimap", pane as u8))
                    .max_rect(minimap_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            minimap::show(&mut minimap_ui, &self.app, &self.ui.theme);
        }
    }

    /// Load the configured picture once, or release it when the setting is
    /// cleared. PNG, JPEG and WebP decode through the workspace `image` crate;
    /// the format is sniffed from the bytes, so the extension does not matter.
    fn refresh_background_image(&mut self, ctx: &Context) {
        // Upload a worker result before looking at the setting, so a picture
        // that finished decoding appears in this frame.
        if let Some(load) = self.ui.background_image_load.take() {
            match load.receiver.try_recv() {
                Ok(Some(image)) => {
                    self.ui.background_image = Some(ctx.load_texture(
                        "workbench-background",
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                    self.ui.background_image_failed = false;
                }
                Ok(None) => self.ui.background_image_failed = true,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.ui.background_image_load = Some(load);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.ui.background_image_failed = true;
                }
            }
        }

        let current = self
            .app
            .settings()
            .appearance
            .background_image
            .as_deref()
            .unwrap_or("");
        if current == self.ui.background_image_path {
            return;
        }
        let path = current.to_string();
        self.ui.background_image_path = path;
        self.ui.background_image = None;
        self.ui.background_image_failed = false;
        self.ui.background_image_load = None;
        if self.ui.background_image_path.is_empty() {
            return;
        }

        // Decoding an 8K photo can take hundreds of milliseconds. Read and
        // resize it on a worker so the window keeps painting; only the final
        // texture upload runs on the UI thread.
        //
        // Without the cap an 8K photo otherwise costs tens of megabytes of
        // texture memory for pixels no display can show. 4096 px still covers
        // 4K screens pixel for pixel.
        let max_side = ctx.input(|input| input.max_texture_side).clamp(256, 4096);
        let repaint = ctx.clone();
        let file = self.ui.background_image_path.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("background-image".into())
            .spawn(move || {
                let image = std::fs::read(&file)
                    .ok()
                    .and_then(|bytes| image::load_from_memory(&bytes).ok())
                    .map(|image| image.into_rgba8())
                    .map(|rgba| {
                        let (width, height) = rgba.dimensions();
                        let rgba = if width.max(height) as usize > max_side {
                            let factor = max_side as f32 / width.max(height) as f32;
                            let width = ((width as f32 * factor).round() as u32).max(1);
                            let height = ((height as f32 * factor).round() as u32).max(1);
                            image::imageops::resize(
                                &rgba,
                                width,
                                height,
                                image::imageops::FilterType::Lanczos3,
                            )
                        } else {
                            rgba
                        };
                        let (width, height) = rgba.dimensions();
                        egui::ColorImage::from_rgba_unmultiplied(
                            [width as usize, height as usize],
                            rgba.as_raw(),
                        )
                    });
                let _ = sender.send(image);
                repaint.request_repaint();
            });
        match spawned {
            Ok(_) => self.ui.background_image_load = Some(BackgroundImageLoad { receiver }),
            Err(_) => self.ui.background_image_failed = true,
        }
    }

    /// Whether a picture or scene is currently available behind the editor.
    fn backdrop_active(&self) -> bool {
        self.ui.background_image.is_some()
            || crate::background::Scene::from_id(&self.app.settings().appearance.background_scene)
                .is_some()
    }

    /// Alpha of the editor fill. A lower value lets more of the picture show.
    fn editor_surface_alpha(&self) -> u8 {
        if !self.backdrop_active() {
            return 255;
        }
        let appearance = &self.app.settings().appearance;
        let mut alpha = appearance.background_visibility.surface_alpha();
        if appearance.glass {
            alpha = alpha.saturating_sub(26).max(140);
        }
        alpha
    }

    /// Paint the configured picture or animated backdrop behind transparent
    /// surfaces. A picture always wins over a scene.
    fn paint_backdrop(&self, painter: &egui::Painter, rect: Rect) {
        let settings = self.app.settings();
        if let Some(texture) = &self.ui.background_image {
            let size = texture.size_vec2();
            if size.x > 0.0 && size.y > 0.0 {
                let scale = (rect.width() / size.x).max(rect.height() / size.y);
                let uv_width = (rect.width() / (size.x * scale)).min(1.0);
                let uv_height = (rect.height() / (size.y * scale)).min(1.0);
                let u0 = (1.0 - uv_width) * 0.5;
                let v0 = (1.0 - uv_height) * 0.5;
                painter.image(
                    texture.id(),
                    rect,
                    Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u0 + uv_width, v0 + uv_height)),
                    Color32::WHITE,
                );
                let dim = settings.appearance.background_visibility.dim();
                if dim > 0.0 {
                    painter.rect_filled(rect, 0.0, Color32::from_black_alpha((dim * 210.0) as u8));
                }
                return;
            }
        }
        if crate::background::Scene::from_id(&settings.appearance.background_scene).is_none() {
            return;
        }
        crate::background::paint(
            painter,
            rect,
            &self.ui.background,
            self.ui.background.time(),
            Color32::TRANSPARENT,
        );
    }

    fn empty_pane(&mut self, ui: &mut Ui, pane: Pane) {
        let rect = ui.max_rect();
        self.paint_backdrop(ui.painter(), rect);
        let theme = &self.ui.theme;
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.30).max(24.0));
            if let Some(texture) = crate::welcome::logo_texture(ui) {
                let (mark, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
                ui.painter().image(
                    texture.id(),
                    mark,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
                ui.add_space(14.0);
            }
            ui.label(
                RichText::new("Tavryne Code")
                    .strong()
                    .size(26.0)
                    .color(color32(theme.colors.foreground)),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("A native, Rust-first editor")
                    .size(12.0)
                    .color(color32(theme.colors.muted)),
            );
            if pane == Pane::Secondary {
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Secondary pane")
                        .italics()
                        .size(11.0)
                        .color(color32(theme.colors.muted)),
                );
            }
        });
    }

    fn overlays(&mut self, ctx: &Context) {
        let overlay = self.app.overlay();
        match overlay {
            Overlay::CommandPalette => {
                if let Some(action) = command_palette::command_palette(
                    ctx,
                    &mut self.app,
                    &mut self.ui.palette,
                    &self.ui.theme,
                ) {
                    self.apply_palette_action(ctx, action);
                }
            }
            Overlay::QuickOpen => {
                if let Some(action) = command_palette::quick_open(
                    ctx,
                    &mut self.app,
                    &mut self.ui.palette,
                    &self.ui.theme,
                ) {
                    self.apply_palette_action(ctx, action);
                }
            }
            Overlay::GoToLine => {
                if let Some(action) = command_palette::go_to_line(
                    ctx,
                    &mut self.app,
                    &mut self.ui.palette,
                    &self.ui.theme,
                ) {
                    self.apply_palette_action(ctx, action);
                }
            }
            Overlay::Settings => {
                if self.ui.settings_draft.is_none() {
                    self.ui.settings_draft = Some(self.app.settings().clone());
                }
                let themes: Vec<tavryne_theme::Theme> =
                    self.app.themes().themes().cloned().collect();
                let theme = &self.ui.theme;
                let code_run = self.app.coderun_state().clone();
                let update = self.app.update_state();
                let copilot = self.app.copilot_snapshot();
                let settings_path = self.app.config().paths.settings_file();
                let github_login = self
                    .app
                    .github()
                    .account
                    .as_ref()
                    .map(|account| account.login.as_str());
                let github_source = self
                    .app
                    .github()
                    .account
                    .as_ref()
                    .map(|account| account.source.as_str());
                let workspace = self.app.workspace().map(|workspace| workspace.root());
                let shell_registered = self.app.shell_registered();
                let context = dialogs::SettingsContext {
                    themes: &themes,
                    current: self.app.settings(),
                    keymap: self.app.keymap(),
                    agent: &self.app.agent().settings,
                    agent_docked: self.app.agent_docked(),
                    github_login,
                    github_source,
                    workspace,
                    code_run: &code_run,
                    update,
                    copilot: &copilot,
                    shell_registered,
                    background_image_failed: self.ui.background_image_failed,
                    settings_path: &settings_path,
                };
                let draft = self.ui.settings_draft.as_mut().expect("draft was set");
                if let Some(action) = dialogs::settings_modal(ctx, draft, &context, theme) {
                    match action {
                        SettingsAction::Apply => {
                            if let Some(settings) = self.ui.settings_draft.clone() {
                                self.app.apply_settings(settings);
                            }
                            self.app.close_overlay();
                        }
                        SettingsAction::InstallCodeRun => self.app.install_coderun(),
                        SettingsAction::CheckForUpdates => self.app.check_for_updates(),
                        SettingsAction::InstallUpdate => self.app.install_update(),
                        SettingsAction::CopilotSignIn => self.app.copilot_sign_in(),
                        SettingsAction::CopilotSignOut => self.app.copilot_sign_out(),
                        SettingsAction::CopilotInstall => self.app.copilot_install(),
                        SettingsAction::CopilotRetry => self.app.copilot_retry(),
                        SettingsAction::ChooseBackgroundImage => {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_title("Choose a background image")
                                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                                .pick_file()
                            {
                                if let Some(draft) = self.ui.settings_draft.as_mut() {
                                    draft.appearance.background_image =
                                        Some(path.display().to_string());
                                }
                                self.apply_settings_draft();
                            }
                        }
                        SettingsAction::RemoveBackgroundImage => {
                            if let Some(draft) = self.ui.settings_draft.as_mut() {
                                draft.appearance.background_image = None;
                            }
                            self.apply_settings_draft();
                        }
                        SettingsAction::SetAgentAccess(access) => self.app.set_agent_access(access),
                        SettingsAction::SetAgentIdle(minutes) => {
                            self.app.agent_settings_mut().idle_min = minutes;
                            self.app.save_agent_settings();
                        }
                        SettingsAction::SetAgentDocked(docked) => {
                            if let Some(draft) = self.ui.settings_draft.as_mut() {
                                draft.workbench.agent_docked = docked;
                            }
                            self.apply_settings_draft();
                        }
                        SettingsAction::SetAgentFollow(follow) => {
                            self.app.agent_settings_mut().follow_edits = follow;
                            self.app.save_agent_settings();
                        }
                        SettingsAction::ManageGitHub => self.app.set_overlay(Overlay::Github),
                        SettingsAction::GitHubSignOut => self.app.github_logout(),
                        SettingsAction::OpenInstruction(path) => {
                            self.app.open_instruction_file(path, false);
                        }
                        SettingsAction::CreateInstruction(path) => {
                            self.app.open_instruction_file(path, true);
                        }
                        SettingsAction::ShowWhatsNew => self.app.open_whats_new(),
                        SettingsAction::SetShellIntegration(enabled) => {
                            match self.app.set_shell_integration(enabled) {
                                Ok(()) => self.app.notify_success(if enabled {
                                    "Added Tavryne Code to the file manager"
                                } else {
                                    "Removed Tavryne Code from the file manager"
                                }),
                                Err(error) => self
                                    .app
                                    .notify_error(format!("Could not change integration: {error}")),
                            }
                        }
                    }
                }
            }
            Overlay::Shortcuts => {
                if dialogs::shortcuts_modal(ctx, &self.app, &self.ui.theme) {
                    self.app.close_overlay();
                }
            }
            Overlay::About => {
                if dialogs::about_modal(ctx, &mut self.app, &self.ui.theme) {
                    self.app.close_overlay();
                }
            }
            Overlay::FormatPreview => {
                let preview = self.app.format_preview().cloned();
                match preview {
                    Some(preview) => {
                        match dialogs::format_preview_modal(ctx, &preview, &self.ui.theme) {
                            Some(dialogs::PreviewChoice::Apply) => {
                                self.app.accept_format_preview();
                            }
                            Some(dialogs::PreviewChoice::Cancel) => {
                                self.app.cancel_format_preview();
                            }
                            None => {}
                        }
                    }
                    None => self.app.close_overlay(),
                }
            }
            Overlay::Viewer => {
                let theme = self.ui.theme.clone();
                if crate::viewer_view::show(ctx, &self.app, &mut self.ui.viewer, &theme) {
                    self.app.close_overlay();
                }
            }
            Overlay::DocumentPreview => {
                let theme = self.ui.theme.clone();
                if crate::fluxdoc_view::show(ctx, &self.app, &mut self.ui.fluxdoc, &theme) {
                    self.app.close_overlay();
                }
            }
            Overlay::GitBranches => {
                if let Some(action) =
                    git::branches_modal(ctx, &self.app, &self.ui.theme, &mut self.ui.git)
                {
                    self.apply_git_action(action);
                }
            }
            Overlay::GitHistory => {
                if let Some(action) = git::history_modal(ctx, &self.app, &self.ui.theme) {
                    self.apply_git_action(action);
                }
            }
            Overlay::GitBlame => {
                if let Some(action) = git::blame_modal(ctx, &self.app, &self.ui.theme) {
                    self.apply_git_action(action);
                }
            }
            Overlay::GitDiff => {
                let theme = self.ui.theme.clone();
                let state = &mut self.ui.git;
                if let Some(action) = git::diff_modal(ctx, &self.app, &theme, state) {
                    self.apply_git_action(action);
                }
            }
            Overlay::LiveShare => {
                let theme = self.ui.theme.clone();
                if let Some(action) =
                    liveshare_view::show(ctx, &self.app, &mut self.ui.liveshare, &theme)
                {
                    match action {
                        LiveShareAction::Close => self.app.close_overlay(),
                        LiveShareAction::Host(name) => {
                            self.app.liveshare_set_name(&name);
                            self.app.liveshare_host();
                        }
                        LiveShareAction::Join { code, name } => {
                            self.app.liveshare_set_name(&name);
                            self.app.liveshare_join(&code);
                        }
                        LiveShareAction::Leave => self.app.liveshare_leave(),
                        LiveShareAction::Copy(code) => {
                            self.app.push_request(AppRequest::CopyToClipboard(code));
                        }
                    }
                }
            }
            Overlay::WhatsNew => {
                let theme = self.ui.theme.clone();
                if let Some(action) = whats_new_view::show(ctx, &self.app, &theme) {
                    match action {
                        WhatsNewAction::Close => self.app.close_overlay(),
                    }
                }
            }
            Overlay::Worktrees => {
                let theme = self.ui.theme.clone();
                if let Some(action) = worktree_view::show(ctx, &self.app, &theme) {
                    match action {
                        WorktreeAction::Close => self.app.close_overlay(),
                        WorktreeAction::Refresh => self.app.refresh_worktrees(),
                        WorktreeAction::Prune => self.app.worktree_prune(),
                        WorktreeAction::Create => self.app.worktree_create(),
                        WorktreeAction::SetBranch(branch) => {
                            self.app.worktree_set_branch(branch);
                            self.app.worktree_suggest_path();
                        }
                        WorktreeAction::SetPath(path) => self.app.worktree_set_path(path),
                        WorktreeAction::SetCreateBranch(create) => {
                            self.app.worktree_set_create_branch(create);
                        }
                        WorktreeAction::SetForceRemove(force) => {
                            self.app.worktree_set_force_remove(force);
                        }
                        WorktreeAction::Open(path) => {
                            if let Err(error) = self.app.open_workspace(&path) {
                                self.app.notify_error(format!(
                                    "Could not open {}: {error}",
                                    path.display()
                                ));
                            } else {
                                self.app.close_overlay();
                            }
                        }
                        WorktreeAction::Remove(path) => self.app.worktree_remove(path),
                    }
                }
            }
            Overlay::Github => {
                let theme = self.ui.theme.clone();
                if let Some(action) = github_view::show(ctx, &self.app, &theme) {
                    match action {
                        GithubAction::Close => self.app.close_overlay(),
                        GithubAction::SignInToken(token) => self.app.github_login_token(&token),
                        GithubAction::SignInCli => self.app.github_login_cli(),
                        GithubAction::SignOut => self.app.github_logout(),
                        GithubAction::CreatePullRequest => self.app.github_pull_request(true),
                        GithubAction::OpenPullRequest => self.app.github_pull_request(false),
                        GithubAction::RefreshActions => self.app.github_refresh_actions(),
                        GithubAction::RunWorkflow(id) => self.app.github_run_workflow(&id),
                        GithubAction::OpenRun(url) => self.app.github_open_run(url),
                    }
                }
            }
            Overlay::Preview => {
                let theme = self.ui.theme.clone();
                if let Some(action) = preview_view::show(ctx, &self.app, &theme) {
                    match action {
                        PreviewAction::Close => self.app.close_overlay(),
                        PreviewAction::Open => self.app.open_preview(),
                        PreviewAction::Reload => self.app.reload_preview(),
                        PreviewAction::Copy(url) => {
                            self.app.push_request(AppRequest::CopyToClipboard(url));
                        }
                        PreviewAction::Stop => self.app.stop_preview(),
                    }
                }
            }
            Overlay::Remote => {
                let theme = self.ui.theme.clone();
                if let Some(action) = remote_view::show(ctx, &self.app, &theme) {
                    match action {
                        RemoteAction::Close => self.app.close_overlay(),
                        RemoteAction::Connect(address) => {
                            self.app.remote_connect(&address);
                        }
                        RemoteAction::ConnectLocal => self.app.remote_connect_local(),
                        RemoteAction::Disconnect => self.app.remote_disconnect(),
                        RemoteAction::List(path) => self.app.remote_list(path),
                        RemoteAction::Up => self.app.remote_up(),
                        RemoteAction::Open(path) => self.app.remote_open(path),
                    }
                }
            }
            Overlay::AgentSettings => {
                let theme = self.ui.theme.clone();
                if let Some(action) = agent_settings_view::show(ctx, &mut self.app, &theme) {
                    match action {
                        AgentSettingsAction::Close => self.app.close_overlay(),
                    }
                }
            }
            Overlay::None | Overlay::Find | Overlay::Replace | Overlay::FindInFiles => {}
        }

        if self.ui.prompt.is_open() {
            if let Some(action) = dialogs::prompt_modal(ctx, &mut self.ui.prompt, &self.ui.theme) {
                self.apply_prompt_action(ctx, action);
            }
        }

        dialogs::notifications(ctx, &mut self.app, &self.ui.theme);
    }
    /// `TAVRYNE_SCREENSHOT=path.png` captures one frame and quits. This is
    /// for inspecting the shell on machines whose compositor refuses
    /// screenshots; normal runs never touch it.
    fn diagnostic_screenshot(&mut self, ctx: &Context) {
        let Ok(path) = std::env::var("TAVRYNE_SCREENSHOT") else {
            return;
        };
        if self.screenshot_done {
            return;
        }
        if let Some(image) = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        }) {
            self.screenshot_done = true;
            let width = image.size[0] as u32;
            let height = image.size[1] as u32;
            let pixels: Vec<u8> = image
                .pixels
                .iter()
                .flat_map(|pixel| pixel.to_array())
                .collect();
            if let Some(raster) = image::RgbaImage::from_raw(width, height, pixels) {
                if let Err(error) = raster.save(&path) {
                    log::warn!("could not save screenshot: {error}");
                } else {
                    log::info!("screenshot saved to {path}");
                }
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if !self.screenshot_requested {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
    }
}

impl eframe::App for TavryneApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.diagnostic_screenshot(ctx);
        self.pump(ctx);
        self.handle_close_request(ctx);
        self.handle_input(ctx);
        self.sync_overlay(ctx);

        if crate::background::Scene::from_id(&self.app.settings().appearance.background_scene)
            .is_some()
        {
            let dt = ctx.input(|input| input.stable_dt).min(0.1);
            self.ui.background.advance(dt);
            if self.ui.background.animate {
                ctx.request_repaint();
            }
        }

        self.edge_resize(ctx);
        self.title_bar(ctx);
        self.status_bar(ctx);
        self.activity_rail(ctx);
        self.sidebar_panel(ctx);
        self.right_dock(ctx);
        self.agent_dock(ctx);
        self.central_panel(ctx);
        self.find_overlay(ctx);

        // A panel action may have opened an overlay after the first sync.
        self.sync_overlay(ctx);
        if self.app.pump_agent() {
            self.app.agent_auto_permission();
            ctx.request_repaint();
        }
        if self.app.pump_extensions() {
            ctx.request_repaint();
        }
        if self.app.pump_liveshare() {
            ctx.request_repaint();
        }
        self.overlays(ctx);
        self.theme_picker(ctx);
        self.update_title(ctx);
        self.schedule_repaint(ctx);
        self.advance_startup(ctx);
    }

    #[cfg(feature = "glow")]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Err(error) = self.app.shutdown() {
            log::warn!("shutdown was incomplete: {error}");
        }
    }

    #[cfg(not(feature = "glow"))]
    fn on_exit(&mut self) {
        if let Err(error) = self.app.shutdown() {
            log::warn!("shutdown was incomplete: {error}");
        }
    }
}

/// Minimum and maximum width for the primary sidebar.
///
/// The sidebar may grow until the editor reaches its own minimum width, so a
/// wide sidebar can never hide the document entirely. On a window narrower
/// than the sidebar minimum, the sidebar uses whatever space is available.
fn sidebar_width_bounds(available: f32) -> (f32, f32) {
    let available = available.max(1.0);
    let min = design::EXPLORER_MIN_WIDTH.min(available);
    let max = (available - design::EDITOR_MIN_WIDTH)
        .max(min)
        .min(available);
    (min, max)
}

/// Default, minimum and maximum height for the terminal panel.
///
/// The default is half of the editor area. The maximum leaves room for the tab
/// strip, breadcrumbs and several lines of code, so dragging the edge cannot
/// hide the document entirely.
fn terminal_height_bounds(available: f32) -> (f32, f32, f32) {
    let available = available.max(1.0);
    let min = design::TERMINAL_MIN_HEIGHT.min(available);
    let max = (available - design::TERMINAL_EDITOR_MIN_HEIGHT)
        .max(min)
        .min(available);
    let default = (available * 0.5).clamp(min, max);
    (default, min, max)
}

// Clipboard ---------------------------------------------------------------

fn set_clipboard(text: String) {
    match arboard::Clipboard::new() {
        Ok(mut clipboard) => {
            if let Err(error) = clipboard.set_text(text) {
                log::warn!("could not write to the clipboard: {error}");
            }
        }
        Err(error) => log::warn!("could not open the clipboard: {error}"),
    }
}

fn clipboard_text() -> Option<String> {
    match arboard::Clipboard::new() {
        Ok(mut clipboard) => match clipboard.get_text() {
            Ok(text) => Some(text),
            Err(error) => {
                log::warn!("could not read the clipboard: {error}");
                None
            }
        },
        Err(error) => {
            log::warn!("could not open the clipboard: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_keeps_room_for_the_editor() {
        let (min, max) = sidebar_width_bounds(1_200.0);
        assert_eq!(min, design::EXPLORER_MIN_WIDTH);
        assert_eq!(max, 1_200.0 - design::EDITOR_MIN_WIDTH);
        assert!(min < max);
    }

    #[test]
    fn sidebar_max_never_drops_below_its_minimum() {
        let (min, max) = sidebar_width_bounds(300.0);
        assert_eq!(min, design::EXPLORER_MIN_WIDTH);
        assert_eq!(max, design::EXPLORER_MIN_WIDTH);
    }

    #[test]
    fn sidebar_uses_the_available_width_when_the_window_is_tiny() {
        let (min, max) = sidebar_width_bounds(120.0);
        assert_eq!(min, 120.0);
        assert_eq!(max, 120.0);
    }

    #[test]
    fn terminal_defaults_to_half_the_editor_area() {
        let (default, min, max) = terminal_height_bounds(900.0);
        assert_eq!(default, 450.0);
        assert_eq!(min, design::TERMINAL_MIN_HEIGHT);
        assert_eq!(max, 720.0);
        assert!(default < max);
    }

    #[test]
    fn terminal_routes_each_press_through_exactly_one_path() {
        let none = Modifiers::NONE;
        let shift = Modifiers {
            shift: true,
            ..none
        };
        let ctrl = Modifiers { ctrl: true, ..none };
        let alt = Modifiers { alt: true, ..none };

        // `a`, `A` and Shift+A arrive only through `Event::Text`.
        assert!(!terminal_key_event(Key::A, none));
        assert!(terminal_text_event(none));
        assert!(!terminal_key_event(Key::A, shift));
        assert!(terminal_text_event(shift));
        // Ctrl+C and Alt+x arrive only through `Event::Key`.
        assert!(terminal_key_event(Key::C, ctrl));
        assert!(!terminal_text_event(ctrl));
        assert!(terminal_key_event(Key::X, alt));
        assert!(!terminal_text_event(alt));
        // Non-text keys are always key events.
        for key in [Key::Enter, Key::Tab, Key::Escape, Key::ArrowLeft] {
            assert!(terminal_key_event(key, none));
        }
    }

    #[test]
    fn terminal_copy_always_prefers_a_selection() {
        let none = Modifiers::NONE;
        assert_eq!(
            terminal_clipboard_action(true, none, false),
            TerminalClipboardAction::CopySelection
        );
        assert_eq!(
            terminal_clipboard_action(
                true,
                Modifiers {
                    shift: true,
                    ..none
                },
                false
            ),
            TerminalClipboardAction::CopySelection
        );
    }

    #[test]
    fn terminal_copy_without_a_selection_only_sends_platform_ctrl() {
        let none = Modifiers::NONE;
        if cfg!(target_os = "macos") {
            assert_eq!(
                terminal_clipboard_action(
                    false,
                    Modifiers {
                        command: true,
                        mac_cmd: true,
                        ..none
                    },
                    false
                ),
                TerminalClipboardAction::Ignore
            );
            assert_eq!(
                terminal_clipboard_action(false, Modifiers { ctrl: true, ..none }, false),
                TerminalClipboardAction::SendCtrl('C')
            );
        } else {
            assert_eq!(
                terminal_clipboard_action(
                    false,
                    Modifiers {
                        ctrl: true,
                        command: true,
                        ..none
                    },
                    false
                ),
                TerminalClipboardAction::SendCtrl('C')
            );
            assert_eq!(
                terminal_clipboard_action(
                    false,
                    Modifiers {
                        ctrl: true,
                        command: true,
                        shift: true,
                        ..none
                    },
                    false
                ),
                TerminalClipboardAction::Ignore
            );
            assert_eq!(
                terminal_clipboard_action(false, none, false),
                TerminalClipboardAction::Ignore
            );
        }
    }

    #[test]
    fn terminal_keeps_room_for_the_editor() {
        let (default, min, max) = terminal_height_bounds(250.0);
        assert_eq!(default, design::TERMINAL_MIN_HEIGHT);
        assert_eq!(min, design::TERMINAL_MIN_HEIGHT);
        assert_eq!(max, design::TERMINAL_MIN_HEIGHT);

        let (default, min, max) = terminal_height_bounds(1_600.0);
        assert_eq!(default, 800.0);
        assert_eq!(min, design::TERMINAL_MIN_HEIGHT);
        assert_eq!(max, 1_420.0);
        assert!(min < default && default < max);
    }
}
