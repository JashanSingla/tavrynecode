//! The explorer and workspace-search sidebar.
//!
//! The sidebar is a projection of application state. It reads a flattened
//! snapshot of the file tree and the last search results, then emits a
//! [`SidebarAction`] for the shell to apply. It never holds a borrow of the
//! workspace or the application across a call that could mutate them.

use std::path::{Path, PathBuf};

use egui::text::LayoutJob;
use egui::{FontFamily, FontId, Label, RichText, ScrollArea, Sense, TextEdit, TextFormat, Ui};
use tavryne_app::{Application, SearchStatus, SidebarView, Workspace};
use tavryne_filesystem::{GitStatus, SearchMatch};
use tavryne_theme::Theme;

use crate::util::{
    color32, color32_alpha, entry_icon, entry_icon_color, git_status_color, relative_display,
    truncate_middle,
};

/// A request produced by the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidebarAction {
    OpenFile(PathBuf),
    OpenFolder,
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
    Delete(PathBuf),
    Refresh,
    RefreshGit,
    CopyPath(PathBuf),
    ShowExplorer,
    ShowSearch,
    ShowGit,
    ReplaceAll,
    OpenMatch(SearchMatch),
}

const MAX_TREE_ROWS: usize = 4_000;
const MAX_TREE_DEPTH: usize = 32;
const MAX_SEARCH_ROWS: usize = 1_000;
const ROW_HEIGHT: f32 = 20.0;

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
    header(ui, app, theme, &mut action);
    ui.separator();

    match app.sidebar() {
        SidebarView::Explorer => explorer(ui, app, theme, &mut action),
        SidebarView::Search => search(ui, app, theme, &mut action),
        SidebarView::Git => git(ui, app, theme, &mut action),
    }

    // Expanding a directory is a view-only change; apply it immediately so the
    // next frame sees the new tree without a round trip through the shell.
    if let Some(SidebarAction::ShowExplorer | SidebarAction::ShowSearch | SidebarAction::ShowGit) =
        action
    {
        let view = match action {
            Some(SidebarAction::ShowSearch) => SidebarView::Search,
            Some(SidebarAction::ShowGit) => SidebarView::Git,
            _ => SidebarView::Explorer,
        };
        app.set_sidebar(view);
        action = None;
    }

    action
}

fn header(ui: &mut Ui, app: &Application, theme: &Theme, action: &mut Option<SidebarAction>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let explorer = ui.selectable_label(
            app.sidebar() == SidebarView::Explorer,
            RichText::new("Explorer").size(12.0),
        );
        if explorer.clicked() {
            *action = Some(SidebarAction::ShowExplorer);
        }
        let search = ui.selectable_label(
            app.sidebar() == SidebarView::Search,
            RichText::new("Search").size(12.0),
        );
        if search.clicked() {
            *action = Some(SidebarAction::ShowSearch);
        }
        let git = ui.selectable_label(
            app.sidebar() == SidebarView::Git,
            RichText::new("Git").size(12.0),
        );
        if git.clicked() {
            *action = Some(SidebarAction::ShowGit);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let refresh = ui.add(
                egui::Button::new(RichText::new("\u{21BB}").size(12.0))
                    .frame(false)
                    .min_size(egui::vec2(20.0, 20.0)),
            );
            if refresh.on_hover_text("Refresh").clicked() {
                *action = Some(SidebarAction::Refresh);
            }
        });
    });
    let _ = theme;
}

fn explorer(ui: &mut Ui, app: &mut Application, theme: &Theme, action: &mut Option<SidebarAction>) {
    let Some(root) = app
        .workspace()
        .map(|workspace| workspace.root().to_path_buf())
    else {
        empty_workspace(ui, theme, action);
        return;
    };

    let name = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string());

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new(truncate_middle(&name, 24))
                .strong()
                .size(12.0)
                .color(color32(theme.colors.foreground)),
        )
        .on_hover_text(root.display().to_string());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("+").size(13.0))
                        .frame(false)
                        .min_size(egui::vec2(18.0, 18.0)),
                )
                .on_hover_text("New file")
                .clicked()
            {
                *action = Some(SidebarAction::NewFile(root.clone()));
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("\u{1F4C1}").size(10.0))
                        .frame(false)
                        .min_size(egui::vec2(18.0, 18.0)),
                )
                .on_hover_text("New folder")
                .clicked()
            {
                *action = Some(SidebarAction::NewFolder(root.clone()));
            }
        });
    });

    let rows = {
        let Some(workspace) = app.workspace_mut() else {
            return;
        };
        let mut rows = Vec::new();
        collect_rows(workspace, &root, 0, &mut rows);
        rows
    };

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
                        .size(11.5)
                        .color(color32(theme.colors.muted)),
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
                        if ui.button("New File…").clicked() {
                            *action = Some(SidebarAction::NewFile(row.path.clone()));
                            ui.close();
                        }
                        if ui.button("New Folder…").clicked() {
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
                    if ui.button("Rename…").clicked() {
                        *action = Some(SidebarAction::Rename(row.path.clone()));
                        ui.close();
                    }
                    if ui.button("Delete…").clicked() {
                        *action = Some(SidebarAction::Delete(row.path.clone()));
                        ui.close();
                    }
                });
            }
        });
}

