//! Floating colour-theme picker above the status bar.
//!
//! The menu is a projection of the theme manager: it lists every loaded theme
//! with a miniature preview and a one-line note, and returns the chosen name to
//! the shell. It never changes settings or paints the workbench itself.

use egui::{
    Align2, Area, Color32, Context, CornerRadius, Frame, Id, Key, Margin, Order, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, Vec2,
};
use tavryne_app::Application;
use tavryne_theme::Theme;

use crate::design;
use crate::icons;
use crate::util::{color32, color32_alpha, truncate_middle};

/// What the caller should do after drawing the menu.
pub enum ThemeMenuAction {
    /// Close the menu without changing anything.
    Close,
    /// Apply the named theme.
    Select(String),
    /// Open Settings on the Appearance page.
    OpenSettings,
}

/// Draw the menu anchored just above `anchor` (the status bar).
pub fn show(
    ctx: &Context,
    anchor: Rect,
    app: &Application,
    theme: &Theme,
) -> Option<ThemeMenuAction> {
    let active = app.themes().active_name().to_string();
    let themes: Vec<Theme> = app.themes().themes().cloned().collect();
    let mut action = None;
    let mut close = ctx.input(|input| input.key_pressed(Key::Escape));

    // A transparent full-screen layer closes the menu on the first click and
    // keeps that click from reaching the editor underneath.
    Area::new(Id::new("theme-menu-backdrop"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::ZERO)
        .show(ctx, |ui| {
            let screen = ctx.screen_rect();
            let response = ui.allocate_rect(screen, Sense::click());
            if response.clicked() {
                close = true;
            }
        });

    let list_max = (anchor.top() - 120.0).clamp(120.0, 420.0);
    let list_height = (themes.len() as f32 * 41.0).min(list_max);
    Area::new(Id::new("theme-menu"))
        .order(Order::Tooltip)
        .pivot(Align2::RIGHT_BOTTOM)
        .default_size(Vec2::new(290.0, 82.0 + list_height))
        .fixed_pos(Pos2::new(anchor.right() - 8.0, anchor.top() - 6.0))
        .show(ctx, |ui| {
            Frame::new()
                .fill(color32(theme.colors.menu_background))
                .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                .corner_radius(CornerRadius::same(8))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_black_alpha(120),
                })
                .inner_margin(Margin::symmetric(6, 6))
                .show(ui, |ui| {
                    ui.set_width(276.0);
                    ui.label(
                        RichText::new("Color theme")
                            .size(10.5)
                            .strong()
                            .color(color32(theme.colors.muted)),
                    );
                    ui.add_space(4.0);
                    ScrollArea::vertical()
                        .max_height(list_max)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            for candidate in &themes {
                                if row(ui, candidate, theme, candidate.name() == active) {
                                    action =
                                        Some(ThemeMenuAction::Select(candidate.name().to_string()));
                                }
                            }
                        });
                    ui.add_space(4.0);
                    ui.separator();
                    if settings_row(ui, theme) {
                        action = Some(ThemeMenuAction::OpenSettings);
                    }
                });
        });

    if close {
        return Some(ThemeMenuAction::Close);
    }
    action
}

/// One theme row. Returns true when it was clicked.
fn row(ui: &mut egui::Ui, candidate: &Theme, theme: &Theme, active: bool) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
    let inner = rect.shrink2(Vec2::new(4.0, 1.0));
    if active || response.hovered() {
        ui.painter().rect_filled(
            inner,
            CornerRadius::same(5),
            color32(theme.colors.menu_hover),
        );
    }

    let thumb = Rect::from_min_size(
        Pos2::new(inner.left() + 6.0, inner.center().y - 15.0),
        Vec2::new(46.0, 30.0),
    );
    ui.painter().rect_filled(
        thumb,
        CornerRadius::same(4),
        color32(candidate.colors.editor),
    );
    ui.painter().rect_filled(
        Rect::from_min_size(thumb.min, Vec2::new(11.0, thumb.height())),
        CornerRadius {
            nw: 4,
            ne: 0,
            sw: 4,
            se: 0,
        },
        color32(candidate.colors.sidebar),
    );
    let line = |x: f32, y: f32, width: f32, color: Color32| {
        ui.painter().rect_filled(
            Rect::from_min_size(
                Pos2::new(thumb.left() + x, thumb.top() + y),
                Vec2::new(width, 2.0),
            ),
            CornerRadius::same(1),
            color,
        );
    };
    line(17.0, 8.0, 18.0, color32(candidate.colors.foreground));
    line(17.0, 14.0, 12.0, color32(candidate.colors.accent));
    line(
        17.0,
        20.0,
        23.0,
        color32_alpha(candidate.colors.foreground, 150),
    );

    let text_left = thumb.right() + 9.0;
    ui.painter().text(
        Pos2::new(text_left, inner.center().y - 7.0),
        Align2::LEFT_CENTER,
        truncate_middle(candidate.name(), 24),
        design::ui(12.0),
        color32(theme.colors.foreground),
    );
    let note = if candidate.meta.note.is_empty() {
        "Custom theme"
    } else {
        candidate.meta.note.as_str()
    };
    ui.painter().text(
        Pos2::new(text_left, inner.center().y + 7.0),
        Align2::LEFT_CENTER,
        truncate_middle(note, 30),
        design::ui(10.0),
        color32(theme.colors.muted),
    );
    if active {
        icons::check(
            ui.painter(),
            Rect::from_center_size(
                Pos2::new(inner.right() - 12.0, inner.center().y),
                Vec2::splat(13.0),
            ),
            color32(theme.colors.accent),
        );
    }
    response.clicked()
}

fn settings_row(ui: &mut egui::Ui, theme: &Theme) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
    let inner = rect.shrink2(Vec2::new(4.0, 1.0));
    if response.hovered() {
        ui.painter().rect_filled(
            inner,
            CornerRadius::same(5),
            color32(theme.colors.menu_hover),
        );
    }
    let icon = Rect::from_center_size(
        Pos2::new(inner.left() + 14.0, inner.center().y),
        Vec2::splat(13.0),
    );
    icons::settings(ui.painter(), icon, color32(theme.colors.muted));
    ui.painter().text(
        Pos2::new(icon.right() + 7.0, inner.center().y),
        Align2::LEFT_CENTER,
        "Background image and more in Settings",
        design::ui(10.5),
        color32(theme.colors.muted),
    );
    response.clicked()
}
