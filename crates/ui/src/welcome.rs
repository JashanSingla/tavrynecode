//! The native Welcome editor tab.
//!
//! Welcome is a virtual tab in the application core. This module only draws
//! the page and returns the action the shell should apply, so the layout stays
//! a projection of state just like every other panel.

use std::hash::Hash;
use std::path::{Path, PathBuf};

use egui::{
    Align, Align2, Button, CornerRadius, CursorIcon, Frame, Id, Key, Layout, Margin, Pos2, Rect,
    Response, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use tavryne_app::{Application, CloneStatus, WalkthroughId};
use tavryne_theme::Theme;

use crate::design;
use crate::util::{color32, color32_alpha, truncate_middle};

/// A request produced by the Welcome page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WelcomeAction {
    NewFile,
    OpenFile,
    OpenFolder,
    CloneRepository,
    RetryClone(String),
    DismissClone,
    OpenRecent(PathBuf),
    OpenRecentInNewWindow(PathBuf),
    RemoveRecent(PathBuf),
    OpenWalkthrough(WalkthroughId),
    SetShowOnStartup(bool),
}

const MAX_CONTENT_WIDTH: f32 = 860.0;
const TWO_COLUMN_WIDTH: f32 = 720.0;
const INITIAL_RECENT: usize = 10;
const RECENT_ROW_HEIGHT: f32 = 38.0;
/// Height reserved below the scrolling content for the startup checkbox.
const FOOTER_HEIGHT: f32 = 48.0;

/// Stable id for the Welcome row that currently owns the keyboard.
///
/// The shell reads this before drawing so it can leave Enter, Space and Tab to
/// the focused row instead of treating them as editor input.
pub fn row_focus_id() -> Id {
    Id::new("welcome-row-focus")
}

/// Draw the Welcome page and return the action the user requested.
pub fn show(ui: &mut Ui, app: &Application, theme: &Theme) -> Option<WelcomeAction> {
    let mut action = None;
    ui.data_mut(|data| data.remove::<Id>(row_focus_id()));

    let available = ui.available_size();
    let scroll_height = (available.y - FOOTER_HEIGHT).max(1.0);
    let expanded_id = ui.id().with("welcome-recent-expanded");
    let visible_recent = visible_recent_count(ui, app, expanded_id);
    let has_more = app.recent_workspaces().len() > INITIAL_RECENT;
    let has_clone = app.clone_state().is_some();
    let estimate = content_height_estimate(available.x, visible_recent, has_more, has_clone);
    let top_space = ((scroll_height - estimate) * 0.5).max(24.0);

    ui.allocate_ui_with_layout(
        Vec2::new(available.x, scroll_height),
        Layout::top_down(Align::Min),
        |ui| {
            ScrollArea::vertical()
                .id_salt("welcome-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(top_space);
                    let full = ui.available_width();
                    let content = (full - 32.0).clamp(1.0, MAX_CONTENT_WIDTH);
                    let side = ((full - content) * 0.5).max(0.0);

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(side);
                        ui.vertical(|ui| {
                            ui.set_width(content);
                            header(ui, theme);
                            ui.add_space(24.0);

                            if content >= TWO_COLUMN_WIDTH {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    let gap = 28.0;
                                    let left_width = ((content - gap) * 0.56).floor();
                                    let right_width = (content - gap - left_width).max(1.0);
                                    ui.vertical(|ui| {
                                        ui.set_width(left_width);
                                        start(ui, theme, &mut action);
                                        clone_status(ui, app, theme, &mut action);
                                        ui.add_space(24.0);
                                        recent(ui, app, theme, expanded_id, &mut action);
                                    });
                                    ui.add_space(gap);
                                    ui.vertical(|ui| {
                                        ui.set_width(right_width);
                                        walkthroughs(ui, app, theme, &mut action);
                                    });
                                });
                            } else {
                                start(ui, theme, &mut action);
                                clone_status(ui, app, theme, &mut action);
                                ui.add_space(24.0);
                                recent(ui, app, theme, expanded_id, &mut action);
                                ui.add_space(24.0);
                                walkthroughs(ui, app, theme, &mut action);
                            }

                            ui.add_space(24.0);
                        });
                    });
                    ui.add_space(24.0);
                });
        },
    );

    ui.add_space(6.0);
    startup_preference(ui, app, theme, &mut action);
    ui.add_space(10.0);
    action
}

