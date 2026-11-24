//! The explorer and workspace-search sidebar.
//!
//! The sidebar is a projection of application state. It reads a flattened
//! snapshot of the file tree and the last search results, then emits a
//! [`SidebarAction`] for the shell to apply. It never holds a borrow of the
//! workspace or the application across a call that could mutate them.

use std::path::{Path, PathBuf};

use egui::text::LayoutJob;
use egui::{
    Align, Align2, Button, Color32, CornerRadius, Frame, Label, Layout, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, TextEdit, TextFormat, Ui, Vec2,
};
use tavryne_app::{Application, SearchStatus, SidebarView, TabId, Workspace};
use tavryne_filesystem::{GitCommit, GitFileStatus, GitRef, GitRefKind, GitStatus, SearchMatch};
use tavryne_theme::Theme;

use crate::agent_view::{self, AgentAction, AgentUi};
use crate::design;
use crate::extensions_view::{self, ExtensionsAction, ExtensionsUi};
use crate::file_icons;
use crate::git::{self, GitUiAction};
use crate::icons;
use crate::run_view::{self, RunAction};
use crate::util::{color32, color32_alpha, relative_display, shade, truncate_end, truncate_middle};

/// A request produced by the sidebar.
#[derive(Debug, Clone, PartialEq)]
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
    RefreshSearch,
    ClearSearchResults,
    SetSearchHidden(bool),
    SetSearchIgnore(bool),
    CopyPath(PathBuf),
    ReplaceAll,
    OpenMatch(SearchMatch),
    Git(GitUiAction),
    CreatePullRequest,
    OpenPullRequest,
    GithubAccount,
    Worktrees,
    Agent(AgentAction),
    Extensions(ExtensionsAction),
    Run(RunAction),
    /// Close the view docked on the right side of the window.
    CloseDock,
    /// Move the view docked on the right back to the primary sidebar.
    MoveDockLeft,
}

/// Transient state for the Source Control surface.
///
/// The application core owns Git data; this only remembers which disclosures
/// the user closed so they stay closed between frames.
#[derive(Debug, Clone)]
pub struct SourceControlUiState {
    pub changes_open: bool,
    pub unstaged_open: bool,
    pub staged_open: bool,
    pub graph_open: bool,
}

impl Default for SourceControlUiState {
    fn default() -> Self {
        Self {
            changes_open: true,
            unstaged_open: true,
            staged_open: true,
            graph_open: true,
        }
    }
}

const MAX_TREE_ROWS: usize = 4_000;
const MAX_TREE_DEPTH: usize = 32;
const MAX_SEARCH_ROWS: usize = 1_000;
const ROW_HEIGHT: f32 = design::TREE_ROW_HEIGHT;
const SCM_HEADER_HEIGHT: f32 = 24.0;
const SCM_FILE_ROW_HEIGHT: f32 = 22.0;
const SCM_GRAPH_ROW_HEIGHT: f32 = 22.0;
const SEARCH_GROUP_ROW_HEIGHT: f32 = 22.0;
const SEARCH_MATCH_ROW_HEIGHT: f32 = 20.0;
const SCM_ACTION_BUTTON: f32 = 18.0;
const SCM_GRAPH_ID: &str = "source-control-graph";

struct TreeRow {
    path: PathBuf,
    name: String,
    depth: usize,
    is_dir: bool,
    expanded: bool,
}

/// Draw the sidebar.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    app: &mut Application,
    theme: &Theme,
    scm: &mut SourceControlUiState,
    agent: &mut AgentUi,
    extensions: &mut ExtensionsUi,
) -> Option<SidebarAction> {
    show_view(ui, app, theme, scm, agent, extensions, app.sidebar(), false)
}

/// Draw one named view. The shell calls this for the primary sidebar and for
/// the right-hand dock; the view itself does not depend on which side it is on.
#[allow(clippy::too_many_arguments)]
pub fn show_view(
    ui: &mut Ui,
    app: &mut Application,
    theme: &Theme,
    scm: &mut SourceControlUiState,
    agent: &mut AgentUi,
    extensions: &mut ExtensionsUi,
    view: SidebarView,
    docked_right: bool,
) -> Option<SidebarAction> {
    let mut action = None;
    header(ui, app, theme, &mut action, view, docked_right);

    match view {
        SidebarView::Explorer => explorer(ui, app, theme, &mut action),
        SidebarView::Search => search(ui, app, theme, &mut action),
        SidebarView::Git => git(ui, app, theme, scm, &mut action),
        SidebarView::Run => {
            if let Some(run) = run_view::show(ui, app, theme) {
                action = Some(SidebarAction::Run(run));
            }
        }
        SidebarView::Agent => {
            if let Some(agent_action) = agent_view::show_sidebar(ui, app, agent, theme) {
                action = Some(SidebarAction::Agent(agent_action));
            }
        }
        SidebarView::Extensions => {
            if let Some(ext_action) = extensions_view::show(ui, app, extensions, theme) {
                action = Some(SidebarAction::Extensions(ext_action));
            }
        }
    }

    action
}

