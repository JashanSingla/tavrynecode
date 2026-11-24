//! The 40px activity rail.
//!
//! Explorer, Search, Source Control, Run, Extensions, Agent and Live Share sit
//! at the top in reference order; Settings is pinned to the bottom. The rail is
//! always visible, even when the explorer itself is collapsed.

use egui::{Align2, Color32, CornerRadius, Key, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use tavryne_app::{Application, Overlay, SidebarView};
use tavryne_theme::Theme;

use crate::design;
use crate::icons;
use crate::util::{color32, color32_alpha};

/// What the user asked the rail to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityAction {
    ShowView(SidebarView),
    /// Move a view to the left or right side of the workbench.
    MoveView {
        view: SidebarView,
        right: bool,
    },
    /// Open the Live Share overlay.
    LiveShare,
    Settings,
}

// Local rail metrics, mirroring the reference activity bar.
const ITEM_SIZE: f32 = 40.0;
const ICON_SIZE: f32 = 17.0;
const ACTIVE_BAR: f32 = 2.0;
const ACTIVE_INSET: f32 = 8.0;
const BADGE_HEIGHT: f32 = 15.0;
const BADGE_MIN_WIDTH: f32 = 15.0;
const BADGE_FONT: f32 = 9.5;
const BADGE_INSET_RIGHT: f32 = 4.0;
const BADGE_INSET_BOTTOM: f32 = 5.0;
const SETTINGS_INSET_BOTTOM: f32 = 4.0;

/// Draw the rail and return a single action.
pub fn show(
    ui: &mut Ui,
    app: &Application,
    theme: &Theme,
    right_view: Option<SidebarView>,
    right_visible: bool,
) -> Option<ActivityAction> {
    let rect = ui.max_rect();
    let painter = ui.painter().clone();
    let panel = color32(theme.colors.panel);
    let line = color32(theme.colors.border);
    let text = color32(theme.colors.foreground);
    let muted = color32_alpha(theme.colors.muted, 190);
    let accent = color32(theme.colors.accent);
    let on_accent = color32(theme.colors.background);
    let git_changes = app.git_statuses().files.len();

    painter.rect_filled(rect, 0.0, panel);
    design::panel_line(&painter, rect, design::Edge::Right, line);

    let active_view = if app.sidebar_visible() {
        Some(app.sidebar())
    } else {
        None
    };
    let docked_right = if right_visible { right_view } else { None };

    // The panel width is the rail width. Use it directly instead of assuming a
    // fixed 42px so the strip still lays out correctly when the shell changes.
    let item_size = rect.width().min(ITEM_SIZE).max(1.0);
    let item_x = rect.left() + (rect.width() - item_size) * 0.5;
    let mut y = rect.top();
    let mut action = None;

    let items = [
        (
            SidebarView::Explorer,
            tavryne_i18n::tr("Explorer"),
            icons::files as fn(&egui::Painter, Rect, Color32),
        ),
        (
            SidebarView::Search,
            tavryne_i18n::tr("Search"),
            icons::search,
        ),
        (
            SidebarView::Git,
            tavryne_i18n::tr("Source Control"),
            icons::git,
        ),
        (
            SidebarView::Run,
            tavryne_i18n::tr("Run and Debug"),
            icons::play,
        ),
        (
            SidebarView::Extensions,
            tavryne_i18n::tr("Extensions"),
            icons::extensions,
        ),
        (SidebarView::Agent, tavryne_i18n::tr("Agent"), icons::agent),
    ];

    for (index, (view, name, draw)) in items.into_iter().enumerate() {
        let item = Rect::from_min_size(Pos2::new(item_x, y), Vec2::splat(item_size));
        let response = ui.interact(item, ui.id().with(("rail", index)), Sense::click());
        let active = active_view == Some(view) || docked_right == Some(view);
        paint_active_bar(&painter, item, active, accent);
        let color = if active || response.hovered() {
            text
        } else {
            muted
        };
        draw(
            &painter,
            Rect::from_center_size(item.center(), Vec2::splat(ICON_SIZE)),
            color,
        );
        if view == SidebarView::Git && git_changes > 0 {
            paint_git_badge(&painter, item, git_changes, accent, on_accent);
        }
        if response.clicked() {
            action = Some(ActivityAction::ShowView(view));
        }
        if response.has_focus()
            && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space))
        {
            action = Some(ActivityAction::ShowView(view));
        }
        let response = response.on_hover_text(name);
        response.context_menu(|ui| {
            ui.set_min_width(190.0);
            if docked_right == Some(view) {
                if ui
                    .button(tavryne_i18n::tr("Move to the left side"))
                    .clicked()
                {
                    action = Some(ActivityAction::MoveView { view, right: false });
                    ui.close();
                }
                if ui.button(tavryne_i18n::tr("Hide this view")).clicked() {
                    action = Some(ActivityAction::ShowView(view));
                    ui.close();
                }
            } else if ui
                .button(tavryne_i18n::tr("Move to the right side"))
                .clicked()
            {
                action = Some(ActivityAction::MoveView { view, right: true });
                ui.close();
            }
        });
        y += item_size;
    }

    // Live Share sits after the agent, before the flexible gap.
    let live_share_item = Rect::from_min_size(Pos2::new(item_x, y), Vec2::splat(item_size));
    let live_share_response = ui.interact(
        live_share_item,
        ui.id().with("rail-live-share"),
        Sense::click(),
    );
    let live_share_active = app.overlay() == Overlay::LiveShare;
    paint_active_bar(&painter, live_share_item, live_share_active, accent);
    users(
        &painter,
        Rect::from_center_size(live_share_item.center(), Vec2::splat(ICON_SIZE)),
        if live_share_active || live_share_response.hovered() {
            text
        } else {
            muted
        },
    );
    if live_share_response.clicked()
        || (live_share_response.has_focus()
            && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space)))
    {
        action = Some(ActivityAction::LiveShare);
    }
    live_share_response.on_hover_text(tavryne_i18n::tr("Live Share"));

    // Settings sits at the bottom of the rail.
    let settings_item = Rect::from_min_size(
        Pos2::new(item_x, rect.bottom() - SETTINGS_INSET_BOTTOM - item_size),
        Vec2::splat(item_size),
    );
    let settings_response =
        ui.interact(settings_item, ui.id().with("rail-settings"), Sense::click());
    let settings_active = app.overlay() == Overlay::Settings;
    paint_active_bar(&painter, settings_item, settings_active, accent);
    icons::settings(
        &painter,
        Rect::from_center_size(settings_item.center(), Vec2::splat(ICON_SIZE)),
        if settings_active || settings_response.hovered() {
            text
        } else {
            muted
        },
    );
    if settings_response.clicked() {
        action = Some(ActivityAction::Settings);
    }
    settings_response.on_hover_text(tavryne_i18n::tr("Settings"));

    action
}