fn header(ui: &mut Ui, theme: &Theme) {
    ui.label(
        RichText::new("Tavryne Code")
            .size(28.0)
            .strong()
            .color(color32(theme.colors.foreground)),
    );
    ui.add_space(3.0);
    ui.label(
        RichText::new("A native, Rust-first editor")
            .size(12.0)
            .color(color32(theme.colors.muted)),
    );
}

fn section_heading(ui: &mut Ui, theme: &Theme, title: &str) {
    ui.label(
        RichText::new(title)
            .size(11.0)
            .strong()
            .color(color32(theme.colors.foreground)),
    );
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0_f32, color32(theme.colors.border)),
    );
    ui.add_space(7.0);
}

fn start(ui: &mut Ui, theme: &Theme, action: &mut Option<WelcomeAction>) {
    section_heading(ui, theme, "Start");
    if action_row(ui, theme, "new-file", "New File\u{2026}") {
        *action = Some(WelcomeAction::NewFile);
    }
    if action_row(ui, theme, "open-file", "Open File\u{2026}") {
        *action = Some(WelcomeAction::OpenFile);
    }
    if action_row(ui, theme, "open-folder", "Open Folder\u{2026}") {
        *action = Some(WelcomeAction::OpenFolder);
    }
    if action_row(
        ui,
        theme,
        "clone-repository",
        "Clone Git Repository\u{2026}",
    ) {
        *action = Some(WelcomeAction::CloneRepository);
    }
}

/// A clickable row that also responds to Enter and Space when focused.
fn action_row(ui: &mut Ui, theme: &Theme, id_salt: &str, label: &str) -> bool {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 25.0), Sense::hover());
    let response = focusable_response(ui, rect, ("welcome-action", id_salt));
    let hovered = response.hovered();
    if hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), design::hover_overlay());
    }
    draw_focus_ring(ui, rect, response.has_focus(), theme);
    ui.painter().text(
        Pos2::new(rect.left() + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        design::mono(11.5),
        color32(if hovered || response.has_focus() {
            theme.colors.foreground
        } else {
            theme.colors.accent
        }),
    );
    activated(ui, &response)
}

fn recent(
    ui: &mut Ui,
    app: &Application,
    theme: &Theme,
    expanded_id: Id,
    action: &mut Option<WelcomeAction>,
) {
    section_heading(ui, theme, "Recent");
    let workspaces = app.recent_workspaces();
    if workspaces.is_empty() {
        ui.label(
            RichText::new("Projects you open will appear here.")
                .size(9.5)
                .italics()
                .color(color32(theme.colors.muted)),
        );
        return;
    }

    let expanded = ui
        .data(|data| data.get_temp::<bool>(expanded_id))
        .unwrap_or(false);
    let visible = if expanded {
        workspaces.len()
    } else {
        workspaces.len().min(INITIAL_RECENT)
    };

    for path in &workspaces[..visible] {
        let missing = app.recent_workspace_missing(path);
        recent_row(ui, theme, path, missing, action);
    }

    if workspaces.len() > INITIAL_RECENT {
        let label = if expanded {
            "Show less"
        } else {
            "More\u{2026}"
        };
        if action_row(ui, theme, "recent-more", label) {
            ui.data_mut(|data| data.insert_temp(expanded_id, !expanded));
        }
    }
}