fn header(
    ui: &mut Ui,
    app: &Application,
    theme: &Theme,
    action: &mut Option<SidebarAction>,
    view: SidebarView,
    docked_right: bool,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(width, design::EXPLORER_HEADER_HEIGHT),
        Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let git_view = view == SidebarView::Git;
    let search_view = view == SidebarView::Search;
    let root = app
        .workspace()
        .map(|workspace| workspace.root().to_path_buf());
    let title = match view {
        SidebarView::Explorer => root
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().to_uppercase())
            .unwrap_or_else(|| tavryne_i18n::tr("Explorer").to_uppercase()),
        SidebarView::Search => tavryne_i18n::tr("Search").to_uppercase(),
        SidebarView::Git => tavryne_i18n::tr("Source Control").to_uppercase(),
        SidebarView::Run => tavryne_i18n::tr("Run").to_uppercase(),
        SidebarView::Agent => tavryne_i18n::tr("Agent").to_uppercase(),
        SidebarView::Extensions => tavryne_i18n::tr("Extensions").to_uppercase(),
    };

    let explorer_tools = view == SidebarView::Explorer && root.is_some() && !docked_right;
    let reserved = if docked_right {
        2.0 * 24.0
    } else if explorer_tools {
        3.0 * 24.0
    } else if search_view {
        3.0 * 24.0
    } else {
        24.0
    };
    let title_x = rect.left() + 20.0;
    let title_width = (rect.right() - 8.0 - reserved - title_x - 8.0).max(24.0);
    let font = design::ui(design::EXPLORER_HEADER_FONT);
    let char_width = ui.fonts(|fonts| fonts.glyph_width(&font, 'M')).max(1.0);
    let max_chars = (title_width / char_width).floor().max(3.0) as usize;
    let title = truncate_end(&title, max_chars);
    painter.text(
        Pos2::new(title_x, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        font,
        muted,
    );

    if docked_right {
        let mut x = rect.right() - 8.0 - 12.0;
        if header_icon(
            ui,
            &painter,
            Pos2::new(x, rect.center().y),
            icons::close,
            "Hide this view",
            ui.id().with(("dock-close", view.label())),
            theme,
        ) {
            *action = Some(SidebarAction::CloseDock);
        }
        x -= 24.0;
        if header_icon(
            ui,
            &painter,
            Pos2::new(x, rect.center().y),
            icons::arrow_left,
            "Move to the left side",
            ui.id().with(("dock-left", view.label())),
            theme,
        ) {
            *action = Some(SidebarAction::MoveDockLeft);
        }
        return;
    }

    if explorer_tools {
        let Some(root) = root else {
            return;
        };
        let mut x = rect.right() - 8.0 - 12.0;
        if header_icon(
            ui,
            &painter,
            Pos2::new(x, rect.center().y),
            icons::refresh,
            "Refresh",
            ui.id().with("explorer-refresh"),
            theme,
        ) {
            *action = Some(SidebarAction::Refresh);
        }
        x -= 24.0;
        if header_icon(
            ui,
            &painter,
            Pos2::new(x, rect.center().y),
            folder_icon,
            "New Folder",
            ui.id().with("explorer-new-folder"),
            theme,
        ) {
            *action = Some(SidebarAction::NewFolder(root.clone()));
        }
        x -= 24.0;
        if header_icon(
            ui,
            &painter,
            Pos2::new(x, rect.center().y),
            icons::plus,
            "New File",
            ui.id().with("explorer-new-file"),
            theme,
        ) {
            *action = Some(SidebarAction::NewFile(root));
        }
        return;
    }

    // Source Control, search and the remaining views keep a quiet ellipsis
    // for the actions that do not fit in the header.
    let ellipsis = Rect::from_center_size(
        Pos2::new(rect.right() - 20.0, rect.center().y),
        Vec2::new(24.0, 24.0),
    );
    let response = ui.interact(ellipsis, ui.id().with("explorer-refresh"), Sense::click());
    if response.hovered() {
        painter.rect_filled(ellipsis, CornerRadius::same(4), design::hover_overlay());
    }
    icons::ellipsis(
        &painter,
        ellipsis.shrink(6.0),
        if response.hovered() {
            foreground
        } else {
            muted
        },
    );

    if git_view {
        let response = response.on_hover_text("More Actions");
        egui::Popup::menu(&response).show(|ui| {
            ui.set_min_width(160.0);
            if ui.button("Refresh Source Control").clicked() {
                *action = Some(SidebarAction::RefreshGit);
                ui.close();
            }
            if ui.button("Refresh Graph").clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::RefreshHistory));
                ui.close();
            }
            if !app.git_is_repository() {
                return;
            }
            ui.separator();
            if ui.button("Branches\u{2026}").clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::OpenBranches));
                ui.close();
            }
            if ui.button("History").clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::OpenHistory));
                ui.close();
            }
            if ui.button("Worktrees\u{2026}").clicked() {
                *action = Some(SidebarAction::Worktrees);
                ui.close();
            }
            ui.separator();
            if ui.button("Fetch").clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::Fetch));
                ui.close();
            }
            if ui.button("Pull").clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::Pull));
                ui.close();
            }
            if ui.button("Push").clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::Push));
                ui.close();
            }
            if ui.button("Sync").clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::Sync));
                ui.close();
            }
            ui.separator();
            let busy = app.git_busy();
            if ui
                .add_enabled(!busy, Button::new("Commit & Push"))
                .clicked()
            {
                *action = Some(SidebarAction::Git(GitUiAction::CommitAfter(
                    tavryne_filesystem::CommitAfter::Push,
                )));
                ui.close();
            }
            if ui
                .add_enabled(!busy, Button::new("Commit & Sync"))
                .clicked()
            {
                *action = Some(SidebarAction::Git(GitUiAction::CommitAfter(
                    tavryne_filesystem::CommitAfter::Sync,
                )));
                ui.close();
            }
            if ui
                .add_enabled(!busy, Button::new("Commit (Amend)"))
                .clicked()
            {
                *action = Some(SidebarAction::Git(GitUiAction::CommitAmend));
                ui.close();
            }
            ui.separator();
            if ui
                .add_enabled(!busy, Button::new("Stage All Changes"))
                .clicked()
            {
                *action = Some(SidebarAction::Git(GitUiAction::StageAll));
                ui.close();
            }
            if ui
                .add_enabled(!busy, Button::new("Unstage All Changes"))
                .clicked()
            {
                *action = Some(SidebarAction::Git(GitUiAction::UnstageAll));
                ui.close();
            }
            ui.separator();
            if ui.button("Create Pull Request").clicked() {
                *action = Some(SidebarAction::CreatePullRequest);
                ui.close();
            }
            if ui.button("Open Pull Request").clicked() {
                *action = Some(SidebarAction::OpenPullRequest);
                ui.close();
            }
            if ui.button("GitHub Account\u{2026}").clicked() {
                *action = Some(SidebarAction::GithubAccount);
                ui.close();
            }
            ui.separator();
            if ui
                .add_enabled(!busy, Button::new("Remove Git from This Folder\u{2026}"))
                .clicked()
            {
                *action = Some(SidebarAction::Git(GitUiAction::RemoveRepository));
                ui.close();
            }
        });
        return;
    }

    if search_view {
        if header_icon(
            ui,
            &painter,
            Pos2::new(rect.right() - 68.0, rect.center().y),
            icons::refresh,
            "Refresh Search",
            ui.id().with("search-refresh"),
            theme,
        ) {
            *action = Some(SidebarAction::RefreshSearch);
        }
        if header_icon(
            ui,
            &painter,
            Pos2::new(rect.right() - 44.0, rect.center().y),
            icons::close,
            "Clear Search Results",
            ui.id().with("search-clear"),
            theme,
        ) {
            *action = Some(SidebarAction::ClearSearchResults);
        }

        let response = response.on_hover_text("More Actions");
        egui::Popup::menu(&response).show(|ui| {
            ui.set_min_width(190.0);
            if ui.button("Refresh").clicked() {
                *action = Some(SidebarAction::RefreshSearch);
                ui.close();
            }
            if ui.button("Clear Search Results").clicked() {
                *action = Some(SidebarAction::ClearSearchResults);
                ui.close();
            }
            ui.separator();
            let mut include_hidden = app.search_state().include_hidden;
            if ui
                .checkbox(&mut include_hidden, "Include Hidden Files")
                .changed()
            {
                *action = Some(SidebarAction::SetSearchHidden(include_hidden));
                ui.close();
            }
            let mut respect_ignore = app.search_state().respect_gitignore;
            if ui
                .checkbox(&mut respect_ignore, "Respect Ignore Files")
                .changed()
            {
                *action = Some(SidebarAction::SetSearchIgnore(respect_ignore));
                ui.close();
            }
            ui.separator();
            let search = app.search_state();
            let can_replace = search
                .results
                .as_ref()
                .is_some_and(|results| !results.is_empty())
                && !search.replacing;
            if ui
                .add_enabled(can_replace, egui::Button::new("Replace All\u{2026}"))
                .clicked()
            {
                *action = Some(SidebarAction::ReplaceAll);
                ui.close();
            }
        });
        return;
    }

    if response.on_hover_text("Refresh").clicked() {
        *action = Some(SidebarAction::Refresh);
    }
}

fn folder_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    file_icons::folder(painter, rect, color, false);
}

/// A borderless icon in the sidebar header.
fn header_icon(
    ui: &mut Ui,
    painter: &egui::Painter,
    center: Pos2,
    icon: fn(&egui::Painter, Rect, Color32),
    hint: &str,
    id: egui::Id,
    theme: &Theme,
) -> bool {
    let rect = Rect::from_center_size(center, Vec2::new(20.0, 18.0));
    let response = ui.interact(rect, id, Sense::click());
    if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(3), design::hover_overlay());
    }
    icon(
        painter,
        rect.shrink(5.0),
        if response.hovered() {
            color32(theme.colors.foreground)
        } else {
            color32(theme.colors.muted)
        },
    );
    let clicked = response.clicked();
    response.on_hover_text(hint);
    clicked
}

fn explorer(ui: &mut Ui, app: &mut Application, theme: &Theme, action: &mut Option<SidebarAction>) {
    let Some(root) = app
        .workspace()
        .map(|workspace| workspace.root().to_path_buf())
    else {
        empty_workspace(ui, theme, action);
        return;
    };

    let rows = {
        let Some(workspace) = app.workspace_mut() else {
            return;
        };
        let mut rows = Vec::new();
        collect_rows(workspace, &root, 0, &mut rows);
        rows
    };

    // The reference has no root row: top-level entries start at the left
    // edge and the workspace folder name is the sidebar header.
    let muted = color32(theme.colors.muted);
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
                        .size(12.0)
                        .color(muted),
                );
            }
            let active_path = app
                .active_tab()
                .and_then(|tab| tab.path())
                .map(Path::to_path_buf);
            for row in &rows {
                let active = active_path.as_deref() == Some(row.path.as_path());
                let response = tree_row(ui, row, theme, app.git_status_for(&row.path), active);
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
    let accent = color32(theme.colors.accent);
    let on_accent = color32(theme.colors.background);
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.label(
                RichText::new("You have not yet opened a folder.")
                    .font(design::ui(14.0))
                    .color(muted),
            );
            let button = egui::Button::new(
                RichText::new("Open folder")
                    .font(design::ui(12.0))
                    .color(on_accent),
            )
            .fill(accent)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(6))
            .min_size(Vec2::new(0.0, 28.0));
            if ui.add(button).clicked() {
                *action = Some(SidebarAction::OpenFolder);
            }
        });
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

