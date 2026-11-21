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

use egui::{Align, Context, Frame, Key, Layout, Modifiers, RichText, Sense, Ui, ViewportCommand};
use tavryne_app::{AppRequest, Application, Focus, KeyHandling, Overlay, Pane, TabId};
use tavryne_commands::{Command, KeyChord, KeyName};
use tavryne_config::{Config, EditorSettings as EditorOptions, Settings};
use tavryne_editor::Motion;
use tavryne_terminal::{KeyModifiers, TerminalKey};
use tavryne_theme::Theme;

use crate::command_palette::{self, PaletteAction, PaletteState};
use crate::dialogs::{self, FindUiState, PromptAction, PromptKind, PromptState, SettingsAction};
use crate::editor_widget::{self, EditorUiState};
use crate::keymap;
use crate::sidebar::{self, SidebarAction};
use crate::statusbar::{self, StatusAction};
use crate::style;
use crate::tabs::{self, TabAction};
use crate::terminal_view::{self, TerminalUiState};
use crate::util::{color32, open_external, relative_display};

/// Transient view state that is not owned by the application core.
struct UiState {
    editors: HashMap<TabId, EditorUiState>,
    terminal: TerminalUiState,
    palette: PaletteState,
    prompt: PromptState,
    find: FindUiState,
    settings_draft: Option<Settings>,
    theme: Theme,
    editor_options: EditorOptions,
    applied_theme: String,
    applied_scale: f32,
    applied_font_size: f32,
    last_overlay: Overlay,
    last_title: String,
}

/// The Tavryne Code window.
pub struct TavryneApp {
    app: Application,
    ui: UiState,
    /// Set once the window may actually close.
    quitting: bool,
    last_tick: Instant,
}

