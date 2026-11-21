//! The document minimap.
//!
//! Bars are derived from the active buffer instead of the fixed sample in the
//! marketing preview. Widths follow line length, indentation shifts the start,
//! and the first meaningful token supplies the tone. The whole strip is drawn
//! at 55% opacity to keep it quieter than the code.

use egui::{Color32, CornerRadius, Rect, Stroke, Ui};
use tavryne_app::Application;
use tavryne_syntax::TokenKind;
use tavryne_theme::Theme;

use crate::design;
use crate::util::color32;

const MAX_SAMPLE_LINES: usize = 4_000;

/// Draw the minimap for the active document.
pub fn show(ui: &mut Ui, app: &Application, theme: &Theme) {
    let rect = ui.max_rect();
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0.0, color32(theme.colors.editor));
    design::panel_line(
        &painter,
        rect,
        design::Edge::Left,
        color32(theme.colors.border),
    );

    let Some(tab) = app.active_tab() else {
        return;
    };
    let line_count = tab.line_count();
    if line_count == 0 {
        return;
    }
    let inner = rect.shrink2(design::MINIMAP_PADDING);
    if inner.width() <= 1.0 || inner.height() <= 1.0 {
        return;
    }

    let sampled = line_count.min(MAX_SAMPLE_LINES);
    let slots = (inner.height() / (design::MINIMAP_BAR_HEIGHT + design::MINIMAP_BAR_GAP))
        .floor()
        .max(1.0) as usize;
    let stride = sampled.div_ceil(slots).max(1);

    let mut max_len = 1usize;
    let mut rows = Vec::new();
    for line in (0..sampled).step_by(stride) {
        let text = tab.line_text(line);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent = text.len() - text.trim_start().len();
        let tone = tab
            .spans(line)
            .iter()
            .find(|span| span.kind != TokenKind::Plain)
            .map(|span| span.kind)
            .unwrap_or(TokenKind::Plain);
        max_len = max_len.max(trimmed.chars().count());
        rows.push((trimmed.chars().count(), indent, tone));
    }
    if rows.is_empty() {
        return;
    }

    let line_color = color32(theme.colors.border);
    let keyword = color32(theme.syntax.keyword);
    let string = color32(theme.syntax.string);
    let comment = color32(theme.syntax.comment);
    let step = design::MINIMAP_BAR_HEIGHT + design::MINIMAP_BAR_GAP;
    for (index, (length, indent, tone)) in rows.iter().enumerate() {
        let y = inner.top() + index as f32 * step;
        if y + design::MINIMAP_BAR_HEIGHT > inner.bottom() {
            break;
        }
        let fraction = (*length as f32 / max_len as f32).clamp(0.16, 1.0);
        let width = inner.width() * 0.92 * fraction;
        let offset = (inner.width() * 0.18 * (*indent as f32 / 24.0)).min(inner.width() * 0.18);
        let bar = Rect::from_min_size(
            egui::Pos2::new(inner.left() + offset, y),
            egui::Vec2::new(width, design::MINIMAP_BAR_HEIGHT),
        );
        let tone = match tone {
            TokenKind::Keyword | TokenKind::Number | TokenKind::Constant | TokenKind::Lifetime => {
                keyword
            }
            TokenKind::String => string,
            TokenKind::Comment => comment,
            _ => line_color,
        };
        painter.rect_filled(
            bar,
            CornerRadius::same(1),
            tone.gamma_multiply(design::MINIMAP_OPACITY),
        );
    }

    // Viewport indicator, only when the buffer is taller than the pane.
    let viewport = tab.editor().viewport();
    let visible = viewport.visible_lines().max(1);
    if line_count > visible {
        let total = inner.height();
        let top = (viewport.top_line() as f32 / line_count as f32) * total;
        let height = (visible as f32 / line_count as f32) * total;
        let viewport_rect = Rect::from_min_size(
            egui::Pos2::new(inner.left(), inner.top() + top),
            egui::Vec2::new(inner.width(), height.max(2.0)),
        );
        painter.rect_stroke(
            viewport_rect,
            CornerRadius::same(1),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(236, 233, 226, 22)),
            egui::StrokeKind::Inside,
        );
    }
}