fn tree_row(
    ui: &mut Ui,
    row: &TreeRow,
    theme: &Theme,
    git: Option<GitStatus>,
    active: bool,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::click());
    let painter = ui.painter_at(rect);
    if active {
        painter.rect_filled(rect, 0.0, color32(theme.colors.panel2));
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0, design::hover_overlay());
    }

    let font = design::ui(design::TREE_FONT);
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let folder = color32(theme.colors.accent);
    let indent = design::TREE_PADDING_START + row.depth as f32 * design::TREE_INDENT;
    let glyph_x = rect.left() + indent;
    let chevron_x = glyph_x + design::TREE_CHEVRON * 0.5;
    let icon_x =
        glyph_x + design::TREE_CHEVRON + design::TREE_GAP + design::TREE_FILE_GLYPH.x * 0.5;

    if row.is_dir {
        icons::chevron(
            &painter,
            Rect::from_center_size(
                Pos2::new(chevron_x, rect.center().y),
                Vec2::splat(design::TREE_CHEVRON),
            ),
            muted,
            row.expanded,
        );
        file_icons::folder(
            &painter,
            Rect::from_center_size(Pos2::new(icon_x, rect.center().y), design::TREE_FILE_GLYPH),
            folder,
            row.expanded,
        );
    } else {
        // Files keep the chevron column so their icons line up with folders.
        file_icons::draw(
            &painter,
            Rect::from_center_size(Pos2::new(icon_x, rect.center().y), design::TREE_FILE_GLYPH),
            file_icons::for_name(&row.name),
        );
    }

    let name_x = icon_x + design::TREE_FILE_GLYPH.x * 0.5 + design::TREE_GAP;
    let status_width = if git.and_then(GitStatus::badge).is_some() {
        18.0
    } else {
        8.0
    };
    let available = (rect.right() - name_x - status_width).max(0.0);
    let char_width = ui.fonts(|fonts| fonts.glyph_width(&font, 'M')).max(1.0);
    let max_chars = (available / char_width).floor().max(1.0) as usize;
    let name = truncate_end(&row.name, max_chars.max(3));
    painter.text(
        Pos2::new(name_x, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        font,
        git.map(|status| git::status_color(theme, status))
            .unwrap_or(foreground),
    );

    if let Some(status) = git {
        if let Some(badge) = status.badge() {
            painter.text(
                Pos2::new(rect.right() - 8.0, rect.center().y),
                Align2::RIGHT_CENTER,
                badge.to_string(),
                design::ui(design::TREE_STATUS_FONT),
                git::status_color(theme, status),
            );
        }
    }

    match git {
        Some(status) => {
            response.on_hover_text(format!("{}\n{}", row.path.display(), status.label()))
        }
        None => response.on_hover_text(row.path.display().to_string()),
    }
}

fn git(
    ui: &mut Ui,
    app: &mut Application,
    theme: &Theme,
    scm: &mut SourceControlUiState,
    action: &mut Option<SidebarAction>,
) {
    if app.workspace().is_none() {
        empty_workspace(ui, theme, action);
        return;
    }

    let Some(root) = app.git_statuses().root.clone() else {
        let status_error = app.git_status_error().map(str::to_string);
        let muted = color32(theme.colors.muted);
        ui.add_space(6.0);
        ui.add(
            Label::new(
                RichText::new("No Git repository in this folder.")
                    .size(12.0)
                    .color(muted),
            )
            .truncate(),
        );
        if let Some(error) = status_error {
            ui.add_space(2.0);
            ui.add(Label::new(RichText::new(error).size(11.5).color(muted)).truncate());
        }
        ui.add_space(8.0);
        if ui
            .add(Button::new(
                RichText::new("Initialize Repository").size(12.0),
            ))
            .clicked()
        {
            *action = Some(SidebarAction::Git(GitUiAction::Init));
        }
        if ui
            .add(Button::new(
                RichText::new("Clone Repository\u{2026}").size(12.0),
            ))
            .clicked()
        {
            *action = Some(SidebarAction::CloneRepository);
        }
        return;
    };

    // The graph loads lazily the first time Source Control is opened, not on
    // every frame, so an empty repository does not spawn a `git log` per frame.
    app.ensure_git_graph_loaded();

    let branch = app.git_statuses().branch.clone();
    let operation = app
        .git_statuses()
        .operation
        .map(|operation| operation.label().to_string());
    let staged: Vec<(PathBuf, GitFileStatus)> = app
        .git_statuses()
        .staged_files()
        .map(|(path, status)| (path.clone(), *status))
        .collect();
    let unstaged: Vec<(PathBuf, GitFileStatus)> = app
        .git_statuses()
        .unstaged_files()
        .map(|(path, status)| (path.clone(), *status))
        .collect();
    let operation_error = app.git_error().map(str::to_string);
    let task = app.git_task().map(|task| task.label().to_string());
    let busy = app.git_busy();
    let history = app.git_history().to_vec();
    let history_loading = app.git_history_loading();
    let history_error = app.git_history_error().map(str::to_string);
    let history_all = app.git_history_all();
    let mut message = app.git_commit_message().to_string();
    let amend = app.git_amend();
    let muted = color32(theme.colors.muted);
    let warning = color32(theme.colors.warning);
    let error_color = color32(theme.colors.error);
    let repo_name = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string());
    let repo_path = root.display().to_string();

    graph_panel(
        ui,
        theme,
        scm,
        &history,
        history_loading,
        history_error.as_deref(),
        history_all,
        busy,
        action,
    );

    ScrollArea::vertical()
        .id_salt("source-control-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            Frame::new()
                .inner_margin(Margin {
                    left: 8,
                    right: 8,
                    top: 0,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    if repo_header(ui, theme, &repo_name, &repo_path, scm.changes_open) {
                        scm.changes_open = !scm.changes_open;
                    }
                    if !scm.changes_open {
                        return;
                    }

                    ui.add_space(3.0);
                    // The full hint names the branch, which is useful when the
                    // sidebar is wide enough for it. Narrow sidebars get a
                    // shorter hint so it cannot spill out of the two-row box.
                    let narrow = ui.available_width() < 250.0;
                    let hint = if narrow {
                        "Message (Ctrl+Enter)".to_string()
                    } else {
                        match branch.as_deref() {
                            Some(branch) => {
                                format!("Message (Ctrl+Enter to commit on \"{branch}\")")
                            }
                            None => "Message (Ctrl+Enter to commit)".to_string(),
                        }
                    };
                    let response = ui.add(
                        TextEdit::multiline(&mut message)
                            .hint_text(hint)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .font(design::ui(12.0))
                            .margin(Margin::symmetric(7, 5)),
                    );
                    let response = match branch.as_deref() {
                        Some(branch) if narrow => {
                            response.on_hover_text(format!("Committing on {branch}"))
                        }
                        _ => response,
                    };
                    if response.changed() {
                        app.set_git_commit_message(message.clone());
                    }

                    let can_commit = !busy && (!staged.is_empty() || !unstaged.is_empty() || amend);
                    let ctrl_enter = response.has_focus()
                        && ui.input(|input| {
                            input.key_pressed(egui::Key::Enter)
                                && (input.modifiers.ctrl || input.modifiers.command)
                        });
                    if ctrl_enter && can_commit {
                        *action = Some(SidebarAction::Git(GitUiAction::Commit));
                    }

                    ui.add_space(3.0);
                    let commit_label = if staged.is_empty() && !unstaged.is_empty() && !amend {
                        "Commit All"
                    } else {
                        "Commit"
                    };
                    if commit_button(ui, theme, can_commit, amend, commit_label, action) && can_commit {
                        *action = Some(SidebarAction::Git(GitUiAction::Commit));
                    }

                    if amend {
                        ui.add(
                            Label::new(
                                RichText::new("Amending the last commit")
                                    .size(11.0)
                                    .color(muted),
                            )
                            .truncate(),
                        );
                    }
                    if let Some(operation) = &operation {
                        ui.add(
                            Label::new(
                                RichText::new(format!("{operation} in progress"))
                                    .size(11.0)
                                    .color(warning),
                            )
                            .truncate(),
                        );
                    }
                    if let Some(task) = &task {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.add(
                                Label::new(RichText::new(task).size(11.0).color(muted)).truncate(),
                            );
                        });
                    }
                    if let Some(error) = &operation_error {
                        ui.add(
                            Label::new(RichText::new(error).size(11.0).color(error_color))
                                .truncate(),
                        );
                    }

                    ui.add_space(5.0);
                    if !staged.is_empty() {
                        let buttons = vec![GroupButton {
                            icon: icons::minus,
                            hint: "Unstage All",
                            action: GitUiAction::UnstageAll,
                        }];
                        group_header(
                            ui,
                            theme,
                            "Staged Changes",
                            staged.len(),
                            &mut scm.staged_open,
                            &buttons,
                            busy,
                            action,
                        );
                        if scm.staged_open {
                            for (path, status) in &staged {
                                git_file_row(ui, theme, &root, path, status, true, busy, action);
                            }
                        }
                        ui.add_space(5.0);
                    }

                    let buttons = if unstaged.is_empty() {
                        Vec::new()
                    } else {
                        vec![
                            GroupButton {
                                icon: icons::trash,
                                hint: "Discard All",
                                action: GitUiAction::Discard(
                                    unstaged.iter().map(|(path, _)| path.clone()).collect(),
                                ),
                            },
                            GroupButton {
                                icon: icons::plus,
                                hint: "Stage All",
                                action: GitUiAction::StageAll,
                            },
                        ]
                    };
                    group_header(
                        ui,
                        theme,
                        "Changes",
                        unstaged.len(),
                        &mut scm.unstaged_open,
                        &buttons,
                        busy,
                        action,
                    );
                    let untracked: Vec<&PathBuf> = unstaged
                        .iter()
                        .filter(|(_, status)| status.worktree == Some(GitStatus::Untracked))
                        .map(|(path, _)| path)
                        .collect();
                    if untracked.len() > 200 {
                        let mut by: std::collections::HashMap<String, usize> =
                            std::collections::HashMap::new();
                        for path in &untracked {
                            let relative = path.strip_prefix(&root).unwrap_or(path);
                            let mut components = relative.components();
                            let Some(first) = components.next() else {
                                continue;
                            };
                            if components.next().is_some() {
                                *by.entry(first.as_os_str().to_string_lossy().into_owned())
                                    .or_default() += 1;
                            }
                        }
                        let mut top: Vec<(String, usize)> = by.into_iter().collect();
                        top.sort_by(|left, right| right.1.cmp(&left.1));
                        top.truncate(6);
                        ui.add_space(3.0);
                        Frame::new()
                            .fill(color32(theme.colors.panel2))
                            .corner_radius(4.0)
                            .inner_margin(Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} untracked files",
                                        untracked.len()
                                    ))
                                    .size(11.5)
                                    .color(color32(theme.colors.foreground)),
                                );
                                ui.label(
                                    RichText::new(
                                        "Folders with the most. Ignore folders Git should not track.",
                                    )
                                    .size(11.0)
                                    .color(muted),
                                );
                                for (dir, count) in &top {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{dir}/"))
                                                .monospace()
                                                .size(11.0)
                                                .color(color32(theme.colors.foreground)),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                let ignore = ui.add_enabled(
                                                    !busy,
                                                    Button::new(
                                                        RichText::new("Ignore").size(11.0),
                                                    )
                                                    .frame(false),
                                                );
                                                if ignore.clicked() {
                                                    let path = root.join(dir);
                                                    *action = Some(SidebarAction::Git(
                                                        GitUiAction::Ignore(path),
                                                    ));
                                                }
                                                ui.label(
                                                    RichText::new(count.to_string())
                                                        .size(11.0)
                                                        .color(muted),
                                                );
                                            },
                                        );
                                    });
                                }
                            });
                    }
                    if scm.unstaged_open {
                        if unstaged.is_empty() {
                            ui.add_space(2.0);
                            ui.add(
                                Label::new(
                                    RichText::new("No changes.")
                                        .italics()
                                        .size(11.5)
                                        .color(muted),
                                )
                                .truncate(),
                            );
                        }
                        for (path, status) in &unstaged {
                            git_file_row(ui, theme, &root, path, status, false, busy, action);
                        }
                    }
                    ui.add_space(8.0);
                });
        });
}

