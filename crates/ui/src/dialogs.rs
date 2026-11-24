//! Find bar, prompts, settings, shortcut help, about and notifications.
//!
//! Dialogs are projections of application state. Confirmed actions are
//! returned to the shell, which calls the application core; the dialogs never
//! touch files or configuration on their own.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use egui::{
    Align, Align2, Area, Button, Color32, ComboBox, Context, CornerRadius, DragValue, Frame, Id,
    Key, Layout, Margin, Modal, Order, Pos2, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui,
    Vec2,
};
use tavryne_agent::settings::{Access, AgentSettings};
use tavryne_app::{
    AppRequest, Application, CURRENT_VERSION, CodeRunState, CopilotSnapshot, CopilotStatus,
    DOCUMENTATION_URL, FormatPreview, NotificationLevel, Overlay, TabId, UpdateState, UpdateStatus,
};
use tavryne_commands::{Category, Keymap};
use tavryne_config::{BackgroundVisibility, LineEndingSetting, Settings};
use tavryne_theme::Theme;

use crate::design;
use crate::icons;
use crate::util::{
    color32, color32_alpha, open_external, split_arguments, truncate_end, truncate_middle,
};

/// Focus bookkeeping for the non-modal find bar.
#[derive(Debug, Default, Clone)]
pub struct FindUiState {
    focus_requested: bool,
}

impl FindUiState {
    /// Ask the query field to take focus on the next frame.
    pub fn request_focus(&mut self) {
        self.focus_requested = false;
    }
}

// Find bar ---------------------------------------------------------------

/// Draw the in-document find or replace bar.
///
/// The bar edits the shared search state, so find options and the workspace
/// search panel stay in sync. The editor remains fully interactive.
pub fn find_bar(ui: &mut Ui, app: &mut Application, theme: &Theme, state: &mut FindUiState) {
    let replace = app.overlay() == Overlay::Replace;
    let search = app.search_state();
    let mut query = search.query.clone();
    let mut replacement = search.replacement.clone();
    let mut case_sensitive = search.case_sensitive;
    let mut whole_word = search.whole_word;
    let mut regex = search.regex;

    let (match_count, current, error) = app
        .active_tab_mut()
        .map(|tab| {
            let editor = tab.editor_mut();
            let count = editor.find_matches().len();
            (
                count,
                editor.find_state().current_index(),
                editor.find_state().error().map(str::to_string),
            )
        })
        .unwrap_or((0, None, None));

    let mut query_changed = false;
    let mut options_changed = false;
    let mut next = false;
    let mut previous = false;
    let mut replace_one = false;
    let mut replace_all = false;
    let mut close = false;

    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let accent = color32(theme.colors.accent);

    // The reference keeps every chrome label on the 9.5px monospace grid.
    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
    ui.spacing_mut().button_padding = egui::vec2(4.0, 1.0);
    ui.spacing_mut().interact_size.y = 18.0;

    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(egui::vec2(11.0, 11.0), egui::Sense::hover());
        icons::search(ui.painter(), icon_rect, muted);

        let response = ui.add(
            TextEdit::singleline(&mut query)
                .hint_text("Find")
                .desired_width(190.0)
                .font(design::ui(design::FIND_FONT))
                .frame(false)
                .margin(egui::Margin::symmetric(2, 1)),
        );
        if response.changed() {
            query_changed = true;
        }
        if !state.focus_requested {
            response.request_focus();
            state.focus_requested = true;
        }
        if response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
            if ui.input(|input| input.modifiers.shift) {
                previous = true;
            } else {
                next = true;
            }
        }

        let counter = if error.is_some() {
            "Invalid pattern".to_string()
        } else if match_count == 0 {
            "No results".to_string()
        } else {
            format!(
                "{} of {}",
                current.map(|index| index + 1).unwrap_or(1),
                match_count
            )
        };
        ui.add_sized(
            egui::vec2(58.0, 16.0),
            egui::Label::new(
                RichText::new(counter)
                    .size(design::FIND_FONT)
                    .monospace()
                    .color(if error.is_some() {
                        color32(theme.colors.error)
                    } else {
                        muted
                    }),
            )
            .selectable(false)
            .halign(egui::Align::RIGHT),
        );

        let toggle = |ui: &mut Ui, value: &mut bool, label: &str, hint: &str| {
            ui.toggle_value(
                value,
                RichText::new(label)
                    .size(design::FIND_FONT)
                    .monospace()
                    .color(if *value { accent } else { muted }),
            )
            .on_hover_text(hint)
            .changed()
        };
        if toggle(ui, &mut case_sensitive, "Aa", "Match case") {
            options_changed = true;
        }
        if toggle(ui, &mut whole_word, "ab", "Whole word") {
            options_changed = true;
        }
        if toggle(ui, &mut regex, ".*", "Regular expression") {
            options_changed = true;
        }

        let arrow = |ui: &mut Ui, glyph: &str, hint: &str| -> bool {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(16.0, 18.0), egui::Sense::click());
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                glyph,
                design::ui(10.5),
                if response.hovered() {
                    foreground
                } else {
                    muted
                },
            );
            response.on_hover_text(hint).clicked()
        };
        if arrow(ui, "\u{2191}", "Previous match (Shift+Enter)") {
            previous = true;
        }
        if arrow(ui, "\u{2193}", "Next match (Enter)") {
            next = true;
        }
        if arrow(ui, "\u{00D7}", "Close find") {
            close = true;
        }
    });

    if replace {
        ui.horizontal(|ui| {
            let (icon_rect, _) =
                ui.allocate_exact_size(egui::vec2(11.0, 11.0), egui::Sense::hover());
            ui.painter().text(
                icon_rect.center(),
                Align2::CENTER_CENTER,
                "\u{21B3}",
                design::ui(9.5),
                muted,
            );
            ui.add(
                TextEdit::singleline(&mut replacement)
                    .hint_text("Replace with")
                    .desired_width(190.0)
                    .font(design::ui(design::FIND_FONT))
                    .frame(false)
                    .margin(egui::Margin::symmetric(2, 1)),
            );
            let enabled = match_count > 0;
            let text = |label: &str| {
                RichText::new(label)
                    .size(design::FIND_FONT)
                    .monospace()
                    .color(if enabled { foreground } else { muted })
            };
            if ui
                .add_enabled(enabled, Button::new(text("Replace")).frame(false).small())
                .on_hover_text("Replace the current match")
                .clicked()
            {
                replace_one = true;
            }
            if ui
                .add_enabled(
                    enabled,
                    Button::new(text("Replace All")).frame(false).small(),
                )
                .on_hover_text("Replace every match in this document")
                .clicked()
            {
                replace_all = true;
            }
        });
    }

    if let Some(message) = &error {
        ui.label(
            RichText::new(message)
                .size(9.0)
                .monospace()
                .color(color32(theme.colors.error)),
        );
    }

    if query_changed || options_changed {
        let search = app.search_state_mut();
        search.query = query.clone();
        search.replacement = replacement.clone();
        search.case_sensitive = case_sensitive;
        search.whole_word = whole_word;
        search.regex = regex;
        app.sync_find_options();
        app.set_find_query(&query);
    }
    if next {
        app.find_next();
    }
    if previous {
        app.find_previous();
    }
    if replace_one && app.replace_current(&replacement) {
        app.notify_info("Replaced match");
    }
    if replace_all {
        let count = app.replace_all(&replacement);
        if count > 0 {
            app.notify_info(format!("Replaced {count} matches"));
        }
    }
    if close {
        app.close_overlay();
    }
}

// Prompts ----------------------------------------------------------------

/// What a prompt is asking for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptKind {
    NewFile {
        parent: PathBuf,
    },
    NewFolder {
        parent: PathBuf,
    },
    Rename {
        path: PathBuf,
    },
    Delete {
        path: PathBuf,
    },
    ReplaceAll {
        replacement: String,
        files: Vec<(String, usize)>,
    },
    RunWithArgs {
        source: PathBuf,
    },
    CloneRepository {
        /// Prefills the URL field when retrying a failed clone.
        url: String,
    },
    DiscardGit {
        paths: Vec<PathBuf>,
    },
    RemoveGit {
        root: PathBuf,
    },
    DeleteBranch {
        name: String,
    },
    ConfirmClose {
        tab: TabId,
        title: String,
    },
    ConfirmExit,
}

/// State of the current prompt.
#[derive(Debug, Default, Clone)]
pub struct PromptState {
    pub kind: Option<PromptKind>,
    pub text: String,
    pub error: Option<String>,
    focus_requested: bool,
}

impl PromptState {
    pub fn open(&mut self, kind: PromptKind) {
        self.text = match &kind {
            PromptKind::Rename { path } => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            PromptKind::CloneRepository { url } => url.clone(),
            _ => String::new(),
        };
        self.error = None;
        self.focus_requested = false;
        self.kind = Some(kind);
    }

    pub fn close(&mut self) {
        self.kind = None;
        self.text.clear();
        self.error = None;
        self.focus_requested = false;
    }

    pub fn is_open(&self) -> bool {
        self.kind.is_some()
    }
}

/// A confirmed prompt action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptAction {
    NewFile {
        parent: PathBuf,
        name: String,
    },
    NewFolder {
        parent: PathBuf,
        name: String,
    },
    Rename {
        from: PathBuf,
        to: PathBuf,
    },
    Delete {
        path: PathBuf,
    },
    ReplaceAll {
        replacement: String,
    },
    RunWithArgs {
        source: PathBuf,
        arguments: Vec<String>,
    },
    CloneRepository {
        url: String,
    },
    DiscardGit {
        paths: Vec<PathBuf>,
    },
    RemoveGit,
    DeleteBranch {
        name: String,
    },
    SaveClose(TabId),
    DiscardClose(TabId),
    SaveAllAndExit,
    DiscardAndExit,
    Cancel,
}

