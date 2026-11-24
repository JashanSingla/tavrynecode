//! The global tab strip.
//!
//! Tabs are global; each pane shows one of them. Geometry follows the
//! reference: 35px tall, 14px left and 6px right padding, an 8px gap, a 16px
//! file icon, a 2px accent marker on the active tab and a 20px close button
//! that turns into the dirty dot while the document has unsaved changes.

use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use tavryne_app::{Application, TabId};
use tavryne_theme::Theme;

use crate::design;
use crate::file_icons::{self, FileIcon};
use crate::util::{color32, truncate_middle};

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
    PreviewDocument(TabId),
}

struct TabGeometry {
    id: TabId,
    title: String,
    dirty: bool,
    icon: Option<FileIcon>,
    selected: bool,
    width: f32,
    left: f32,
}

/// Draw the tab strip.
pub fn show(ui: &mut Ui, app: &Application, theme: &Theme) -> Option<TabAction> {
    let tabs = app.tabs();
    let active = app.active_tab_id();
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
    let font = design::ui(design::TAB_FONT);
    let viewport_right = rect.right();

    // Measure first so the active tab can be scrolled into view. Welcome and
    // Walkthroughs are virtual tabs, so they are listed before the documents.
    let mut entries = Vec::new();
    if let Some(id) = app.welcome_tab_id() {
        entries.push((id, "Welcome".to_string(), false, None));
    }
    if let Some(id) = app.walkthrough_tab_id() {
        entries.push((id, "Walkthroughs".to_string(), false, None));
    }
    entries.extend(tabs.iter().map(|tab| {
        (
            tab.id(),
            tab.title(),
            tab.is_dirty(),
            tab.path().map(file_icons::for_path),
        )
    }));

    let mut geometries = Vec::new();
    let mut x = 0.0;
    for (id, title, dirty, icon) in entries {
        let selected = Some(id) == active;
        let title = truncate_middle(&title, 32);
        let text_w = design::text_width(&painter, &font, &title);
        let icon_width = if icon.is_some() {
            design::TAB_ICON + 8.0
        } else {
            0.0
        };
        let width = (design::TAB_PADDING_LEFT
            + icon_width
            + text_w
            + 8.0
            + design::TAB_CLOSE
            + design::TAB_PADDING_RIGHT)
            .max(design::TAB_MIN_WIDTH);
        geometries.push(TabGeometry {
            id,
            title,
            dirty,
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
        let hovered = response.hovered();
        painter.rect_filled(
            tab_rect,
            CornerRadius::ZERO,
            if tab.selected {
                bg
            } else if hovered {
                color32(theme.colors.panel2)
            } else {
                panel
            },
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

        let mut cursor = tab_rect.left() + design::TAB_PADDING_LEFT;
        if let Some(icon) = tab.icon {
            file_icons::draw(
                &painter,
                Rect::from_center_size(
                    Pos2::new(cursor + design::TAB_ICON * 0.5, tab_rect.center().y),
                    Vec2::splat(design::TAB_ICON),
                ),
                icon,
            );
            cursor += design::TAB_ICON + 8.0;
        }
        painter.text(
            Pos2::new(cursor, tab_rect.center().y),
            Align2::LEFT_CENTER,
            &tab.title,
            font.clone(),
            if tab.selected { text } else { muted },
        );

        let close_rect = Rect::from_center_size(
            Pos2::new(
                tab_rect.right() - design::TAB_PADDING_RIGHT - design::TAB_CLOSE * 0.5,
                tab_rect.center().y,
            ),
            Vec2::splat(design::TAB_CLOSE),
        );
        let close_response = ui.interact(
            close_rect,
            ui.id().with(("tab-close", tab.id.get())),
            Sense::click(),
        );
        let close_hovered = close_response.hovered();
        if close_hovered {
            painter.rect_filled(close_rect, CornerRadius::same(4), design::hover_overlay());
        }
        let close_color = if close_hovered {
            text
        } else if tab.dirty {
            accent
        } else {
            muted
        };
        painter.text(
            close_rect.center(),
            Align2::CENTER_CENTER,
            if tab.dirty { "\u{25CF}" } else { "\u{00D7}" },
            design::ui(if tab.dirty { 8.0 } else { 13.0 }),
            close_color,
        );
        let close_clicked = close_response.clicked();
        if close_clicked {
            action = Some(TabAction::Close(tab.id));
        }
        close_response.on_hover_text(if tab.dirty {
            "Unsaved changes \u{2014} close"
        } else {
            "Close"
        });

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
            if ui.button("Preview Document").clicked() {
                action = Some(TabAction::PreviewDocument(id));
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
    }

    action
}