/// The source control graph is a bottom pane, like the terminal, so it never
/// steals rows from the commit form when the sidebar is short.
#[allow(clippy::too_many_arguments)]
fn graph_panel(
    ui: &mut Ui,
    theme: &Theme,
    scm: &mut SourceControlUiState,
    history: &[GitCommit],
    loading: bool,
    error: Option<&str>,
    all_branches: bool,
    busy: bool,
    action: &mut Option<SidebarAction>,
) {
    let available = ui.available_height();
    let frame = Frame::new()
        .fill(color32(theme.colors.panel))
        .inner_margin(Margin {
            left: 8,
            right: 6,
            top: 0,
            bottom: 0,
        });

    if scm.graph_open {
        let max = (available - 110.0).max(74.0);
        let min = 74.0f32.min(max);
        let default = (available * 0.42).clamp(min, max);
        let panel = egui::TopBottomPanel::bottom(SCM_GRAPH_ID)
            .resizable(true)
            .default_height(default)
            .height_range(min..=max)
            .show_separator_line(false)
            .frame(frame)
            .show_inside(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_min_height(ui.available_height());
                if graph_header(ui, theme, scm, all_branches, loading, busy, action) {
                    scm.graph_open = false;
                } else {
                    graph_body(ui, theme, history, loading, error, action);
                }
            });
        ui.painter().hline(
            ui.max_rect().x_range(),
            panel.response.rect.top(),
            Stroke::new(1.0_f32, color32(theme.colors.border)),
        );
    } else {
        let panel = egui::TopBottomPanel::bottom("source-control-graph-collapsed")
            .exact_height(SCM_HEADER_HEIGHT)
            .resizable(false)
            .show_separator_line(false)
            .frame(frame)
            .show_inside(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if graph_header(ui, theme, scm, all_branches, loading, busy, action) {
                    scm.graph_open = true;
                }
            });
        ui.painter().hline(
            ui.max_rect().x_range(),
            panel.response.rect.top(),
            Stroke::new(1.0_f32, color32(theme.colors.border)),
        );
    }
}

/// Draw the graph toolbar. Returns true when the disclosure was toggled.
fn graph_header(
    ui: &mut Ui,
    theme: &Theme,
    scm: &mut SourceControlUiState,
    all_branches: bool,
    loading: bool,
    busy: bool,
    action: &mut Option<SidebarAction>,
) -> bool {
    let width = ui.available_width();
    let muted = color32(theme.colors.muted);
    let mut toggled = false;
    ui.horizontal(|ui| {
        ui.set_min_height(SCM_HEADER_HEIGHT);
        ui.spacing_mut().item_spacing.x = 2.0;
        if chevron_button(ui, scm.graph_open, "Toggle graph", true).clicked() {
            toggled = true;
        }
        let title = ui.add(
            Label::new(RichText::new("Graph").size(11.5).color(muted))
                .truncate()
                .sense(Sense::click()),
        );
        if title.clicked() {
            toggled = true;
        }
        if loading {
            ui.spinner();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let more = icon_button(ui, icons::ellipsis, "Graph actions", true);
            egui::Popup::menu(&more).show(|ui| {
                ui.set_min_width(180.0);
                if ui
                    .button(if all_branches {
                        "Show Current Branch"
                    } else {
                        "Show All Branches"
                    })
                    .clicked()
                {
                    *action = Some(SidebarAction::Git(GitUiAction::SetHistoryAll(
                        !all_branches,
                    )));
                    ui.close();
                }
                if ui.button("Refresh Graph").clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::RefreshHistory));
                    ui.close();
                }
                if ui.button("Open History").clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::OpenHistory));
                    ui.close();
                }
                ui.separator();
                if ui.button("Branches\u{2026}").clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::OpenBranches));
                    ui.close();
                }
                if ui.add_enabled(!busy, Button::new("Fetch")).clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::Fetch));
                    ui.close();
                }
                if ui.add_enabled(!busy, Button::new("Pull")).clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::Pull));
                    ui.close();
                }
                if ui.add_enabled(!busy, Button::new("Push")).clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::Push));
                    ui.close();
                }
                if ui.add_enabled(!busy, Button::new("Sync")).clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::Sync));
                    ui.close();
                }
            });

            if width >= 218.0 && icon_button(ui, icons::refresh, "Refresh graph", true).clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::RefreshHistory));
            }
            if width >= 252.0 && icon_button(ui, icons::history, "Open history", true).clicked() {
                *action = Some(SidebarAction::Git(GitUiAction::OpenHistory));
            }
            if width >= 260.0 {
                let label = if all_branches { "All" } else { "Auto" };
                let response = ui
                    .add(Button::new(RichText::new(label).size(11.0)).frame(false))
                    .on_hover_text(if all_branches {
                        "Showing every branch. Click to follow HEAD."
                    } else {
                        "Following HEAD. Click to show every branch."
                    });
                if response.clicked() {
                    *action = Some(SidebarAction::Git(GitUiAction::SetHistoryAll(
                        !all_branches,
                    )));
                }
            }
        });
    });
    toggled
}

