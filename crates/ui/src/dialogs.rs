//! Find bar, prompts, settings, shortcut help, about and notifications.
//!
//! Dialogs are projections of application state. Confirmed actions are
//! returned to the shell, which calls the application core; the dialogs never
//! touch files or configuration on their own.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use egui::{
    Align, Align2, Area, Button, Color32, ComboBox, Context, DragValue, Frame, Grid, Id, Key,
    Layout, Modal, RichText, ScrollArea, Stroke, TextEdit, Ui,
};
use tavryne_app::{
    AppRequest, Application, CURRENT_VERSION, CodeRunState, DOCUMENTATION_URL, FormatPreview,
    NotificationLevel, Overlay, TabId, UpdateState, UpdateStatus,
};
use tavryne_commands::Category;
use tavryne_config::{LineEndingSetting, Settings};
use tavryne_theme::Theme;

use crate::design;
use crate::icons;
use crate::util::{color32, color32_alpha, split_arguments, truncate_middle};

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
                .font(design::mono(design::FIND_FONT))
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
                design::mono(10.5),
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
                design::mono(9.5),
                muted,
            );
            ui.add(
                TextEdit::singleline(&mut replacement)
                    .hint_text("Replace with")
                    .desired_width(190.0)
                    .font(design::mono(design::FIND_FONT))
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    Apply,
    Close,
    InstallCodeRun,
    CheckForUpdates,
    InstallUpdate,
}

