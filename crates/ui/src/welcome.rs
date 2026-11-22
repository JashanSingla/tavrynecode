//! The native Welcome editor tab.
//!
//! Welcome is a virtual tab in the application core. This module only draws
//! the page and returns the action the shell should apply, so the layout stays
//! a projection of state just like every other panel.

use std::path::{Path, PathBuf};

use egui::{
    Align, Align2, CornerRadius, CursorIcon, Frame, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};
use tavryne_app::Application;
use tavryne_theme::Theme;

use crate::design;
use crate::util::{color32, color32_alpha, truncate_middle};

/// A request produced by the Welcome page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WelcomeAction {
    NewFile,
    OpenFile,
    OpenFolder,
    OpenRecent(PathBuf),
    OpenRecentInNewWindow(PathBuf),
    RemoveRecent(PathBuf),
    SetShowOnStartup(bool),
}

const MAX_CONTENT_WIDTH: f32 = 860.0;
const TWO_COLUMN_WIDTH: f32 = 720.0;
const INITIAL_RECENT: usize = 10;
const RECENT_ROW_HEIGHT: f32 = 38.0;
/// Recent folders are stat'ed at most this often, so a slow or disconnected
/// network mount cannot stall every frame.
const MISSING_CHECK_SECONDS: f64 = 5.0;

const WALKTHROUGHS: &[(&str, &str)] = &[
    (
        "Get Started with Tavryne Code",
        "Tabs, panes, the command palette and core shortcuts.",
    ),
    (
        "Learn the Editor Fundamentals",
        "Navigation, multi-cursor editing, search and replace.",
    ),
    (
        "Git and Source Control",
        "Review changes and work with the repository sidebar.",
    ),
    (
        "Rust Development Setup",
        "Formatting, CodeRun and the tools that ship with Tavryne.",
    ),
    (
        "Extensions and Customization",
        "Themes, keybindings and settings for your workflow.",
    ),
];

/// Draw the Welcome page and return the action the user requested.
pub fn show(ui: &mut Ui, app: &Application, theme: &Theme) -> Option<WelcomeAction> {
    let mut action = None;
    ScrollArea::vertical()
        .id_salt("welcome-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(24.0);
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
                                ui.add_space(24.0);
                                recent(ui, app, theme, &mut action);
                            });
                            ui.add_space(gap);
                            ui.vertical(|ui| {
                                ui.set_width(right_width);
                                walkthroughs(ui, theme);
                            });
                        });
                    } else {
                        start(ui, theme, &mut action);
                        ui.add_space(24.0);
                        recent(ui, app, theme, &mut action);
                        ui.add_space(24.0);
                        walkthroughs(ui, theme);
                    }

                    ui.add_space(24.0);
                    startup_preference(ui, app, theme, &mut action);
                    ui.add_space(24.0);
                });
            });
        });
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
    if action_row(ui, theme, "New File\u{2026}") {
        *action = Some(WelcomeAction::NewFile);
    }
    if action_row(ui, theme, "Open File\u{2026}") {
        *action = Some(WelcomeAction::OpenFile);
    }
    if action_row(ui, theme, "Open Folder\u{2026}") {
        *action = Some(WelcomeAction::OpenFolder);
    }
}

fn action_row(ui: &mut Ui, theme: &Theme, label: &str) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 25.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let hovered = response.hovered();
    if hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), design::hover_overlay());
    }
    ui.painter().text(
        Pos2::new(rect.left() + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        design::mono(11.5),
        color32(if hovered {
            theme.colors.foreground
        } else {
            theme.colors.accent
        }),
    );
    response.clicked()
}

fn recent(ui: &mut Ui, app: &Application, theme: &Theme, action: &mut Option<WelcomeAction>) {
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

    let expanded_id = ui.id().with("welcome-recent-expanded");
    let expanded = ui
        .data(|data| data.get_temp::<bool>(expanded_id))
        .unwrap_or(false);
    let visible = if expanded {
        workspaces.len()
    } else {
        workspaces.len().min(INITIAL_RECENT)
    };

    for path in &workspaces[..visible] {
        recent_row(ui, theme, path, action);
    }

    if workspaces.len() > INITIAL_RECENT {
        let label = if expanded {
            "Show less"
        } else {
            "More\u{2026}"
        };
        if action_row(ui, theme, label) {
            ui.data_mut(|data| data.insert_temp(expanded_id, !expanded));
        }
    }
}