fn graph_body(
    ui: &mut Ui,
    theme: &Theme,
    history: &[GitCommit],
    loading: bool,
    error: Option<&str>,
    action: &mut Option<SidebarAction>,
) {
    let muted = color32(theme.colors.muted);
    if let Some(error) = error {
        ui.add_space(4.0);
        ui.add(Label::new(RichText::new(error).size(11.0).color(muted)).truncate());
        return;
    }
    if history.is_empty() {
        ui.add_space(4.0);
        if loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new("Reading commits\u{2026}")
                        .size(11.0)
                        .color(muted),
                );
            });
        } else {
            ui.add(Label::new(RichText::new("No commits yet.").size(11.5).color(muted)).truncate());
        }
        return;
    }

    ScrollArea::vertical()
        .id_salt("source-control-graph-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let last = history.len().saturating_sub(1);
            for (index, commit) in history.iter().enumerate() {
                commit_row(ui, theme, commit, index == 0, index == last, action);
            }
        });
}

fn commit_row(
    ui: &mut Ui,
    theme: &Theme,
    commit: &GitCommit,
    first: bool,
    last: bool,
    action: &mut Option<SidebarAction>,
) {
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, SCM_GRAPH_ROW_HEIGHT), Sense::click());
    let painter = ui.painter_at(rect);
    if response.hovered() {
        painter.rect_filled(rect, 0.0, design::hover_overlay());
    }

    let accent = color32(theme.colors.accent);
    let foreground = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);
    let head = commit
        .refs
        .iter()
        .any(|reference| reference.head || reference.kind == GitRefKind::Head);
    let lane_x = rect.left() + 8.0;
    let center = Pos2::new(lane_x, rect.center().y);
    let line_stroke = Stroke::new(1.5_f32, color32_alpha(theme.colors.accent, 120));
    if !first {
        painter.line_segment([Pos2::new(lane_x, rect.top()), center], line_stroke);
    }
    if !last {
        painter.line_segment([center, Pos2::new(lane_x, rect.bottom())], line_stroke);
    }
    if head {
        painter.circle_filled(center, 4.5, color32(theme.colors.panel));
        painter.circle_stroke(center, 3.4, Stroke::new(1.6_f32, accent));
    } else {
        painter.circle_filled(center, 3.0, accent);
        painter.circle_filled(center, 1.2, color32(theme.colors.panel));
    }

    // Ref pills are right-aligned. Keep a readable amount of room for the
    // subject; if the pills would take it, drop them rather than crushing it.
    let mut refs = Vec::new();
    let max_refs = width * 0.42;
    let mut refs_width = 0.0;
    for reference in &commit.refs {
        if reference.kind == GitRefKind::Head && reference.name == "HEAD" {
            continue;
        }
        let font = design::ui(9.5);
        let text_width = design::text_width(&painter, &font, &reference.name);
        let pill_width = text_width
            + 10.0
            + if reference.kind == GitRefKind::Tag {
                11.0
            } else {
                0.0
            };
        if refs_width + pill_width > max_refs {
            break;
        }
        refs_width += pill_width;
        refs.push((reference, pill_width));
    }
    let mut refs_right = rect.right() - 6.0;
    for (reference, pill_width) in refs.iter().rev() {
        let pill = Rect::from_min_size(
            Pos2::new(refs_right - pill_width, rect.center().y - 7.0),
            Vec2::new(*pill_width, 14.0),
        );
        draw_ref(&painter, theme, &pill, reference);
        refs_right = pill.left() - 3.0;
    }

    let text_left = lane_x + 13.0;
    let text_right = refs_right - 6.0;
    let text_width = (text_right - text_left).max(1.0);
    let mut job = LayoutJob::default();
    job.wrap.max_width = text_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('\u{2026}');
    job.append(
        &commit.subject,
        0.0,
        TextFormat {
            font_id: design::ui(11.5),
            color: foreground,
            ..Default::default()
        },
    );
    if text_width > 250.0 {
        job.append(
            "   ",
            0.0,
            TextFormat {
                font_id: design::ui(10.5),
                color: muted,
                ..Default::default()
            },
        );
        job.append(
            &commit.author,
            0.0,
            TextFormat {
                font_id: design::ui(10.5),
                color: muted,
                ..Default::default()
            },
        );
    }
    let galley = painter.layout_job(job);
    painter.galley(
        Pos2::new(text_left, rect.center().y - galley.size().y * 0.5),
        galley,
        foreground,
    );

    let refs = commit
        .refs
        .iter()
        .map(|reference| reference.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let tooltip = if refs.is_empty() {
        format!(
            "{}\n{} \u{2014} {}",
            commit.short, commit.subject, commit.author
        )
    } else {
        format!(
            "{}\n{} \u{2014} {}\n{}",
            commit.short, commit.subject, commit.author, refs
        )
    };
    let response = response.on_hover_text(tooltip);
    if response.clicked() {
        *action = Some(SidebarAction::Git(GitUiAction::OpenHistory));
    }
}

fn draw_ref(painter: &egui::Painter, theme: &Theme, rect: &Rect, reference: &GitRef) {
    let accent = color32(theme.colors.accent);
    let warning = color32(theme.colors.warning);
    let color = if reference.kind == GitRefKind::Tag {
        warning
    } else if reference.head || reference.kind == GitRefKind::Head {
        accent
    } else {
        color32(theme.colors.muted)
    };
    painter.rect_filled(
        *rect,
        CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 22),
    );
    painter.rect_stroke(
        *rect,
        CornerRadius::same(4),
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 70),
        ),
        egui::StrokeKind::Inside,
    );
    let font = design::ui(9.5);
    let mut text_x = rect.left() + 5.0;
    if reference.kind == GitRefKind::Tag {
        icons::tag(
            painter,
            Rect::from_center_size(Pos2::new(text_x + 4.0, rect.center().y), Vec2::splat(8.0)),
            color,
        );
        text_x += 11.0;
    }
    painter.text(
        Pos2::new(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        &reference.name,
        font,
        color,
    );
}

/// Repository disclosure row. The title is truncated, never wrapped.
fn repo_header(ui: &mut Ui, theme: &Theme, title: &str, path: &str, open: bool) -> bool {
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, SCM_HEADER_HEIGHT), Sense::click());
    let painter = ui.painter_at(rect);
    if response.hovered() {
        painter.rect_filled(rect, 0.0, design::hover_overlay());
    }
    let muted = color32(theme.colors.muted);
    icons::chevron(
        &painter,
        Rect::from_center_size(
            Pos2::new(rect.left() + 8.0, rect.center().y),
            Vec2::splat(design::TREE_CHEVRON),
        ),
        muted,
        open,
    );
    let font = design::ui(12.0);
    let available = rect.width() - 26.0;
    let char_width = ui.fonts(|fonts| fonts.glyph_width(&font, 'M')).max(1.0);
    let max_chars = (available / char_width).floor().max(1.0) as usize;
    painter.text(
        Pos2::new(rect.left() + 21.0, rect.center().y),
        Align2::LEFT_CENTER,
        truncate_end(title, max_chars),
        font,
        color32(theme.colors.foreground),
    );
    let clicked = response.clicked();
    response.on_hover_text(path);
    clicked
}

struct GroupButton {
    icon: fn(&egui::Painter, Rect, Color32),
    hint: &'static str,
    action: GitUiAction,
}

