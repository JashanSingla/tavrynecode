//! The custom window title bar.
//!
//! The native window is borderless, so this strip owns dragging, the three
//! window buttons, the centred document title and the `NATIVE` badge.

use egui::{
    Align2, Color32, Context, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2, ViewportCommand,
};
use tavryne_theme::Theme;

use crate::design;
use crate::util::color32;

/// A window command produced by the title bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleAction {
    Minimize,
    ToggleMaximize,
    Close,
    About,
}

/// Draw the title bar and return any window command the user requested.
pub fn show(ui: &mut Ui, ctx: &Context, theme: &Theme, title: &str) -> Option<TitleAction> {
    let line = color32(theme.colors.border);
    let muted = color32(theme.colors.muted);
    let rect = ui.max_rect();
    let painter = ui.painter().clone();

    // Background drag. Double-clicking the bar toggles maximise, matching
    // native window behaviour.
    let drag = ui.interact(rect, ui.id().with("titlebar-drag"), Sense::click_and_drag());
    let mut action = None;
    if drag.double_clicked() {
        action = Some(TitleAction::ToggleMaximize);
    } else if drag.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    // Traffic lights. They are grey in the reference; the familiar colours
    // appear on hover so the controls stay discoverable without changing the
    // resting appearance.
    let light_y = rect.center().y;
    let mut x = rect.left() + design::TITLEBAR_PADDING + design::TRAFFIC_LIGHT * 0.5;
    let lights = [
        (TitleAction::Close, Color32::from_rgb(0xff, 0x5f, 0x57)),
        (TitleAction::Minimize, Color32::from_rgb(0xfe, 0xbc, 0x2e)),
        (
            TitleAction::ToggleMaximize,
            Color32::from_rgb(0x28, 0xc8, 0x40),
        ),
    ];
    for (index, (command, hover_color)) in lights.into_iter().enumerate() {
        let light_rect =
            Rect::from_center_size(Pos2::new(x, light_y), Vec2::splat(design::TRAFFIC_LIGHT));
        let response = ui.interact(
            light_rect,
            ui.id().with(("traffic-light", index)),
            Sense::click(),
        );
        let color = if response.hovered() {
            hover_color
        } else {
            line
        };
        painter.circle_filled(light_rect.center(), design::TRAFFIC_LIGHT * 0.5, color);
        if response.clicked() {
            action = Some(command);
        }
        x += design::TRAFFIC_LIGHT + design::TRAFFIC_LIGHT_GAP;
    }

    // Centred title.
    let font = design::mono(10.5);
    let available = (rect.width() * 0.5 - 80.0).max(40.0);
    let title = crate::util::truncate_middle(title, (available / 6.4) as usize);
    design::tracked_text(
        &painter,
        Pos2::new(rect.center().x, rect.center().y),
        Align2::CENTER_CENTER,
        &title,
        &font,
        muted,
        0.1,
    );

    // NATIVE badge, right aligned.
    let badge_font = design::mono(8.0);
    let badge_text = "NATIVE";
    let badge_width = design::text_width(&painter, &badge_font, badge_text)
        + 0.96 * (badge_text.len().saturating_sub(1)) as f32
        + 12.0;
    let badge_height = 14.0;
    let badge = Rect::from_min_size(
        Pos2::new(
            rect.right() - design::TITLEBAR_PADDING - badge_width,
            rect.center().y - badge_height * 0.5,
        ),
        Vec2::new(badge_width, badge_height),
    );
    let badge_response = ui.interact(badge, ui.id().with("native-badge"), Sense::click());
    painter.rect(
        badge,
        CornerRadius::same(8),
        Color32::TRANSPARENT,
        Stroke::new(1.0_f32, line),
        egui::StrokeKind::Inside,
    );
    design::tracked_text(
        &painter,
        badge.center(),
        Align2::CENTER_CENTER,
        badge_text,
        &badge_font,
        muted,
        0.96,
    );
    if badge_response.clicked() {
        action = Some(TitleAction::About);
    }
    badge_response.on_hover_text("Native Rust UI");

    design::panel_line(&painter, rect, design::Edge::Bottom, line);
    action
}