fn recent_row(ui: &mut Ui, theme: &Theme, path: &Path, action: &mut Option<WelcomeAction>) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, RECENT_ROW_HEIGHT), Sense::hover());
    let missing = folder_is_missing(ui, path);
    let actions_width = if missing { 24.0 } else { 48.0 };
    let main_rect = Rect::from_min_max(
        rect.min,
        Pos2::new(
            (rect.right() - actions_width).max(rect.left()),
            rect.bottom(),
        ),
    );
    let main = ui
        .interact(
            main_rect,
            ui.id().with(("welcome-recent", path)),
            Sense::click(),
        )
        .on_hover_cursor(if missing {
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

    let name = project_name(path);
    let detail = if missing {
        "Folder not found".to_string()
    } else {
        shortened_path(path)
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
    ui.painter().text(
        Pos2::new(main_rect.left() + 2.0, rect.center().y + 7.0),
        Align2::LEFT_CENTER,
        truncate_middle(&detail, 46),
        design::mono(8.5),
        color32(detail_color),
    );

    if main.clicked() && !missing {
        *action = Some(WelcomeAction::OpenRecent(path.to_path_buf()));
    }

    if !missing {
        let new_window_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 28.0, rect.center().y),
            Vec2::splat(20.0),
        );
        let new_window = ui
            .interact(
                new_window_rect,
                ui.id().with(("welcome-recent-window", path)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Open in a new window");
        ui.painter().text(
            new_window_rect.center(),
            Align2::CENTER_CENTER,
            "\u{2197}",
            design::mono(11.0),
            color32(if new_window.hovered() {
                theme.colors.foreground
            } else {
                theme.colors.muted
            }),
        );
        if new_window.clicked() {
            *action = Some(WelcomeAction::OpenRecentInNewWindow(path.to_path_buf()));
        }
    }

    let remove_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 8.0, rect.center().y),
        Vec2::splat(20.0),
    );
    let remove = ui
        .interact(
            remove_rect,
            ui.id().with(("welcome-recent-remove", path)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Remove from recent projects");
    ui.painter().text(
        remove_rect.center(),
        Align2::CENTER_CENTER,
        "\u{00D7}",
        design::mono(10.5),
        if remove.hovered() {
            color32(theme.colors.foreground)
        } else {
            color32_alpha(theme.colors.muted, 160)
        },
    );
    if remove.clicked() {
        *action = Some(WelcomeAction::RemoveRecent(path.to_path_buf()));
    }
}

fn walkthroughs(ui: &mut Ui, theme: &Theme) {
    section_heading(ui, theme, "Walkthroughs");
    for (title, description) in WALKTHROUGHS {
        Frame::new()
            .fill(color32(theme.colors.panel))
            .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(*title)
                        .size(10.5)
                        .strong()
                        .color(color32(theme.colors.foreground)),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(*description)
                        .size(8.5)
                        .color(color32(theme.colors.muted)),
                );
            });
        ui.add_space(6.0);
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

fn folder_is_missing(ui: &Ui, path: &Path) -> bool {
    let id = ui.id().with(("welcome-recent-missing", path));
    let now = ui.input(|input| input.time);
    if let Some((checked_at, missing)) = ui.data(|data| data.get_temp::<(f64, bool)>(id)) {
        if now - checked_at < MISSING_CHECK_SECONDS {
            return missing;
        }
    }
    let missing = !path.is_dir();
    ui.data_mut(|data| data.insert_temp(id, (now, missing)));
    missing
}

fn project_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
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
            "~/Desktop/tavrynecode"
        );
        assert_eq!(shortened_path(&home), "~");
    }
}