/// Section header with a count badge and icon-only actions.
///
/// Drawing this row manually is deliberate: egui's horizontal layout will
/// happily squeeze a label until it wraps mid-word when the actions are wide.
/// A measured ellipsis keeps the title intact at every sidebar width.
#[allow(clippy::too_many_arguments)]
fn group_header(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    count: usize,
    open: &mut bool,
    buttons: &[GroupButton],
    busy: bool,
    action: &mut Option<SidebarAction>,
) {
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, SCM_HEADER_HEIGHT), Sense::click());
    let painter = ui.painter_at(rect);
    if response.hovered() {
        painter.rect_filled(rect, 0.0, design::hover_overlay());
    }
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let accent = color32(theme.colors.accent);

    icons::chevron(
        &painter,
        Rect::from_center_size(
            Pos2::new(rect.left() + 8.0, rect.center().y),
            Vec2::splat(design::TREE_CHEVRON),
        ),
        muted,
        *open,
    );

    let badge_text = count.to_string();
    let badge_font = design::ui(9.5);
    let badge_width = (design::text_width(&painter, &badge_font, &badge_text) + 9.0).max(16.0);
    let badge = Rect::from_center_size(
        Pos2::new(rect.right() - 5.0 - badge_width * 0.5, rect.center().y),
        Vec2::new(badge_width, 15.0),
    );
    painter.rect_filled(
        badge,
        CornerRadius::same(7),
        color32_alpha(theme.colors.accent, 38),
    );
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        badge_text,
        badge_font,
        accent,
    );

    let mut action_right = badge.left() - 3.0;
    let mut clicked = None;
    // Draw in reverse so the first action in the list is the leftmost icon.
    for (index, button) in buttons.iter().enumerate().rev() {
        if action_right - SCM_ACTION_BUTTON < rect.left() + 20.0 {
            break;
        }
        let button_rect = Rect::from_center_size(
            Pos2::new(action_right - SCM_ACTION_BUTTON * 0.5, rect.center().y),
            Vec2::splat(SCM_ACTION_BUTTON),
        );
        action_right = button_rect.left() - 1.0;
        let enabled = !busy && count > 0;
        let response = ui.interact(
            button_rect,
            ui.id().with(("scm-group-action", title, index)),
            Sense::click(),
        );
        if response.hovered() && enabled {
            painter.rect_filled(button_rect, CornerRadius::same(3), design::hover_overlay());
        }
        (button.icon)(
            &painter,
            button_rect.shrink(4.5),
            if enabled {
                if response.hovered() {
                    foreground
                } else {
                    muted
                }
            } else {
                color32_alpha(theme.colors.muted, 90)
            },
        );
        response.clone().on_hover_text(button.hint);
        if enabled && response.clicked() {
            clicked = Some(button.action.clone());
        }
    }

    let title_x = rect.left() + 21.0;
    let available = (action_right - title_x - 4.0).max(0.0);
    let font = design::ui(11.5);
    let char_width = ui.fonts(|fonts| fonts.glyph_width(&font, 'M')).max(1.0);
    let max_chars = (available / char_width).floor().max(1.0) as usize;
    painter.text(
        Pos2::new(title_x, rect.center().y),
        Align2::LEFT_CENTER,
        truncate_end(title, max_chars),
        font,
        muted,
    );

    if let Some(next) = clicked {
        *action = Some(SidebarAction::Git(next));
        return;
    }
    if response.clicked() {
        *open = !*open;
    }
}

/// Full-width split commit button.
///
/// Returns true when the main button was clicked; the split half opens a menu
/// for amend and commit options.
fn commit_button(
    ui: &mut Ui,
    theme: &Theme,
    enabled: bool,
    amend: bool,
    label: &str,
    action: &mut Option<SidebarAction>,
) -> bool {
    let width = ui.available_width();
    let height = 24.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let split_width = 24.0f32.min(width * 0.25);
    let main_rect = Rect::from_min_max(
        rect.min,
        Pos2::new(rect.right() - split_width, rect.bottom()),
    );
    let split_rect =
        Rect::from_min_max(Pos2::new(rect.right() - split_width, rect.top()), rect.max);
    let main = ui.interact(main_rect, ui.id().with("scm-commit"), Sense::click());
    let split = ui.interact(split_rect, ui.id().with("scm-commit-menu"), Sense::click());

    let accent = color32(theme.colors.accent);
    let foreground = color32(theme.colors.foreground);
    let fill = if enabled {
        if main.hovered() || main.is_pointer_button_down_on() {
            shade(accent, 1.12)
        } else {
            accent
        }
    } else {
        color32(theme.colors.panel2)
    };
    let split_fill = if split.hovered() || split.is_pointer_button_down_on() {
        if enabled {
            shade(accent, 1.12)
        } else {
            color32(theme.colors.border)
        }
    } else {
        fill
    };
    let text_color = if enabled {
        contrast_text(accent, foreground)
    } else {
        color32(theme.colors.muted)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        main_rect,
        CornerRadius {
            nw: 3,
            sw: 3,
            ne: 0,
            se: 0,
        },
        fill,
    );
    painter.rect_filled(
        split_rect,
        CornerRadius {
            nw: 0,
            sw: 0,
            ne: 3,
            se: 3,
        },
        split_fill,
    );
    painter.vline(
        split_rect.left(),
        rect.y_range(),
        Stroke::new(1.0_f32, color32_alpha(theme.colors.background, 90)),
    );

    let text = label;
    let font = design::ui(11.5);
    let text_width = design::text_width(&painter, &font, text);
    let total = 10.0 + 5.0 + text_width;
    let start_x = main_rect.center().x - total * 0.5;
    icons::check(
        &painter,
        Rect::from_center_size(Pos2::new(start_x + 5.0, rect.center().y), Vec2::splat(10.0)),
        text_color,
    );
    painter.text(
        Pos2::new(start_x + 15.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        text_color,
    );
    icons::chevron(
        &painter,
        Rect::from_center_size(split_rect.center(), Vec2::splat(10.0)),
        if enabled {
            text_color
        } else {
            color32(theme.colors.muted)
        },
        true,
    );
    main.clone().on_hover_text(if amend {
        "Amend the last commit"
    } else {
        "Commit every change when nothing is staged"
    });
    split.clone().on_hover_text("Commit options");

    egui::Popup::menu(&split).show(|ui| {
        ui.set_min_width(190.0);
        let mut amend_value = amend;
        if ui.checkbox(&mut amend_value, "Amend last commit").changed() {
            *action = Some(SidebarAction::Git(GitUiAction::SetAmend(amend_value)));
        }
        ui.separator();
        if ui
            .add_enabled(enabled, Button::new("Commit & Push"))
            .on_hover_text("Commit, then push the current branch")
            .clicked()
        {
            *action = Some(SidebarAction::Git(GitUiAction::CommitAfter(
                tavryne_filesystem::CommitAfter::Push,
            )));
            ui.close();
        }
        if ui
            .add_enabled(enabled, Button::new("Commit & Sync"))
            .on_hover_text("Commit, then pull and push")
            .clicked()
        {
            *action = Some(SidebarAction::Git(GitUiAction::CommitAfter(
                tavryne_filesystem::CommitAfter::Sync,
            )));
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(
                enabled,
                Button::new(if amend { "Commit (Amend)" } else { "Commit" }),
            )
            .on_hover_text("Commit the staged changes")
            .clicked()
        {
            *action = Some(SidebarAction::Git(GitUiAction::Commit));
            ui.close();
        }
    });

    enabled && main.clicked()
}

/// One changed file. Actions stay hidden until hover, leaving the name and
/// status readable at narrow widths.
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
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, SCM_FILE_ROW_HEIGHT), Sense::click());
    let painter = ui.painter_at(rect);
    if response.hovered() {
        painter.rect_filled(rect, 0.0, design::hover_overlay());
    }

    let status_width = 15.0;
    let actions_width = if response.hovered() && !busy {
        40.0
    } else {
        0.0
    };
    let name_x = rect.left() + 25.0;
    let name_right = rect.right() - status_width - actions_width;
    let font = design::ui(12.0);
    let char_width = ui.fonts(|fonts| fonts.glyph_width(&font, 'M')).max(1.0);
    let max_chars = ((name_right - name_x) / char_width).floor().max(1.0) as usize;
    // A bare filename reads best cut at the end. Paths keep their filename
    // visible by losing the middle of the directory instead.
    let label = if relative.contains('/') || relative.contains('\\') {
        truncate_middle(&relative, max_chars)
    } else {
        truncate_end(&relative, max_chars)
    };
    painter.text(
        Pos2::new(name_x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        color,
    );
    file_icons::draw(
        &painter,
        Rect::from_center_size(
            Pos2::new(rect.left() + 12.0, rect.center().y),
            design::TREE_FILE_GLYPH,
        ),
        file_icons::for_path(path),
    );
    if let Some(badge) = marker.badge() {
        painter.text(
            Pos2::new(rect.right() - 6.0, rect.center().y),
            Align2::RIGHT_CENTER,
            badge.to_string(),
            design::ui(design::TREE_STATUS_FONT),
            color,
        );
    }

    let mut clicked_action = None;
    if response.hovered() && !busy {
        let mut right = rect.right() - status_width;
        if staged {
            if small_icon_action(
                ui,
                &painter,
                Rect::from_center_size(
                    Pos2::new(right - SCM_ACTION_BUTTON * 0.5, rect.center().y),
                    Vec2::splat(SCM_ACTION_BUTTON),
                ),
                ui.id().with(("scm-file-action", path, staged, "unstage")),
                icons::minus,
                "Unstage",
                foreground,
                muted,
            ) {
                clicked_action = Some(GitUiAction::Unstage(vec![path.to_path_buf()]));
            }
        } else {
            if small_icon_action(
                ui,
                &painter,
                Rect::from_center_size(
                    Pos2::new(right - SCM_ACTION_BUTTON * 0.5, rect.center().y),
                    Vec2::splat(SCM_ACTION_BUTTON),
                ),
                ui.id().with(("scm-file-action", path, staged, "stage")),
                icons::plus,
                "Stage",
                foreground,
                muted,
            ) {
                clicked_action = Some(GitUiAction::Stage(vec![path.to_path_buf()]));
            }
            right -= SCM_ACTION_BUTTON + 1.0;
            if small_icon_action(
                ui,
                &painter,
                Rect::from_center_size(
                    Pos2::new(right - SCM_ACTION_BUTTON * 0.5, rect.center().y),
                    Vec2::splat(SCM_ACTION_BUTTON),
                ),
                ui.id().with(("scm-file-action", path, staged, "discard")),
                icons::undo,
                "Discard changes",
                foreground,
                muted,
            ) {
                clicked_action = Some(GitUiAction::Discard(vec![path.to_path_buf()]));
            }
        }
    }

    let response = response.on_hover_text(format!("{}\n{}", path.display(), marker.label()));
    if let Some(next) = clicked_action {
        *action = Some(SidebarAction::Git(next));
        return;
    }
    if response.clicked() {
        *action = Some(SidebarAction::OpenFile(path.to_path_buf()));
    }
    response.context_menu(|ui| {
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
        } else if ui.button("Stage").clicked() {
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
    });
}