/// Draw the settings dialog over a draft copy of the settings.
pub fn settings_modal(
    ctx: &Context,
    draft: &mut Settings,
    theme_names: &[String],
    theme: &Theme,
    code_run: &CodeRunState,
    update: &UpdateState,
) -> Option<SettingsAction> {
    let mut action = None;
    let modal = Modal::new(Id::new("settings-dialog")).show(ctx, |ui| {
        ui.set_width(640.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Settings")
                    .strong()
                    .size(14.0)
                    .color(color32(theme.colors.foreground)),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Cancel").clicked() {
                    action = Some(SettingsAction::Close);
                }
                if ui.button("Apply").clicked() {
                    action = Some(SettingsAction::Apply);
                }
            });
        });
        ui.separator();

        ScrollArea::vertical()
            .id_salt("settings-scroll")
            .max_height(520.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                section(ui, "Editor", |ui| {
                    Grid::new("settings-editor")
                        .num_columns(2)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            labeled(ui, "Font size", |ui| {
                                ui.add(
                                    DragValue::new(&mut draft.editor.font_size)
                                        .range(6.0..=72.0)
                                        .speed(0.5)
                                        .suffix(" pt"),
                                );
                            });
                            labeled(ui, "Tab size", |ui| {
                                ui.add(
                                    DragValue::new(&mut draft.editor.tab_size)
                                        .range(1..=16)
                                        .speed(0.2),
                                );
                            });
                            labeled(ui, "Wrap column", |ui| {
                                ui.add(
                                    DragValue::new(&mut draft.editor.max_width)
                                        .range(20..=500)
                                        .speed(1.0),
                                );
                            });
                            labeled(ui, "Line endings", |ui| {
                                ComboBox::from_id_salt("settings-line-ending")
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
                            });
                        });
                    ui.add_space(2.0);
                    ui.checkbox(&mut draft.editor.insert_spaces, "Insert spaces for tabs");
                    ui.checkbox(&mut draft.editor.auto_indent, "Auto indent");
                    ui.checkbox(
                        &mut draft.editor.auto_indent_pasted_blocks,
                        "Auto indent pasted blocks",
                    );
                    ui.checkbox(&mut draft.editor.auto_close_brackets, "Auto close brackets");
                    ui.checkbox(&mut draft.editor.auto_close_quotes, "Auto close quotes");
                    ui.checkbox(&mut draft.editor.word_wrap, "Word wrap");
                    ui.checkbox(&mut draft.editor.line_numbers, "Line numbers");
                    ui.checkbox(
                        &mut draft.editor.highlight_current_line,
                        "Highlight current line",
                    );
                    ui.checkbox(&mut draft.editor.bracket_matching, "Bracket matching");
                    ui.checkbox(&mut draft.editor.cursor_blink, "Blinking cursor");
                    ui.checkbox(&mut draft.editor.format_on_save, "Format on save");
                    ui.checkbox(
                        &mut draft.editor.trim_trailing_whitespace,
                        "Trim trailing whitespace",
                    );
                    ui.checkbox(
                        &mut draft.editor.insert_final_newline,
                        "Insert final newline",
                    );
                });

                section(ui, "Appearance", |ui| {
                    Grid::new("settings-appearance")
                        .num_columns(2)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            labeled(ui, "Theme", |ui| {
                                ComboBox::from_id_salt("settings-theme")
                                    .selected_text(&draft.appearance.theme)
                                    .show_ui(ui, |ui| {
                                        for name in theme_names {
                                            ui.selectable_value(
                                                &mut draft.appearance.theme,
                                                name.clone(),
                                                name,
                                            );
                                        }
                                    });
                            });
                            labeled(ui, "UI scale", |ui| {
                                ui.add(
                                    egui::Slider::new(&mut draft.appearance.ui_scale, 0.5..=3.0)
                                        .step_by(0.05),
                                );
                            });
                        });
                    ui.checkbox(&mut draft.appearance.show_sidebar, "Show sidebar");
                    ui.checkbox(&mut draft.appearance.show_status_bar, "Show status bar");
                });

                section(ui, "Files", |ui| {
                    ui.checkbox(&mut draft.files.show_hidden, "Show hidden files");
                    ui.checkbox(
                        &mut draft.files.respect_gitignore,
                        "Respect .gitignore and ignore files",
                    );
                    ui.checkbox(&mut draft.files.auto_save, "Auto save");
                    ui.checkbox(&mut draft.files.watch_files, "Watch files for changes");
                    Grid::new("settings-files")
                        .num_columns(2)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            labeled(ui, "Auto save delay", |ui| {
                                ui.add(
                                    DragValue::new(&mut draft.files.auto_save_delay_ms)
                                        .range(100..=60_000)
                                        .speed(10.0)
                                        .suffix(" ms"),
                                );
                            });
                            labeled(ui, "Maximum file size", |ui| {
                                let mut mebibytes = (draft.files.max_file_size as f64
                                    / (1024.0 * 1024.0))
                                    .max(0.001);
                                if ui
                                    .add(
                                        DragValue::new(&mut mebibytes)
                                            .range(0.001..=1024.0)
                                            .speed(0.5)
                                            .suffix(" MiB"),
                                    )
                                    .changed()
                                {
                                    draft.files.max_file_size =
                                        (mebibytes * 1024.0 * 1024.0) as u64;
                                }
                            });
                        });
                });

                section(ui, "Search", |ui| {
                    ui.checkbox(&mut draft.search.case_sensitive, "Match case");
                    ui.checkbox(&mut draft.search.whole_word, "Whole word");
                    ui.checkbox(&mut draft.search.regex, "Regular expressions");
                    ui.checkbox(&mut draft.search.respect_gitignore, "Respect ignore files");
                    ui.checkbox(&mut draft.search.include_hidden, "Include hidden files");
                    Grid::new("settings-search")
                        .num_columns(2)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            labeled(ui, "Maximum results", |ui| {
                                ui.add(
                                    DragValue::new(&mut draft.search.max_results)
                                        .range(1..=100_000)
                                        .speed(50.0),
                                );
                            });
                        });
                });

                section(ui, "Terminal", |ui| {
                    Grid::new("settings-terminal")
                        .num_columns(2)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            labeled(ui, "Font size", |ui| {
                                ui.add(
                                    DragValue::new(&mut draft.terminal.font_size)
                                        .range(6.0..=72.0)
                                        .speed(0.5)
                                        .suffix(" pt"),
                                );
                            });
                            labeled(ui, "Scrollback", |ui| {
                                ui.add(
                                    DragValue::new(&mut draft.terminal.scrollback)
                                        .range(100..=1_000_000)
                                        .speed(100.0)
                                        .suffix(" lines"),
                                );
                            });
                            labeled(ui, "Shell", |ui| {
                                let mut shell = draft.terminal.shell.clone().unwrap_or_default();
                                if ui
                                    .add(
                                        TextEdit::singleline(&mut shell)
                                            .hint_text("System default")
                                            .desired_width(260.0),
                                    )
                                    .changed()
                                {
                                    draft.terminal.shell = if shell.trim().is_empty() {
                                        None
                                    } else {
                                        Some(shell)
                                    };
                                }
                            });
                        });
                    ui.checkbox(&mut draft.terminal.cursor_blink, "Blinking cursor");
                });

                section(ui, "Tools", |ui| {
                    ui.checkbox(
                        &mut draft.tools.coderun.enabled,
                        "Enable CodeRun integration",
                    );
                    Grid::new("settings-tools")
                        .num_columns(2)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            labeled(ui, "CodeRun executable", |ui| {
                                ui.add(
                                    TextEdit::singleline(&mut draft.tools.coderun.executable)
                                        .desired_width(260.0),
                                );
                            });
                        });
                    ui.checkbox(
                        &mut draft.tools.coderun.auto_detect,
                        "Find CodeRun on PATH automatically",
                    );
                    ui.checkbox(
                        &mut draft.tools.coderun.auto_install,
                        "Install CodeRun automatically when it is missing",
                    );
                    ui.checkbox(&mut draft.tools.coderun.quiet, "Run quietly");
                    ui.checkbox(&mut draft.tools.coderun.time, "Report execution time");
                    ui.checkbox(
                        &mut draft.tools.formatter.external,
                        "Allow external formatters (rustfmt, clang-format, …)",
                    );
                });

                section(ui, "CodeRun", |ui| {
                    ui.label(RichText::new(code_run.label()).size(11.5).color(color32(
                        if code_run.install.is_some() {
                            theme.colors.success
                        } else {
                            theme.colors.muted
                        },
                    )));
                    if let Some(install) = &code_run.install {
                        ui.label(
                            RichText::new(install.executable().display().to_string())
                                .size(10.5)
                                .color(color32(theme.colors.muted)),
                        );
                    }
                    if let Some(error) = &code_run.last_error {
                        ui.label(
                            RichText::new(error)
                                .size(10.5)
                                .color(color32(theme.colors.error)),
                        );
                    }
                    if ui
                        .add_enabled(
                            !code_run.installing,
                            egui::Button::new(if code_run.installing {
                                "Installing…"
                            } else {
                                "Install or Update CodeRun…"
                            }),
                        )
                        .clicked()
                    {
                        action = Some(SettingsAction::InstallCodeRun);
                    }
                    ui.label(
                        RichText::new(
                            "Downloads the latest verified CodeRun release for this platform.",
                        )
                        .size(10.0)
                        .color(color32(theme.colors.muted)),
                    );
                });

                section(ui, "Updates", |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Tavryne Code {CURRENT_VERSION}"))
                                .size(11.5)
                                .color(color32(theme.colors.foreground)),
                        );
                        ui.label(
                            RichText::new(update.label())
                                .size(10.5)
                                .color(update_color(update, theme)),
                        );
                    });

                    if let Some((downloaded, total)) = update.progress {
                        if total > 0 {
                            ui.add(
                                egui::ProgressBar::new(
                                    (downloaded as f32 / total as f32).clamp(0.0, 1.0),
                                )
                                .desired_width(300.0)
                                .show_percentage(),
                            );
                        }
                    }

                    ui.horizontal(|ui| {
                        let checking = update.status == UpdateStatus::Checking;
                        if ui
                            .add_enabled(
                                !update.is_busy(),
                                Button::new(if checking {
                                    "Checking…"
                                } else {
                                    "Check for Updates"
                                }),
                            )
                            .clicked()
                        {
                            action = Some(SettingsAction::CheckForUpdates);
                        }
                        if update.status == UpdateStatus::Available {
                            let label = match update.latest_version.as_deref() {
                                Some(version) => format!("Update to v{version}"),
                                None => "Update".to_string(),
                            };
                            if ui
                                .add(
                                    Button::new(label).fill(color32_alpha(theme.colors.accent, 40)),
                                )
                                .clicked()
                            {
                                action = Some(SettingsAction::InstallUpdate);
                            }
                        }
                    });

                    if let Some(error) = &update.error {
                        ui.label(
                            RichText::new(error)
                                .size(10.5)
                                .color(color32(theme.colors.error)),
                        );
                    }
                    if update.status == UpdateStatus::Available {
                        if let Some(version) = &update.latest_version {
                            ui.label(
                                RichText::new(format!(
                                    "Downloads the verified {version} release for this platform."
                                ))
                                .size(10.0)
                                .color(color32(theme.colors.muted)),
                            );
                        }
                    }

                    ui.checkbox(
                        &mut draft.updates.check_on_startup,
                        "Check for updates on startup",
                    );
                });

                section(ui, "Session", |ui| {
                    ui.checkbox(
                        &mut draft.session.restore_workspace,
                        "Reopen the last workspace",
                    );
                    ui.checkbox(
                        &mut draft.session.restore_open_files,
                        "Reopen previously open files",
                    );
                    Grid::new("settings-session")
                        .num_columns(2)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            labeled(ui, "Recent entries", |ui| {
                                ui.add(
                                    DragValue::new(&mut draft.session.recent_limit).range(1..=50),
                                );
                            });
                        });
                });
            });
    });

    if modal.backdrop_response.clicked() {
        action = Some(SettingsAction::Close);
    }
    action
}

fn update_color(update: &UpdateState, theme: &Theme) -> Color32 {
    match update.status {
        UpdateStatus::Available | UpdateStatus::Installed => color32(theme.colors.success),
        UpdateStatus::Downloading | UpdateStatus::Installing => color32(theme.colors.accent),
        UpdateStatus::Failed => color32(theme.colors.error),
        _ => color32(theme.colors.muted),
    }
}

fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::CollapsingHeader::new(
        RichText::new(title)
            .strong()
            .size(12.5)
            .color(ui.visuals().text_color()),
    )
    .default_open(true)
    .show(ui, add);
    ui.add_space(4.0);
}

fn labeled(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.label(RichText::new(label).size(11.5));
    add(ui);
    ui.end_row();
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
