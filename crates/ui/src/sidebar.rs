//! The explorer and workspace-search sidebar.
//!
//! The sidebar is a projection of application state. It reads a flattened
//! snapshot of the file tree and the last search results, then emits a
//! [`SidebarAction`] for the shell to apply. It never holds a borrow of the
//! workspace or the application across a call that could mutate them.

use std::path::{Path, PathBuf};

use egui::text::LayoutJob;
use egui::{
    Align, Align2, Button, Color32, Label, Layout, Pos2, Rect, RichText, ScrollArea, Sense,
    TextEdit, TextFormat, Ui, Vec2,
};
use tavryne_app::{Application, SearchStatus, SidebarView, TabId, Workspace};
use tavryne_filesystem::{GitFileStatus, GitStatus, SearchMatch};
use tavryne_theme::Theme;

use crate::design;
use crate::git::{self, GitUiAction};
use crate::icons;
use crate::util::{color32, relative_display, truncate_middle};

/// A request produced by the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidebarAction {
    OpenFile(PathBuf),
    OpenTab(TabId),
    OpenFolder,
    CloneRepository,
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
    Delete(PathBuf),
    Refresh,
    RefreshGit,
    CopyPath(PathBuf),
    ReplaceAll,
    OpenMatch(SearchMatch),
    Git(GitUiAction),
}

const MAX_TREE_ROWS: usize = 4_000;
const MAX_TREE_DEPTH: usize = 32;
const MAX_SEARCH_ROWS: usize = 1_000;
const ROW_HEIGHT: f32 = design::TREE_ROW_HEIGHT;
const HEADER_HEIGHT: f32 = 20.0;

struct TreeRow {
    path: PathBuf,
    name: String,
    depth: usize,
    is_dir: bool,
    expanded: bool,
}

/// Draw the sidebar.
pub fn show(ui: &mut Ui, app: &mut Application, theme: &Theme) -> Option<SidebarAction> {
    let mut action = None;
    ui.add_space(design::EXPLORER_PADDING);
    header(ui, app, theme, &mut action);

    match app.sidebar() {
        SidebarView::Explorer => explorer(ui, app, theme, &mut action),
        SidebarView::Search => search(ui, app, theme, &mut action),
        SidebarView::Git => git(ui, app, theme, &mut action),
    }

    action
}

fn header(ui: &mut Ui, app: &Application, theme: &Theme, action: &mut Option<SidebarAction>) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, HEADER_HEIGHT), Sense::hover());
    let painter = ui.painter_at(rect);
    let muted = color32(theme.colors.muted);
    let title = match app.sidebar() {
        SidebarView::Explorer => "EXPLORER",
        SidebarView::Search => "SEARCH",
        SidebarView::Git => "SOURCE CONTROL",
    };
    design::tracked_text(
        &painter,
        Pos2::new(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        &design::mono(design::EXPLORER_HEADER_FONT),
        muted,
        design::EXPLORER_HEADER_FONT * 0.12,
    );

    // The reference ends the header with a quiet ellipsis. It doubles as the
    // refresh affordance so the chrome stays uncluttered.
    let ellipsis = Rect::from_center_size(
        Pos2::new(rect.right() - 18.0, rect.center().y),
        Vec2::new(20.0, 18.0),
    );
    let response = ui.interact(ellipsis, ui.id().with("explorer-refresh"), Sense::click());
    painter.text(
        ellipsis.center(),
        Align2::CENTER_CENTER,
        "\u{00B7}\u{00B7}\u{00B7}",
        design::mono(9.5),
        if response.hovered() {
            color32(theme.colors.foreground)
        } else {
            muted
        },
    );
    if response.on_hover_text("Refresh").clicked() {
        *action = Some(match app.sidebar() {
            SidebarView::Git => SidebarAction::RefreshGit,
            _ => SidebarAction::Refresh,
        });
    }
}

