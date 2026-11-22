//! The 42px activity rail.
//!
//! Files, Search and Git select the sidebar view; Run launches the active file
//! through CodeRun; Settings opens the settings overlay. The rail is always
//! visible, even when the explorer itself is collapsed.

use egui::{Align2, Color32, CornerRadius, Key, Pos2, Rect, Sense, Ui, Vec2};
use tavryne_app::{Application, SidebarView};
use tavryne_theme::Theme;

use crate::design;
use crate::icons;
use crate::util::color32;

/// What the user asked the rail to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityAction {
    ShowView(SidebarView),
    Run,
    Settings,
}

/// Draw the rail and return a single action.
pub fn show(ui: &mut Ui, app: &Application, theme: &Theme) -> Option<ActivityAction> {
    let rect = ui.max_rect();
    let painter = ui.painter().clone();
    let panel = color32(theme.colors.panel);
    let panel2 = color32(theme.colors.panel2);
    let line = color32(theme.colors.border);
    let text = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);
    let accent = color32(theme.colors.accent);
    let background = color32(theme.colors.background);
    let git_changes = app.git_statuses().files.len();

    painter.rect_filled(rect, 0.0, panel);
    design::panel_line(&painter, rect, design::Edge::Right, line);

    let active_view = if app.sidebar_visible() {
        Some(app.sidebar())
    } else {
        None
    };
    let item_x = rect.left() + (design::RAIL_WIDTH - design::RAIL_ITEM) * 0.5;
    let mut y = rect.top() + design::RAIL_PADDING;
    let mut action = None;

    let items = [
        (
            SidebarView::Explorer,
            "Files",
            icons::files as fn(&egui::Painter, Rect, Color32),
        ),
        (SidebarView::Search, "Search", icons::search),
        (SidebarView::Git, "Source control", icons::git),
    ];
    for (index, (view, name, draw)) in items.into_iter().enumerate() {
        let item = Rect::from_min_size(Pos2::new(item_x, y), Vec2::splat(design::RAIL_ITEM));
        let response = ui.interact(item, ui.id().with(("rail", index)), Sense::click());
        let active = active_view == Some(view);
        paint_item(&painter, item, active, response.hovered(), panel2, accent);
        draw(
            &painter,
            item.shrink((design::RAIL_ITEM - design::RAIL_ICON) * 0.5),
            if active || response.hovered() {
                text
            } else {
                muted
            },
        );
        if view == SidebarView::Git && git_changes > 0 {
            let badge = Pos2::new(item.right() - 5.0, item.bottom() - 5.0);
            painter.circle_filled(badge, 5.5, accent);
            let label = if git_changes > 99 {
                "99".to_string()
            } else {
                git_changes.to_string()
            };
            painter.text(
                badge,
                Align2::CENTER_CENTER,
                label,
                design::mono(7.0),
                background,
            );
        }
        if response.clicked() {
            action = Some(ActivityAction::ShowView(view));
        }
        if response.has_focus()
            && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space))
        {
            action = Some(ActivityAction::ShowView(view));
        }
        response.on_hover_text(name);
        y += design::RAIL_ITEM;
    }

    // Run is an action rather than a persistent view.
    let run_item = Rect::from_min_size(Pos2::new(item_x, y), Vec2::splat(design::RAIL_ITEM));
    let run_response = ui.interact(run_item, ui.id().with("rail-run"), Sense::click());
    paint_item(
        &painter,
        run_item,
        false,
        run_response.hovered(),
        panel2,
        accent,
    );
    icons::play(
        &painter,
        run_item.shrink((design::RAIL_ITEM - design::RAIL_ICON) * 0.5),
        if run_response.hovered() { text } else { muted },
    );
    if run_response.clicked() {
        action = Some(ActivityAction::Run);
    }
    run_response.on_hover_text("Run active file");

    // Settings sits at the bottom of the rail.
    let settings_item = Rect::from_min_size(
        Pos2::new(
            item_x,
            rect.bottom() - design::RAIL_PADDING - design::RAIL_ITEM,
        ),
        Vec2::splat(design::RAIL_ITEM),
    );
    let settings_response =
        ui.interact(settings_item, ui.id().with("rail-settings"), Sense::click());
    paint_item(
        &painter,
        settings_item,
        false,
        settings_response.hovered(),
        panel2,
        accent,
    );
    icons::settings(
        &painter,
        settings_item.shrink((design::RAIL_ITEM - design::RAIL_ICON) * 0.5),
        if settings_response.hovered() {
            text
        } else {
            muted
        },
    );
    if settings_response.clicked() {
        action = Some(ActivityAction::Settings);
    }
    settings_response.on_hover_text("Settings");

    action
}

fn paint_item(
    painter: &egui::Painter,
    rect: Rect,
    active: bool,
    hovered: bool,
    panel2: Color32,
    accent: Color32,
) {
    if active || hovered {
        painter.rect_filled(rect, CornerRadius::same(design::RAIL_RADIUS), panel2);
    }
    if active {
        painter.rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(design::ACTIVE_BAR, rect.height())),
            CornerRadius::ZERO,
            accent,
        );
    }
}