#[allow(clippy::too_many_arguments)]
fn small_icon_action(
    ui: &mut Ui,
    painter: &egui::Painter,
    rect: Rect,
    id: egui::Id,
    icon: fn(&egui::Painter, Rect, Color32),
    hint: &str,
    foreground: Color32,
    muted: Color32,
) -> bool {
    let response = ui.interact(rect, id, Sense::click());
    if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(3), design::hover_overlay());
    }
    icon(
        painter,
        rect.shrink(4.5),
        if response.hovered() {
            foreground
        } else {
            muted
        },
    );
    response.on_hover_text(hint).clicked()
}

/// A borderless toolbar icon.
fn icon_button(
    ui: &mut Ui,
    icon: fn(&egui::Painter, Rect, Color32),
    hint: &str,
    enabled: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::splat(SCM_ACTION_BUTTON),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if response.hovered() && enabled {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), design::hover_overlay());
    }
    icon(
        ui.painter(),
        rect.shrink(4.0),
        if !enabled {
            Color32::from_gray(110)
        } else if response.hovered() {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().weak_text_color()
        },
    );
    response.on_hover_text(hint)
}

fn chevron_button(ui: &mut Ui, open: bool, hint: &str, enabled: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(14.0, SCM_ACTION_BUTTON),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if response.hovered() && enabled {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), design::hover_overlay());
    }
    icons::chevron(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(design::TREE_CHEVRON)),
        if enabled {
            ui.visuals().weak_text_color()
        } else {
            Color32::from_gray(110)
        },
        open,
    );
    response.on_hover_text(hint)
}

fn contrast_text(background: Color32, fallback: Color32) -> Color32 {
    let luminance = 0.2126 * f32::from(background.r())
        + 0.7152 * f32::from(background.g())
        + 0.0722 * f32::from(background.b());
    if luminance > 150.0 {
        Color32::from_rgb(0x12, 0x13, 0x16)
    } else {
        fallback
    }
}
struct SearchFieldOption<'a> {
    label: &'a str,
    hint: &'a str,
    value: &'a mut bool,
}

/// A compact search field with option toggles inside its trailing edge.
fn search_field(
    ui: &mut Ui,
    theme: &Theme,
    text: &mut String,
    hint: &str,
    options: &mut [SearchFieldOption<'_>],
    id_salt: &str,
    width: f32,
) -> (egui::Response, bool) {
    let mut toggled = false;
    let field =
        ui.allocate_ui_with_layout(Vec2::new(width, 28.0), Layout::top_down(Align::Min), |ui| {
            let frame = Frame::new()
                .fill(color32(theme.colors.input_background))
                .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 1.0;
                        let options_width =
                            options.len() as f32 * 18.0 + options.len().saturating_sub(1) as f32;
                        let clear_width = if text.is_empty() { 0.0 } else { 16.0 };
                        let edit_width =
                            (ui.available_width() - options_width - clear_width - 1.0).max(20.0);
                        let response = ui.add_sized(
                            Vec2::new(edit_width, 20.0),
                            TextEdit::singleline(text)
                                .hint_text(hint)
                                .font(design::ui(12.5))
                                .frame(false)
                                .margin(Margin::ZERO)
                                .id_salt(id_salt),
                        );
                        for option in options.iter_mut() {
                            if option_toggle(ui, theme, option.value, option.label, option.hint) {
                                toggled = true;
                            }
                        }
                        if !text.is_empty() {
                            let (clear_rect, clear) =
                                ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                            if clear.hovered() {
                                ui.painter().rect_filled(
                                    clear_rect,
                                    CornerRadius::same(3),
                                    design::hover_overlay(),
                                );
                            }
                            icons::close(
                                ui.painter(),
                                clear_rect.shrink(3.0),
                                color32(theme.colors.muted),
                            );
                            if clear.clicked() {
                                text.clear();
                                toggled = true;
                            }
                        }
                        response
                    })
                    .inner
                });
            let response = frame.inner;
            if response.has_focus() {
                ui.painter().rect_stroke(
                    frame.response.rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, color32(theme.colors.accent)),
                    egui::StrokeKind::Inside,
                );
            }
            response
        });
    (field.inner, toggled)
}

fn option_toggle(ui: &mut Ui, theme: &Theme, value: &mut bool, label: &str, hint: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
    let accent = color32(theme.colors.accent);
    let muted = color32(theme.colors.muted);
    if *value {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(3),
            color32_alpha(theme.colors.accent, 40),
        );
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), design::hover_overlay());
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        design::ui(11.0),
        if *value { accent } else { muted },
    );
    let clicked = response.clicked();
    if clicked {
        *value = !*value;
    }
    response.on_hover_text(hint);
    clicked
}

/// The disclosure that shows or hides the replace field.
fn replace_toggle(ui: &mut Ui, theme: &Theme, open: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(14.0, 26.0), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), design::hover_overlay());
    }
    icons::chevron(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(rect.center().x, rect.top() + 13.0),
            Vec2::splat(design::TREE_CHEVRON),
        ),
        color32(theme.colors.muted),
        open,
    );
    let clicked = response.clicked();
    response.on_hover_text(if open { "Hide Replace" } else { "Show Replace" });
    clicked
}