fn recent_row(
    ui: &mut Ui,
    theme: &Theme,
    path: &Path,
    missing: bool,
    action: &mut Option<WelcomeAction>,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, RECENT_ROW_HEIGHT), Sense::hover());
    let actions_width = if missing { 24.0 } else { 48.0 };
    let main_rect = Rect::from_min_max(
        rect.min,
        Pos2::new(
            (rect.right() - actions_width).max(rect.left()),
            rect.bottom(),
        ),
    );
    let main =
        focusable_response(ui, main_rect, ("welcome-recent", path)).on_hover_cursor(if missing {
            CursorIcon::NotAllowed
        } else {
            CursorIcon::PointingHand
        });
    let main = if missing {
        main.on_hover_text("This folder no longer exists")
    } else {
        main
    };
    if main.hovered() && !missing {
        ui.painter()
            .rect_filled(main_rect, CornerRadius::same(3), design::hover_overlay());
    }
    draw_focus_ring(ui, main_rect, main.has_focus(), theme);

    let name = project_name(path);
    let detail = if missing {
        "Folder not found".to_string()
    } else {
        parent_display(path)
    };
    // A root path would otherwise repeat the project name on both lines.
    let detail = if detail == name {
        String::new()
    } else {
        detail
    };
    let name_color = if missing {
        theme.colors.muted
    } else {
        theme.colors.foreground
    };
    let detail_color = if missing {
        theme.colors.warning
    } else {
        theme.colors.muted
    };
    ui.painter().text(
        Pos2::new(main_rect.left() + 2.0, rect.center().y - 7.0),
        Align2::LEFT_CENTER,
        truncate_middle(&name, 34),
        design::mono(11.0),
        color32(name_color),
    );
    if !detail.is_empty() {
        ui.painter().text(
            Pos2::new(main_rect.left() + 2.0, rect.center().y + 7.0),
            Align2::LEFT_CENTER,
            truncate_middle(&detail, 46),
            design::mono(8.5),
            color32(detail_color),
        );
    }

    if activated(ui, &main) && !missing {
        *action = Some(WelcomeAction::OpenRecent(path.to_path_buf()));
    }

    if !missing {
        let new_window_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 28.0, rect.center().y),
            Vec2::splat(20.0),
        );
        let new_window = focusable_response(ui, new_window_rect, ("welcome-recent-window", path))
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Open in a new window");
        draw_focus_ring(ui, new_window_rect, new_window.has_focus(), theme);
        ui.painter().text(
            new_window_rect.center(),
            Align2::CENTER_CENTER,
            "\u{2197}",
            design::mono(11.0),
            color32(if new_window.hovered() || new_window.has_focus() {
                theme.colors.foreground
            } else {
                theme.colors.muted
            }),
        );
        if activated(ui, &new_window) {
            *action = Some(WelcomeAction::OpenRecentInNewWindow(path.to_path_buf()));
        }
    }

    let remove_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 8.0, rect.center().y),
        Vec2::splat(20.0),
    );
    let remove = focusable_response(ui, remove_rect, ("welcome-recent-remove", path))
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Remove from recent projects");
    draw_focus_ring(ui, remove_rect, remove.has_focus(), theme);
    ui.painter().text(
        remove_rect.center(),
        Align2::CENTER_CENTER,
        "\u{00D7}",
        design::mono(10.5),
        if remove.hovered() || remove.has_focus() {
            color32(theme.colors.foreground)
        } else {
            color32_alpha(theme.colors.muted, 160)
        },
    );
    if activated(ui, &remove) {
        *action = Some(WelcomeAction::RemoveRecent(path.to_path_buf()));
    }
}