impl TavryneApp {
    /// Build the shell around a loaded configuration.
    pub fn new(config: Config) -> Self {
        let app = Application::new(config);
        let theme = app.themes().active().clone();
        let editor_options = app.settings().editor.clone();
        let last_overlay = app.overlay();
        Self {
            app,
            ui: UiState {
                editors: HashMap::new(),
                terminal: TerminalUiState::default(),
                palette: PaletteState::default(),
                prompt: PromptState::default(),
                find: FindUiState::default(),
                settings_draft: None,
                theme,
                editor_options,
                applied_theme: String::new(),
                applied_scale: f32::NAN,
                applied_font_size: f32::NAN,
                last_overlay,
                last_title: String::new(),
            },
            quitting: false,
            last_tick: Instant::now(),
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
    /// `run_file`, when set, is opened and then handed to CodeRun. Startup
    /// errors become notifications rather than preventing the window from
    /// opening, so a single bad path never makes the editor unusable.
    pub fn open_startup(&mut self, paths: &[PathBuf], run_file: Option<PathBuf>) {
        for path in paths {
            if let Err(error) = self.app.open_path(path) {
                self.app
                    .notify_error(format!("Could not open {}: {error}", path.display()));
            }
        }
        if let Some(file) = run_file {
            if let Err(error) = self.app.open_file(&file) {
                self.app
                    .notify_error(format!("Could not open {}: {error}", file.display()));
            } else if let Err(error) = self.app.run_with_arguments(&file, Vec::new()) {
                self.app
                    .notify_error(format!("Could not run {}: {error}", file.display()));
            }
        }
        if !paths.is_empty() {
            self.app.set_focus(Focus::Editor);
        }
    }

    // Frame plumbing ------------------------------------------------------

    fn pump(&mut self, ctx: &Context) {
        let interval = if self.app.terminal_visible() {
            Duration::from_millis(16)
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
            ctx.request_repaint();
        }
        self.refresh_caches(ctx);
        self.handle_requests(ctx);
    }

    fn refresh_caches(&mut self, ctx: &Context) {
        let settings = self.app.settings();
        let scale = settings.appearance.ui_scale;
        let font_size = settings.editor.font_size;
        let theme_name = self.app.themes().active_name().to_string();
        let theme_changed = theme_name != self.ui.applied_theme;

        if theme_changed {
            self.ui.theme = self.app.themes().active().clone();
            self.ui.applied_theme = theme_name;
        }
        if self.ui.editor_options != settings.editor {
            self.ui.editor_options = settings.editor.clone();
        }
        if theme_changed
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
        let status = self.app.status();
        let name = status
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                self.app
                    .active_tab()
                    .map(|tab| tab.title())
                    .unwrap_or_else(|| "Tavryne Code".to_string())
            });
        let marker = if status.dirty { "\u{25CF} " } else { "" };
        let title = if status.path.is_some() || self.app.active_tab().is_some() {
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
            Duration::from_millis(16)
        } else if self.app.is_busy()
            || self.app.search_state().is_running()
            || !self.app.notifications().is_empty()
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

    // Input ---------------------------------------------------------------

    fn handle_input(&mut self, ctx: &Context) {
        let prompt_open = self.ui.prompt.is_open();
        let has_text_focus = ctx.wants_keyboard_input();
        let terminal_focused = self.app.focus() == Focus::Terminal;
        let editor_focused = self.app.focus() == Focus::Editor;
        let modal_open = self.app.overlay().is_modal() || prompt_open;
        let modifiers = ctx.input(|input| input.modifiers);
        let events = ctx.input(|input| input.events.clone());

        for event in events {
            match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if key == Key::Escape {
                        if prompt_open {
                            self.ui.prompt.close();
                            ctx.memory_mut(|memory| memory.stop_text_input());
                        } else if self.app.overlay() != Overlay::None
                            || !self.app.pending_chords().is_empty()
                        {
                            self.app.handle_key(KeyChord::new(KeyName::Escape));
                        } else if self.app.focus() != Focus::Editor {
                            self.app.set_focus(Focus::Editor);
                        }
                        continue;
                    }
                    if prompt_open {
                        continue;
                    }
                    if has_text_focus {
                        continue;
                    }
                    if terminal_focused {
                        self.terminal_key(key, modifiers);
                        continue;
                    }
                    if !editor_focused {
                        continue;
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
                    if modal_open || has_text_focus {
                        continue;
                    }
                    if terminal_focused {
                        self.app.terminal_write(&text);
                    } else if editor_focused {
                        self.app.insert_text(&text);
                    }
                }
                egui::Event::Copy => {
                    if modal_open || has_text_focus {
                        continue;
                    }
                    if terminal_focused {
                        if modifiers.shift {
                            self.copy_terminal_selection();
                        } else {
                            self.terminal_ctrl('C');
                        }
                    } else if editor_focused {
                        self.app.copy();
                    }
                }
                egui::Event::Cut => {
                    if modal_open || has_text_focus {
                        continue;
                    }
                    if terminal_focused {
                        if modifiers.shift {
                            self.copy_terminal_selection();
                        } else {
                            self.terminal_ctrl('X');
                        }
                    } else if editor_focused {
                        self.app.cut();
                    }
                }
                egui::Event::Paste(text) => {
                    if modal_open || has_text_focus {
                        continue;
                    }
                    if terminal_focused {
                        self.app.terminal_paste(&text);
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
                } else {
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
                self.app.handle_key(chord);
                return;
            }
        }
        if let Some(key) = keymap::terminal_key(key) {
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
        let Some(snapshot) = self.app.terminal_snapshot() else {
            return;
        };
        let Some(selection) = self.ui.terminal.selection else {
            return;
        };
        if let Some(text) = terminal_view::selection_text(&snapshot, selection) {
            if !text.is_empty() {
                self.app.push_request(AppRequest::CopyToClipboard(text));
            }
        }
    }

    // Actions -------------------------------------------------------------

    fn apply_palette_action(&mut self, action: PaletteAction) {
        match action {
            PaletteAction::Command(command) => {
                self.app.close_overlay();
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
                let others: Vec<TabId> = self
                    .app
                    .tabs()
                    .iter()
                    .map(|tab| tab.id())
                    .filter(|other| *other != id)
                    .collect();
                for other in others {
                    self.app.close_tab(other);
                }
            }
            TabAction::OpenInOtherPane(id) => self.open_in_other_pane(id),
            TabAction::NewFile => {
                self.app.new_file();
            }
            TabAction::CloseSplit => self.app.close_split(),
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
            SidebarAction::CopyPath(path) => {
                set_clipboard(path.display().to_string());
            }
            SidebarAction::ShowExplorer => self.app.set_sidebar(tavryne_app::SidebarView::Explorer),
            SidebarAction::ShowSearch => self.app.set_sidebar(tavryne_app::SidebarView::Search),
            SidebarAction::ShowGit => self.app.set_sidebar(tavryne_app::SidebarView::Git),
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
            StatusAction::ToggleTerminal => self.app.toggle_terminal(),
            StatusAction::CycleTheme => self.app.next_theme(),
            StatusAction::RefreshCodeRun => self.app.discover_coderun(),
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

    fn menu_bar(&mut self, ctx: &Context) {
        let fill = color32(self.ui.theme.colors.menu_background);
        let muted = color32(self.ui.theme.colors.muted);
        let accent = color32(self.ui.theme.colors.accent);
        egui::TopBottomPanel::top("menu-bar")
            .frame(
                Frame::new()
                    .fill(fill)
                    .inner_margin(egui::Margin::symmetric(6, 2)),
            )
            .show(ctx, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    let app = &mut self.app;
                    ui.menu_button("File", |ui| file_menu(ui, &mut *app));
                    ui.menu_button("Edit", |ui| edit_menu(ui, &mut *app));
                    ui.menu_button("Selection", |ui| selection_menu(ui, &mut *app));
                    ui.menu_button("View", |ui| view_menu(ui, &mut *app));
                    ui.menu_button("Run", |ui| run_menu(ui, &mut *app));
                    ui.menu_button("Terminal", |ui| terminal_menu(ui, &mut *app));
                    ui.menu_button("Help", |ui| help_menu(ui, &mut *app));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let status = app.status();
                        ui.label(RichText::new(status.theme).size(10.5).color(muted));
                        let pending = app.pending_chords();
                        if !pending.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "{} \u{2026}",
                                    keymap::format_sequence(pending)
                                ))
                                .size(10.5)
                                .color(accent),
                            );
                        }
                    });
                });
            });
    }

    fn tab_strip(&mut self, ctx: &Context) {
        let theme = &self.ui.theme;
        let mut action = None;
        egui::TopBottomPanel::top("tab-strip")
            .frame(
                Frame::new()
                    .fill(color32(theme.colors.background))
                    .inner_margin(egui::Margin::symmetric(6, 3)),
            )
            .show(ctx, |ui| {
                action = tabs::show(ui, &self.app, theme);
            });
        if let Some(action) = action {
            self.apply_tab_action(action);
        }
    }

    fn find_bar(&mut self, ctx: &Context) {
        if !matches!(self.app.overlay(), Overlay::Find | Overlay::Replace) {
            return;
        }
        let theme = &self.ui.theme;
        let state = &mut self.ui.find;
        egui::TopBottomPanel::top("find-bar")
            .frame(
                Frame::new()
                    .fill(color32(theme.colors.panel))
                    .inner_margin(egui::Margin::symmetric(8, 4)),
            )
            .show(ctx, |ui| {
                dialogs::find_bar(ui, &mut self.app, theme, state);
            });
    }

    fn sidebar_panel(&mut self, ctx: &Context) {
        if !self.app.sidebar_visible() {
            return;
        }
        let theme = &self.ui.theme;
        let mut action = None;
        egui::SidePanel::left("sidebar")
            .resizable(true)
            .default_width(248.0)
            .width_range(160.0..=560.0)
            .frame(
                Frame::new()
                    .fill(color32(theme.colors.sidebar))
                    .inner_margin(egui::Margin::symmetric(6, 4)),
            )
            .show(ctx, |ui| {
                action = sidebar::show(ui, &mut self.app, theme);
            });
        if let Some(action) = action {
            self.apply_sidebar_action(action);
        }
    }

    fn status_bar(&mut self, ctx: &Context) {
        if !self.app.settings().appearance.show_status_bar {
            return;
        }
        let theme = &self.ui.theme;
        let mut action = None;
        egui::TopBottomPanel::bottom("status-bar")
            .exact_height(24.0)
            .frame(
                Frame::new()
                    .fill(color32(theme.colors.panel))
                    .inner_margin(egui::Margin::symmetric(8, 2)),
            )
            .show(ctx, |ui| {
                action = statusbar::show(ui, &self.app, theme);
            });
        if let Some(action) = action {
            self.apply_status_action(action);
        }
    }

    fn terminal_panel(&mut self, ctx: &Context) {
        if !self.app.terminal_visible() {
            return;
        }
        let focused = self.app.focus() == Focus::Terminal;
        let font_size = self.app.settings().terminal.font_size;
        let theme = &self.ui.theme;
        let state = &mut self.ui.terminal;
        let mut response = None;
        egui::TopBottomPanel::bottom("terminal-panel")
            .resizable(true)
            .default_height(240.0)
            .height_range(80.0..=900.0)
            .frame(
                Frame::new()
                    .fill(color32(theme.colors.terminal_background))
                    .inner_margin(egui::Margin::symmetric(4, 4)),
            )
            .show(ctx, |ui| {
                response = Some(terminal_view::show(
                    ui,
                    &mut self.app,
                    theme,
                    font_size,
                    state,
                    focused,
                    true,
                ));
            });
        if response.is_some_and(|response| response.focus_requested) {
            self.app.set_focus(Focus::Terminal);
        }
    }

    fn central_panel(&mut self, ctx: &Context) {
        let fill = color32(self.ui.theme.colors.editor);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(fill))
            .show(ctx, |ui| {
                if self.app.is_split() {
                    let height = ui.available_height();
                    let total = ui.available_width();
                    let gap = 1.0;
                    let width = ((total - gap) * 0.5).max(80.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.allocate_ui_with_layout(
                            egui::vec2(width, height),
                            Layout::top_down(Align::Min),
                            |ui| self.show_pane(ui, Pane::Primary),
                        );
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(gap, height), Sense::hover());
                        ui.painter()
                            .rect_filled(rect, 0.0, color32(self.ui.theme.colors.border));
                        let remaining = ui.available_width();
                        ui.allocate_ui_with_layout(
                            egui::vec2(remaining, height),
                            Layout::top_down(Align::Min),
                            |ui| self.show_pane(ui, Pane::Secondary),
                        );
                    });
                } else {
                    self.show_pane(ui, Pane::Primary);
                }
            });
    }

    fn show_pane(&mut self, ui: &mut Ui, pane: Pane) {
        let id = match pane {
            Pane::Primary => self.app.primary_tab_id(),
            Pane::Secondary => self.app.secondary_tab_id(),
        };
        let Some(id) = id else {
            self.empty_pane(ui, pane);
            return;
        };
        crate::breadcrumbs::show(ui, &mut self.app, &self.ui.theme, pane);
        let focused = self.app.focused_pane() == pane && self.app.focus() == Focus::Editor;
        let theme = &self.ui.theme;
        let options = &self.ui.editor_options;
        let state = self.ui.editors.entry(id).or_default();
        let response = match self.app.tab_mut(id) {
            Some(tab) => editor_widget::show(ui, tab, theme, options, state, focused, true),
            None => return,
        };
        if response.clicked {
            self.app.set_focused_pane(pane);
            self.app.set_focus(Focus::Editor);
        }
        if let Some(offset) = response.add_cursor {
            self.app.add_cursor_at(offset);
        }
    }

    fn empty_pane(&mut self, ui: &mut Ui, pane: Pane) {
        let theme = &self.ui.theme;
        let mut command = None;
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.32).max(24.0));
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
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if ui.button("New File").clicked() {
                    command = Some(Command::NewFile);
                }
                if ui.button("Open File\u{2026}").clicked() {
                    command = Some(Command::OpenFile);
                }
                if ui.button("Open Folder\u{2026}").clicked() {
                    command = Some(Command::OpenFolder);
                }
                if ui.button("Command Palette").clicked() {
                    command = Some(Command::CommandPalette);
                }
            });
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
        if let Some(command) = command {
            self.app.execute(command);
        }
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
                    self.apply_palette_action(action);
                }
            }
            Overlay::QuickOpen => {
                if let Some(action) = command_palette::quick_open(
                    ctx,
                    &mut self.app,
                    &mut self.ui.palette,
                    &self.ui.theme,
                ) {
                    self.apply_palette_action(action);
                }
            }
            Overlay::GoToLine => {
                if let Some(action) = command_palette::go_to_line(
                    ctx,
                    &mut self.app,
                    &mut self.ui.palette,
                    &self.ui.theme,
                ) {
                    self.apply_palette_action(action);
                }
            }
            Overlay::Settings => {
                let theme_names = self.app.themes().names();
                if self.ui.settings_draft.is_none() {
                    self.ui.settings_draft = Some(self.app.settings().clone());
                }
                let theme = &self.ui.theme;
                let code_run = self.app.coderun_state().clone();
                let draft = self.ui.settings_draft.as_mut().expect("draft was set");
                if let Some(action) =
                    dialogs::settings_modal(ctx, draft, &theme_names, theme, &code_run)
                {
                    match action {
                        SettingsAction::Apply => {
                            if let Some(settings) = self.ui.settings_draft.clone() {
                                self.app.apply_settings(settings);
                            }
                            self.app.close_overlay();
                        }
                        SettingsAction::Close => {
                            self.ui.settings_draft = None;
                            self.app.close_overlay();
                        }
                        SettingsAction::InstallCodeRun => self.app.install_coderun(),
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
            Overlay::None | Overlay::Find | Overlay::Replace | Overlay::FindInFiles => {}
        }

        if self.ui.prompt.is_open() {
            if let Some(action) = dialogs::prompt_modal(ctx, &mut self.ui.prompt, &self.ui.theme) {
                self.apply_prompt_action(ctx, action);
            }
        }

        dialogs::notifications(ctx, &mut self.app, &self.ui.theme);
    }
}