/// Draw the active prompt.
pub fn prompt_modal(ctx: &Context, state: &mut PromptState, theme: &Theme) -> Option<PromptAction> {
    let kind = state.kind.clone()?;
    let mut action = None;
    let needs_text = matches!(
        kind,
        PromptKind::NewFile { .. }
            | PromptKind::NewFolder { .. }
            | PromptKind::Rename { .. }
            | PromptKind::RunWithArgs { .. }
            | PromptKind::CloneRepository { .. }
    );
    let destructive = matches!(
        kind,
        PromptKind::Delete { .. }
            | PromptKind::ConfirmExit
            | PromptKind::ConfirmClose { .. }
            | PromptKind::DiscardGit { .. }
            | PromptKind::RemoveGit { .. }
            | PromptKind::DeleteBranch { .. }
    );

    let modal = Modal::new(Id::new("prompt")).show(ctx, |ui| {
        ui.set_width(460.0);
        ui.label(
            RichText::new(prompt_title(&kind))
                .strong()
                .size(13.5)
                .color(color32(theme.colors.foreground)),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(prompt_description(&kind))
                .size(11.5)
                .color(color32(theme.colors.muted)),
        );

        if let PromptKind::ReplaceAll { files, .. } = &kind {
            if !files.is_empty() {
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("replace-preview")
                    .max_height(150.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (path, count) in files.iter().take(200) {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(path)
                                        .monospace()
                                        .size(10.5)
                                        .color(color32(theme.colors.foreground)),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(count.to_string())
                                            .size(10.0)
                                            .color(color32(theme.colors.muted)),
                                    );
                                });
                            });
                        }
                        if files.len() > 200 {
                            ui.label(
                                RichText::new(format!(
                                    "\u{2026} and {} more files",
                                    files.len() - 200
                                ))
                                .size(10.0)
                                .color(color32(theme.colors.muted)),
                            );
                        }
                    });
            }
        }

        if needs_text {
            ui.add_space(6.0);
            let hint = match &kind {
                PromptKind::RunWithArgs { .. } => "Arguments, space separated",
                PromptKind::Rename { .. } => "New name",
                PromptKind::CloneRepository { .. } => {
                    "https://github.com/user/repo.git or git@host:user/repo.git"
                }
                _ => "Name",
            };
            let response = ui.add(
                TextEdit::singleline(&mut state.text)
                    .hint_text(hint)
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Monospace),
            );
            if !state.focus_requested {
                response.request_focus();
                state.focus_requested = true;
            }
        }

        if let Some(error) = &state.error {
            ui.add_space(4.0);
            ui.label(
                RichText::new(error)
                    .size(11.0)
                    .color(color32(theme.colors.error)),
            );
        }

        ui.add_space(8.0);
        ui.separator();
        let mut submit = ui.input(|input| input.key_pressed(Key::Enter));
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let confirm_label = match &kind {
                    PromptKind::NewFile { .. } => "Create File",
                    PromptKind::NewFolder { .. } => "Create Folder",
                    PromptKind::Rename { .. } => "Rename",
                    PromptKind::Delete { .. } => "Delete",
                    PromptKind::ReplaceAll { .. } => "Replace All",
                    PromptKind::RunWithArgs { .. } => "Run",
                    PromptKind::CloneRepository { .. } => "Clone\u{2026}",
                    PromptKind::DiscardGit { .. } => "Discard",
                    PromptKind::RemoveGit { .. } => "Remove Git",
                    PromptKind::DeleteBranch { .. } => "Delete Branch",
                    PromptKind::ConfirmClose { .. } => "Save",
                    PromptKind::ConfirmExit => "Save All and Exit",
                };
                let mut confirm = Button::new(RichText::new(confirm_label).size(12.0));
                if destructive {
                    confirm = confirm.fill(color32_alpha(theme.colors.error, 60));
                }
                if ui.add(confirm).clicked() {
                    submit = true;
                }

                let discard = match &kind {
                    PromptKind::ConfirmClose { tab, .. } => {
                        Some(("Discard", PromptAction::DiscardClose(*tab)))
                    }
                    PromptKind::ConfirmExit => {
                        Some(("Discard and Exit", PromptAction::DiscardAndExit))
                    }
                    _ => None,
                };
                if let Some((label, discard_action)) = discard {
                    if ui.button(label).clicked() {
                        action = Some(discard_action);
                    }
                }

                if ui.button("Cancel").clicked() {
                    action = Some(PromptAction::Cancel);
                }
            });
        });

        if submit && action.is_none() {
            match build_prompt_action(&kind, &state.text) {
                Ok(next) => action = Some(next),
                Err(message) => state.error = Some(message),
            }
        }
    });

    if modal.backdrop_response.clicked() {
        action = Some(PromptAction::Cancel);
    }
    action
}

fn build_prompt_action(kind: &PromptKind, text: &str) -> Result<PromptAction, String> {
    let name = text.trim().to_string();
    match kind {
        PromptKind::NewFile { parent } => {
            validate_name(&name)?;
            Ok(PromptAction::NewFile {
                parent: parent.clone(),
                name,
            })
        }
        PromptKind::NewFolder { parent } => {
            validate_name(&name)?;
            Ok(PromptAction::NewFolder {
                parent: parent.clone(),
                name,
            })
        }
        PromptKind::Rename { path } => {
            validate_name(&name)?;
            let target = path.with_file_name(&name);
            Ok(PromptAction::Rename {
                from: path.clone(),
                to: target,
            })
        }
        PromptKind::Delete { path } => Ok(PromptAction::Delete { path: path.clone() }),
        PromptKind::ReplaceAll { replacement, .. } => Ok(PromptAction::ReplaceAll {
            replacement: replacement.clone(),
        }),
        PromptKind::RunWithArgs { source } => Ok(PromptAction::RunWithArgs {
            source: source.clone(),
            arguments: split_arguments(text),
        }),
        PromptKind::CloneRepository { .. } => {
            if name.is_empty() {
                return Err("Enter a repository URL".to_string());
            }
            if name.starts_with('-') {
                return Err("A repository URL cannot start with '-'".to_string());
            }
            Ok(PromptAction::CloneRepository { url: name })
        }
        PromptKind::DiscardGit { paths } => Ok(PromptAction::DiscardGit {
            paths: paths.clone(),
        }),
        PromptKind::RemoveGit { .. } => Ok(PromptAction::RemoveGit),
        PromptKind::DeleteBranch { name } => Ok(PromptAction::DeleteBranch { name: name.clone() }),
        PromptKind::ConfirmClose { tab, .. } => Ok(PromptAction::SaveClose(*tab)),
        PromptKind::ConfirmExit => Ok(PromptAction::SaveAllAndExit),
    }
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Enter a name".to_string());
    }
    if name == "." || name == ".." {
        return Err("That name is reserved".to_string());
    }
    if Path::new(name).has_root() {
        return Err("Use a path inside the workspace".to_string());
    }
    Ok(())
}

fn prompt_title(kind: &PromptKind) -> &'static str {
    match kind {
        PromptKind::NewFile { .. } => "New File",
        PromptKind::NewFolder { .. } => "New Folder",
        PromptKind::Rename { .. } => "Rename",
        PromptKind::Delete { .. } => "Delete",
        PromptKind::ReplaceAll { .. } => "Replace All",
        PromptKind::RunWithArgs { .. } => "Run with Arguments",
        PromptKind::CloneRepository { .. } => "Clone Git Repository",
        PromptKind::DiscardGit { .. } => "Discard Changes",
        PromptKind::RemoveGit { .. } => "Remove Git",
        PromptKind::DeleteBranch { .. } => "Delete Branch",
        PromptKind::ConfirmClose { .. } | PromptKind::ConfirmExit => "Unsaved Changes",
    }
}

fn prompt_description(kind: &PromptKind) -> String {
    match kind {
        PromptKind::NewFile { parent } => {
            format!("Create a file in {}", parent.display())
        }
        PromptKind::NewFolder { parent } => {
            format!("Create a folder in {}", parent.display())
        }
        PromptKind::Rename { path } => format!("Rename {}", path.display()),
        PromptKind::Delete { path } => {
            format!("Delete {}? This cannot be undone.", path.display())
        }
        PromptKind::ReplaceAll { replacement, files } => {
            let matches: usize = files.iter().map(|(_, count)| count).sum();
            let match_noun = if matches == 1 { "match" } else { "matches" };
            let noun = if files.len() == 1 { "file" } else { "files" };
            format!(
                "Replace {matches} {match_noun} in {} {noun} with \"{replacement}\"?",
                files.len()
            )
        }
        PromptKind::RunWithArgs { source } => {
            format!("Arguments passed to CodeRun for {}", source.display())
        }
        PromptKind::CloneRepository { .. } => {
            "Enter the repository URL. You will choose a destination folder next.".to_string()
        }
        PromptKind::DiscardGit { paths } => {
            let noun = if paths.len() == 1 { "file" } else { "files" };
            format!(
                "Discard all changes in {} {noun}? This cannot be undone.",
                paths.len()
            )
        }
        PromptKind::DeleteBranch { name } => {
            format!("Delete the local branch {name}? This cannot be undone.")
        }
        PromptKind::RemoveGit { root } => {
            format!(
                "Delete the .git folder in {}? Commits, branches and settings are lost; your working files stay as they are.",
                root.display()
            )
        }
        PromptKind::ConfirmClose { title, .. } => {
            format!("Save changes to {title} before closing?")
        }
        PromptKind::ConfirmExit => {
            "There are unsaved changes. Save them before exiting?".to_string()
        }
    }
}

// Settings ---------------------------------------------------------------

/// A settings-dialog decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsAction {
    Apply,
    InstallCodeRun,
    CheckForUpdates,
    InstallUpdate,
    CopilotSignIn,
    CopilotSignOut,
    CopilotInstall,
    CopilotRetry,
    ChooseBackgroundImage,
    RemoveBackgroundImage,
    SetAgentAccess(Access),
    SetAgentIdle(u32),
    SetAgentDocked(bool),
    SetAgentFollow(bool),
    ManageGitHub,
    GitHubSignOut,
    OpenInstruction(PathBuf),
    CreateInstruction(PathBuf),
    ShowWhatsNew,
    SetShellIntegration(bool),
}

/// Read-only state the Settings pages render beside the draft configuration.
pub struct SettingsContext<'a> {
    pub themes: &'a [Theme],
    pub current: &'a Settings,
    pub keymap: &'a Keymap,
    pub agent: &'a AgentSettings,
    pub agent_docked: bool,
    pub github_login: Option<&'a str>,
    /// `token` or `gh` for the signed-in GitHub account.
    pub github_source: Option<&'a str>,
    pub workspace: Option<&'a Path>,
    pub code_run: &'a CodeRunState,
    pub update: &'a UpdateState,
    pub copilot: &'a CopilotSnapshot,
    pub shell_registered: bool,
    pub background_image_failed: bool,
    pub settings_path: &'a Path,
}

/// Settings pages, in reference order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) enum SettingsPage {
    #[default]
    Appearance,
    Editor,
    Wsl,
    Windows,
    Agents,
    Instructions,
    Shortcuts,
    Updates,
    About,
}

impl SettingsPage {
    const ALL: [SettingsPage; 9] = [
        SettingsPage::Appearance,
        SettingsPage::Editor,
        SettingsPage::Wsl,
        SettingsPage::Windows,
        SettingsPage::Agents,
        SettingsPage::Instructions,
        SettingsPage::Shortcuts,
        SettingsPage::Updates,
        SettingsPage::About,
    ];