fn explorer(ui: &mut Ui, app: &mut Application, theme: &Theme, action: &mut Option<SidebarAction>) {
    let Some(root) = app
        .workspace()
        .map(|workspace| workspace.root().to_path_buf())
    else {
        empty_workspace(ui, theme, action);
        return;
    };

    let root_name = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string());

    open_editors(ui, app, theme, action);
    let root_git = app.git_status_for(&root);

    let rows = {
        let Some(workspace) = app.workspace_mut() else {
            return;
        };
        let mut rows = Vec::new();
        collect_rows(workspace, &root, 0, &mut rows);
        rows
    };

    // The root row is always visible and always open in the reference.
    let (root_rect, root_response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
    if root_response.hovered() {
        ui.painter()
            .rect_filled(root_rect, 0.0, design::hover_overlay());
    }
    let painter = ui.painter_at(root_rect);
    let muted = color32(theme.colors.muted);
    let text = color32(theme.colors.foreground);
    icons::chevron(
        &painter,
        Rect::from_center_size(
            Pos2::new(
                root_rect.left() + design::TREE_PADDING_START + design::TREE_CHEVRON * 0.5,
                root_rect.center().y,
            ),
            Vec2::splat(design::TREE_CHEVRON),
        ),
        muted,
        true,
    );
    design::tracked_text(
        &painter,
        Pos2::new(
            root_rect.left() + design::TREE_PADDING_START + design::TREE_CHEVRON + 5.0,
            root_rect.center().y,
        ),
        Align2::LEFT_CENTER,
        &root_name.to_uppercase(),
        &design::mono(design::TREE_ROOT_FONT),
        text,
        design::TREE_ROOT_FONT * 0.1,
    );
    if let Some(status) = root_git {
        painter.text(
            Pos2::new(root_rect.right() - 10.0, root_rect.center().y),
            Align2::RIGHT_CENTER,
            status.letter().to_string(),
            design::mono(design::TREE_STATUS_FONT),
            git::status_color(theme, status),
        );
    }
    let root_response = match root_git {
        Some(status) => root_response.on_hover_text(format!(
            "{}\n{} change in this folder",
            root.display(),
            status.label()
        )),
        None => root_response,
    };
    if root_response.clicked() {
        if let Some(workspace) = app.workspace_mut() {
            workspace.toggle_expanded(&root);
        }
    }
    root_response.context_menu(|ui| {
        if ui.button("New File\u{2026}").clicked() {
            *action = Some(SidebarAction::NewFile(root.clone()));
            ui.close();
        }
        if ui.button("New Folder\u{2026}").clicked() {
            *action = Some(SidebarAction::NewFolder(root.clone()));
            ui.close();
        }
        if ui.button("Refresh").clicked() {
            *action = Some(SidebarAction::Refresh);
            ui.close();
        }
        if app.git_is_repository() {
            ui.separator();
            if ui.button("Branches\u{2026}").clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::OpenBranches));
                ui.close();
            }
            if ui.button("View History").clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::OpenHistory));
                ui.close();
            }
            if ui.button("Refresh Git Status").clicked() {
                *action = Some(SidebarAction::RefreshGit);
                ui.close();
            }
        }
    });

    ScrollArea::vertical()
        .id_salt("explorer-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if rows.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    RichText::new("This folder is empty")
                        .italics()
                        .size(10.5)
                        .color(muted),
                );
            }
            for row in &rows {
                let response = tree_row(ui, row, theme, app.git_status_for(&row.path));
                if response.clicked() {
                    if row.is_dir {
                        if let Some(workspace) = app.workspace_mut() {
                            workspace.toggle_expanded(&row.path);
                        }
                    } else {
                        *action = Some(SidebarAction::OpenFile(row.path.clone()));
                    }
                }
                response.context_menu(|ui| {
                    if !row.is_dir && ui.button("Open").clicked() {
                        *action = Some(SidebarAction::OpenFile(row.path.clone()));
                        ui.close();
                    }
                    if row.is_dir {
                        if ui.button("New File\u{2026}").clicked() {
                            *action = Some(SidebarAction::NewFile(row.path.clone()));
                            ui.close();
                        }
                        if ui.button("New Folder\u{2026}").clicked() {
                            *action = Some(SidebarAction::NewFolder(row.path.clone()));
                            ui.close();
                        }
                        if ui.button("Refresh").clicked() {
                            *action = Some(SidebarAction::Refresh);
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Copy Path").clicked() {
                        *action = Some(SidebarAction::CopyPath(row.path.clone()));
                        ui.close();
                    }
                    if ui.button("Rename\u{2026}").clicked() {
                        *action = Some(SidebarAction::Rename(row.path.clone()));
                        ui.close();
                    }
                    if ui.button("Delete\u{2026}").clicked() {
                        *action = Some(SidebarAction::Delete(row.path.clone()));
                        ui.close();
                    }
                });
            }
        });
}