impl eframe::App for TavryneApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.pump(ctx);
        self.handle_close_request(ctx);
        self.handle_input(ctx);
        self.sync_overlay(ctx);

        self.menu_bar(ctx);
        self.tab_strip(ctx);
        self.find_bar(ctx);
        self.status_bar(ctx);
        self.terminal_panel(ctx);
        self.sidebar_panel(ctx);
        self.central_panel(ctx);

        // A panel action may have opened an overlay after the first sync.
        self.sync_overlay(ctx);
        self.overlays(ctx);
        self.update_title(ctx);
        self.schedule_repaint(ctx);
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

// Menus -------------------------------------------------------------------

fn menu_item(ui: &mut Ui, app: &mut Application, label: &str, command: Command) {
    let shortcut = app.keybinding_display(command);
    let mut button = egui::Button::new(label);
    if let Some(shortcut) = shortcut {
        button = button.shortcut_text(shortcut);
    }
    if ui.add(button).clicked() {
        app.execute(command);
        ui.close();
    }
}

fn file_menu(ui: &mut Ui, app: &mut Application) {
    menu_item(ui, app, "New File", Command::NewFile);
    menu_item(ui, app, "Open File\u{2026}", Command::OpenFile);
    menu_item(ui, app, "Open Folder\u{2026}", Command::OpenFolder);
    ui.separator();
    menu_item(ui, app, "Save", Command::Save);
    menu_item(ui, app, "Save As\u{2026}", Command::SaveAs);
    menu_item(ui, app, "Save All", Command::SaveAll);
    ui.separator();
    menu_item(ui, app, "Close Tab", Command::CloseTab);
    menu_item(ui, app, "Reopen Closed Tab", Command::ReopenClosedTab);
    ui.separator();
    menu_item(ui, app, "Settings\u{2026}", Command::OpenSettings);
    if ui.button("Edit settings.toml").clicked() {
        if let Err(error) = app.open_settings_file() {
            app.notify_error(error.to_string());
        }
        ui.close();
    }
    menu_item(ui, app, "Edit Keybindings", Command::OpenKeybindings);
    ui.separator();
    menu_item(ui, app, "Exit", Command::Exit);
}