    fn label(self) -> &'static str {
        match self {
            SettingsPage::Appearance => "Appearance",
            SettingsPage::Editor => "Editor",
            SettingsPage::Wsl => "WSL",
            SettingsPage::Windows => {
                if cfg!(windows) {
                    "Windows"
                } else {
                    "Desktop integration"
                }
            }
            SettingsPage::Agents => "AI agents and GitHub",
            SettingsPage::Instructions => "Agent instructions",
            SettingsPage::Shortcuts => "Keyboard shortcuts",
            SettingsPage::Updates => "Updates",
            SettingsPage::About => "About Tavryne Code",
        }
    }

    /// Short label for the navigation column.
    fn nav_label(self) -> &'static str {
        match self {
            SettingsPage::Agents => "AI agents",
            SettingsPage::About => "About",
            other => other.label(),
        }
    }

    fn description(self) -> &'static str {
        match self {
            SettingsPage::Appearance => {
                "Themes, language, interface size, background pictures and motion."
            }
            SettingsPage::Editor => "How text is drawn, indented, folded, saved and completed.",
            SettingsPage::Wsl => {
                "Read folders inside a WSL distribution, either directly or through a helper."
            }
            SettingsPage::Windows => {
                if cfg!(windows) {
                    "How Tavryne Code shows up in Windows Explorer."
                } else {
                    "How Tavryne Code shows up in your desktop's file manager."
                }
            }
            SettingsPage::Agents => {
                "The AI agent's permissions, idle behaviour, GitHub and Copilot accounts."
            }
            SettingsPage::Instructions => {
                "Standing instructions the agent reads before it starts a task."
            }
            SettingsPage::Shortcuts => "Every command and the keys that run it.",
            SettingsPage::Updates => {
                "Check for new builds and whether Tavryne Code looks for them."
            }
            SettingsPage::About => "Version, license and links to the project.",
        }
    }

    /// The configuration groups this page owns. Used for the "modified" dot.
    fn modified(self, draft: &Settings, context: &SettingsContext<'_>) -> bool {
        let current = context.current;
        match self {
            SettingsPage::Appearance => draft.appearance != current.appearance,
            SettingsPage::Editor => {
                draft.editor != current.editor
                    || draft.files != current.files
                    || draft.search != current.search
                    || draft.terminal != current.terminal
                    || draft.tools != current.tools
                    || draft.session != current.session
            }
            SettingsPage::Wsl => draft.wsl != current.wsl,
            SettingsPage::Windows => false,
            SettingsPage::Agents => {
                let defaults = AgentSettings::default();
                context.agent.access != defaults.access
                    || context.agent.idle_min != defaults.idle_min
                    || context.agent.follow_edits != defaults.follow_edits
                    || context.agent_docked
                    || context.github_login.is_some()
            }
            SettingsPage::Instructions => false,
            SettingsPage::Shortcuts => false,
            SettingsPage::Updates => draft.updates != current.updates,
            SettingsPage::About => false,
        }
    }
}

/// Ask the next Settings frame to show `page`. Commands such as
/// "Check for Updates" use this so they land on the page they act on.
pub(crate) fn request_settings_page(ctx: &Context, page: SettingsPage) {
    ctx.data_mut(|data| data.insert_temp(Id::new("settings-page"), page));
}

/// Map the `TAVRYNE_OPEN_SETTINGS` diagnostic value to a page.
pub(crate) fn settings_page_from_name(name: &str) -> Option<SettingsPage> {
    match name.trim().to_ascii_lowercase().as_str() {
        "appearance" | "1" | "true" => Some(SettingsPage::Appearance),
        "editor" => Some(SettingsPage::Editor),
        "wsl" => Some(SettingsPage::Wsl),
        "windows" | "desktop" => Some(SettingsPage::Windows),
        "agents" | "ai" => Some(SettingsPage::Agents),
        "instructions" | "soul" => Some(SettingsPage::Instructions),
        "shortcuts" | "keys" => Some(SettingsPage::Shortcuts),
        "updates" | "update" => Some(SettingsPage::Updates),
        "about" => Some(SettingsPage::About),
        _ => None,
    }
}

/// Draw the settings workspace over a draft copy of the settings.
pub fn settings_modal(
    ctx: &Context,
    draft: &mut Settings,
    context: &SettingsContext<'_>,
    theme: &Theme,
) -> Option<SettingsAction> {
    let mut action = None;
    let page_id = Id::new("settings-page");
    let mut page = ctx
        .data(|data| data.get_temp::<SettingsPage>(page_id))
        .unwrap_or_default();
    let screen = ctx.screen_rect();
    let nav_width = 220.0_f32.min((screen.width() * 0.42).max(180.0));
    let top = design::TITLEBAR_HEIGHT;
    let height = (screen.bottom() - design::STATUS_HEIGHT - top).max(160.0);

    Area::new(Id::new("settings-surface"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(design::RAIL_WIDTH, top))
        .interactable(true)
        .show(ctx, |ui| {
            ui.set_width((screen.width() - design::RAIL_WIDTH).max(360.0));
            ui.set_height(height);
            let rect = ui.max_rect();
            ui.painter()
                .rect_filled(rect, 0.0, color32(theme.colors.editor));
            // The surface owns the whole content area; consume clicks on empty
            // space so they never reach the editor underneath.
            ui.interact(rect, Id::new("settings-backdrop"), Sense::click());

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.allocate_ui_with_layout(
                    Vec2::new(nav_width, height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        let nav = ui.max_rect();
                        ui.painter()
                            .rect_filled(nav, 0.0, color32(theme.colors.sidebar));
                        design::panel_line(
                            ui.painter(),
                            nav,
                            design::Edge::Right,
                            color32(theme.colors.border),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.add_space(12.0);
                            ui.label(
                                RichText::new("Settings")
                                    .size(13.0)
                                    .strong()
                                    .color(color32(theme.colors.foreground)),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(8.0);
                                let close = egui::Button::new(
                                    RichText::new("Close")
                                        .size(12.0)
                                        .color(color32(theme.colors.foreground)),
                                )
                                .fill(color32(theme.colors.panel2))
                                .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                                .corner_radius(egui::CornerRadius::same(5))
                                .min_size(Vec2::new(58.0, 24.0));
                                if ui.add(close).clicked() {
                                    action = Some(SettingsAction::Apply);
                                }
                            });
                        });
                        ui.add_space(8.0);
                        for candidate in SettingsPage::ALL {
                            let width = ui.available_width();
                            let (rect, response) =
                                ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click());
                            let item = rect.shrink2(Vec2::new(8.0, 0.0));
                            let selected = candidate == page;
                            if selected {
                                ui.painter().rect_filled(
                                    item,
                                    egui::CornerRadius::same(6),
                                    color32(theme.colors.selection),
                                );
                            } else if response.hovered() {
                                ui.painter().rect_filled(
                                    item,
                                    egui::CornerRadius::same(6),
                                    design::hover_overlay(),
                                );
                            }
                            if selected {
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        Pos2::new(item.left(), item.top() + 7.0),
                                        Vec2::new(2.0, item.height() - 14.0),
                                    ),
                                    egui::CornerRadius::same(2),
                                    color32(theme.colors.accent),
                                );
                            }
                            ui.painter().text(
                                Pos2::new(item.left() + 12.0, item.center().y),
                                Align2::LEFT_CENTER,
                                candidate.nav_label(),
                                design::ui(13.0),
                                color32(if selected {
                                    theme.colors.foreground
                                } else {
                                    theme.colors.muted
                                }),
                            );
                            if candidate.modified(draft, context) {
                                ui.painter().circle_filled(
                                    Pos2::new(item.right() - 10.0, item.center().y),
                                    3.0,
                                    color32(theme.colors.warning),
                                );
                            }
                            if response.clicked() {
                                page = candidate;
                            }
                        }
                    },
                );

                ui.vertical(|ui| {
                    let width = ui.available_width();
                    ui.set_width(width);
                    ui.set_height(height);
                    let content_rect = ui.max_rect();
                    ui.painter()
                        .rect_filled(content_rect, 0.0, color32(theme.colors.editor));
                    ScrollArea::vertical()
                        .id_salt(("settings-scroll", page))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            Frame::new()
                                .inner_margin(Margin {
                                    left: 40,
                                    right: 40,
                                    top: 32,
                                    bottom: 40,
                                })
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width().min(860.0));
                                    ui.label(
                                        RichText::new(page.label())
                                            .size(18.0)
                                            .strong()
                                            .color(color32(theme.colors.foreground)),
                                    );
                                    ui.label(
                                        RichText::new(page.description())
                                            .size(12.0)
                                            .color(color32(theme.colors.muted)),
                                    );
                                    ui.add_space(14.0);
                                    page_body(ui, page, draft, context, theme, &mut action);
                                });
                        });
                });
            });
        });

    ctx.data_mut(|data| data.insert_temp(page_id, page));
    action
}

/// Render the controls for one settings page.
fn page_body(
    ui: &mut Ui,
    page: SettingsPage,
    draft: &mut Settings,
    context: &SettingsContext<'_>,
    theme: &Theme,
    action: &mut Option<SettingsAction>,
) {
    match page {
        SettingsPage::Appearance => appearance_page(ui, draft, context, theme, action),
        SettingsPage::Editor => editor_page(ui, draft, context, theme, action),
        SettingsPage::Wsl => wsl_page(ui, draft, theme),
        SettingsPage::Windows => windows_page(ui, context, theme, action),
        SettingsPage::Agents => agents_page(ui, context, theme, action),
        SettingsPage::Instructions => instructions_page(ui, context, theme, action),
        SettingsPage::Shortcuts => shortcuts_page(ui, context, theme),
        SettingsPage::Updates => updates_page(ui, draft, context, theme, action),
        SettingsPage::About => about_page(ui, context, theme, action),
    }
}

