//! The status bar.
//!
//! The reference keeps the bar deliberately sparse: the dirty document name,
//! the git branch, a problem count on the left, and cursor/position/encoding
//! readouts on the right. Everything is 8.5px monospace on a 25px strip.

use egui::{Align2, Pos2, Rect, Sense, Ui, Vec2};
use tavryne_app::Application;
use tavryne_theme::Theme;

use crate::design;
use crate::icons;
use crate::util::color32;

/// A clickable status-bar affordance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusAction {
    GoToLine,
}

/// Draw the status bar.
pub fn show(ui: &mut Ui, app: &Application, theme: &Theme) -> Option<StatusAction> {
    let status = app.status();
    let rect = ui.max_rect();
    let painter = ui.painter_at(rect);
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let accent = color32(theme.colors.accent);
    let success = color32(theme.colors.success);

    painter.rect_filled(rect, 0.0, color32(theme.colors.background));
    design::panel_line(
        &painter,
        rect,
        design::Edge::Top,
        color32(theme.colors.border),
    );

    let font = design::mono(design::STATUS_FONT);
    let y = rect.center().y;
    let left = rect.left() + design::STATUS_PADDING;
    let right = rect.right() - design::STATUS_PADDING;
    let gap = 12.0;
    let mut x = left;
    let mut action = None;

    // Dirty document name.
    if let Some(tab) = app.active_tab() {
        let name = status
            .path
            .as_ref()
            .and_then(|path| path.file_stem())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| tab.title());
        let label = if status.dirty {
            format!("{name}*")
        } else {
            name
        };
        let label = crate::util::truncate_middle(&label, 28);
        painter.text(
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            &label,
            font.clone(),
            if status.dirty { accent } else { muted },
        );
        x += design::text_width(&painter, &font, &label) + gap;
    }

    // Git branch.
    if let Some(branch) = &status.branch {
        let branch = crate::util::truncate_middle(branch, 24);
        icons::git(
            &painter,
            Rect::from_center_size(Pos2::new(x + 5.5, y), Vec2::splat(design::CRUMB_ICON)),
            muted,
        );
        x += design::CRUMB_ICON + 4.0;
        painter.text(
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            &branch,
            font.clone(),
            muted,
        );
        x += design::text_width(&painter, &font, &branch) + gap;
    }

    // Problem count. The editor has no diagnostics yet, so it stays at zero.
    let problems = "0 problems";
    painter.text(
        Pos2::new(x, y),
        Align2::LEFT_CENTER,
        problems,
        font.clone(),
        success,
    );

    // Right-aligned readouts.
    let mut items: Vec<(String, egui::Color32)> = Vec::new();
    if status.cursors > 1 {
        items.push((format!("{} cursors", status.cursors), muted));
    }
    let position = format!("Ln {}, Col {}", status.line, status.column);
    items.push((position.clone(), muted));
    items.push(("UTF-8".to_string(), muted));
    if !status.language.is_empty() {
        items.push((status.language.clone(), muted));
    }

    let widths: Vec<f32> = items
        .iter()
        .map(|(text, _)| design::text_width(&painter, &font, text))
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + gap * items.len().saturating_sub(1) as f32;
    let mut item_x = right - total;
    for ((text, color), width) in items.iter().zip(&widths) {
        painter.text(
            Pos2::new(item_x, y),
            Align2::LEFT_CENTER,
            text,
            font.clone(),
            *color,
        );
        if text == &position {
            let hit = Rect::from_min_max(
                Pos2::new(item_x - 2.0, rect.top()),
                Pos2::new(item_x + width + 2.0, rect.bottom()),
            );
            let response = ui.interact(hit, ui.id().with("status-position"), Sense::click());
            if response.on_hover_text("Go to line").clicked() {
                action = Some(StatusAction::GoToLine);
            }
        }
        item_x += width + gap;
    }

    let _ = foreground;
    action
}