fn replace_all_button(ui: &mut Ui, theme: &Theme, enabled: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(24.0, 26.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), design::hover_overlay());
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        "ab\u{2192}",
        design::ui(11.0),
        if enabled {
            color32(theme.colors.foreground)
        } else {
            Color32::from_gray(110)
        },
    );
    let clicked = response.clicked();
    response.on_hover_text("Replace All");
    clicked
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
    let mut preserve_case = state.preserve_case;
    let status = state.status;
    let error = state.error.clone();
    let results = state.results.clone();
    let replacing = state.replacing;

    let mut start_search = false;
    let mut rerun = false;
    let muted = color32(theme.colors.muted);
    let has_results = results
        .as_ref()
        .map(|results| !results.is_empty())
        .unwrap_or(false);
    let replace_id = ui.id().with("search-replace-open");
    let mut replace_open = ui
        .data(|data| data.get_temp::<bool>(replace_id))
        .unwrap_or(false);

    if root.is_none() {
        ui.add_space(4.0);
        ui.label(
            RichText::new("Open a folder to search its files.")
                .size(13.0)
                .color(muted),
        );
    }

    ui.add_space(3.0);
    let mut replace_toggled = false;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if replace_toggle(ui, theme, replace_open) {
            replace_toggled = true;
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let width = ui.available_width();
            let mut options = [
                SearchFieldOption {
                    label: "Aa",
                    hint: "Match case",
                    value: &mut case_sensitive,
                },
                SearchFieldOption {
                    label: "ab",
                    hint: "Match whole word",
                    value: &mut whole_word,
                },
                SearchFieldOption {
                    label: ".*",
                    hint: "Use regular expression",
                    value: &mut regex,
                },
            ];
            let (query_response, _toggled) = search_field(
                ui,
                theme,
                &mut query,
                "Search",
                &mut [],
                "search-query",
                width,
            );
            if query_response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))
            {
                start_search = true;
            }

            let summary = match (&results, status) {
                (Some(results), SearchStatus::Done) if !results.is_empty() => {
                    let files = results.by_file().len();
                    let result_label = if results.len() == 1 {
                        "result"
                    } else {
                        "results"
                    };
                    let file_label = if files == 1 { "file" } else { "files" };
                    format!("{} {result_label} in {files} {file_label}", results.len())
                }
                _ => String::new(),
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for option in options.iter_mut() {
                    if option_toggle(ui, theme, option.value, option.label, option.hint) {
                        rerun = true;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !summary.is_empty() {
                        ui.label(RichText::new(summary).size(11.5).color(muted));
                    }
                });
            });

            if replace_open {
                let row_width = ui.available_width();
                let show_action = row_width >= 250.0;
                let action_width = if show_action { 29.0 } else { 0.0 };
                let field_width = (row_width - action_width).max(40.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let mut options = [SearchFieldOption {
                        label: "AB",
                        hint: "Preserve case",
                        value: &mut preserve_case,
                    }];
                    let (_response, _toggled) = search_field(
                        ui,
                        theme,
                        &mut replacement,
                        "Replace",
                        &mut options,
                        "search-replace",
                        field_width,
                    );
                    if show_action && replace_all_button(ui, theme, has_results && !replacing) {
                        *action = Some(SidebarAction::ReplaceAll);
                    }
                });
            }
        });
    });
    if replace_toggled {
        replace_open = !replace_open;
        ui.data_mut(|data| data.insert_temp(replace_id, replace_open));
    }

    if replacing {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Replacing\u{2026}").size(12.0).color(muted));
        });
    }

    if status == SearchStatus::Running {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Searching\u{2026}").size(12.0).color(muted));
        });
    }
    if let Some(message) = &error {
        ui.label(
            RichText::new(message)
                .size(12.0)
                .color(color32(theme.colors.error)),
        );
    }

    if let Some(results) = &results {
        if results.is_empty() && status == SearchStatus::Done {
            ui.add_space(6.0);
            ui.label(
                RichText::new("No results")
                    .italics()
                    .size(12.5)
                    .color(muted),
            );
        } else if !results.is_empty() {
            let grouped = results.by_file();
            ui.add_space(2.0);
            if results.truncated {
                ui.label(
                    RichText::new("Results were truncated")
                        .size(11.0)
                        .color(color32(theme.colors.warning)),
                );
            }
            ScrollArea::vertical()
                .id_salt("search-results")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let width = ui.available_width();
                    let mut shown = 0usize;
                    'files: for (path, matches) in grouped {
                        let open = search_group_row(
                            ui,
                            theme,
                            root.as_deref(),
                            &path,
                            matches.len(),
                            width,
                        );
                        if open {
                            for &found in &matches {
                                if shown >= MAX_SEARCH_ROWS {
                                    break;
                                }
                                shown += 1;
                                if search_match_row(ui, theme, found, width) {
                                    *action = Some(SidebarAction::OpenMatch(found.clone()));
                                }
                            }
                        }
                        if shown >= MAX_SEARCH_ROWS {
                            ui.label(
                                RichText::new("More results are not shown")
                                    .italics()
                                    .size(11.0)
                                    .color(muted),
                            );
                            break 'files;
                        }
                    }
                });
        }
    }

    // Apply edits only after every immutable borrow of the search state has
    // ended, so the sidebar can safely request a new search. Hidden-file and
    // ignore options are changed from the header menu after this frame.
    let state = app.search_state_mut();
    state.query = query;
    state.replacement = replacement;
    state.case_sensitive = case_sensitive;
    state.whole_word = whole_word;
    state.regex = regex;
    state.preserve_case = preserve_case;

    if start_search || rerun {
        // Restart so Enter or an option toggle supersedes any in-flight
        // search instead of failing with a search-in-progress error. This
        // also keeps completed results consistent with the visible options.
        if let Err(error) = app.restart_search() {
            app.notify_error(error.to_string());
        }
    }
}

/// Draw a file group header in the search results and return whether its
/// matches are expanded.
///
/// The disclosure state is remembered per path so a group the user collapsed
/// stays collapsed across frames. Read the stored value first, then toggle and
/// write it back, so a click cannot flip the group twice in one frame.
fn search_group_row(
    ui: &mut Ui,
    theme: &Theme,
    root: Option<&Path>,
    path: &Path,
    count: usize,
    width: f32,
) -> bool {
    let id = ui.id().with(("search-group", path));
    let mut open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(true);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, SEARCH_GROUP_ROW_HEIGHT), Sense::click());
    let painter = ui.painter_at(rect);
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    if response.hovered() {
        painter.rect_filled(
            rect,
            CornerRadius::same(4),
            color32_alpha(theme.colors.selection, 140),
        );
    }

    let left = rect.left() + 4.0;
    painter.text(
        Pos2::new(left + 5.0, rect.center().y),
        Align2::CENTER_CENTER,
        if open { "\u{25be}" } else { "\u{25b8}" },
        design::ui(10.0),
        muted,
    );
    let icon_center = Pos2::new(left + 10.0 + 4.0 + 6.5, rect.center().y);
    file_icons::draw(
        &painter,
        Rect::from_center_size(icon_center, Vec2::splat(13.0)),
        file_icons::for_path(path),
    );

    let name_font = design::ui(11.5);
    let small_font = design::ui(10.5);
    let count_text = count.to_string();
    let count_width = design::text_width(&painter, &small_font, &count_text);
    let count_right = rect.right() - 6.0;
    let text_right = (count_right - count_width - 8.0).max(left);
    let name_x = left + 10.0 + 4.0 + 13.0 + 6.0;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let name_available = (text_right - name_x).max(0.0);
    let name_width = design::text_width(&painter, &name_font, &file_name);
    // The file name always wins; the directory label gives up room instead.
    let name_chars = (name_available
        / ui.fonts(|fonts| fonts.glyph_width(&name_font, 'M'))
            .max(1.0))
    .floor();
    let name = if name_width <= name_available {
        file_name.clone()
    } else {
        truncate_end(&file_name, (name_chars as usize).max(1))
    };
    let name_width = if name == file_name {
        name_width
    } else {
        design::text_width(&painter, &name_font, &name)
    };
    painter.text(
        Pos2::new(name_x, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        name_font,
        foreground,
    );

    let directory = match (root, path.parent()) {
        (Some(root), Some(parent)) if parent != root => relative_display(root, parent),
        _ => String::new(),
    };
    let directory_x = name_x + name_width + 6.0;
    let directory_available = (text_right - directory_x).max(0.0);
    if !directory.is_empty() && directory_available > 8.0 {
        let char_width = ui
            .fonts(|fonts| fonts.glyph_width(&small_font, 'M'))
            .max(1.0);
        let chars = (directory_available / char_width).floor().max(1.0) as usize;
        painter.text(
            Pos2::new(directory_x, rect.center().y),
            Align2::LEFT_CENTER,
            truncate_end(&directory, chars),
            small_font.clone(),
            muted,
        );
    }
    painter.text(
        Pos2::new(count_right, rect.center().y),
        Align2::RIGHT_CENTER,
        count_text,
        small_font,
        muted,
    );

    if response.clicked() {
        open = !open;
        ui.data_mut(|data| data.insert_temp(id, open));
    }
    let _ = response.on_hover_text(path.display().to_string());
    open
}

/// Draw one search match row and return whether it was clicked.
fn search_match_row(ui: &mut Ui, theme: &Theme, found: &SearchMatch, width: f32) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, SEARCH_MATCH_ROW_HEIGHT), Sense::click());
    let painter = ui.painter_at(rect);
    if response.hovered() {
        painter.rect_filled(
            rect,
            CornerRadius::same(3),
            color32_alpha(theme.colors.selection, 90),
        );
    }

    let left = rect.left() + 14.0;
    painter.text(
        Pos2::new(left + 34.0, rect.center().y),
        Align2::RIGHT_CENTER,
        found.line_number().to_string(),
        design::ui(10.5),
        color32(theme.colors.muted),
    );
    let text_x = left + 38.0 + 6.0;
    let mut job = match_layout(found, theme);
    job.wrap.max_width = (rect.right() - 4.0 - text_x).max(1.0);
    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    painter.galley(
        Pos2::new(text_x, rect.center().y - galley.size().y * 0.5),
        galley,
        Color32::PLACEHOLDER,
    );
    response.clicked()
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

    let font = design::mono(11.0);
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