fn appearance_page(
    ui: &mut Ui,
    draft: &mut Settings,
    context: &SettingsContext<'_>,
    theme: &Theme,
    action: &mut Option<SettingsAction>,
) {
    settings_card(ui, theme, |ui| {
        Frame::new()
            .inner_margin(Margin {
                left: 16,
                right: 16,
                top: 14,
                bottom: 6,
            })
            .show(ui, |ui| {
                theme_cards(ui, context.themes, &mut draft.appearance.theme, theme);
            });
        card_separator(ui, theme);
        settings_row(
            ui,
            theme,
            "Language",
            "Menus, panels and messages. Automatic follows the desktop locale.",
            false,
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (tag, name) in [
                        ("auto", "Automatic"),
                        ("en", "English"),
                        ("fr", "Français"),
                        ("ms", "Bahasa Melayu"),
                    ]
                    .into_iter()
                    .rev()
                    {
                        if choice_pill(ui, theme, name, draft.appearance.language == tag) {
                            draft.appearance.language = tag.to_string();
                        }
                    }
                });
            },
        );
        settings_row(
            ui,
            theme,
            "Interface size",
            "Menus, tabs, the explorer, panels and icons. The editor font has its own size on the Editor page.",
            false,
            |ui| interface_size(ui, &mut draft.appearance.ui_scale, theme),
        );
        settings_row(
            ui,
            theme,
            "Background image",
            &background_image_description(
                draft.appearance.background_image.as_deref(),
                context.background_image_failed,
            ),
            false,
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if ui
                        .button(if draft.appearance.background_image.is_some() {
                            "Change image…"
                        } else {
                            "Choose image…"
                        })
                        .clicked()
                    {
                        *action = Some(SettingsAction::ChooseBackgroundImage);
                    }
                    if draft.appearance.background_image.is_some() && ui.button("Remove").clicked()
                    {
                        *action = Some(SettingsAction::RemoveBackgroundImage);
                    }
                });
            },
        );
        settings_row(
            ui,
            theme,
            "Liquid glass",
            "Lower the editor surface a little further over a picture or scene, so more of the backdrop shows through. Off keeps the standard surface and is a little lighter on the GPU.",
            false,
            |ui| toggle_pill(ui, theme, &mut draft.appearance.glass),
        );
        settings_row(
            ui,
            theme,
            "Animated background",
            if draft.appearance.background_image.is_some() {
                "Your background image shows instead. Remove it to see the scene."
            } else {
                "Twelve scenes drawn live in your theme's colours: change the theme and the scene changes with it. Nothing to download, and they fit any window size."
            },
            false,
            |ui| {
                if choice_pill(
                    ui,
                    theme,
                    "None",
                    draft.appearance.background_scene == "none",
                ) {
                    draft.appearance.background_scene = "none".to_string();
                }
            },
        );
        Frame::new()
            .inner_margin(Margin {
                left: 16,
                right: 16,
                top: 0,
                bottom: 14,
            })
            .show(ui, |ui| {
                crate::background::scene_grid(ui, &mut draft.appearance.background_scene, theme);
            });
        card_separator(ui, theme);
        settings_row(
            ui,
            theme,
            "Background animation",
            "Off by default: the scene stands still and costs nothing while you work.",
            false,
            |ui| toggle_pill(ui, theme, &mut draft.appearance.background_motion),
        );
        if draft.appearance.has_backdrop() {
            settings_row(
                ui,
                theme,
                "Background visibility",
                "How much of the picture shows through the editor and panels.",
                false,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for visibility in BackgroundVisibility::ALL.into_iter().rev() {
                            if choice_pill(
                                ui,
                                theme,
                                visibility.label(),
                                draft.appearance.background_visibility == visibility,
                            ) {
                                draft.appearance.background_visibility = visibility;
                            }
                        }
                    });
                },
            );
        }
        settings_row(
            ui,
            theme,
            "Show sidebar",
            "Keep the activity bar and the side panels visible.",
            false,
            |ui| toggle_pill(ui, theme, &mut draft.appearance.show_sidebar),
        );
        settings_row(
            ui,
            theme,
            "Show status bar",
            "Show the cursor position, encoding and language strip at the bottom.",
            true,
            |ui| toggle_pill(ui, theme, &mut draft.appearance.show_status_bar),
        );
    });
}

fn editor_page(
    ui: &mut Ui,
    draft: &mut Settings,
    context: &SettingsContext<'_>,
    theme: &Theme,
    action: &mut Option<SettingsAction>,
) {
    section(ui, "Text", |ui| {
        settings_card(ui, theme, |ui| {
            settings_row(
                ui,
                theme,
                "Font size",
                "Font size of the editor and terminal, in pixels.",
                false,
                |ui| {
                    let change = stepper(ui, theme, &format!("{}", draft.editor.font_size as i32));
                    if change != 0 {
                        draft.editor.font_size =
                            (draft.editor.font_size + change as f32).clamp(8.0, 32.0);
                    }
                },
            );
            settings_row(
                ui,
                theme,
                "Tab size",
                "Spaces per indentation level (applies to newly opened files).",
                false,
                |ui| {
                    let change = stepper(ui, theme, &draft.editor.tab_size.to_string());
                    if change != 0 {
                        draft.editor.tab_size =
                            (draft.editor.tab_size as i32 + change).clamp(1, 8) as usize;
                    }
                },
            );
            settings_row(
                ui,
                theme,
                "Word wrap",
                "Wrap long lines at the edge of the editor.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.word_wrap),
            );
            settings_row(
                ui,
                theme,
                "Whitespace dots",
                "Show each space as a faint dot and each tab as a small arrow.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.show_whitespace),
            );
            settings_row(
                ui,
                theme,
                "Font",
                "The editor and terminal font. Fonts that are not installed fall back to the system's monospace font.",
                false,
                |ui| {
                    let current = match draft.editor.font_family.as_str() {
                        "monospace" => "System monospace",
                        other => other,
                    };
                    ComboBox::from_id_salt("settings-editor-font")
                        .width(200.0)
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for font in [
                                "System monospace",
                                "JetBrains Mono",
                                "DejaVu Sans Mono",
                                "Liberation Mono",
                                "Noto Sans Mono",
                                "Ubuntu Mono",
                            ] {
                                let value = if font == "System monospace" {
                                    "monospace"
                                } else {
                                    font
                                };
                                ui.selectable_value(
                                    &mut draft.editor.font_family,
                                    value.to_string(),
                                    font,
                                );
                            }
                        });
                },
            );
            settings_row(
                ui,
                theme,
                "Line numbers",
                "Numbers in the gutter left of the code.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.line_numbers),
            );
            settings_row(
                ui,
                theme,
                "Code folding",
                "Arrows in the gutter that fold an indented block away.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.folding),
            );
            settings_row(
                ui,
                theme,
                "Blinking cursor",
                "The caret fades in and out while the editor is idle.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.cursor_blink),
            );
            settings_row(
                ui,
                theme,
                "Highlight the current line",
                "A faint band behind the line the caret sits on.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.highlight_current_line),
            );
            settings_row(
                ui,
                theme,
                "Bracket matching",
                "Outline the bracket that pairs with the one at the caret.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.bracket_matching),
            );
            settings_row(
                ui,
                theme,
                "Insert spaces for tabs",
                "Tab presses indent with spaces instead of a tab character.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.insert_spaces),
            );
            settings_row(
                ui,
                theme,
                "Smart indent",
                "A new line keeps the indentation of the line above and adds a level after a block opener.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.auto_indent),
            );
            settings_row(
                ui,
                theme,
                "Auto indent pasted blocks",
                "Re-indent a pasted block to the line it lands on.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.auto_indent_pasted_blocks),
            );
            settings_row(
                ui,
                theme,
                "Auto close brackets",
                "Typing ( [ { adds its closing pair.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.auto_close_brackets),
            );
            settings_row(
                ui,
                theme,
                "Auto close quotes",
                "Typing a quote adds its closing pair.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.auto_close_quotes),
            );
            settings_row(
                ui,
                theme,
                "Cursor padding",
                "Lines kept visible above and below the cursor as it moves. Zero uses the editor's own margin.",
                false,
                |ui| {
                    let change = stepper(ui, theme, &draft.editor.cursor_padding.to_string());
                    if change != 0 {
                        draft.editor.cursor_padding =
                            (draft.editor.cursor_padding as i32 + change).clamp(0, 12) as usize;
                    }
                },
            );
            settings_row(
                ui,
                theme,
                "Scroll past the last line",
                "Leave room below the end of a file, so its last lines can sit mid-screen.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.scroll_past_end),
            );
            settings_row(
                ui,
                theme,
                "Format on save",
                "Ask the formatter for the file's language to tidy it before writing.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.format_on_save),
            );
            settings_row(
                ui,
                theme,
                "Trim trailing whitespace",
                "Remove spaces at the end of every line when saving.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.trim_trailing_whitespace),
            );
            settings_row(
                ui,
                theme,
                "Insert final newline",
                "End the file with one newline, as POSIX tools expect.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.editor.insert_final_newline),
            );
            settings_row(
                ui,
                theme,
                "Wrap column",
                "Column the guide line marks; word wrap uses it when a wrap column is set.",
                false,
                |ui| {
                    ui.add(
                        DragValue::new(&mut draft.editor.max_width)
                            .range(20..=500)
                            .speed(1.0),
                    );
                },
            );
            settings_row(
                ui,
                theme,
                "Line endings",
                "Which line ending new files are written with. Auto keeps the file's own.",
                false,
                |ui| {
                    ComboBox::from_id_salt("settings-line-ending")
                        .width(140.0)
                        .selected_text(line_ending_label(draft.editor.line_ending))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut draft.editor.line_ending,
                                LineEndingSetting::Auto,
                                "Auto",
                            );
                            ui.selectable_value(
                                &mut draft.editor.line_ending,
                                LineEndingSetting::Lf,
                                "LF",
                            );
                            ui.selectable_value(
                                &mut draft.editor.line_ending,
                                LineEndingSetting::Crlf,
                                "CRLF",
                            );
                        });
                },
            );
            settings_row(
                ui,
                theme,
                "Copilot suggestions",
                "Ghost-text completions from GitHub Copilot, a moment after you stop typing. Tab accepts, Esc dismisses.",
                true,
                |ui| toggle_pill(ui, theme, &mut draft.editor.copilot),
            );
        });
    });

    section(ui, "Files", |ui| {
        settings_card(ui, theme, |ui| {
            settings_row(
                ui,
                theme,
                "Show hidden files",
                "List dotfiles and folders the desktop hides.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.files.show_hidden),
            );
            settings_row(
                ui,
                theme,
                "Respect .gitignore",
                "Hide the files your repository's ignore files exclude.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.files.respect_gitignore),
            );
            settings_row(
                ui,
                theme,
                "Auto save",
                "Save a file shortly after you stop typing.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.files.auto_save),
            );
            settings_row(
                ui,
                theme,
                "Auto save delay",
                "Idle time before an auto save writes the file.",
                false,
                |ui| {
                    ui.add(
                        DragValue::new(&mut draft.files.auto_save_delay_ms)
                            .range(100..=60_000)
                            .speed(10.0)
                            .suffix(" ms"),
                    );
                },
            );
            settings_row(
                ui,
                theme,
                "Watch files",
                "Reload a file when another program changes it on disk.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.files.watch_files),
            );
            settings_row(
                ui,
                theme,
                "Maximum file size",
                "Larger files open in the viewer instead of the editor.",
                true,
                |ui| {
                    let mut mebibytes =
                        (draft.files.max_file_size as f64 / (1024.0 * 1024.0)).max(0.001);
                    if ui
                        .add(
                            DragValue::new(&mut mebibytes)
                                .range(0.001..=1024.0)
                                .speed(0.5)
                                .suffix(" MiB"),
                        )
                        .changed()
                    {
                        draft.files.max_file_size = (mebibytes * 1024.0 * 1024.0) as u64;
                    }
                },
            );
        });
    });

    section(ui, "Search", |ui| {
        settings_card(ui, theme, |ui| {
            settings_row(
                ui,
                theme,
                "Match case",
                "Only find text with the same capitalisation.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.search.case_sensitive),
            );
            settings_row(
                ui,
                theme,
                "Whole word",
                "Skip matches that sit inside a longer word.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.search.whole_word),
            );
            settings_row(
                ui,
                theme,
                "Regular expressions",
                "Read the search box as a regular expression.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.search.regex),
            );
            settings_row(
                ui,
                theme,
                "Respect ignore files",
                "Skip files your repository's ignore rules exclude.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.search.respect_gitignore),
            );
            settings_row(
                ui,
                theme,
                "Include hidden files",
                "Search dotfiles and hidden folders too.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.search.include_hidden),
            );
            settings_row(
                ui,
                theme,
                "Maximum results",
                "Stop after this many matches, so a broad search stays quick.",
                true,
                |ui| {
                    ui.add(
                        DragValue::new(&mut draft.search.max_results)
                            .range(1..=100_000)
                            .speed(50.0),
                    );
                },
            );
        });
    });

    section(ui, "Terminal", |ui| {
        settings_card(ui, theme, |ui| {
            settings_row(
                ui,
                theme,
                "Font size",
                "Terminal text size, in pixels.",
                false,
                |ui| {
                    let change =
                        stepper(ui, theme, &format!("{}", draft.terminal.font_size as i32));
                    if change != 0 {
                        draft.terminal.font_size =
                            (draft.terminal.font_size + change as f32).clamp(8.0, 32.0);
                    }
                },
            );
            settings_row(
                ui,
                theme,
                "Scrollback",
                "Lines kept above the visible screen.",
                false,
                |ui| {
                    ui.add(
                        DragValue::new(&mut draft.terminal.scrollback)
                            .range(100..=1_000_000)
                            .speed(100.0)
                            .suffix(" lines"),
                    );
                },
            );
            settings_row(
                ui,
                theme,
                "Shell",
                "Leave empty to use the system's default shell.",
                false,
                |ui| {
                    let mut shell = draft.terminal.shell.clone().unwrap_or_default();
                    if ui
                        .add(
                            TextEdit::singleline(&mut shell)
                                .hint_text("System default")
                                .desired_width(240.0),
                        )
                        .changed()
                    {
                        draft.terminal.shell = if shell.trim().is_empty() {
                            None
                        } else {
                            Some(shell)
                        };
                    }
                },
            );
            settings_row(
                ui,
                theme,
                "Blinking cursor",
                "The terminal caret fades in and out while idle.",
                true,
                |ui| toggle_pill(ui, theme, &mut draft.terminal.cursor_blink),
            );
        });
    });

    section(ui, "CodeRun", |ui| {
        settings_card(ui, theme, |ui| {
            settings_row(
                ui,
                theme,
                "CodeRun integration",
                "Run the file in the active editor through CodeRun.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.tools.coderun.enabled),
            );
            settings_row(
                ui,
                theme,
                "CodeRun executable",
                "Absolute path, or a name found on PATH.",
                false,
                |ui| {
                    ui.add(
                        TextEdit::singleline(&mut draft.tools.coderun.executable)
                            .desired_width(240.0),
                    );
                },
            );
            settings_row(
                ui,
                theme,
                "Find CodeRun on PATH",
                "Look for an installation in the usual places when none is configured.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.tools.coderun.auto_detect),
            );
            settings_row(
                ui,
                theme,
                "Install CodeRun automatically",
                "Fetch a verified release the first time it is needed.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.tools.coderun.auto_install),
            );
            settings_row(
                ui,
                theme,
                "Run quietly",
                "Do not announce a run in the status bar.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.tools.coderun.quiet),
            );
            settings_row(
                ui,
                theme,
                "Report execution time",
                "Time each run and show how long it took.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.tools.coderun.time),
            );
            settings_row(
                ui,
                theme,
                "External formatters",
                "Allow rustfmt, clang-format and similar tools to format a file.",
                true,
                |ui| toggle_pill(ui, theme, &mut draft.tools.formatter.external),
            );
        });

        let executable = context
            .code_run
            .install
            .as_ref()
            .map(|install| install.executable().display().to_string())
            .unwrap_or_else(|| "Not installed yet.".to_string());
        let error = context.code_run.last_error.clone();
        settings_card(ui, theme, |ui| {
            let installing = context.code_run.installing;
            settings_row(
                ui,
                theme,
                "CodeRun",
                &format!(
                    "{} Downloads the latest verified release for this platform.",
                    context.code_run.label()
                ),
                error.is_none(),
                |ui| {
                    if ui
                        .add_enabled(
                            !installing,
                            Button::new(if installing {
                                "Installing…"
                            } else {
                                "Install or update"
                            }),
                        )
                        .clicked()
                    {
                        *action = Some(SettingsAction::InstallCodeRun);
                    }
                },
            );
            if let Some(error) = &error {
                settings_row(ui, theme, "Executable", &executable, false, |_ui| {});
                settings_row(ui, theme, "Last error", error, true, |_ui| {});
            } else {
                settings_row(ui, theme, "Executable", &executable, true, |_ui| {});
            }
        });
    });

    section(ui, "Session", |ui| {
        settings_card(ui, theme, |ui| {
            settings_row(
                ui,
                theme,
                "Reopen the last workspace",
                "Start where you left off instead of on the Welcome page.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.session.restore_workspace),
            );
            settings_row(
                ui,
                theme,
                "Reopen previously open files",
                "Restore the tabs that were open with the workspace.",
                false,
                |ui| toggle_pill(ui, theme, &mut draft.session.restore_open_files),
            );
            settings_row(
                ui,
                theme,
                "Recent entries",
                "How many workspaces the Welcome page remembers.",
                true,
                |ui| {
                    ui.add(DragValue::new(&mut draft.session.recent_limit).range(1..=50));
                },
            );
        });
    });
}