fn edit_menu(ui: &mut Ui, app: &mut Application) {
    menu_item(ui, app, "Undo", Command::Undo);
    menu_item(ui, app, "Redo", Command::Redo);
    ui.separator();
    menu_item(ui, app, "Cut", Command::Cut);
    menu_item(ui, app, "Copy", Command::Copy);
    menu_item(ui, app, "Paste", Command::Paste);
    ui.separator();
    menu_item(ui, app, "Find", Command::Find);
    menu_item(ui, app, "Replace", Command::Replace);
    menu_item(ui, app, "Find in Files", Command::FindInFiles);
    menu_item(ui, app, "Go to Line\u{2026}", Command::GoToLine);
    ui.separator();
    menu_item(ui, app, "Toggle Comment", Command::ToggleComment);
    menu_item(ui, app, "Duplicate Line", Command::DuplicateLine);
    menu_item(ui, app, "Delete Line", Command::DeleteLine);
    menu_item(ui, app, "Move Line Up", Command::MoveLineUp);
    menu_item(ui, app, "Move Line Down", Command::MoveLineDown);
    menu_item(ui, app, "Indent", Command::Indent);
    menu_item(ui, app, "Outdent", Command::Outdent);
    ui.separator();
    menu_item(ui, app, "Format Document", Command::FormatDocument);
    menu_item(ui, app, "Format Selection", Command::FormatSelection);
    menu_item(ui, app, "Preview Formatting…", Command::PreviewFormat);
}