fn empty_workspace(ui: &mut Ui, theme: &Theme, action: &mut Option<SidebarAction>) {
    ui.add_space(18.0);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new("No folder open")
                .size(12.0)
                .color(color32(theme.colors.muted)),
        );
        ui.add_space(6.0);
        if ui.button("Open Folder…").clicked() {
            *action = Some(SidebarAction::OpenFolder);
        }
        ui.add_space(4.0);
        if ui.button("New File").clicked() {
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
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), Sense::click());
    let painter = ui.painter_at(rect);
    if response.hovered() {
        painter.rect_filled(rect, 3.0, color32_alpha(theme.colors.accent, 26));
    }

    let font = FontId::new(12.0, FontFamily::Proportional);
    let char_width = ui.fonts(|fonts| fonts.glyph_width(&font, 'M')).max(1.0);
    let base = rect.left() + 6.0 + row.depth as f32 * 12.0;

    if row.is_dir {
        painter.text(
            egui::Pos2::new(base, rect.center().y),
            egui::Align2::LEFT_CENTER,
            if row.expanded { "\u{25BE}" } else { "\u{25B8}" },
            FontId::new(9.0, FontFamily::Proportional),
            color32(theme.colors.muted),
        );
    }

    let icon = entry_icon(&row.name, row.is_dir);
    painter.text(
        egui::Pos2::new(base + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        icon,
        FontId::new(9.5, FontFamily::Monospace),
        entry_icon_color(&row.name, row.is_dir, theme),
    );

    let name_x = base + 30.0;
    let status_width = if git.is_some() { 16.0 } else { 4.0 };
    let available = (rect.right() - name_x - status_width).max(0.0);
    let max_chars = (available / char_width).floor().max(1.0) as usize;
    let name = truncate_middle(&row.name, max_chars.max(3));
    painter.text(
        egui::Pos2::new(name_x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        name,
        font,
        color32(theme.colors.foreground),
    );

    if let Some(status) = git {
        painter.text(
            egui::Pos2::new(rect.right() - 6.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            status.letter().to_string(),
            FontId::new(9.5, FontFamily::Monospace),
            git_status_color(status, theme),
        );
    }

    match git {
        Some(status) => {
            response.on_hover_text(format!("{}\n{}", row.path.display(), status.label()))
        }
        None => response.on_hover_text(row.path.display().to_string()),
    }
}

fn git(ui: &mut Ui, app: &mut Application, theme: &Theme, action: &mut Option<SidebarAction>) {
    let Some(workspace_root) = app
        .workspace()
        .map(|workspace| workspace.root().to_path_buf())
    else {
        empty_workspace(ui, theme, action);
        return;
    };

    let statuses = app.git_statuses();
    let repository = statuses.root.as_deref();
    let changed = statuses.files.len();

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new("Changes")
                .strong()
                .size(12.0)
                .color(color32(theme.colors.foreground)),
        );
        ui.label(
            RichText::new(changed.to_string())
                .size(10.5)
                .color(color32(theme.colors.muted)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("\u{21BB}").size(12.0))
                        .frame(false)
                        .min_size(egui::vec2(18.0, 18.0)),
                )
                .on_hover_text("Refresh git status")
                .clicked()
            {
                *action = Some(SidebarAction::RefreshGit);
            }
        });
    });

    if repository.is_none() {
        ui.add_space(8.0);
        ui.label(
            RichText::new("No git repository here, or git is not installed.")
                .size(11.5)
                .color(color32(theme.colors.muted)),
        );
        return;
    }
    if changed == 0 {
        ui.add_space(8.0);
        ui.label(
            RichText::new("Working tree clean.")
                .size(11.5)
                .color(color32(theme.colors.muted)),
        );
        return;
    }

    ui.add_space(2.0);
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (path, status) in &statuses.files {
                let width = ui.available_width();
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), Sense::click());
                let painter = ui.painter_at(rect);
                if response.hovered() {
                    painter.rect_filled(rect, 3.0, color32_alpha(theme.colors.accent, 26));
                }

                let font = FontId::new(11.5, FontFamily::Proportional);
                let char_width = ui.fonts(|fonts| fonts.glyph_width(&font, 'M')).max(1.0);
                painter.text(
                    egui::Pos2::new(rect.left() + 6.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    status.letter().to_string(),
                    FontId::new(10.0, FontFamily::Monospace),
                    git_status_color(*status, theme),
                );
                let available = (rect.width() - 28.0).max(0.0);
                let max_chars = (available / char_width).floor().max(1.0) as usize;
                let label = relative_display(&workspace_root, path);
                painter.text(
                    egui::Pos2::new(rect.left() + 22.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    truncate_middle(&label, max_chars.max(3)),
                    font,
                    color32(theme.colors.foreground),
                );

                let response =
                    response.on_hover_text(format!("{}\n{}", path.display(), status.label()));
                if response.clicked() && *status != GitStatus::Deleted {
                    *action = Some(SidebarAction::OpenFile(path.clone()));
                }
            }
        });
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

    if root.is_none() {
        ui.add_space(8.0);
        ui.label(
            RichText::new("Open a folder to search its files.")
                .size(11.5)
                .color(color32(theme.colors.muted)),
        );
    }

    let query_response = ui.add(
        TextEdit::singleline(&mut query)
            .hint_text("Search in files")
            .desired_width(f32::INFINITY),
    );
    if query_response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
        start_search = true;
    }

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if ui
            .toggle_value(&mut case_sensitive, RichText::new("Aa").size(11.0))
            .on_hover_text("Match case")
            .changed()
        {
            rerun = true;
        }
        if ui
            .toggle_value(&mut whole_word, RichText::new("ab").size(11.0))
            .on_hover_text("Whole word")
            .changed()
        {
            rerun = true;
        }
        if ui
            .toggle_value(&mut regex, RichText::new(".*").size(11.0))
            .on_hover_text("Regular expression")
            .changed()
        {
            rerun = true;
        }
        if ui
            .toggle_value(&mut include_hidden, RichText::new("\u{25CF}H").size(10.0))
            .on_hover_text("Include hidden files")
            .changed()
        {
            rerun = true;
        }
        if ui
            .toggle_value(&mut respect_gitignore, RichText::new("git").size(10.0))
            .on_hover_text("Respect ignore files")
            .changed()
        {
            rerun = true;
        }
    });

    ui.add(
        TextEdit::singleline(&mut replacement)
            .hint_text("Replace with")
            .desired_width(f32::INFINITY),
    );

    let has_results = results
        .as_ref()
        .map(|results| !results.is_empty())
        .unwrap_or(false);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(has_results && !replacing, egui::Button::new("Replace All"))
            .on_hover_text("Replace every match in the workspace")
            .clicked()
        {
            *action = Some(SidebarAction::ReplaceAll);
        }
        if replacing {
            ui.spinner();
            ui.label(
                RichText::new("Replacing…")
                    .size(11.0)
                    .color(color32(theme.colors.muted)),
            );
        }
    });

    if status == SearchStatus::Running {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(
                RichText::new("Searching…")
                    .size(11.0)
                    .color(color32(theme.colors.muted)),
            );
        });
    }
    if let Some(message) = &error {
        ui.label(
            RichText::new(message)
                .size(11.0)
                .color(color32(theme.colors.error)),
        );
    }

    if let Some(results) = &results {
        if results.is_empty() && status == SearchStatus::Done {
            ui.add_space(6.0);
            ui.label(
                RichText::new("No results")
                    .italics()
                    .size(11.5)
                    .color(color32(theme.colors.muted)),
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
                .size(11.0)
                .color(color32(theme.colors.muted)),
            );
            if results.truncated {
                ui.label(
                    RichText::new("Results were truncated")
                        .size(10.5)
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
                                .size(11.5)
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
                                                .size(10.0)
                                                .monospace()
                                                .color(color32(theme.colors.muted)),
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
                                    .size(10.5)
                                    .color(color32(theme.colors.muted)),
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

    let font = FontId::new(10.5, FontFamily::Monospace);
    let plain = |color: egui::Color32| TextFormat {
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
