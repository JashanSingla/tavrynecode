//! Path breadcrumbs above an editor pane.
//!
//! Breadcrumbs are a projection of the active tab: the file path split into
//! clickable directory segments plus the CodeRun affordance on the right.
//! Clicking a directory reveals it in the explorer; the file itself is not a
//! navigation target.

use std::path::{Path, PathBuf};

use egui::{Align2, Pos2, Rect, Sense, Ui, Vec2};
use tavryne_app::{Application, Pane, SidebarView};
use tavryne_theme::Theme;

use crate::design;
use crate::file_icons;
use crate::git;
use crate::icons;
use crate::util::{color32, truncate_middle};

struct Segment {
    name: String,
    target: Option<PathBuf>,
}

/// Draw the breadcrumb strip for one pane. Does nothing for an empty pane.
pub fn show(ui: &mut Ui, app: &mut Application, theme: &Theme, pane: Pane) {
    let id = match pane {
        Pane::Primary => app.primary_tab_id(),
        Pane::Secondary => app.secondary_tab_id(),
    };
    let Some(id) = id else {
        return;
    };
    let Some(tab) = app.tab(id) else {
        return;
    };
    let path = tab.path().map(Path::to_path_buf);
    let title = tab.title();
    let root = app
        .workspace()
        .map(|workspace| workspace.root().to_path_buf());

    let segments = match &path {
        Some(path) => segments(path, root.as_deref()),
        None => vec![Segment {
            name: title.clone(),
            target: None,
        }],
    };

    let rect = ui.max_rect();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, color32(theme.colors.panel));
    design::panel_line(
        &painter,
        rect,
        design::Edge::Bottom,
        color32(theme.colors.border),
    );

    let muted = color32(theme.colors.muted);
    let comment = color32(theme.syntax.comment);
    let foreground = color32(theme.colors.foreground);
    let font = design::mono(design::CRUMB_FONT);
    let strong = design::mono_medium(design::CRUMB_FONT);
    let separator = " / ";
    let separator_width = design::text_width(&painter, &font, separator);

    let mut x = rect.left() + design::CRUMBS_PADDING;
    let mut reveal = None;
    let mut last_status = None;
    let last = segments.len().saturating_sub(1);
    for (index, segment) in segments.iter().enumerate() {
        let is_last = index == last;
        if is_last {
            if let Some(path) = path.as_deref() {
                file_icons::draw(
                    &painter,
                    Rect::from_center_size(
                        Pos2::new(x + design::CRUMB_ICON * 0.5, rect.center().y),
                        Vec2::splat(design::CRUMB_ICON),
                    ),
                    file_icons::for_path(path),
                );
                x += design::CRUMB_ICON + 4.0;
            }
        }
        let name = truncate_middle(&segment.name, 36);
        let width = design::text_width(&painter, &font, &name);
        let hit = Rect::from_min_max(
            Pos2::new(x - 2.0, rect.top()),
            Pos2::new(x + width + 2.0, rect.bottom()),
        );
        let response = segment
            .target
            .as_ref()
            .filter(|_| !is_last)
            .map(|directory| {
                ui.interact(hit, ui.id().with(("crumb", index)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(directory.display().to_string())
            });
        let hovered = response.as_ref().is_some_and(|response| response.hovered());
        let segment_path = if is_last {
            path.as_deref()
        } else {
            segment.target.as_deref()
        };
        let status = segment_path.and_then(|path| app.git_status_for(path));
        if is_last {
            last_status = status;
        }
        painter.text(
            Pos2::new(x, rect.center().y),
            Align2::LEFT_CENTER,
            &name,
            if is_last {
                strong.clone()
            } else {
                font.clone()
            },
            if let Some(status) = status {
                git::status_color(theme, status)
            } else if is_last || hovered {
                foreground
            } else {
                muted
            },
        );
        if response.is_some_and(|response| response.clicked()) {
            reveal = segment.target.clone();
        }
        x += width;
        if !is_last {
            painter.text(
                Pos2::new(x, rect.center().y),
                Align2::LEFT_CENTER,
                separator,
                font.clone(),
                comment,
            );
            x += separator_width;
        }
    }

    if let Some(status) = last_status {
        if let Some(badge) = status.badge() {
            painter.text(
                Pos2::new(x + 5.0, rect.center().y),
                Align2::LEFT_CENTER,
                badge.to_string(),
                design::mono(design::CRUMB_FONT),
                git::status_color(theme, status),
            );
        }
    }

    // Run affordance, right aligned.
    let runnable = app.can_run_active();
    let run_color = if runnable {
        color32(theme.colors.accent)
    } else {
        muted
    };
    let run_font = design::mono(design::CRUMB_FONT);
    let label = "Run";
    let label_width = design::text_width(&painter, &run_font, label);
    let run_width = design::CRUMB_ICON + 4.0 + label_width;
    let run_left = rect.right() - design::CRUMBS_PADDING - run_width;
    let run_rect = Rect::from_min_max(
        Pos2::new(run_left - 4.0, rect.top()),
        Pos2::new(rect.right() - design::CRUMBS_PADDING + 4.0, rect.bottom()),
    );
    let response = ui
        .interact(run_rect, ui.id().with("crumb-run"), Sense::click())
        .on_hover_cursor(if runnable {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::Default
        });
    icons::play(
        &painter,
        Rect::from_center_size(
            Pos2::new(run_left + design::CRUMB_ICON * 0.5, rect.center().y),
            Vec2::splat(design::CRUMB_ICON),
        ),
        run_color,
    );
    painter.text(
        Pos2::new(run_left + design::CRUMB_ICON + 4.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        run_font,
        run_color,
    );
    let run_hint = if !app.settings().tools.coderun.enabled {
        "CodeRun is disabled in Settings".to_string()
    } else if app.coderun_state().install.is_none() {
        "CodeRun is not installed yet. Install it from Settings.".to_string()
    } else if path.is_none() {
        "Save the file before running it".to_string()
    } else {
        "CodeRun does not support this file type".to_string()
    };
    let response = if runnable {
        response.on_hover_text(format!("Run {title} with CodeRun (Ctrl+F5)"))
    } else {
        response.on_hover_text(run_hint)
    };
    if response.clicked() && runnable {
        if let Err(error) = app.run_active_file() {
            log::debug!("run request was not started: {error}");
        }
    }

    if let Some(directory) = reveal {
        app.set_sidebar(SidebarView::Explorer);
        if let Some(workspace) = app.workspace_mut() {
            workspace.reveal(directory);
        }
    }
}

fn segments(path: &Path, root: Option<&Path>) -> Vec<Segment> {
    if let Some(root) = root {
        if let Ok(relative) = path.strip_prefix(root) {
            let mut segments = vec![Segment {
                name: root
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| root.display().to_string()),
                target: Some(root.to_path_buf()),
            }];
            let mut current = PathBuf::new();
            let components: Vec<_> = relative.components().collect();
            for (index, component) in components.iter().enumerate() {
                current.push(component);
                let last = index + 1 == components.len();
                segments.push(Segment {
                    name: component.as_os_str().to_string_lossy().into_owned(),
                    target: if last {
                        None
                    } else {
                        Some(root.join(&current))
                    },
                });
            }
            return segments;
        }
    }

    path.components()
        .map(|component| Segment {
            name: component.as_os_str().to_string_lossy().into_owned(),
            target: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_workspace_path_into_clickable_directories() {
        let segments = segments(
            Path::new("/work/project/src/main.rs"),
            Some(Path::new("/work/project")),
        );
        let names: Vec<_> = segments.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["project", "src", "main.rs"]);
        assert_eq!(
            segments[0].target.as_deref(),
            Some(Path::new("/work/project"))
        );
        assert_eq!(
            segments[1].target.as_deref(),
            Some(Path::new("/work/project/src"))
        );
        assert!(segments[2].target.is_none());
    }

    #[test]
    fn falls_back_to_absolute_components_outside_the_workspace() {
        let segments = segments(Path::new("/tmp/file.rs"), Some(Path::new("/work")));
        assert!(segments.iter().all(|segment| segment.target.is_none()));
        assert_eq!(segments.last().unwrap().name, "file.rs");
    }
}