fn wsl_page(ui: &mut Ui, draft: &mut Settings, theme: &Theme) {
    settings_card(ui, theme, |ui| {
        settings_row(
            ui,
            theme,
            "Read WSL folders through a helper in the distro",
            "Faster: the helper reads the distribution's own disk instead of Windows' 9p share. Off reads through \\\\wsl.localhost, which works but is slower.",
            true,
            |ui| toggle_pill(ui, theme, &mut draft.wsl.helper),
        );
    });
    let note = if cfg!(windows) {
        "The helper is installed on first use. Until then, folders are read through the \\\\wsl.localhost share."
    } else {
        "This build runs on Linux, where WSL folders are ordinary paths. The preference is saved for Windows builds."
    };
    ui.label(
        RichText::new(note)
            .size(11.5)
            .color(color32(theme.colors.muted)),
    );
}

fn windows_page(
    ui: &mut Ui,
    context: &SettingsContext<'_>,
    theme: &Theme,
    action: &mut Option<SettingsAction>,
) {
    let registered = context.shell_registered;
    settings_card(ui, theme, |ui| {
        settings_row(
            ui,
            theme,
            "Open with Tavryne Code",
            "Adds Tavryne Code to the right-click menu of files and folders, and to Open with for code and text files. A file opened this way joins the window that is already open.",
            true,
            |ui| {
                let mut on = registered;
                toggle_pill(ui, theme, &mut on);
                if on != registered {
                    *action = Some(SettingsAction::SetShellIntegration(on));
                }
            },
        );
    });
    let note = if cfg!(windows) {
        "The Windows installer registers the entries. Turning this off removes the per-user entries and leaves the installer's files alone."
    } else {
        "On Linux the package installs the desktop entry and file associations. This switch writes a per-user desktop entry for the current build."
    };
    ui.label(
        RichText::new(note)
            .size(11.5)
            .color(color32(theme.colors.muted)),
    );
}

fn agents_page(
    ui: &mut Ui,
    context: &SettingsContext<'_>,
    theme: &Theme,
    action: &mut Option<SettingsAction>,
) {
    settings_card(ui, theme, |ui| {
        settings_row(
            ui,
            theme,
            "AI agent: access",
            "Read only: it reads and explains, edits and commands are refused. Read and edit: it edits files (Undo is under the chat), commands ask first. Full access: nothing asks.",
            false,
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for access in Access::ALL.into_iter().rev() {
                        if choice_pill(ui, theme, access.label(), context.agent.access == access) {
                            *action = Some(SettingsAction::SetAgentAccess(access));
                        }
                    }
                });
            },
        );
        settings_row(
            ui,
            theme,
            "AI agent: turn off when idle",
            "After ten idle minutes the agent process stops and frees its memory. Your next message starts it again and continues the same chat.",
            false,
            |ui| {
                let mut on = context.agent.idle_min > 0;
                toggle_pill(ui, theme, &mut on);
                if on != (context.agent.idle_min > 0) {
                    *action = Some(SettingsAction::SetAgentIdle(if on { 10 } else { 0 }));
                }
            },
        );
        settings_row(
            ui,
            theme,
            "Agent panel on the right",
            "Dock the agent chat beside the editor instead of in the side bar. The arrow button in its header does the same.",
            false,
            |ui| {
                let mut on = context.agent_docked;
                toggle_pill(ui, theme, &mut on);
                if on != context.agent_docked {
                    *action = Some(SettingsAction::SetAgentDocked(on));
                }
            },
        );
        settings_row(
            ui,
            theme,
            "Follow the agent's edits",
            "When the agent changes a file, it opens in the editor and the change is typed in line by line while the view follows it.",
            false,
            |ui| {
                let mut on = context.agent.follow_edits;
                toggle_pill(ui, theme, &mut on);
                if on != context.agent.follow_edits {
                    *action = Some(SettingsAction::SetAgentFollow(on));
                }
            },
        );
        settings_row(
            ui,
            theme,
            "GitHub",
            "Sign in so gh, git and the agent can use your account (GH_TOKEN).",
            true,
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // The row is pinned right-to-left; add the buttons first so
                    // the account label reads on the left.
                    if ui.button("Manage…").clicked() {
                        *action = Some(SettingsAction::ManageGitHub);
                    }
                    match context.github_login {
                        Some(login) => {
                            if ui.button("Sign out").clicked() {
                                *action = Some(SettingsAction::GitHubSignOut);
                            }
                            let source = match context.github_source {
                                Some("gh") => "GitHub CLI",
                                Some(_) => "token",
                                None => "account",
                            };
                            ui.label(
                                RichText::new(format!("{login} ({source})"))
                                    .size(11.5)
                                    .color(color32(theme.colors.success)),
                            );
                        }
                        None => {
                            ui.label(
                                RichText::new("Not signed in")
                                    .size(11.5)
                                    .color(color32(theme.colors.muted)),
                            );
                        }
                    }
                });
            },
        );
    });

    section(ui, "GitHub Copilot", |ui| {
        let copilot = context.copilot;
        settings_card(ui, theme, |ui| {
            Frame::new()
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    let status_color = match &copilot.status {
                        CopilotStatus::Ready => color32(theme.colors.success),
                        CopilotStatus::Starting => color32(theme.colors.muted),
                        CopilotStatus::Off => color32(theme.colors.muted),
                        _ => color32(theme.colors.warning),
                    };
                    ui.horizontal_wrapped(|ui| {
                        let status = copilot.status.label();
                        ui.label(
                            RichText::new(status)
                                .size(11.5)
                                .strong()
                                .color(status_color),
                        );
                        // `account()` falls back to the status for states such
                        // as "Starting…", so only repeat it when it adds a name.
                        let account = copilot.account();
                        if copilot.enabled && account != status {
                            ui.label(
                                RichText::new(account)
                                    .size(11.5)
                                    .color(color32(theme.colors.muted)),
                            );
                        }
                    });
                    if let Some(detail) = copilot.status.detail() {
                        ui.label(
                            RichText::new(detail)
                                .size(11.5)
                                .color(color32(theme.colors.muted)),
                        );
                    }
                    if let Some(code) = &copilot.user_code {
                        ui.label(
                            RichText::new(format!("Your sign-in code: {code}"))
                                .size(11.5)
                                .monospace()
                                .color(color32(theme.colors.accent)),
                        );
                        ui.label(
                            RichText::new(
                                "Paste it on github.com/login/device and click Authorize; this page updates by itself.",
                            )
                            .size(11.0)
                            .color(color32(theme.colors.muted)),
                        );
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Copy code").clicked() {
                                ui.ctx().copy_text(code.clone());
                            }
                            if ui.button("Open GitHub").clicked() {
                                open_external("https://github.com/login/device");
                            }
                        });
                    }
                    if let Some(notice) = &copilot.notice {
                        ui.label(
                            RichText::new(notice)
                                .size(11.5)
                                .color(color32(theme.colors.muted)),
                        );
                    }
                    if !copilot.enabled {
                        ui.label(
                            RichText::new(
                                "Enable Copilot suggestions on the Editor page to use Copilot.",
                            )
                            .size(11.5)
                            .color(color32(theme.colors.muted)),
                        );
                    } else {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            let signed_in = matches!(
                                copilot.status,
                                CopilotStatus::Ready | CopilotStatus::Warning(_)
                            );
                            if !signed_in
                                && ui
                                    .button(if copilot.signing_in {
                                        "Signing in…"
                                    } else {
                                        "Sign in"
                                    })
                                    .clicked()
                            {
                                *action = Some(SettingsAction::CopilotSignIn);
                            }
                            if signed_in && ui.button("Sign out").clicked() {
                                *action = Some(SettingsAction::CopilotSignOut);
                            }
                            if matches!(copilot.status, CopilotStatus::NotInstalled)
                                || matches!(copilot.status, CopilotStatus::Error(_))
                            {
                                if copilot.installing {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new("Installing the language server…")
                                            .size(11.5)
                                            .color(color32(theme.colors.muted)),
                                    );
                                } else if copilot.npm {
                                    if ui.button("Install server").clicked() {
                                        *action = Some(SettingsAction::CopilotInstall);
                                    }
                                } else if ui.button("Get Node.js").clicked() {
                                    open_external("https://nodejs.org");
                                }
                                if ui.button("Retry").clicked() {
                                    *action = Some(SettingsAction::CopilotRetry);
                                }
                            }
                        });
                    }
                });
        });
    });
}