fn empty_workspace(ui: &mut Ui, theme: &Theme, action: &mut Option<SidebarAction>) {
    let muted = color32(theme.colors.muted);
    ui.add_space(18.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new("No folder open").size(10.5).color(muted));
        ui.add_space(6.0);
        if ui
            .add(egui::Button::new(RichText::new("Open Folder\u{2026}").size(10.5)).frame(false))
            .clicked()
        {
            *action = Some(SidebarAction::OpenFolder);
        }
        if ui
            .add(egui::Button::new(RichText::new("New File").size(10.5)).frame(false))
            .clicked()
        {
            *action = Some(SidebarAction::NewFile(PathBuf::new()));
        }
    });
}

fn collect_rows(
    workspace: &mut Workspace,
    directory: &Path,
    depth: usize,
    rows: &mut Vec<TreeRow>,
) {
    if depth > MAX_TREE_DEPTH || rows.len() >= MAX_TREE_ROWS {
        return;
    }
    if !workspace.is_expanded(directory) {
        return;
    }
    let children = match workspace.children(directory) {
        Ok(children) => children.to_vec(),
        Err(error) => {
            log::debug!("could not list {}: {error}", directory.display());
            return;
        }
    };
    for entry in children {
        if rows.len() >= MAX_TREE_ROWS {
            break;
        }
        let is_dir = entry.is_dir();
        let expanded = is_dir && workspace.is_expanded(&entry.path);
        rows.push(TreeRow {
            path: entry.path.clone(),
            name: entry.name.clone(),
            depth,
            is_dir,
            expanded,
        });
        if is_dir {
            collect_rows(workspace, &entry.path, depth + 1, rows);
        }
    }
}

fn tree_row(ui: &mut Ui, row: &TreeRow, theme: &Theme, git: Option<GitStatus>) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::click());
    let painter = ui.painter_at(rect);
    if response.hovered() {
        painter.rect_filled(rect, 0.0, design::hover_overlay());
    }

    let font = design::mono(design::TREE_FONT);
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let indent = design::TREE_PADDING_START + (row.depth as f32 + 1.0) * design::TREE_INDENT;
    let glyph_x = rect.left() + indent;

    if row.is_dir {
        icons::chevron(
            &painter,
            Rect::from_center_size(
                Pos2::new(glyph_x + design::TREE_CHEVRON * 0.5, rect.center().y),
                Vec2::splat(design::TREE_CHEVRON),
            ),
            muted,
            row.expanded,
        );
    } else {
        icons::file_glyph(
            &painter,
            Rect::from_center_size(
                Pos2::new(glyph_x + design::TREE_FILE_GLYPH.x * 0.5, rect.center().y),
                design::TREE_FILE_GLYPH,
            ),
            muted,
        );
    }

    let glyph_width = if row.is_dir {
        design::TREE_CHEVRON
    } else {
        design::TREE_FILE_GLYPH.x
    };
    let name_x = glyph_x + glyph_width + 5.0;
    let status_width = if git.is_some() { 18.0 } else { 10.0 };
    let available = (rect.right() - name_x - status_width).max(0.0);
    let char_width = ui.fonts(|fonts| fonts.glyph_width(&font, 'M')).max(1.0);
    let max_chars = (available / char_width).floor().max(1.0) as usize;
    let name = truncate_middle(&row.name, max_chars.max(3));
    painter.text(
        Pos2::new(name_x, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        font,
        if row.is_dir { muted } else { foreground },
    );

    if let Some(status) = git {
        painter.text(
            Pos2::new(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            status.letter().to_string(),
            design::mono(design::TREE_STATUS_FONT),
            git::status_color(theme, status),
        );
    }

    match git {
        Some(status) => {
            response.on_hover_text(format!("{}\n{}", row.path.display(), status.label()))
        }
        None => response.on_hover_text(row.path.display().to_string()),
    }
}

fn open_editors(ui: &mut Ui, app: &Application, theme: &Theme, action: &mut Option<SidebarAction>) {
    let entries: Vec<(TabId, String, bool, Option<GitStatus>)> = app
        .tabs()
        .iter()
        .filter_map(|tab| {
            let path = tab.path()?;
            Some((
                tab.id(),
                tab.title(),
                tab.is_dirty(),
                app.git_status_for(path),
            ))
        })
        .collect();
    if entries.is_empty() {
        return;
    }

    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let accent = color32(theme.colors.accent);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(
            RichText::new("OPEN EDITORS")
                .monospace()
                .size(8.5)
                .color(muted),
        );
        ui.label(
            RichText::new(entries.len().to_string())
                .monospace()
                .size(8.5)
                .color(muted),
        );
    });
    ui.add_space(2.0);

    for (id, title, dirty, status) in entries.iter().take(10) {
        ui.horizontal(|ui| {
            ui.set_min_height(ROW_HEIGHT);
            ui.spacing_mut().item_spacing.x = 5.0;
            match status {
                Some(status) => {
                    ui.label(
                        RichText::new(status.letter().to_string())
                            .monospace()
                            .size(design::TREE_STATUS_FONT)
                            .color(git::status_color(theme, *status)),
                    );
                }
                None => {
                    ui.add_space(design::TREE_STATUS_FONT);
                }
            }
            let label = ui.add(
                Label::new(
                    RichText::new(truncate_middle(title, 34))
                        .monospace()
                        .size(design::TREE_FONT)
                        .color(if *dirty { accent } else { foreground }),
                )
                .sense(Sense::click()),
            );
            if label.clicked() {
                *action = Some(SidebarAction::OpenTab(*id));
            }
            if *dirty {
                ui.label(RichText::new("\u{25CF}").size(7.0).color(accent));
            }
            label.on_hover_text(title);
        });
    }
    if entries.len() > 10 {
        ui.label(
            RichText::new(format!("\u{2026} and {} more", entries.len() - 10))
                .size(9.0)
                .color(muted),
        );
    }
    ui.add_space(4.0);
    ui.separator();
}