fn selection_menu(ui: &mut Ui, app: &mut Application) {
    menu_item(ui, app, "Select All", Command::SelectAll);
    menu_item(ui, app, "Select Line", Command::SelectLine);
    menu_item(ui, app, "Select Word", Command::SelectWord);
    ui.separator();
    menu_item(ui, app, "Add Cursor Above", Command::AddCursorAbove);
    menu_item(ui, app, "Add Cursor Below", Command::AddCursorBelow);
}

fn view_menu(ui: &mut Ui, app: &mut Application) {
    menu_item(ui, app, "Command Palette\u{2026}", Command::CommandPalette);
    menu_item(ui, app, "Quick Open\u{2026}", Command::QuickOpen);
    ui.separator();
    menu_item(ui, app, "Toggle Sidebar", Command::ToggleSidebar);
    menu_item(ui, app, "Toggle Terminal", Command::ToggleTerminal);
    menu_item(ui, app, "Split Editor", Command::SplitEditor);
    menu_item(ui, app, "Toggle Word Wrap", Command::ToggleWordWrap);
    menu_item(ui, app, "Toggle Line Numbers", Command::ToggleLineNumbers);
    ui.separator();
    menu_item(ui, app, "Zoom In", Command::ZoomIn);
    menu_item(ui, app, "Zoom Out", Command::ZoomOut);
    menu_item(ui, app, "Reset Zoom", Command::ZoomReset);
    ui.separator();
    menu_item(ui, app, "Next Theme", Command::NextTheme);
    menu_item(ui, app, "Previous Theme", Command::PreviousTheme);
    ui.separator();
    menu_item(ui, app, "Keyboard Shortcuts", Command::KeyboardShortcuts);
}