fn instructions_page(
    ui: &mut Ui,
    context: &SettingsContext<'_>,
    theme: &Theme,
    action: &mut Option<SettingsAction>,
) {
    let workspace = context.workspace;
    let entries: [(&str, &str, Option<PathBuf>); 3] = [
        (
            "Workspace instructions",
            "AGENTS.md at the workspace root. Read before the agent starts a task.",
            workspace.map(|root| root.join("AGENTS.md")),
        ),
        (
            "Project agent file",
            ".tavryne/agent.md inside the workspace, for instructions that should not sit at the root.",
            workspace.map(|root| root.join(".tavryne").join("agent.md")),
        ),
        (
            "Your instructions",
            "Read for every workspace on this machine.",
            Some(tavryne_agent::settings::config_dir().join("AGENTS.md")),
        ),
    ];
    let count = entries.len();
    settings_card(ui, theme, |ui| {
        for (index, (title, description, path)) in entries.into_iter().enumerate() {
            let last = index + 1 == count;
            let exists = path.as_deref().is_some_and(Path::is_file);
            let description = match &path {
                Some(path) => format!(
                    "{description}\n{}",
                    truncate_middle(&path.display().to_string(), 72)
                ),
                None => format!("{description}\nOpen a workspace first."),
            };
            settings_row(ui, theme, title, &description, last, |ui| {
                let Some(path) = path else {
                    return;
                };
                if ui.button(if exists { "Open" } else { "Create" }).clicked() {
                    *action = Some(if exists {
                        SettingsAction::OpenInstruction(path)
                    } else {
                        SettingsAction::CreateInstruction(path)
                    });
                }
            });
        }
    });
    ui.label(
        RichText::new(
            "Instruction files are prepended to each agent prompt. Keep them short and specific.",
        )
        .size(11.5)
        .color(color32(theme.colors.muted)),
    );
}

fn shortcuts_page(ui: &mut Ui, context: &SettingsContext<'_>, theme: &Theme) {
    let mut groups: BTreeMap<Category, Vec<(String, String)>> = BTreeMap::new();
    for (keys, command) in context.keymap.bindings() {
        let keys = keys
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        groups
            .entry(command.category())
            .or_default()
            .push((command.title().to_string(), keys));
    }
    for (category, rows) in groups {
        section(ui, category.label(), |ui| {
            settings_card(ui, theme, |ui| {
                for (index, (label, keys)) in rows.iter().enumerate() {
                    settings_row(ui, theme, label, "", index + 1 == rows.len(), |ui| {
                        key_chip(ui, theme, keys);
                    });
                }
            });
        });
    }
}

fn updates_page(
    ui: &mut Ui,
    draft: &mut Settings,
    context: &SettingsContext<'_>,
    theme: &Theme,
    action: &mut Option<SettingsAction>,
) {
    let update = context.update;
    settings_card(ui, theme, |ui| {
        settings_row(
            ui,
            theme,
            "Check for new builds",
            &format!(
                "Tavryne Code {CURRENT_VERSION} · {}. Releases are read from GitHub at start and every six hours. Nothing about you or your files is sent.",
                update.label()
            ),
            false,
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let checking = update.status == UpdateStatus::Checking;
                    if ui
                        .add_enabled(
                            !update.is_busy(),
                            Button::new(if checking { "Checking…" } else { "Check now" }),
                        )
                        .clicked()
                    {
                        *action = Some(SettingsAction::CheckForUpdates);
                    }
                    let retry =
                        update.status == UpdateStatus::Failed && update.latest_version.is_some();
                    if update.status == UpdateStatus::Available || retry {
                        let label = match (retry, update.latest_version.as_deref()) {
                            (true, _) => "Try again".to_string(),
                            (false, Some(version)) => format!("Update to v{version}"),
                            (false, None) => "Update".to_string(),
                        };
                        if ui
                            .add(Button::new(label).fill(color32_alpha(theme.colors.accent, 40)))
                            .clicked()
                        {
                            *action = Some(SettingsAction::InstallUpdate);
                        }
                    }
                });
            },
        );
        if let Some(url) = &update.release_url {
            settings_row(
                ui,
                theme,
                "Release notes",
                "The GitHub release this build was checked against.",
                false,
                |ui| {
                    ui.hyperlink_to(RichText::new("Open on GitHub").size(11.5), url.as_str());
                },
            );
        }
        if let Some((downloaded, total)) = update.progress {
            if total > 0 {
                Frame::new()
                    .inner_margin(Margin {
                        left: 16,
                        right: 16,
                        top: 0,
                        bottom: 10,
                    })
                    .show(ui, |ui| {
                        ui.add(
                            egui::ProgressBar::new(
                                (downloaded as f32 / total as f32).clamp(0.0, 1.0),
                            )
                            .desired_width(300.0)
                            .show_percentage(),
                        );
                    });
            }
        }
        if let Some(error) = &update.error {
            Frame::new()
                .inner_margin(Margin {
                    left: 16,
                    right: 16,
                    top: 0,
                    bottom: 10,
                })
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(error)
                            .size(11.5)
                            .color(color32(theme.colors.error)),
                    );
                });
        }
        settings_row(
            ui,
            theme,
            "Check on startup",
            "Ask for the release list at start and every six hours.",
            false,
            |ui| toggle_pill(ui, theme, &mut draft.updates.check_on_startup),
        );
        settings_row(
            ui,
            theme,
            "What changed",
            "Open the release notes for this build and the releases before it.",
            true,
            |ui| {
                if ui.button("Show what's new").clicked() {
                    *action = Some(SettingsAction::ShowWhatsNew);
                }
            },
        );
    });
}

fn about_page(
    ui: &mut Ui,
    context: &SettingsContext<'_>,
    theme: &Theme,
    action: &mut Option<SettingsAction>,
) {
    settings_card(ui, theme, |ui| {
        Frame::new()
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(texture) = crate::welcome::logo_texture(ui) {
                        let (mark, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                        ui.painter().image(
                            texture.id(),
                            mark,
                            egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(format!("Tavryne Code {CURRENT_VERSION}"))
                                .size(14.0)
                                .color(color32(theme.colors.foreground)),
                        );
                        ui.label(
                            RichText::new("A native, Rust-first code editor built with egui and eframe.")
                                .size(11.5)
                                .color(color32(theme.colors.muted)),
                        );
                    });
                });
                ui.add_space(10.0);
                ui.label(
                    RichText::new(
                        "Tavryne Code is open source under the MIT license and still in development, so expect rough edges and frequent builds. The code, every build and the issue tracker are on GitHub.",
                    )
                    .size(11.5)
                    .color(color32(theme.colors.foreground)),
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    ui.hyperlink_to(
                        RichText::new("Repository").size(11.5),
                        DOCUMENTATION_URL,
                    );
                    ui.hyperlink_to(
                        RichText::new("Report a problem").size(11.5),
                        "https://github.com/pjprogrammers/tavrynecode/issues",
                    );
                    if ui.button("What changed").clicked() {
                        *action = Some(SettingsAction::ShowWhatsNew);
                    }
                });
                ui.add_space(10.0);
                ui.label(
                    RichText::new(format!(
                        "Settings are stored in {}",
                        context.settings_path.display()
                    ))
                    .size(10.5)
                    .color(color32(theme.colors.muted)),
                );
            });
    });
}

