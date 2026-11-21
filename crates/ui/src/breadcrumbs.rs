//! Path breadcrumbs above an editor pane.
//!
//! Breadcrumbs are a projection of the active tab: the file path split into
//! clickable directory segments plus the language and git state on the right.
//! Clicking a directory reveals it in the explorer; the file itself is not a
//! navigation target.

use std::path::{Path, PathBuf};

use egui::{FontFamily, FontId, RichText, Sense, Ui};
use tavryne_app::{Application, Pane, SidebarView};
use tavryne_theme::Theme;

use crate::util::{color32, git_status_color, truncate_middle};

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
    let language = tab.language().label();
    let root = app
        .workspace()
        .map(|workspace| workspace.root().to_path_buf());
    let git = path.as_deref().and_then(|path| app.git_status_for(path));

    let segments = match &path {
        Some(path) => segments(path, root.as_deref()),
        None => vec![Segment {
            name: title.clone(),
            target: None,
        }],
    };

    let mut reveal = None;
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let runnable = app.can_run_active();
    let run_hint = if !app.settings().tools.coderun.enabled {
        "CodeRun is disabled in Settings".to_string()
    } else if app.coderun_state().install.is_none() {
        "CodeRun is not installed yet. Install it from Settings.".to_string()
    } else if path.is_none() {
        "Save the file before running it".to_string()
    } else {
        "CodeRun does not support this file type".to_string()
    };
    egui::Frame::new()
        .fill(color32(theme.colors.panel))
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (index, segment) in segments.iter().enumerate() {
                    if index > 0 {
                        ui.label(
                            RichText::new("\u{203A}")
                                .size(10.0)
                                .color(color32(theme.colors.border)),
                        );
                    }
                    let last = index + 1 == segments.len();
                    let text = RichText::new(truncate_middle(&segment.name, 36))
                        .size(10.5)
                        .color(if last { foreground } else { muted });
                    match &segment.target {
                        Some(directory) if !last => {
                            let response = ui
                                .add(egui::Label::new(text).sense(Sense::click()))
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(directory.display().to_string());
                            if response.clicked() {
                                reveal = Some(directory.clone());
                            }
                        }
                        _ => {
                            ui.label(text);
                        }
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let run = ui.add_enabled(
                        runnable,
                        egui::Button::new(RichText::new("\u{25B6}").size(11.0).color(
                            if runnable {
                                color32(theme.colors.success)
                            } else {
                                muted
                            },
                        ))
                        .frame(false),
                    );
                    let run = if runnable {
                        run.on_hover_text(format!("Run {title} with CodeRun (Ctrl+F5)"))
                    } else {
                        run.on_hover_text(run_hint)
                    };
                    if run.clicked() {
                        if let Err(error) = app.run_active_file() {
                            log::debug!("run request was not started: {error}");
                        }
                    }
                    ui.label(
                        RichText::new(language)
                            .size(10.0)
                            .color(color32(theme.colors.muted)),
                    );
                    if let Some(status) = git {
                        ui.label(
                            RichText::new(status.letter().to_string())
                                .font(FontId::new(10.0, FontFamily::Monospace))
                                .color(git_status_color(status, theme)),
                        )
                        .on_hover_text(status.label());
                    }
                });
            });
        });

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
