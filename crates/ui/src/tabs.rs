//! The global tab strip.
//!
//! Tabs are global; each pane shows one of them. The strip lists every open
//! document and marks which pane currently owns the tab. Geometry follows the
//! reference: 36px tall, 12px inline padding, a 2px top marker on the active
//! tab, a 5px dirty dot and a dimmed close glyph.

use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use tavryne_app::{Application, TabId};
use tavryne_filesystem::GitStatus;
use tavryne_theme::Theme;

use crate::design;
use crate::file_icons::{self, FileIcon};
use crate::git;
use crate::util::{color32, color32_alpha, truncate_middle};

/// A tab-strip action for the application shell to apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabAction {
    Select(TabId),
    Close(TabId),
    CloseOthers(TabId),
    OpenInOtherPane(TabId),
    NewFile,
    CloseSplit,
    ViewDiff {
        path: std::path::PathBuf,
        staged: bool,
    },
    ViewBlame(std::path::PathBuf),
    ViewHistory,
}

struct TabGeometry {
    id: TabId,
    title: String,
    dirty: bool,
    git: Option<GitStatus>,
    icon: Option<FileIcon>,
    selected: bool,
    width: f32,
    left: f32,
}

/// Draw the tab strip.
pub fn show(ui: &mut Ui, app: &Application, theme: &Theme) -> Option<TabAction> {
    let tabs = app.tabs();
    let active = app.active_tab_id();
    let primary = app.primary_tab_id();
    let secondary = app.secondary_tab_id();
    let mut action = None;

    let rect = ui.max_rect();
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, color32(theme.colors.panel));
    design::panel_line(
        &painter,
        rect,
        design::Edge::Bottom,
        color32(theme.colors.border),
    );

    let line = color32(theme.colors.border);
    let text = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);
    let accent = color32(theme.colors.accent);
    let bg = color32(theme.colors.background);
    let panel = color32(theme.colors.panel);
    let font = design::mono(design::TAB_FONT);

    let split_width = if app.is_split() { 26.0 } else { 0.0 };
    let viewport_right = rect.right() - 34.0 - split_width;

    // Measure first so the active tab can be scrolled into view. Welcome and
    // Walkthroughs are virtual tabs, so they are listed before the documents.
    let mut entries = Vec::new();
    if let Some(id) = app.welcome_tab_id() {
        entries.push((id, "Welcome".to_string(), false, None, None));
    }
    if let Some(id) = app.walkthrough_tab_id() {
        entries.push((id, "Walkthroughs".to_string(), false, None, None));
    }
    entries.extend(tabs.iter().map(|tab| {
        (
            tab.id(),
            tab.title(),
            tab.is_dirty(),
            tab.path().and_then(|path| app.git_status_for(path)),
            tab.path().map(file_icons::for_path),
        )
    }));

    let mut geometries = Vec::new();
    let mut x = 0.0;
    for (id, title, dirty, git, icon) in entries {
        let selected = Some(id) == active;
        let title = truncate_middle(&title, 28);
        let text_w = design::text_width(&painter, &font, &title);
        let status_width = if git.and_then(GitStatus::badge).is_some() {
            design::TAB_DIRTY_DOT + 5.0
        } else {
            0.0
        };
        let icon_width = if icon.is_some() {
            design::TAB_ICON + 5.0
        } else {
            0.0
        };
        let width = design::TAB_PADDING * 2.0
            + icon_width
            + if dirty {
                design::TAB_DIRTY_DOT + 6.0
            } else {
                0.0
            }
            + text_w
            + status_width
            + if selected { 6.0 + 5.0 } else { 0.0 };
        geometries.push(TabGeometry {
            id,
            title,
            dirty,
            git,
            icon,
            selected,
            width,
            left: x,
        });
        x += width;
    }
    let total = x;

    let offset_id = ui.id().with("tab-strip-offset");
    let mut offset = ui
        .data_mut(|data| data.get_temp::<f32>(offset_id))
        .unwrap_or(0.0);
    let viewport_width = (viewport_right - rect.left()).max(40.0);
    if let Some(active) = geometries.iter().find(|tab| tab.selected) {
        if active.left < offset {
            offset = active.left;
        } else if active.left + active.width > offset + viewport_width {
            offset = active.left + active.width - viewport_width;
        }
    }
    let max_offset = (total - viewport_width).max(0.0);
    offset = offset.clamp(0.0, max_offset);

    // Horizontal wheel / shift-wheel scrolling, matching the reference note
    // that overflow should scroll rather than wrap.
    let hovered = ui
        .input(|input| input.pointer.hover_pos())
        .is_some_and(|pointer| rect.contains(pointer));
    if hovered {
        let (scroll, shift) = ui.input(|input| (input.smooth_scroll_delta, input.modifiers.shift));
        let delta = if scroll.x.abs() > 0.01 {
            scroll.x
        } else if shift {
            scroll.y
        } else {
            0.0
        };
        if delta.abs() > 0.01 {
            offset = (offset - delta).clamp(0.0, max_offset);
        }
    }
    ui.data_mut(|data| data.insert_temp(offset_id, offset));

    for tab in &geometries {
        let tab_rect = Rect::from_min_size(
            Pos2::new(rect.left() + tab.left - offset, rect.top()),
            Vec2::new(tab.width, rect.height()),
        );
        if tab_rect.right() < rect.left() || tab_rect.left() > viewport_right {
            continue;
        }
        let response = ui.interact(
            tab_rect,
            ui.id().with(("tab", tab.id.get())),
            Sense::click(),
        );
        painter.rect_filled(
            tab_rect,
            CornerRadius::ZERO,
            if tab.selected { bg } else { panel },
        );
        if tab.selected {
            painter.rect_filled(
                Rect::from_min_size(tab_rect.min, Vec2::new(tab_rect.width(), 2.0)),
                CornerRadius::ZERO,
                accent,
            );
        }
        painter.vline(
            tab_rect.right() - 0.5,
            tab_rect.y_range(),
            Stroke::new(1.0_f32, line),
        );

        let mut cursor = tab_rect.left() + design::TAB_PADDING;
        if let Some(icon) = tab.icon {
            file_icons::draw(
                &painter,
                Rect::from_center_size(
                    Pos2::new(cursor + design::TAB_ICON * 0.5, tab_rect.center().y),
                    Vec2::splat(design::TAB_ICON),
                ),
                icon,
            );
            cursor += design::TAB_ICON + 5.0;
        }
        if tab.dirty {
            painter.circle_filled(
                Pos2::new(cursor + design::TAB_DIRTY_DOT * 0.5, tab_rect.center().y),
                design::TAB_DIRTY_DOT * 0.5,
                accent,
            );
            cursor += design::TAB_DIRTY_DOT + 6.0;
        }
        painter.text(
            Pos2::new(cursor, tab_rect.center().y),
            Align2::LEFT_CENTER,
            &tab.title,
            font.clone(),
            tab.git
                .map(|status| git::status_color(theme, status))
                .unwrap_or(if tab.selected { text } else { muted }),
        );

        if let Some(status) = tab.git {
            if let Some(badge) = status.badge() {
                let status_x = if tab.selected {
                    tab_rect.right() - design::TAB_PADDING - 15.0
                } else {
                    tab_rect.right() - design::TAB_PADDING
                };
                painter.text(
                    Pos2::new(status_x, tab_rect.center().y),
                    Align2::RIGHT_CENTER,
                    badge.to_string(),
                    design::mono(9.0),
                    git::status_color(theme, status),
                );
            }
        }

        let mut close_clicked = false;
        if tab.selected {
            let close_rect = Rect::from_center_size(
                Pos2::new(tab_rect.right() - design::TAB_PADDING, tab_rect.center().y),
                Vec2::new(14.0, 20.0),
            );
            let close_response = ui.interact(
                close_rect,
                ui.id().with(("tab-close", tab.id.get())),
                Sense::click(),
            );
            let close_color = if close_response.hovered() {
                text
            } else {
                color32_alpha(theme.colors.muted, 128)
            };
            painter.text(
                close_rect.center(),
                Align2::CENTER_CENTER,
                "\u{00D7}",
                design::mono(10.5),
                close_color,
            );
            close_clicked = close_response.clicked();
            if close_clicked {
                action = Some(TabAction::Close(tab.id));
            }
        }

        if response.clicked() && !close_clicked {
            action = Some(TabAction::Select(tab.id));
        }
        if response.middle_clicked() {
            action = Some(TabAction::Close(tab.id));
        }
        let id = tab.id;
        response.context_menu(|ui| {
            if ui.button("Close").clicked() {
                action = Some(TabAction::Close(id));
                ui.close();
            }
            if ui.button("Close Other Tabs").clicked() {
                action = Some(TabAction::CloseOthers(id));
                ui.close();
            }
            if ui.button("Open in Other Pane").clicked() {
                action = Some(TabAction::OpenInOtherPane(id));
                ui.close();
            }
            if let Some(path) = app.tab(id).and_then(|tab| tab.path()) {
                let path = path.to_path_buf();
                if let Some(status) = app.git_statuses().file_status_for(&path) {
                    let staged = !status.is_unstaged() && status.is_staged();
                    if ui.button("View Diff").clicked() {
                        action = Some(TabAction::ViewDiff {
                            path: path.clone(),
                            staged,
                        });
                        ui.close();
                    }
                    if ui.button("View Blame").clicked() {
                        action = Some(TabAction::ViewBlame(path.clone()));
                        ui.close();
                    }
                }
                if app.git_is_repository() && ui.button("View History").clicked() {
                    action = Some(TabAction::ViewHistory);
                    ui.close();
                }
                if ui.button("Copy Path").clicked() {
                    ui.ctx().copy_text(path.display().to_string());
                    ui.close();
                }
            }
        });

        // A quiet marker when a tab lives in a split pane.
        if app.is_split() {
            if Some(id) == secondary {
                painter.text(
                    Pos2::new(tab_rect.right() - 6.0, tab_rect.center().y),
                    Align2::RIGHT_CENTER,
                    "\u{25E7}",
                    design::mono(8.0),
                    color32_alpha(theme.colors.muted, 150),
                );
            } else if Some(id) == primary {
                painter.text(
                    Pos2::new(tab_rect.right() - 6.0, tab_rect.center().y),
                    Align2::RIGHT_CENTER,
                    "\u{25E8}",
                    design::mono(8.0),
                    color32_alpha(theme.colors.muted, 150),
                );
            }
        }
    }

    // Add button after the last tab.
    let add_rect = Rect::from_min_size(
        Pos2::new(rect.left() + total - offset, rect.top()),
        Vec2::new(34.0, rect.height()),
    );
    let add_response = ui.interact(add_rect, ui.id().with("tab-add"), Sense::click());
    painter.text(
        add_rect.center(),
        Align2::CENTER_CENTER,
        "+",
        design::mono(design::TAB_ADD_FONT),
        if add_response.hovered() { text } else { muted },
    );
    if add_response.clicked() {
        action = Some(TabAction::NewFile);
    }
    add_response.on_hover_text("New file");

    if app.is_split() {
        let close_rect = Rect::from_min_size(
            Pos2::new(rect.right() - 26.0, rect.top()),
            Vec2::new(26.0, rect.height()),
        );
        let response = ui.interact(close_rect, ui.id().with("tab-close-split"), Sense::click());
        painter.text(
            close_rect.center(),
            Align2::CENTER_CENTER,
            "\u{25EB}",
            design::mono(13.0),
            if response.hovered() { text } else { muted },
        );
        if response.clicked() {
            action = Some(TabAction::CloseSplit);
        }
        response.on_hover_text("Close split");
    }

    action
}