fn clone_status(ui: &mut Ui, app: &Application, theme: &Theme, action: &mut Option<WelcomeAction>) {
    let Some(state) = app.clone_state() else {
        return;
    };
    ui.add_space(14.0);
    let failed = matches!(state.status, CloneStatus::Failed(_));
    Frame::new()
        .fill(if failed {
            color32_alpha(theme.colors.error, 16)
        } else {
            color32_alpha(theme.colors.accent, 14)
        })
        .stroke(Stroke::new(
            1.0_f32,
            color32(if failed {
                theme.colors.error
            } else {
                theme.colors.accent
            }),
        ))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if failed {
                    ui.label(
                        RichText::new("CLONE FAILED")
                            .size(7.5)
                            .strong()
                            .color(color32(theme.colors.error)),
                    );
                } else {
                    ui.add(egui::Spinner::new().size(10.0));
                    ui.label(
                        RichText::new("CLONING REPOSITORY")
                            .size(7.5)
                            .strong()
                            .color(color32(theme.colors.accent)),
                    );
                }
            });
            ui.add_space(3.0);
            ui.label(
                RichText::new(truncate_middle(&state.url, 52))
                    .size(9.5)
                    .color(color32(theme.colors.foreground)),
            )
            .on_hover_text(&state.url);
            ui.label(
                RichText::new(truncate_middle(&state.target.display().to_string(), 58))
                    .size(8.5)
                    .color(color32(theme.colors.muted)),
            )
            .on_hover_text(state.target.display().to_string());

            match &state.status {
                CloneStatus::Running => {
                    ui.add_space(3.0);
                    ui.label(
                        RichText::new("Git is downloading the repository in the background.")
                            .size(8.5)
                            .italics()
                            .color(color32(theme.colors.muted)),
                    );
                }
                CloneStatus::Failed(message) => {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(message)
                            .size(8.5)
                            .color(color32(theme.colors.error)),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(Button::new(RichText::new("Retry").size(9.5)))
                            .clicked()
                        {
                            *action = Some(WelcomeAction::RetryClone(state.url.clone()));
                        }
                        if ui
                            .add(Button::new(RichText::new("Dismiss").size(9.5)).frame(false))
                            .clicked()
                        {
                            *action = Some(WelcomeAction::DismissClone);
                        }
                    });
                }
            }
        });
}

fn walkthroughs(ui: &mut Ui, app: &Application, theme: &Theme, action: &mut Option<WelcomeAction>) {
    section_heading(ui, theme, "Walkthroughs");
    let state = app.walkthrough_state();
    for guide in WalkthroughId::ALL {
        let (done, total) = state.progress(guide);
        let response = Frame::new()
            .fill(color32(theme.colors.panel))
            .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(guide.title())
                        .size(10.5)
                        .strong()
                        .color(color32(theme.colors.foreground)),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(guide.description())
                        .size(8.5)
                        .color(color32(theme.colors.muted)),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    progress_bar(ui, done, total, theme, 64.0);
                    let (label, color) = if total > 0 && done == total {
                        ("Complete".to_string(), theme.colors.success)
                    } else if done == 0 {
                        ("Not started".to_string(), theme.colors.muted)
                    } else {
                        (format!("{done} of {total} steps"), theme.colors.muted)
                    };
                    ui.label(RichText::new(label).size(7.5).color(color32(color)));
                });
            })
            .response;
        let response = ui
            .interact(
                response.rect,
                ui.id().with(("welcome-walkthrough", guide.index())),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            *action = Some(WelcomeAction::OpenWalkthrough(guide));
        }
        ui.add_space(6.0);
    }
}

fn progress_bar(ui: &mut Ui, done: usize, total: usize, theme: &Theme, width: f32) {
    let fraction = if total == 0 {
        0.0
    } else {
        done as f32 / total as f32
    };
    let width = width.min(ui.available_width().max(24.0));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 3.0), Sense::hover());
    let radius = CornerRadius::same(2);
    ui.painter()
        .rect_filled(rect, radius, color32(theme.colors.border));
    if fraction > 0.0 {
        let filled = Rect::from_min_size(
            rect.min,
            Vec2::new((rect.width() * fraction).max(2.0), rect.height()),
        );
        ui.painter()
            .rect_filled(filled, radius, color32(theme.colors.accent));
    }
}