fn git(ui: &mut Ui, app: &mut Application, theme: &Theme, action: &mut Option<SidebarAction>) {
    let Some(_workspace_root) = app
        .workspace()
        .map(|workspace| workspace.root().to_path_buf())
    else {
        empty_workspace(ui, theme, action);
        return;
    };

    let statuses = app.git_statuses();
    let repository = statuses.root.clone();
    let branch = statuses.branch.clone();
    let detached = statuses.detached;
    let upstream = statuses.upstream.clone();
    let ahead = statuses.ahead;
    let behind = statuses.behind;
    let operation = statuses
        .operation
        .map(|operation| operation.label().to_string());
    let staged: Vec<(PathBuf, GitFileStatus)> = statuses
        .staged_files()
        .map(|(path, status)| (path.clone(), *status))
        .collect();
    let unstaged: Vec<(PathBuf, GitFileStatus)> = statuses
        .unstaged_files()
        .map(|(path, status)| (path.clone(), *status))
        .collect();

    let status_error = app.git_status_error().map(str::to_string);
    let operation_error = app.git_error().map(str::to_string);
    let task = app.git_task().map(|task| task.label().to_string());
    let busy = app.git_busy();
    let mut message = app.git_commit_message().to_string();
    let mut amend = app.git_amend();
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let warning = color32(theme.colors.warning);
    let error_color = color32(theme.colors.error);

    let Some(root) = repository else {
        ui.add_space(6.0);
        ui.label(
            RichText::new("No Git repository in this folder.")
                .size(10.5)
                .color(muted),
        );
        if let Some(error) = &status_error {
            ui.add_space(2.0);
            ui.label(RichText::new(error).size(9.5).color(muted));
        }
        ui.add_space(8.0);
        if ui
            .add(Button::new(
                RichText::new("Initialize Repository").size(10.5),
            ))
            .clicked()
        {
            *action = Some(SidebarAction::Git(GitUiAction::Init));
        }
        if ui
            .add(Button::new(
                RichText::new("Clone Repository\u{2026}").size(10.5),
            ))
            .clicked()
        {
            *action = Some(SidebarAction::CloneRepository);
        }
        return;
    };

    ScrollArea::vertical()
        .id_salt("source-control-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;

            // Branch header. Clicking it opens the branch picker.
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(11.0), Sense::hover());
                icons::git(ui.painter(), icon_rect, muted);
                let label = branch.clone().unwrap_or_else(|| {
                    if detached {
                        "Detached HEAD".to_string()
                    } else {
                        "No branch".to_string()
                    }
                });
                let response = ui
                    .add(
                        Label::new(
                            RichText::new(label)
                                .monospace()
                                .size(10.5)
                                .color(foreground),
                        )
                        .sense(Sense::click()),
                    )
                    .on_hover_text("Switch branch");
                if response.clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::OpenBranches));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(Button::new(RichText::new("\u{21BB}").size(10.0)).frame(false))
                        .on_hover_text("Refresh source control")
                        .clicked()
                    {
                        *action = Some(SidebarAction::RefreshGit);
                    }
                    if ui
                        .add(Button::new(RichText::new("History").size(9.5)).frame(false))
                        .on_hover_text("View commit history")
                        .clicked()
                    {
                        *action = Some(SidebarAction::Git(GitUiAction::OpenHistory));
                    }
                });
            });

            // Sync controls.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if upstream.is_some() {
                    ui.label(
                        RichText::new(format!("\u{2191}{ahead} \u{2193}{behind}"))
                            .monospace()
                            .size(9.0)
                            .color(muted),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut button = |ui: &mut Ui, label: &str, hint: &str, next: GitUiAction| {
                        if ui
                            .add_enabled(
                                !busy,
                                Button::new(RichText::new(label).size(9.0)).frame(false),
                            )
                            .on_hover_text(hint)
                            .clicked()
                        {
                            *action = Some(SidebarAction::Git(next));
                        }
                    };
                    button(ui, "Sync", "Pull then push", GitUiAction::Sync);
                    button(ui, "Push", "Push commits", GitUiAction::Push);
                    button(ui, "Pull", "Pull remote commits", GitUiAction::Pull);
                    button(ui, "Fetch", "Fetch remote updates", GitUiAction::Fetch);
                });
            });

            if let Some(operation) = &operation {
                ui.label(
                    RichText::new(format!("{operation} in progress"))
                        .size(9.5)
                        .color(warning),
                );
            }
            if let Some(task) = &task {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(task).size(9.5).color(muted));
                });
            }

            // Commit message and action.
            ui.add_space(2.0);
            let response = ui.add(
                TextEdit::multiline(&mut message)
                    .hint_text("Message (Ctrl+Enter to commit)")
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .font(design::mono(10.0)),
            );
            if response.changed() {
                app.set_git_commit_message(message.clone());
            }
            if response.has_focus()
                && ui.input(|input| {
                    input.key_pressed(egui::Key::Enter)
                        && (input.modifiers.ctrl || input.modifiers.command)
                })
            {
                *action = Some(SidebarAction::Git(GitUiAction::Commit));
            }

            ui.horizontal(|ui| {
                if ui.checkbox(&mut amend, "Amend").changed() {
                    *action = Some(SidebarAction::Git(GitUiAction::SetAmend(amend)));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let enabled = !busy && (!staged.is_empty() || amend);
                    if ui
                        .add_enabled(enabled, Button::new(RichText::new("Commit").size(10.0)))
                        .on_hover_text("Commit staged changes")
                        .clicked()
                    {
                        *action = Some(SidebarAction::Git(GitUiAction::Commit));
                    }
                });
            });

            if let Some(error) = &operation_error {
                ui.label(RichText::new(error).size(9.5).color(error_color));
            }

            // Unstaged changes.
            ui.add_space(6.0);
            section_header(
                ui,
                theme,
                &format!("CHANGES  {}", unstaged.len()),
                !unstaged.is_empty(),
                busy,
                action,
                Some((GitUiAction::StageAll, "Stage All")),
                Some((
                    GitUiAction::Discard(unstaged.iter().map(|(path, _)| path.clone()).collect()),
                    "Discard All",
                )),
            );
            if unstaged.is_empty() {
                ui.label(RichText::new("No unstaged changes.").size(9.5).color(muted));
            }
            for (path, status) in &unstaged {
                git_file_row(ui, theme, &root, path, status, false, busy, action);
            }

            // Staged changes.
            ui.add_space(6.0);
            section_header(
                ui,
                theme,
                &format!("STAGED CHANGES  {}", staged.len()),
                !staged.is_empty(),
                busy,
                action,
                Some((GitUiAction::UnstageAll, "Unstage All")),
                None,
            );
            if staged.is_empty() {
                ui.label(RichText::new("Nothing staged.").size(9.5).color(muted));
            }
            for (path, status) in &staged {
                git_file_row(ui, theme, &root, path, status, true, busy, action);
            }

            ui.add_space(8.0);
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add(Button::new(RichText::new("Branches").size(10.0)).frame(false))
                    .clicked()
                {
                    *action = Some(SidebarAction::Git(GitUiAction::OpenBranches));
                }
                if ui
                    .add(Button::new(RichText::new("History").size(10.0)).frame(false))
                    .clicked()
                {
                    *action = Some(SidebarAction::Git(GitUiAction::OpenHistory));
                }
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn section_header(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    visible: bool,
    busy: bool,
    action: &mut Option<SidebarAction>,
    primary: Option<(GitUiAction, &str)>,
    secondary: Option<(GitUiAction, &str)>,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .monospace()
                .size(8.5)
                .color(color32(theme.colors.muted)),
        );
        if !visible {
            return;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some((next, label)) = secondary {
                if ui
                    .add_enabled(
                        !busy,
                        Button::new(RichText::new(label).size(9.0)).frame(false),
                    )
                    .clicked()
                {
                    *action = Some(SidebarAction::Git(next));
                }
            }
            if let Some((next, label)) = primary {
                if ui
                    .add_enabled(
                        !busy,
                        Button::new(RichText::new(label).size(9.0)).frame(false),
                    )
                    .clicked()
                {
                    *action = Some(SidebarAction::Git(next));
                }
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn git_file_row(
    ui: &mut Ui,
    theme: &Theme,
    root: &Path,
    path: &Path,
    status: &GitFileStatus,
    staged: bool,
    busy: bool,
    action: &mut Option<SidebarAction>,
) {
    let relative = relative_display(root, path);
    let marker = if staged {
        status.staged()
    } else {
        status.unstaged()
    }
    .or_else(|| status.decoration());
    let Some(marker) = marker else {
        return;
    };
    let color = git::status_color(theme, marker);
    let foreground = color32(theme.colors.foreground);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new(marker.letter().to_string())
                .monospace()
                .size(design::TREE_STATUS_FONT)
                .color(color),
        );
        let label = ui
            .add(
                Label::new(
                    RichText::new(truncate_middle(&relative, 30))
                        .monospace()
                        .size(10.0)
                        .color(foreground),
                )
                .sense(Sense::click()),
            )
            .on_hover_text(format!("{}\n{}", path.display(), marker.label()));
        if label.clicked() {
            *action = Some(SidebarAction::OpenFile(path.to_path_buf()));
        }
        label.context_menu(|ui| {
            if ui.button("Open").clicked() {
                *action = Some(SidebarAction::OpenFile(path.to_path_buf()));
                ui.close();
            }
            if ui.button("View Diff").clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::ViewDiff {
                    path: path.to_path_buf(),
                    staged,
                }));
                ui.close();
            }
            if ui.button("View Blame").clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::ViewBlame(
                    path.to_path_buf(),
                )));
                ui.close();
            }
            if status.is_conflicted() {
                ui.menu_button("Resolve Conflicts", |ui| {
                    let resolutions = [
                        (
                            "Accept Current Change",
                            tavryne_filesystem::ConflictResolution::Ours,
                        ),
                        (
                            "Accept Incoming Change",
                            tavryne_filesystem::ConflictResolution::Theirs,
                        ),
                        (
                            "Accept Both Changes",
                            tavryne_filesystem::ConflictResolution::Both,
                        ),
                    ];
                    for (label, resolution) in resolutions {
                        if ui.button(label).clicked() {
                            *action = Some(SidebarAction::Git(GitUiAction::Resolve {
                                paths: vec![path.to_path_buf()],
                                resolution,
                            }));
                            ui.close();
                        }
                    }
                });
            }
            if staged {
                if ui.button("Unstage").clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::Unstage(vec![
                        path.to_path_buf(),
                    ])));
                    ui.close();
                }
                if ui.button("Discard Changes\u{2026}").clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::Discard(vec![
                        path.to_path_buf(),
                    ])));
                    ui.close();
                }
            } else {
                if ui.button("Stage").clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::Stage(vec![
                        path.to_path_buf(),
                    ])));
                    ui.close();
                }
                if ui.button("Discard Changes\u{2026}").clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::Discard(vec![
                        path.to_path_buf(),
                    ])));
                    ui.close();
                }
            }
        });

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if icon_action(ui, "\u{29C9}", "View diff", !busy) {
                *action = Some(SidebarAction::Git(GitUiAction::ViewDiff {
                    path: path.to_path_buf(),
                    staged,
                }));
            }
            if staged {
                if icon_action(ui, "\u{2212}", "Unstage", !busy) {
                    *action = Some(SidebarAction::Git(GitUiAction::Unstage(vec![
                        path.to_path_buf(),
                    ])));
                }
            } else {
                if icon_action(ui, "\u{21BA}", "Discard changes", !busy) {
                    *action = Some(SidebarAction::Git(GitUiAction::Discard(vec![
                        path.to_path_buf(),
                    ])));
                }
                if icon_action(ui, "\u{FF0B}", "Stage", !busy) {
                    *action = Some(SidebarAction::Git(GitUiAction::Stage(vec![
                        path.to_path_buf(),
                    ])));
                }
            }
        });
    });
}

