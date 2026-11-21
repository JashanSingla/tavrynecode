//! Translation of a Tavryne theme into egui visuals and text styles.
//!
//! The theme crate is deliberately independent of egui; this module is the
//! only place where the two vocabularies meet.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, Style, TextStyle, Visuals};
use tavryne_theme::Theme;

use crate::util::{color32, color32_alpha, shade};

/// The monospace font used by the editor and terminal.
pub fn editor_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Apply a theme to the whole context.
pub fn apply(ctx: &egui::Context, theme: &Theme, ui_scale: f32, editor_font_size: f32) {
    let colors = &theme.colors;
    let background = color32(colors.background);
    let panel = color32(colors.panel);
    let border = color32(colors.border);
    let foreground = color32(colors.foreground);
    let muted = color32(colors.muted);
    let accent = color32(colors.accent);
    let menu = color32(colors.menu_background);
    let input = color32(colors.input_background);

    let mut style = Style::default();
    let mut visuals = if is_light(background) {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    visuals.dark_mode = !is_light(background);
    visuals.override_text_color = Some(foreground);
    visuals.panel_fill = background;
    visuals.window_fill = menu;
    visuals.extreme_bg_color = input;
    visuals.faint_bg_color = panel;
    visuals.code_bg_color = input;
    visuals.hyperlink_color = color32(colors.accent_secondary);
    visuals.warn_fg_color = color32(colors.warning);
    visuals.error_fg_color = color32(colors.error);
    visuals.selection.bg_fill = color32_alpha(colors.selection, 170);
    visuals.selection.stroke = Stroke::new(1.0_f32, color32(colors.cursor));
    visuals.window_stroke = Stroke::new(1.0_f32, border);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(100),
    };
    visuals.text_cursor.stroke = Stroke::new(1.5_f32, color32(colors.cursor));
    visuals.widgets.noninteractive.bg_fill = panel;
    visuals.widgets.noninteractive.weak_bg_fill = panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, muted);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(4);
    visuals.widgets.inactive.bg_fill = shade(panel, 1.08);
    visuals.widgets.inactive.weak_bg_fill = shade(panel, 1.08);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, foreground);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(4);
    visuals.widgets.hovered.bg_fill = color32(colors.menu_hover);
    visuals.widgets.hovered.weak_bg_fill = color32(colors.menu_hover);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, foreground);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(4);
    visuals.widgets.active.bg_fill = color32_alpha(colors.accent, 90);
    visuals.widgets.active.weak_bg_fill = color32_alpha(colors.accent, 90);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, foreground);
    visuals.widgets.active.corner_radius = CornerRadius::same(4);
    visuals.widgets.open.bg_fill = color32(colors.menu_hover);
    visuals.widgets.open.weak_bg_fill = color32(colors.menu_hover);
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, border);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, foreground);
    visuals.widgets.open.corner_radius = CornerRadius::same(4);
    style.visuals = visuals;

    let body_size = 13.5;
    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(20.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Body,
            FontId::new(body_size, FontFamily::Proportional),
        ),
        (TextStyle::Monospace, editor_font(editor_font_size)),
        (
            TextStyle::Button,
            FontId::new(body_size, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(11.5, FontFamily::Proportional),
        ),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.indent = 16.0;
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = false;
    style.spacing.interact_size.y = 22.0;
    style.animation_time = 0.12;
    style.visuals.button_frame = true;

    ctx.set_style(style);
    ctx.set_zoom_factor(ui_scale.clamp(0.5, 3.0));
}

fn is_light(color: Color32) -> bool {
    let luminance =
        0.299 * f32::from(color.r()) + 0.587 * f32::from(color.g()) + 0.114 * f32::from(color.b());
    luminance > 140.0
}