fn run_menu(ui: &mut Ui, app: &mut Application) {
    menu_item(ui, app, "Run File", Command::RunFile);
    menu_item(ui, app, "Run with Arguments\u{2026}", Command::RunWithArgs);
    menu_item(ui, app, "Stop", Command::StopRun);
    ui.separator();
    let installing = app.coderun_state().installing;
    if ui
        .add_enabled(
            !installing,
            egui::Button::new(if installing {
                "Installing CodeRun\u{2026}"
            } else {
                "Install or Update CodeRun\u{2026}"
            }),
        )
        .clicked()
    {
        app.install_coderun();
        ui.close();
    }
    ui.separator();
    let status = match app.run_plan() {
        Some(plan) => plan.command_line(),
        None => "No run yet".to_string(),
    };
    ui.label(RichText::new(status).size(10.5).weak());
    if let Some(error) = &app.coderun_state().last_error {
        ui.label(RichText::new(error).size(10.5).weak());
    }
}

fn terminal_menu(ui: &mut Ui, app: &mut Application) {
    menu_item(ui, app, "New Terminal", Command::NewTerminal);
    menu_item(ui, app, "Kill Terminal", Command::KillTerminal);
    menu_item(ui, app, "Clear Terminal", Command::ClearTerminal);
    ui.separator();
    menu_item(ui, app, "Next Terminal", Command::NextTerminal);
    menu_item(ui, app, "Previous Terminal", Command::PreviousTerminal);
}

fn help_menu(ui: &mut Ui, app: &mut Application) {
    menu_item(ui, app, "Documentation", Command::Documentation);
    menu_item(ui, app, "Keyboard Shortcuts", Command::KeyboardShortcuts);
    ui.separator();
    menu_item(ui, app, "About Tavryne Code", Command::About);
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