fn icon_action(ui: &mut Ui, glyph: &str, hint: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        Button::new(RichText::new(glyph).size(9.5)).frame(false),
    )
    .on_hover_text(hint)
    .clicked()
}

fn search(ui: &mut Ui, app: &mut Application, theme: &Theme, action: &mut Option<SidebarAction>) {
    let root = app
        .workspace()
        .map(|workspace| workspace.root().to_path_buf());
    let state = app.search_state();
    let mut query = state.query.clone();
    let mut replacement = state.replacement.clone();
    let mut case_sensitive = state.case_sensitive;
    let mut whole_word = state.whole_word;
    let mut regex = state.regex;
    let mut include_hidden = state.include_hidden;
    let mut respect_gitignore = state.respect_gitignore;
    let status = state.status;
    let error = state.error.clone();
    let results = state.results.clone();
    let replacing = state.replacing;

    let mut start_search = false;
    let mut rerun = false;
    let muted = color32(theme.colors.muted);

    if root.is_none() {
        ui.add_space(4.0);
        ui.label(
            RichText::new("Open a folder to search its files.")
                .size(10.5)
                .color(muted),
        );
    }

    ui.add_space(2.0);
    let query_response = ui.add(
        TextEdit::singleline(&mut query)
            .hint_text("Search in files")
            .desired_width(f32::INFINITY)
            .font(design::mono(10.5)),
    );
    if query_response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
        start_search = true;
    }

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if ui
            .toggle_value(&mut case_sensitive, RichText::new("Aa").size(10.0))
            .on_hover_text("Match case")
            .changed()
        {
            rerun = true;
        }
        if ui
            .toggle_value(&mut whole_word, RichText::new("ab").size(10.0))
            .on_hover_text("Whole word")
            .changed()
        {
            rerun = true;
        }
        if ui
            .toggle_value(&mut regex, RichText::new(".*").size(10.0))
            .on_hover_text("Regular expression")
            .changed()
        {
            rerun = true;
        }
        if ui
            .toggle_value(&mut include_hidden, RichText::new("\u{25CF}H").size(9.5))
            .on_hover_text("Include hidden files")
            .changed()
        {
            rerun = true;
        }
        if ui
            .toggle_value(&mut respect_gitignore, RichText::new("git").size(9.5))
            .on_hover_text("Respect ignore files")
            .changed()
        {
            rerun = true;
        }
    });

    ui.add(
        TextEdit::singleline(&mut replacement)
            .hint_text("Replace with")
            .desired_width(f32::INFINITY)
            .font(design::mono(10.5)),
    );

    let has_results = results
        .as_ref()
        .map(|results| !results.is_empty())
        .unwrap_or(false);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                has_results && !replacing,
                egui::Button::new(RichText::new("Replace All").size(10.5)),
            )
            .on_hover_text("Replace every match in the workspace")
            .clicked()
        {
            *action = Some(SidebarAction::ReplaceAll);
        }
        if replacing {
            ui.spinner();
            ui.label(RichText::new("Replacing\u{2026}").size(10.0).color(muted));
        }
    });

    if status == SearchStatus::Running {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Searching\u{2026}").size(10.0).color(muted));
        });
    }
    if let Some(message) = &error {
        ui.label(
            RichText::new(message)
                .size(10.0)
                .color(color32(theme.colors.error)),
        );
    }

    if let Some(results) = &results {
        if results.is_empty() && status == SearchStatus::Done {
            ui.add_space(6.0);
            ui.label(
                RichText::new("No results")
                    .italics()
                    .size(10.5)
                    .color(muted),
            );
        } else if !results.is_empty() {
            let grouped = results.by_file();
            ui.add_space(2.0);
            ui.label(
                RichText::new(format!(
                    "{} results in {} files",
                    results.len(),
                    grouped.len()
                ))
                .size(10.0)
                .color(muted),
            );
            if results.truncated {
                ui.label(
                    RichText::new("Results were truncated")
                        .size(9.5)
                        .color(color32(theme.colors.warning)),
                );
            }
            ScrollArea::vertical()
                .id_salt("search-results")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let mut shown = 0usize;
                    'files: for (path, matches) in grouped {
                        let relative = root
                            .as_ref()
                            .map(|root| relative_display(root, &path))
                            .unwrap_or_else(|| path.display().to_string());
                        let file_name = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| relative.clone());
                        let header = format!("{}  ({})", file_name, matches.len());
                        egui::CollapsingHeader::new(
                            RichText::new(header)
                                .size(10.5)
                                .color(color32(theme.colors.foreground)),
                        )
                        .id_salt(&path)
                        .default_open(true)
                        .show(ui, |ui| {
                            for found in matches {
                                if shown >= MAX_SEARCH_ROWS {
                                    break;
                                }
                                shown += 1;
                                let response = ui
                                    .horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        ui.label(
                                            RichText::new(found.line_number().to_string())
                                                .size(9.5)
                                                .monospace()
                                                .color(muted),
                                        );
                                        let job = match_layout(found, theme);
                                        ui.add(Label::new(job).sense(Sense::click()))
                                    })
                                    .inner;
                                if response.clicked() {
                                    *action = Some(SidebarAction::OpenMatch(found.clone()));
                                }
                            }
                        });
                        if shown >= MAX_SEARCH_ROWS {
                            ui.label(
                                RichText::new("More results are not shown")
                                    .italics()
                                    .size(9.5)
                                    .color(muted),
                            );
                            break 'files;
                        }
                    }
                });
        }
    }

    // Apply edits only after every immutable borrow of the search state has
    // ended, so the sidebar can safely request a new search.
    let state = app.search_state_mut();
    let toggles_changed = state.case_sensitive != case_sensitive
        || state.whole_word != whole_word
        || state.regex != regex
        || state.include_hidden != include_hidden
        || state.respect_gitignore != respect_gitignore;
    state.query = query;
    state.replacement = replacement;
    state.case_sensitive = case_sensitive;
    state.whole_word = whole_word;
    state.regex = regex;
    state.include_hidden = include_hidden;
    state.respect_gitignore = respect_gitignore;

    if start_search || (rerun && has_results) {
        if let Err(error) = app.start_search() {
            app.notify_error(error.to_string());
        }
    }
    let _ = toggles_changed;
}