/// A 2px accent bar inset vertically on the rail edge.
fn paint_active_bar(painter: &egui::Painter, rect: Rect, active: bool, accent: Color32) {
    if !active {
        return;
    }
    let bar = Rect::from_min_max(
        Pos2::new(rect.left(), rect.top() + ACTIVE_INSET),
        Pos2::new(rect.left() + ACTIVE_BAR, rect.bottom() - ACTIVE_INSET),
    );
    painter.rect_filled(bar, CornerRadius::ZERO, accent);
}

/// Accent pill at the bottom-right of the Source Control icon.
fn paint_git_badge(
    painter: &egui::Painter,
    item: Rect,
    changes: usize,
    accent: Color32,
    on_accent: Color32,
) {
    let label = if changes > 99 {
        "99+".to_string()
    } else {
        changes.to_string()
    };
    let font = design::ui(BADGE_FONT);
    let text_width = design::text_width(painter, &font, &label);
    let width = (text_width + 8.0).max(BADGE_MIN_WIDTH);
    let badge = Rect::from_min_size(
        Pos2::new(
            item.right() - BADGE_INSET_RIGHT - width,
            item.bottom() - BADGE_INSET_BOTTOM - BADGE_HEIGHT,
        ),
        Vec2::new(width, BADGE_HEIGHT),
    );
    painter.rect_filled(
        badge,
        CornerRadius::same((BADGE_HEIGHT * 0.5) as u8),
        accent,
    );
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        on_accent,
    );
}

/// Two heads and shoulders, matching the reference Live Share glyph.
fn users(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.7 * rect.width() / 24.0, color);
    painter.circle_stroke(point(rect, 9.0, 8.0), rect.width() * 3.2 / 24.0, stroke);
    painter.circle_stroke(point(rect, 16.6, 9.2), rect.width() * 2.5 / 24.0, stroke);
    polyline(
        painter,
        rect,
        &[
            (3.6, 20.0),
            (3.6, 18.4),
            (4.8, 16.0),
            (7.0, 14.8),
            (11.0, 14.8),
            (13.2, 16.0),
            (14.4, 18.4),
            (14.4, 20.0),
        ],
        color,
    );
    polyline(
        painter,
        rect,
        &[
            (15.6, 14.9),
            (17.6, 14.9),
            (19.6, 16.0),
            (20.4, 18.0),
            (20.4, 20.0),
        ],
        color,
    );
}

fn point(rect: Rect, x: f32, y: f32) -> Pos2 {
    Pos2::new(
        rect.min.x + rect.width() * x / 24.0,
        rect.min.y + rect.height() * y / 24.0,
    )
}

fn polyline(painter: &egui::Painter, rect: Rect, points: &[(f32, f32)], color: Color32) {
    let points: Vec<Pos2> = points.iter().map(|&(x, y)| point(rect, x, y)).collect();
    painter.add(Shape::line(
        points,
        Stroke::new(1.7 * rect.width() / 24.0, color),
    ));
}
