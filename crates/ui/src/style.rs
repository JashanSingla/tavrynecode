//! Translation of a Tavryne theme into egui visuals and text styles.
//!
//! The theme crate is deliberately independent of egui; this module is the
//! only place where the two vocabularies meet. JetBrains Mono is embedded so
//! the editor and every chrome label use the same face as the reference.

use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Stroke,
    Style, TextStyle, Visuals,
};
use tavryne_theme::Theme;

use crate::util::{color32, color32_alpha};

const JETBRAINS_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");
const JETBRAINS_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf");
const JETBRAINS_BOLD: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Bold.ttf");

/// The monospace font used by the editor and terminal.
pub fn editor_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// The bold cut of the embedded monospace face.
pub fn editor_font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("jetbrains-mono-bold".into()))
}

/// Register the embedded JetBrains Mono cuts with the context.
///
/// Fonts are context-wide and do not depend on the theme, so this is done
/// once per context. Re-registering them during a palette fade made egui
/// compare the full TTF payload and rebuild its atlas every frame.
pub fn install_fonts(ctx: &Context) {
    let marker = Id::new("tavryne-fonts-installed");
    if ctx.data(|data| data.get_temp::<bool>(marker).unwrap_or(false)) {
        return;
    }
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "jetbrains-mono".to_owned(),
        FontData::from_static(JETBRAINS_REGULAR).into(),
    );
    fonts.font_data.insert(
        "jetbrains-mono-medium".to_owned(),
        FontData::from_static(JETBRAINS_MEDIUM).into(),
    );
    fonts.font_data.insert(
        "jetbrains-mono-bold".to_owned(),
        FontData::from_static(JETBRAINS_BOLD).into(),
    );

    // The reference uses its default sans for chrome and JetBrains Mono for
    // code. Keep the built-in proportional family (and its emoji fallbacks)
    // for labels, and put the embedded mono face first only in Monospace.
    let mono = fonts.families.entry(FontFamily::Monospace).or_default();
    if !mono.iter().any(|name| name == "jetbrains-mono") {
        mono.insert(0, "jetbrains-mono".to_owned());
    }
    fonts.families.insert(
        FontFamily::Name("jetbrains-mono-medium".into()),
        vec![
            "jetbrains-mono-medium".to_owned(),
            "jetbrains-mono".to_owned(),
        ],
    );
    fonts.families.insert(
        FontFamily::Name("jetbrains-mono-bold".into()),
        vec![
            "jetbrains-mono-bold".to_owned(),
            "jetbrains-mono".to_owned(),
        ],
    );

    ctx.set_fonts(fonts);
    ctx.data_mut(|data| data.insert_temp(marker, true));
}

/// Apply a theme to the whole context.
pub fn apply(ctx: &egui::Context, theme: &Theme, ui_scale: f32, editor_font_size: f32) {
    install_fonts(ctx);

    let colors = &theme.colors;
    let background = color32(colors.background);
    let panel = color32(colors.panel);
    let panel2 = color32(colors.panel2);
    let border = color32(colors.border);
    let foreground = color32(colors.foreground);
    let muted = color32(colors.muted);
    let accent = color32(colors.accent);
    let input = color32(colors.input_background);
    let menu = color32(colors.menu_background);

    let mut style = Style::default();
    let mut visuals = Visuals::dark();
    visuals.dark_mode = true;
    visuals.override_text_color = Some(foreground);
    visuals.panel_fill = background;
    visuals.window_fill = panel;
    visuals.extreme_bg_color = input;
    visuals.faint_bg_color = panel2;
    visuals.code_bg_color = input;
    visuals.hyperlink_color = accent;
    visuals.warn_fg_color = color32(colors.warning);
    visuals.error_fg_color = color32(colors.error);
    visuals.selection.bg_fill = color32(colors.selection);
    visuals.selection.stroke = Stroke::new(1.0_f32, color32(colors.cursor));
    visuals.window_stroke = Stroke::new(1.0_f32, border);
    visuals.window_corner_radius = CornerRadius::same(4);
    visuals.menu_corner_radius = CornerRadius::same(4);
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
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(3);

    visuals.widgets.inactive.bg_fill = panel;
    visuals.widgets.inactive.weak_bg_fill = panel;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, foreground);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(3);

    visuals.widgets.hovered.bg_fill = panel2;
    visuals.widgets.hovered.weak_bg_fill = panel2;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, border);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, foreground);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(3);

    visuals.widgets.active.bg_fill = color32_alpha(colors.accent, 36);
    visuals.widgets.active.weak_bg_fill = color32_alpha(colors.accent, 36);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, foreground);
    visuals.widgets.active.corner_radius = CornerRadius::same(3);

    visuals.widgets.open.bg_fill = menu;
    visuals.widgets.open.weak_bg_fill = menu;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, border);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, foreground);
    visuals.widgets.open.corner_radius = CornerRadius::same(3);
    style.visuals = visuals;

    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(16.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(13.0, FontFamily::Proportional)),
        (
            TextStyle::Monospace,
            FontId::new(editor_font_size.max(6.0), FontFamily::Monospace),
        ),
        (
            TextStyle::Button,
            FontId::new(12.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(11.0, FontFamily::Proportional),
        ),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.indent = 12.0;
    style.spacing.scroll.bar_width = 4.0;
    style.spacing.scroll.floating = true;
    style.spacing.interact_size.y = 20.0;
    style.animation_time = 0.08;
    style.visuals.button_frame = true;

    ctx.set_style(style);
    let zoom = ui_scale.clamp(0.5, 3.0);
    if (ctx.zoom_factor() - zoom).abs() > 0.0001 {
        ctx.set_zoom_factor(zoom);
    }
}