/// A grid of theme swatches. Clicking one selects that theme for the draft.
fn theme_cards(ui: &mut Ui, themes: &[Theme], selected: &mut String, theme: &Theme) {
    if themes.is_empty() {
        return;
    }
    // The reference uses a fixed 176px card, so four fit on the 760px column
    // and the grid wraps the same way at narrower widths.
    let card_width = 176.0_f32.min(ui.available_width());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
        for candidate in themes {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(card_width, 88.0), Sense::click());
            let is_selected = theme_is_selected(candidate.name(), selected);
            let corners = CornerRadius::same(7);
            let preview = egui::Rect::from_min_size(
                rect.min,
                Vec2::new(rect.width(), (rect.height() * 0.57).round()),
            );
            let body = egui::Rect::from_min_max(Pos2::new(rect.left(), preview.bottom()), rect.max);
            let top = CornerRadius {
                nw: 7,
                ne: 7,
                sw: 0,
                se: 0,
            };
            let bottom = CornerRadius {
                nw: 0,
                ne: 0,
                sw: 7,
                se: 7,
            };
            ui.painter()
                .rect_filled(preview, top, color32(candidate.colors.editor));
            ui.painter().rect_filled(
                egui::Rect::from_min_size(preview.min, Vec2::new(36.0, preview.height())),
                top,
                color32(candidate.colors.sidebar),
            );
            ui.painter()
                .rect_filled(body, bottom, color32(theme.colors.panel2));
            // A miniature editor: text lines in the palette's own colours.
            let line = |x: f32, y: f32, width: f32, color: egui::Color32| {
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        Pos2::new(preview.left() + x, preview.top() + y),
                        Vec2::new(width, 3.0),
                    ),
                    CornerRadius::same(1),
                    color,
                );
            };
            line(48.0, 12.0, 72.0, color32(candidate.colors.foreground));
            line(48.0, 21.0, 48.0, color32(candidate.colors.accent));
            line(
                48.0,
                30.0,
                94.0,
                color32_alpha(candidate.colors.foreground, 150),
            );
            ui.painter().rect_stroke(
                rect,
                corners,
                Stroke::new(
                    if is_selected { 2.0_f32 } else { 1.0_f32 },
                    if is_selected {
                        color32(theme.colors.accent)
                    } else {
                        color32(theme.colors.border)
                    },
                ),
                egui::StrokeKind::Inside,
            );
            let name = truncate_middle(candidate.name(), 22);
            ui.painter().text(
                Pos2::new(rect.left() + 10.0, preview.bottom() + 8.0),
                Align2::LEFT_TOP,
                name,
                design::ui(11.5),
                color32(theme.colors.foreground),
            );
            let note = if candidate.meta.note.is_empty() {
                "Custom theme"
            } else {
                candidate.meta.note.as_str()
            };
            ui.painter().text(
                Pos2::new(rect.left() + 10.0, preview.bottom() + 23.0),
                Align2::LEFT_TOP,
                truncate_end(note, 30),
                design::ui(10.0),
                color32(theme.colors.muted),
            );
            if is_selected {
                ui.painter().text(
                    Pos2::new(rect.right() - 9.0, preview.bottom() + 9.0),
                    Align2::RIGHT_TOP,
                    "Active",
                    design::ui(10.0),
                    color32(theme.colors.accent),
                );
            }
            if response.clicked() && !is_selected {
                *selected = candidate.name().to_string();
            }
        }
    });
}

/// Themes written by older builds use the short name (`obsidian`); the
/// manager stores the display name (`Tavryne Obsidian`).
fn theme_is_selected(name: &str, selected: &str) -> bool {
    name == selected || name.eq_ignore_ascii_case(&format!("Tavryne {selected}"))
}

fn background_image_description(path: Option<&str>, failed: bool) -> String {
    match path {
        Some(path) if failed => format!(
            "{} could not be read. PNG, JPEG and WebP are supported. Choose another image or remove it.",
            truncate_middle(
                &Path::new(path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.to_string()),
                48
            )
        ),
        Some(path) if !Path::new(path).is_file() => format!(
            "{} was not found. Choose another image or remove it.",
            truncate_middle(
                &Path::new(path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.to_string()),
                48
            )
        ),
        Some(path) => format!(
            "A picture of your own behind the panels. Stays on your PC. Current: {}",
            truncate_middle(
                &Path::new(path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.to_string()),
                48
            )
        ),
        None => {
            "A picture of your own behind the panels. Stays on your PC. PNG, JPEG and WebP are supported.".to_string()
        }
    }
}

fn key_chip(ui: &mut Ui, theme: &Theme, keys: &str) {
    Frame::new()
        .fill(color32(theme.colors.panel2))
        .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(keys)
                    .size(10.5)
                    .monospace()
                    .color(color32(theme.colors.foreground)),
            );
        });
}

/// A bordered settings card: elevated fill, one-pixel border, eight-pixel
/// radius and a 760px width cap, matching the reference.
fn settings_card(ui: &mut Ui, theme: &Theme, add: impl FnOnce(&mut Ui)) {
    let width = ui.available_width().min(760.0);
    Frame::new()
        .fill(color32(theme.colors.panel2))
        .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
        .corner_radius(CornerRadius::same(8))
        .show(ui, |ui| {
            ui.set_width((width - 2.0).max(200.0));
            add(ui);
        });
    ui.add_space(16.0);
}

/// A title + description on the left and a control pinned to the top right.
fn settings_row(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    description: &str,
    last: bool,
    add: impl FnOnce(&mut Ui),
) {
    Frame::new()
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 220.0).max(120.0));
                    ui.label(
                        RichText::new(title)
                            .size(13.0)
                            .color(color32(theme.colors.foreground)),
                    );
                    if !description.is_empty() {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(description)
                                .size(11.5)
                                .color(color32(theme.colors.muted)),
                        );
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    add(ui);
                });
            });
        });
    if !last {
        card_separator(ui, theme);
    }
}

fn card_separator(ui: &mut Ui, theme: &Theme) {
    let y = ui.cursor().top();
    ui.painter().hline(
        ui.max_rect().x_range(),
        y,
        Stroke::new(1.0_f32, color32(theme.colors.border)),
    );
}

/// Compact On/Off pill used by the reference for boolean settings.
fn toggle_pill(ui: &mut Ui, theme: &Theme, value: &mut bool) {
    let on = *value;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), Sense::click());
    let fill = if on {
        color32(theme.colors.accent)
    } else {
        color32(theme.colors.panel2)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    if !on {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, color32(theme.colors.border)),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        if on { "On" } else { "Off" },
        design::ui(11.5),
        if on {
            color32(theme.colors.background)
        } else {
            color32(theme.colors.muted)
        },
    );
    if response.clicked() {
        *value = !on;
    }
}

/// A small selection pill (for example the scene picker's "None").
fn choice_pill(ui: &mut Ui, theme: &Theme, label: &str, selected: bool) -> bool {
    let font = design::ui(11.5);
    let width = design::text_width(ui.painter(), &font, label) + 20.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(6),
        if selected {
            color32(theme.colors.accent)
        } else {
            color32(theme.colors.panel2)
        },
    );
    if !selected {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, color32(theme.colors.border)),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if selected {
            color32(theme.colors.background)
        } else {
            color32(theme.colors.muted)
        },
    );
    response.clicked()
}

/// A minus / value / plus control. Returns -1 for minus, 1 for plus, 0 for
/// no change.
fn stepper(ui: &mut Ui, theme: &Theme, value: &str) -> i32 {
    let mut change = 0;
    // Controls sit in a right-to-left layout, so the plus is added first to
    // read "minus, value, plus" from left to right.
    ui.spacing_mut().item_spacing.x = 4.0;
    if step_button(ui, theme, "+") {
        change = 1;
    }
    ui.label(
        RichText::new(value)
            .size(12.0)
            .color(color32(theme.colors.foreground)),
    );
    if step_button(ui, theme, "\u{2212}") {
        change = -1;
    }
    change
}

fn step_button(ui: &mut Ui, theme: &Theme, glyph: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(5),
        if response.hovered() {
            color32(theme.colors.menu_hover)
        } else {
            color32(theme.colors.panel2)
        },
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0_f32, color32(theme.colors.border)),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        design::ui(12.0),
        color32(theme.colors.foreground),
    );
    response.clicked()
}

/// Three-step interface scale, matching the reference's Compact/Medium/Large
/// segmented control. The stored value stays a float so custom scales from an
/// edited settings file still round to the nearest step.
fn interface_size(ui: &mut Ui, scale: &mut f32, theme: &Theme) {
    const CHOICES: [(&str, f32); 3] = [("Compact", 0.9), ("Medium", 1.0), ("Large", 1.15)];
    let nearest = CHOICES
        .iter()
        .min_by(|a, b| {
            (a.1 - *scale)
                .abs()
                .partial_cmp(&(b.1 - *scale).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(_, value)| *value)
        .unwrap_or(1.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        // The row is pinned right-to-left; iterate backwards so Compact still
        // sits left of Medium and Large.
        for (label, value) in CHOICES.into_iter().rev() {
            let selected = (nearest - value).abs() < f32::EPSILON;
            let text_color = if selected {
                color32(theme.colors.panel)
            } else {
                color32(theme.colors.muted)
            };
            let button = Button::new(RichText::new(label).size(12.0).color(text_color))
                .fill(if selected {
                    color32(theme.colors.accent)
                } else {
                    color32(theme.colors.panel2)
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if selected {
                        color32(theme.colors.accent)
                    } else {
                        color32(theme.colors.border)
                    },
                ))
                .corner_radius(egui::CornerRadius::same(5))
                .min_size(Vec2::new(64.0, 24.0));
            if ui.add(button).clicked() {
                *scale = value;
            }
        }
    });
}

fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.add_space(2.0);
    ui.label(
        RichText::new(title)
            .strong()
            .size(13.0)
            .color(ui.visuals().text_color()),
    );
    ui.add_space(7.0);
    add(ui);
    ui.add_space(14.0);
    let y = ui.cursor().top();
    let left = ui.max_rect().left();
    let right = ui.max_rect().right();
    ui.painter().hline(
        left..=right,
        y,
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
    ui.add_space(14.0);
}

fn line_ending_label(setting: LineEndingSetting) -> &'static str {
    match setting {
        LineEndingSetting::Auto => "Auto",
        LineEndingSetting::Lf => "LF",
        LineEndingSetting::Crlf => "CRLF",
    }
}

// Keyboard shortcuts -----------------------------------------------------

/// Draw the keyboard-shortcuts reference. Returns true when it should close.
pub fn shortcuts_modal(ctx: &Context, app: &Application, theme: &Theme) -> bool {
    let mut close = false;
    let modal = Modal::new(Id::new("shortcuts-dialog")).show(ctx, |ui| {
        ui.set_width(620.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Keyboard Shortcuts")
                    .strong()
                    .size(14.0)
                    .color(color32(theme.colors.foreground)),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
        ui.separator();

        let mut grouped: BTreeMap<Category, Vec<&tavryne_commands::CommandDef>> = BTreeMap::new();
        for def in app.registry().all() {
            grouped.entry(def.category).or_default().push(def);
        }

        ScrollArea::vertical()
            .id_salt("shortcuts-scroll")
            .max_height(520.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (category, defs) in grouped {
                    egui::CollapsingHeader::new(
                        RichText::new(category.label())
                            .strong()
                            .size(12.0)
                            .color(color32(theme.colors.foreground)),
                    )
                    .default_open(true)
                    .show(ui, |ui| {
                        for def in defs {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(def.title)
                                        .size(11.5)
                                        .color(color32(theme.colors.foreground)),
                                );
                                ui.with_layout(
                                    Layout::right_to_left(Align::Center),
                                    |ui| match app.keybinding_display(def.command) {
                                        Some(keys) => {
                                            ui.label(
                                                RichText::new(keys)
                                                    .monospace()
                                                    .size(10.5)
                                                    .color(color32(theme.colors.muted)),
                                            );
                                        }
                                        None => {
                                            ui.label(
                                                RichText::new("Unbound")
                                                    .italics()
                                                    .size(10.5)
                                                    .color(color32(theme.colors.muted)),
                                            );
                                        }
                                    },
                                );
                            });
                        }
                    });
                }
            });
    });
    if modal.backdrop_response.clicked() {
        close = true;
    }
    close
}