/// Build a monospace line preview with the matched span highlighted.
fn match_layout(found: &SearchMatch, theme: &Theme) -> LayoutJob {
    let text: Vec<char> = found.text.chars().collect();
    let start = found.column.min(text.len());
    let end = found.end_column.clamp(start, text.len());
    let max_chars = 160;
    let from = if text.len() <= max_chars {
        0
    } else {
        start
            .saturating_sub(48)
            .min(text.len().saturating_sub(max_chars))
    };
    let to = (from + max_chars).min(text.len());

    let font = design::mono(10.0);
    let plain = |color: Color32| TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    let foreground = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);
    let accent = color32(theme.colors.accent);

    let mut job = LayoutJob::default();
    job.wrap.max_rows = 1;
    if from > 0 {
        job.append("\u{2026}", 0.0, plain(muted));
    }
    let before: String = text[from..start.min(to)].iter().collect();
    if !before.is_empty() {
        job.append(&before, 0.0, plain(foreground));
    }
    if start >= from && start < to {
        let matched: String = text[start..end.min(to)].iter().collect();
        job.append(&matched, 0.0, plain(accent));
        let after: String = text[end.min(to)..to].iter().collect();
        if !after.is_empty() {
            job.append(&after, 0.0, plain(foreground));
        }
    } else {
        let rest: String = text[start.min(to)..to].iter().collect();
        if !rest.is_empty() {
            job.append(&rest, 0.0, plain(foreground));
        }
    }
    if to < text.len() {
        job.append("\u{2026}", 0.0, plain(muted));
    }
    if job.text.is_empty() {
        job.append(" ", 0.0, plain(foreground));
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, column: usize, end_column: usize) -> SearchMatch {
        SearchMatch {
            path: PathBuf::from("/project/src/main.rs"),
            line: 3,
            column,
            end_column,
            start_byte: 0,
            end_byte: 0,
            matched: text
                .chars()
                .skip(column)
                .take(end_column.saturating_sub(column))
                .collect(),
            text: text.to_string(),
        }
    }

    #[test]
    fn match_layout_marks_the_match() {
        let theme = Theme::default();
        let job = match_layout(&found("let needle = 1;", 4, 10), &theme);
        assert!(job.text.contains("needle"));
        assert_eq!(job.sections.len(), 3);
    }

    #[test]
    fn match_layout_windows_long_lines() {
        let theme = Theme::default();
        let line = "x".repeat(400);
        let job = match_layout(&found(&line, 300, 320), &theme);
        assert!(job.text.starts_with('\u{2026}'));
        assert!(job.text.contains("xxxxxxxxxxxxxxxxxxxx"));
        assert!(job.text.len() < 200);
    }
}
