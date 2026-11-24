//! Exact layout and typography tokens for the hero editor chrome.
//!
//! The values mirror `hero-editor/tokens.json`. They are logical points; egui
//! scales them with the window's pixels-per-point. Keep this module free of
//! state so every widget reads the same numbers.

use egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect};

// Window chrome ------------------------------------------------------------
pub const TITLEBAR_HEIGHT: f32 = 34.0;
pub const STATUS_HEIGHT: f32 = 24.0;
pub const STATUS_PADDING: f32 = 12.0;
pub const STATUS_FONT: f32 = 12.0;

// Activity rail ------------------------------------------------------------
pub const RAIL_WIDTH: f32 = 40.0;
pub const RAIL_PADDING: f32 = 0.0;
pub const RAIL_ITEM: f32 = 40.0;
pub const RAIL_RADIUS: u8 = 4;
pub const RAIL_ICON: f32 = 17.0;
pub const ACTIVE_BAR: f32 = 2.0;

// Explorer ----------------------------------------------------------------
pub const EXPLORER_WIDTH: f32 = 260.0;
/// The narrowest the primary sidebar may become before it collapses.
pub const EXPLORER_MIN_WIDTH: f32 = 170.0;
pub const EXPLORER_PADDING: f32 = 12.0;
pub const EXPLORER_HEADER_HEIGHT: f32 = 35.0;
pub const EXPLORER_HEADER_FONT: f32 = 12.0;
pub const TREE_ROW_HEIGHT: f32 = 20.0;
pub const TREE_FONT: f32 = 11.5;
pub const TREE_PADDING_START: f32 = 6.0;
pub const TREE_INDENT: f32 = 10.0;
pub const TREE_GAP: f32 = 4.0;
pub const TREE_CHEVRON: f32 = 12.0;
pub const TREE_FILE_GLYPH: egui::Vec2 = egui::vec2(13.0, 13.0);
pub const TREE_STATUS_FONT: f32 = 11.0;

// Tabs --------------------------------------------------------------------
pub const TABS_HEIGHT: f32 = 35.0;
pub const TAB_PADDING_LEFT: f32 = 14.0;
pub const TAB_PADDING_RIGHT: f32 = 6.0;
pub const TAB_MIN_WIDTH: f32 = 96.0;
pub const TAB_FONT: f32 = 14.0;
pub const TAB_ICON: f32 = 16.0;
pub const TAB_CLOSE: f32 = 20.0;
pub const TAB_DIRTY_DOT: f32 = 5.0;
pub const TAB_ADD_FONT: f32 = 15.0;

// Breadcrumbs -------------------------------------------------------------
pub const CRUMBS_HEIGHT: f32 = 28.0;
pub const CRUMBS_PADDING: f32 = 14.0;
pub const CRUMB_FONT: f32 = 12.0;
pub const CRUMB_ICON: f32 = 13.0;

// Code --------------------------------------------------------------------
/// Space the editor keeps when the primary sidebar is dragged wide.
pub const EDITOR_MIN_WIDTH: f32 = 220.0;
pub const GUTTER_WIDTH: f32 = 45.0;
pub const GUTTER_PADDING_RIGHT: f32 = 12.0;
pub const GUTTER_FONT: f32 = 13.0;
/// The editor's default face size and line advance. The live editor uses the
/// configured font size; these constants keep diff/minimap proportions in step.
pub const CODE_FONT: f32 = 15.0;
pub const CODE_LINE_HEIGHT: f32 = 24.0;
pub const CODE_PADDING_BLOCK: f32 = 12.0;

// Minimap -----------------------------------------------------------------
pub const MINIMAP_WIDTH: f32 = 78.0;
pub const AGENT_DOCK_WIDTH: f32 = 380.0;
pub const MINIMAP_PADDING: egui::Vec2 = egui::vec2(9.0, 13.0);
pub const MINIMAP_BAR_HEIGHT: f32 = 2.0;
pub const MINIMAP_BAR_GAP: f32 = 3.0;
pub const MINIMAP_OPACITY: f32 = 0.55;

// Find --------------------------------------------------------------------
pub const FIND_TOP: f32 = 10.0;
pub const FIND_RIGHT: f32 = 92.0;
pub const FIND_FONT: f32 = 12.0;

// Terminal ----------------------------------------------------------------
pub const TERMINAL_HEAD_HEIGHT: f32 = 35.0;
/// Smallest useful terminal height, including the tab strip.
pub const TERMINAL_MIN_HEIGHT: f32 = 96.0;
/// Space kept for tabs, breadcrumbs and code when the terminal is tallest.
pub const TERMINAL_EDITOR_MIN_HEIGHT: f32 = 180.0;
/// Visible grip drawn on the terminal's top edge.
pub const TERMINAL_HANDLE_WIDTH: f32 = 44.0;
pub const TERMINAL_HANDLE_HEIGHT: f32 = 4.0;

/// The editor face. JetBrains Mono is installed for this family in `style`.
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// The chrome face. The reference uses its default UI sans for menus, the
/// title bar, the sidebar, tabs and the status bar; only the editor, diff and
/// terminal use the monospace face.
pub fn ui(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Width of a single line of text, without laying out a full paragraph.
pub fn text_width(painter: &Painter, font: &FontId, text: &str) -> f32 {
    painter
        .fonts(|fonts| fonts.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE))
        .size()
        .x
}

/// Paint text with CSS-style letter tracking (extra points between glyphs).
///
/// egui has no letter-spacing property. The uppercase micro-labels in the
/// reference use 0.12em tracking, which is visible at 8.5px, so they are drawn
/// glyph by glyph instead of relying on the layout engine.
pub fn tracked_text(
    painter: &Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: &FontId,
    color: Color32,
    tracking: f32,
) {
    if text.is_empty() {
        return;
    }
    let widths: Vec<f32> = text
        .chars()
        .map(|ch| painter.fonts(|fonts| fonts.glyph_width(font, ch)).max(0.0))
        .collect();
    let total: f32 =
        widths.iter().sum::<f32>() + tracking * (widths.len().saturating_sub(1) as f32);
    let mut x = match anchor.x() {
        egui::Align::Min => pos.x,
        egui::Align::Center => pos.x - total * 0.5,
        egui::Align::Max => pos.x - total,
    };
    for (ch, width) in text.chars().zip(widths) {
        painter.text(
            Pos2::new(x, pos.y),
            Align2::LEFT_CENTER,
            ch,
            font.clone(),
            color,
        );
        x += width + tracking;
    }
}

/// A hairline separator used between chrome panels.
pub fn panel_line(painter: &Painter, rect: Rect, edge: Edge, color: Color32) {
    let stroke = egui::Stroke::new(1.0_f32, color);
    match edge {
        Edge::Top => painter.hline(rect.x_range(), rect.top() + 0.5, stroke),
        Edge::Bottom => painter.hline(rect.x_range(), rect.bottom() - 0.5, stroke),
        Edge::Left => painter.vline(rect.left() + 0.5, rect.y_range(), stroke),
        Edge::Right => painter.vline(rect.right() - 0.5, rect.y_range(), stroke),
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

/// Hover background from the reference: rgba(236,233,226,0.04).
pub fn hover_overlay() -> Color32 {
    Color32::from_rgba_unmultiplied(236, 233, 226, 10)
}