// About ------------------------------------------------------------------

/// Draw the About dialog. Returns true when it should close.
pub fn about_modal(ctx: &Context, app: &mut Application, theme: &Theme) -> bool {
    let mut close = false;
    let modal = Modal::new(Id::new("about-dialog")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.vertical_centered(|ui| {
            ui.add_space(4.0);
            if let Some(texture) = crate::welcome::logo_texture(ui) {
                let (mark, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
                ui.painter().image(
                    texture.id(),
                    mark,
                    egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                Frame::new()
                    .fill(color32_alpha(theme.colors.accent, 45))
                    .stroke(Stroke::new(1.0_f32, color32(theme.colors.accent)))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("T")
                                .strong()
                                .size(28.0)
                                .color(color32(theme.colors.accent)),
                        );
                    });
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new("Tavryne Code")
                    .strong()
                    .size(18.0)
                    .color(color32(theme.colors.foreground)),
            );
            ui.label(
                RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                    .size(11.0)
                    .color(color32(theme.colors.muted)),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new("A native, Rust-first code editor built with egui and eframe.")
                    .size(11.5)
                    .color(color32(theme.colors.foreground)),
            );
            ui.label(
                RichText::new("Ropey · Syntect · Alacritty Terminal · CodeRun")
                    .size(10.5)
                    .color(color32(theme.colors.muted)),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Documentation").clicked() {
                    app.push_request(AppRequest::OpenUrl(DOCUMENTATION_URL.to_string()));
                }
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("MIT License")
                    .size(10.0)
                    .color(color32(theme.colors.muted)),
            );
        });
    });
    if modal.backdrop_response.clicked() {
        close = true;
    }
    close
}

// Format preview ---------------------------------------------------------

/// What the user chose in the formatting preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewChoice {
    Apply,
    Cancel,
}

#[derive(Debug, Clone)]
enum DiffLine {
    Context(String),
    Removed(String),
    Added(String),
    Skipped(usize),
}

/// Build a compact diff with a few context lines around the change.
fn preview_diff(original: &str, formatted: &str) -> Vec<DiffLine> {
    const CONTEXT: usize = 6;
    const MAX_CHANGED: usize = 240;

    let before: Vec<&str> = original.split('\n').collect();
    let after: Vec<&str> = formatted.split('\n').collect();

    let mut prefix = 0;
    while prefix < before.len() && prefix < after.len() && before[prefix] == after[prefix] {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < before.len().saturating_sub(prefix)
        && suffix < after.len().saturating_sub(prefix)
        && before[before.len() - 1 - suffix] == after[after.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let mut lines = Vec::new();
    let context_start = prefix.saturating_sub(CONTEXT);
    if context_start > 0 {
        lines.push(DiffLine::Skipped(context_start));
    }
    for line in &before[context_start..prefix] {
        lines.push(DiffLine::Context((*line).to_string()));
    }

    let removed = &before[prefix..before.len() - suffix];
    let added = &after[prefix..after.len() - suffix];
    for line in removed.iter().take(MAX_CHANGED) {
        lines.push(DiffLine::Removed((*line).to_string()));
    }
    if removed.len() > MAX_CHANGED {
        lines.push(DiffLine::Skipped(removed.len() - MAX_CHANGED));
    }
    for line in added.iter().take(MAX_CHANGED) {
        lines.push(DiffLine::Added((*line).to_string()));
    }
    if added.len() > MAX_CHANGED {
        lines.push(DiffLine::Skipped(added.len() - MAX_CHANGED));
    }

    let context_end = suffix.min(CONTEXT);
    for line in &before[before.len() - context_end..] {
        lines.push(DiffLine::Context((*line).to_string()));
    }
    if suffix > CONTEXT {
        lines.push(DiffLine::Skipped(suffix - CONTEXT));
    }
    lines
}

/// Show the formatter result and ask whether to apply it.
pub fn format_preview_modal(
    ctx: &Context,
    preview: &FormatPreview,
    theme: &Theme,
) -> Option<PreviewChoice> {
    let mut choice = None;
    let lines = preview_diff(&preview.original, &preview.formatted);
    let added = lines
        .iter()
        .filter(|line| matches!(line, DiffLine::Added(_)))
        .count();
    let removed = lines
        .iter()
        .filter(|line| matches!(line, DiffLine::Removed(_)))
        .count();

    let modal = Modal::new(Id::new("format-preview-dialog")).show(ctx, |ui| {
        ui.set_width(720.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Preview Formatting")
                        .strong()
                        .size(14.0)
                        .color(color32(theme.colors.foreground)),
                );
                let detail = match &preview.path {
                    Some(path) => format!(
                        "{} · {}",
                        path.file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string()),
                        preview.language
                    ),
                    None => preview.language.clone(),
                };
                ui.label(
                    RichText::new(detail)
                        .size(10.5)
                        .color(color32(theme.colors.muted)),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        Button::new(RichText::new("Apply").size(12.0))
                            .fill(color32_alpha(theme.colors.accent, 60)),
                    )
                    .clicked()
                {
                    choice = Some(PreviewChoice::Apply);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(PreviewChoice::Cancel);
                }
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("+{added}"))
                    .size(11.0)
                    .color(color32(theme.colors.success)),
            );
            ui.label(
                RichText::new(format!("-{removed}"))
                    .size(11.0)
                    .color(color32(theme.colors.error)),
            );
            ui.label(
                RichText::new("Lines are shown with a few lines of context.")
                    .size(10.5)
                    .color(color32(theme.colors.muted)),
            );
        });
        ui.add_space(4.0);

        ScrollArea::both()
            .id_salt("format-preview-scroll")
            .max_height(380.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let font = egui::FontId::new(11.5, egui::FontFamily::Monospace);
                for line in &lines {
                    let (marker, text, color) = match line {
                        DiffLine::Context(text) => (" ", text.as_str(), theme.colors.muted),
                        DiffLine::Removed(text) => ("-", text.as_str(), theme.colors.error),
                        DiffLine::Added(text) => ("+", text.as_str(), theme.colors.success),
                        DiffLine::Skipped(count) => {
                            ui.label(
                                RichText::new(format!("… {count} more lines"))
                                    .size(10.5)
                                    .italics()
                                    .color(color32(theme.colors.muted)),
                            );
                            continue;
                        }
                    };
                    let job = egui::text::LayoutJob::simple_singleline(
                        format!("{marker} {text}"),
                        font.clone(),
                        color32(color),
                    );
                    ui.label(job);
                }
            });
    });

    if modal.backdrop_response.clicked() && choice.is_none() {
        choice = Some(PreviewChoice::Cancel);
    }
    choice
}

// Notifications ----------------------------------------------------------

/// Draw transient notifications in the bottom-right corner.
pub fn notifications(ctx: &Context, app: &mut Application, theme: &Theme) {
    let messages = app.notifications().to_vec();
    if messages.is_empty() {
        return;
    }
    let mut dismiss = None;
    Area::new(Id::new("notifications"))
        .order(egui::Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -36.0))
        .show(ctx, |ui| {
            ui.set_max_width(440.0);
            for (index, notification) in messages.iter().enumerate().rev().take(5) {
                let color = level_color(notification.level, theme);
                Frame::new()
                    .fill(color32_alpha(theme.colors.panel, 248))
                    .stroke(Stroke::new(1.0_f32, color))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(level_icon(notification.level))
                                    .size(11.0)
                                    .color(color),
                            );
                            ui.label(
                                RichText::new(truncate_middle(&notification.message, 90))
                                    .size(11.0)
                                    .color(color32(theme.colors.foreground)),
                            );
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("\u{00D7}")
                                            .size(10.0)
                                            .color(color32(theme.colors.muted)),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                dismiss = Some(index);
                            }
                        });
                    });
                ui.add_space(4.0);
            }
        });
    if let Some(index) = dismiss {
        app.dismiss_notification(index);
    }
}

fn level_color(level: NotificationLevel, theme: &Theme) -> Color32 {
    let color = match level {
        NotificationLevel::Info => theme.colors.info,
        NotificationLevel::Success => theme.colors.success,
        NotificationLevel::Warning => theme.colors.warning,
        NotificationLevel::Error => theme.colors.error,
    };
    color32(color)
}

fn level_icon(level: NotificationLevel) -> &'static str {
    match level {
        NotificationLevel::Info => "\u{2139}",
        NotificationLevel::Success => "\u{2713}",
        NotificationLevel::Warning => "\u{26A0}",
        NotificationLevel::Error => "\u{2717}",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_page_request_targets_the_next_frame() {
        let ctx = Context::default();
        request_settings_page(&ctx, SettingsPage::Updates);
        let page = ctx.data(|data| data.get_temp::<SettingsPage>(Id::new("settings-page")));
        assert_eq!(page, Some(SettingsPage::Updates));
    }

    #[test]
    fn prompt_defaults_to_the_existing_name() {
        let mut state = PromptState::default();
        state.open(PromptKind::Rename {
            path: PathBuf::from("/project/src/main.rs"),
        });
        assert_eq!(state.text, "main.rs");
        assert!(state.is_open());
        state.close();
        assert!(!state.is_open());
    }

    #[test]
    fn prompt_rejects_empty_and_absolute_names() {
        assert!(validate_name("").is_err());
        assert!(validate_name("..").is_err());
        assert!(validate_name("/etc/passwd").is_err());
        assert!(validate_name("src/new.rs").is_ok());
    }

    #[test]
    fn run_with_arguments_splits_the_text() {
        let action = build_prompt_action(
            &PromptKind::RunWithArgs {
                source: PathBuf::from("/project/main.py"),
            },
            "--flag \"two words\"",
        )
        .unwrap();
        match action {
            PromptAction::RunWithArgs { arguments, .. } => {
                assert_eq!(arguments, vec!["--flag", "two words"]);
            }
            other => panic!("unexpected action: {other:?}"),
        }
    }

    #[test]
    fn replace_prompt_keeps_the_replacement() {
        let action = build_prompt_action(
            &PromptKind::ReplaceAll {
                replacement: "new".to_string(),
                files: vec![("src/main.rs".to_string(), 4)],
            },
            "",
        )
        .unwrap();
        assert_eq!(
            action,
            PromptAction::ReplaceAll {
                replacement: "new".to_string()
            }
        );
    }

    #[test]
    fn clone_prompt_prefills_and_validates_the_url() {
        let kind = PromptKind::CloneRepository {
            url: "https://example.com/repo.git".to_string(),
        };
        let mut state = PromptState::default();
        state.open(kind.clone());
        assert_eq!(state.text, "https://example.com/repo.git");

        assert!(build_prompt_action(&kind, "   ").is_err());
        assert!(build_prompt_action(&kind, "-upload-pack=evil").is_err());
        assert_eq!(
            build_prompt_action(&kind, "  git@example.com:user/repo.git  ").unwrap(),
            PromptAction::CloneRepository {
                url: "git@example.com:user/repo.git".to_string()
            }
        );
    }
}