fn startup_preference(
    ui: &mut Ui,
    app: &Application,
    theme: &Theme,
    action: &mut Option<WelcomeAction>,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0_f32, color32(theme.colors.border)),
    );
    ui.add_space(12.0);
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        let mut enabled = app.settings().workbench.show_welcome_on_startup;
        let response = ui.checkbox(
            &mut enabled,
            RichText::new("Show welcome page on startup")
                .size(10.0)
                .color(color32(theme.colors.muted)),
        );
        if response.changed() {
            *action = Some(WelcomeAction::SetShowOnStartup(enabled));
        }
    });
}

/// A clickable region that can also receive keyboard focus.
fn focusable_response(ui: &Ui, rect: Rect, id_salt: impl Hash) -> Response {
    let response = ui.interact(rect, ui.id().with(id_salt), Sense::click());
    if response.clicked() {
        response.request_focus();
    }
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(row_focus_id(), response.id));
    }
    response
}

fn activated(ui: &Ui, response: &Response) -> bool {
    response.clicked()
        || (response.has_focus()
            && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space)))
}

fn draw_focus_ring(ui: &Ui, rect: Rect, focused: bool, theme: &Theme) {
    if focused {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            CornerRadius::same(3),
            Stroke::new(1.0_f32, color32(theme.colors.accent)),
            StrokeKind::Inside,
        );
    }
}

fn visible_recent_count(ui: &Ui, app: &Application, expanded_id: Id) -> usize {
    let workspaces = app.recent_workspaces();
    if workspaces.is_empty() {
        return 0;
    }
    let expanded = ui
        .data(|data| data.get_temp::<bool>(expanded_id))
        .unwrap_or(false);
    if expanded {
        workspaces.len()
    } else {
        workspaces.len().min(INITIAL_RECENT)
    }
}

/// Rough height of the main content, used only to balance short pages.
fn content_height_estimate(
    width: f32,
    visible_recent: usize,
    has_more: bool,
    has_clone: bool,
) -> f32 {
    let content = (width - 32.0).clamp(1.0, MAX_CONTENT_WIDTH);
    let left = 174.0
        + visible_recent as f32 * RECENT_ROW_HEIGHT
        + if has_more { 25.0 } else { 0.0 }
        + if has_clone { 104.0 } else { 0.0 };
    let right = 25.0 + WalkthroughId::ALL.len() as f32 * 74.0;
    let columns = if content >= TWO_COLUMN_WIDTH {
        left.max(right)
    } else {
        left + 24.0 + right
    };
    51.0 + 24.0 + columns + 24.0
}

fn project_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// The recent list already shows the project name, so the detail line shows
/// the folder that contains it.
fn parent_display(path: &Path) -> String {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => shortened_path(parent),
        _ => shortened_path(path),
    }
}

fn shortened_path(path: &Path) -> String {
    let Some(home) = home_directory() else {
        return path.display().to_string();
    };
    match path.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

fn home_directory() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_projects_use_the_folder_name() {
        assert_eq!(project_name(Path::new("/work/tavrynecode")), "tavrynecode");
        assert_eq!(project_name(Path::new("/")), "/");
    }

    #[test]
    fn shortened_paths_replace_the_home_directory() {
        let Some(home) = home_directory() else {
            return;
        };
        assert_eq!(
            shortened_path(&home.join("Desktop").join("tavrynecode")),
            format!("~/Desktop{}tavrynecode", std::path::MAIN_SEPARATOR)
        );
        assert_eq!(shortened_path(&home), "~");
    }

    #[test]
    fn recent_detail_uses_the_parent_folder() {
        assert_eq!(parent_display(Path::new("/work/tavrynecode")), "/work");
        assert_eq!(parent_display(Path::new("/")), "/");
    }
}
