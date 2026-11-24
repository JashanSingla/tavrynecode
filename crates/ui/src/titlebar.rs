//! The custom window title bar and command bar.
//!
//! The window is borderless, so this strip owns dragging, the application
//! menus, the command search field, the update pill and the quiet window
//! buttons. Everything is painted on one fixed-height bar that stays visible
//! above the activity rail, the sidebar and the editor.

use egui::{
    Align, Align2, Button, Color32, Context, CornerRadius, Layout, Pos2, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, ViewportCommand,
};
use tavryne_app::{Application, UpdateStatus};
use tavryne_commands::Command;
use tavryne_theme::Theme;

use crate::design;
use crate::icons;
use crate::util::{color32, color32_alpha};

/// A command produced by the title bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleAction {
    Minimize,
    ToggleMaximize,
    Close,
    /// The update pill was clicked while a release is waiting.
    InstallUpdate,
    Command(Command),
}

// Local metrics, mirroring the reference title bar. They are deliberately kept
// here instead of `design` so the chrome can be tuned without touching the
// editor tokens.
const WORDMARK_FONT: f32 = 13.0;
const MARK: f32 = 16.0;
const BADGE_FONT: f32 = 9.5;
const BADGE_HEIGHT: f32 = 15.0;
const MENU_FONT: f32 = 12.5;
const MENU_PAD_X: f32 = 9.0;
const MENU_HEIGHT: f32 = 24.0;
const SEARCH_FONT: f32 = 12.0;
const SEARCH_HEIGHT: f32 = 24.0;
const SEARCH_RADIUS: u8 = 6;
const SEARCH_MAX_WIDTH: f32 = 420.0;
const WINDOW_BUTTON_WIDTH: f32 = 46.0;
const RUN_BUTTON_WIDTH: f32 = 38.0;
const WINDOW_ICON: f32 = 10.0;
const RUN_ICON: f32 = 13.0;
const UPDATE_HEIGHT: f32 = 22.0;
const UPDATE_FONT: f32 = 11.0;
const EDGE_PAD: f32 = 12.0;

const FILE_MENU: &[Option<Command>] = &[
    Some(Command::QuickOpen),
    Some(Command::OpenFile),
    Some(Command::OpenFolder),
    Some(Command::CloneRepository),
    None,
    Some(Command::NewFile),
    None,
    Some(Command::Save),
    Some(Command::SaveAll),
    None,
    Some(Command::OpenSettings),
    None,
    Some(Command::CloseTab),
    Some(Command::Exit),
];

const EDIT_MENU: &[Option<Command>] = &[
    Some(Command::Undo),
    Some(Command::Redo),
    None,
    Some(Command::Cut),
    Some(Command::Copy),
    Some(Command::Paste),
    None,
    Some(Command::Find),
    Some(Command::FindInFiles),
];

const VIEW_MENU: &[Option<Command>] = &[
    Some(Command::ShowExplorer),
    Some(Command::ShowSearch),
    Some(Command::ShowSourceControl),
    Some(Command::ShowRunPanel),
    Some(Command::ShowAgent),
    None,
    Some(Command::ToggleSidebar),
    Some(Command::TogglePanel),
    Some(Command::ShowOutput),
];

const RUN_MENU: &[Option<Command>] = &[
    Some(Command::RunFile),
    Some(Command::StopRun),
    None,
    Some(Command::TogglePreview),
];

const TERMINAL_MENU: &[Option<Command>] = &[Some(Command::ToggleTerminal)];

const HELP_MENU: &[Option<Command>] = &[
    Some(Command::CommandPalette),
    Some(Command::NextTheme),
    None,
    Some(Command::WhatsNew),
    Some(Command::CheckForUpdates),
    Some(Command::About),
];

/// Draw the title bar and return any window or editor command the user asked
/// for. The shell applies the action after the panel has finished drawing.
pub fn show(ui: &mut Ui, ctx: &Context, app: &Application, theme: &Theme) -> Option<TitleAction> {
    let rect = ui.max_rect();
    let painter = ui.painter().clone();
    let background = color32(theme.colors.panel);
    let line = color32(theme.colors.border);

    painter.rect_filled(rect, 0.0, background);
    design::panel_line(&painter, rect, design::Edge::Bottom, line);

    // Background drag. Interactive controls are registered afterwards, so they
    // win the pointer and the empty parts of the bar still move the window.
    let drag = ui.interact(rect, ui.id().with("titlebar-drag"), Sense::click_and_drag());
    let mut action = None;
    if drag.double_clicked() {
        action = Some(TitleAction::ToggleMaximize);
    } else if drag.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    // Quiet window buttons hug the right edge: close, maximize, minimize.
    let mut x = rect.right();
    let close = take_right(&mut x, WINDOW_BUTTON_WIDTH, rect.top(), rect.height());
    let maximize = take_right(&mut x, WINDOW_BUTTON_WIDTH, rect.top(), rect.height());
    let minimize = take_right(&mut x, WINDOW_BUTTON_WIDTH, rect.top(), rect.height());
    let run = take_right(&mut x, RUN_BUTTON_WIDTH, rect.top(), rect.height());
    let controls_left = x - 8.0;

    if control_button(
        ui,
        &painter,
        run,
        theme,
        Control {
            id: "titlebar-run",
            tooltip: "Run File (F5)",
            danger: false,
            icon_size: RUN_ICON,
            rounded: true,
            draw: icons::play,
        },
    )
    .clicked()
    {
        action = Some(TitleAction::Command(Command::RunFile));
    }

    if control_button(
        ui,
        &painter,
        minimize,
        theme,
        Control {
            id: "window-minimize",
            tooltip: "Minimize",
            danger: false,
            icon_size: WINDOW_ICON,
            rounded: false,
            draw: draw_minimize,
        },
    )
    .clicked()
    {
        action = Some(TitleAction::Minimize);
    }

    if control_button(
        ui,
        &painter,
        maximize,
        theme,
        Control {
            id: "window-maximize",
            tooltip: "Maximize",
            danger: false,
            icon_size: WINDOW_ICON,
            rounded: false,
            draw: draw_maximize,
        },
    )
    .clicked()
    {
        action = Some(TitleAction::ToggleMaximize);
    }

    if control_button(
        ui,
        &painter,
        close,
        theme,
        Control {
            id: "window-close",
            tooltip: "Close",
            danger: true,
            icon_size: WINDOW_ICON,
            rounded: false,
            draw: draw_close,
        },
    )
    .clicked()
    {
        action = Some(TitleAction::Close);
    }

    // Product wordmark and the small development badge.
    let foreground = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);
    let border_strong = color32_alpha(theme.colors.foreground, 60);
    let wordmark_font = design::ui(WORDMARK_FONT);
    let wordmark = "Tavryne Code";
    if let Some(texture) = crate::welcome::logo_texture(ui) {
        let mark = Rect::from_min_size(
            Pos2::new(rect.left() + EDGE_PAD, rect.center().y - MARK * 0.5),
            Vec2::splat(MARK),
        );
        painter.image(
            texture.id(),
            mark,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    let wordmark_left = rect.left() + EDGE_PAD + MARK + 7.0;
    let wordmark_pos = Pos2::new(wordmark_left, rect.center().y);
    painter.text(
        wordmark_pos,
        Align2::LEFT_CENTER,
        wordmark,
        wordmark_font.clone(),
        foreground,
    );
    let mut cursor_x =
        wordmark_left + design::text_width(&painter, &wordmark_font, wordmark) + 8.0;

    let badge_font = design::ui(BADGE_FONT);
    let badge_width = design::text_width(&painter, &badge_font, "DEV") + 8.0;
    let badge = Rect::from_min_size(
        Pos2::new(cursor_x, rect.center().y - BADGE_HEIGHT * 0.5),
        Vec2::new(badge_width, BADGE_HEIGHT),
    );
    painter.rect(
        badge,
        CornerRadius::same(3),
        Color32::TRANSPARENT,
        Stroke::new(1.0_f32, border_strong),
        StrokeKind::Inside,
    );
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        "DEV",
        badge_font,
        muted,
    );
    cursor_x = badge.right() + 10.0;

    // Application menus.
    let menus_rect = Rect::from_min_max(
        Pos2::new(cursor_x, rect.top()),
        Pos2::new((controls_left - 12.0).max(cursor_x), rect.bottom()),
    );
    let mut menus_right = menus_rect.left();
    if menus_rect.width() > 60.0 {
        let mut menu_ui = ui.new_child(
            UiBuilder::new()
                .id_salt("titlebar-menus")
                .max_rect(menus_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        menu_ui.spacing_mut().item_spacing.x = 0.0;
        menu_bar(&mut menu_ui, app, theme, &mut action);
        menus_right = menu_ui.min_rect().right();
    }

    // Update pill: only while a release is waiting to be installed.
    let update = app.update_state();
    let mut content_left = menus_right + 12.0;
    if update.status == UpdateStatus::Available {
        let label = tavryne_i18n::tr("Update");
        let font = design::ui(UPDATE_FONT);
        let width = design::text_width(&painter, &font, label) + 12.0 + 18.0 + 16.0;
        let pill = Rect::from_center_size(
            Pos2::new(content_left + width * 0.5, rect.center().y),
            Vec2::new(width, UPDATE_HEIGHT),
        );
        if pill.right() < controls_left - 12.0 {
            let response = ui.interact(pill, ui.id().with("titlebar-update"), Sense::click());
            if response.hovered() {
                painter.rect_filled(
                    pill,
                    CornerRadius::same(4),
                    color32(theme.colors.panel2),
                );
            }
            painter.rect(
                pill,
                CornerRadius::same(4),
                Color32::TRANSPARENT,
                Stroke::new(1.0_f32, color32_alpha(theme.colors.accent, 128)),
                StrokeKind::Inside,
            );
            draw_arrow_down(
                &painter,
                Rect::from_center_size(
                    Pos2::new(pill.left() + 10.0, pill.center().y),
                    Vec2::splat(11.0),
                ),
                color32(theme.colors.accent),
            );
            painter.text(
                Pos2::new(pill.left() + 22.0, pill.center().y),
                Align2::LEFT_CENTER,
                label,
                font,
                color32(theme.colors.accent),
            );
            let tooltip = match &update.latest_version {
                Some(version) => format!("Update ready: version {version}"),
                None => "Update ready".to_string(),
            };
            let response = response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tooltip);
            if response.clicked() {
                action = Some(TitleAction::InstallUpdate);
            }
            content_left = pill.right() + 12.0;
        }
    }

    // Command centre: a wide search field, centred in the window but kept
    // clear of the menus and the window buttons.
    let available_right = controls_left - 12.0;
    let mut search_width = (rect.width() * 0.25).min(SEARCH_MAX_WIDTH);
    search_width = search_width.min((available_right - content_left).max(0.0));
    if search_width >= 180.0 {
        let half = search_width * 0.5;
        let center_x = rect
            .center()
            .x
            .clamp(content_left + half, available_right - half);
        let search_rect = Rect::from_center_size(
            Pos2::new(center_x, rect.center().y),
            Vec2::new(search_width, SEARCH_HEIGHT),
        );
        if search_field(ui, &painter, search_rect, app, theme) {
            action = Some(TitleAction::Command(Command::QuickOpen));
        }
    }

    action
}

/// Place a control by moving the right-to-left cursor.
fn take_right(x: &mut f32, width: f32, y: f32, height: f32) -> Rect {
    *x -= width;
    Rect::from_min_size(Pos2::new(*x, y), Vec2::new(width, height))
}

fn menu_bar(ui: &mut Ui, app: &Application, theme: &Theme, action: &mut Option<TitleAction>) {
    menu(ui, tavryne_i18n::tr("File"), app, theme, FILE_MENU, action);
    menu(ui, tavryne_i18n::tr("Edit"), app, theme, EDIT_MENU, action);
    menu(ui, tavryne_i18n::tr("View"), app, theme, VIEW_MENU, action);
    menu(ui, tavryne_i18n::tr("Run"), app, theme, RUN_MENU, action);
    menu(
        ui,
        tavryne_i18n::tr("Terminal"),
        app,
        theme,
        TERMINAL_MENU,
        action,
    );
    menu(ui, tavryne_i18n::tr("Help"), app, theme, HELP_MENU, action);
}

fn menu(
    ui: &mut Ui,
    label: &str,
    app: &Application,
    theme: &Theme,
    entries: &[Option<Command>],
    action: &mut Option<TitleAction>,
) {
    let font = design::ui(MENU_FONT);
    let width = design::text_width(ui.painter(), &font, label) + MENU_PAD_X * 2.0;
    let height = MENU_HEIGHT.min(ui.available_height().max(MENU_HEIGHT));
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(3),
            color32(theme.colors.panel2),
        );
    }
    let color = if hovered {
        color32(theme.colors.foreground)
    } else {
        color32(theme.colors.muted)
    };
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, color);
    let response = response.on_hover_cursor(egui::CursorIcon::Default);
    let _ = egui::Popup::menu(&response).show(|ui| {
        menu_contents(ui, app, entries, action);
    });
}

fn menu_contents(
    ui: &mut Ui,
    app: &Application,
    entries: &[Option<Command>],
    action: &mut Option<TitleAction>,
) {
    ui.set_min_width(220.0);
    ui.spacing_mut().button_padding = Vec2::new(8.0, 4.0);
    for entry in entries {
        match entry {
            Some(command) => command_item(ui, app, *command, action),
            None => {
                ui.separator();
            }
        }
    }
}

fn command_item(
    ui: &mut Ui,
    app: &Application,
    command: Command,
    action: &mut Option<TitleAction>,
) {
    let mut button = Button::new(RichText::new(command.title()).size(12.5));
    if let Some(shortcut) = app.keybinding_display(command) {
        button = button.shortcut_text(RichText::new(shortcut).size(10.5));
    }
    if ui.add(button).clicked() {
        *action = Some(TitleAction::Command(command));
        ui.close();
    }
}

/// One painted control on the command bar.
struct Control {
    id: &'static str,
    tooltip: &'static str,
    danger: bool,
    /// Edge length of the square glyph centred in the hit rect.
    icon_size: f32,
    rounded: bool,
    draw: fn(&egui::Painter, Rect, Color32),
}

fn control_button(
    ui: &Ui,
    painter: &egui::Painter,
    rect: Rect,
    theme: &Theme,
    control: Control,
) -> Response {
    let response = ui.interact(rect, ui.id().with(control.id), Sense::click());
    let hovered = response.hovered();
    if hovered {
        let radius = if control.rounded {
            CornerRadius::same(3)
        } else {
            CornerRadius::ZERO
        };
        painter.rect_filled(
            rect,
            radius,
            if control.danger {
                color32_alpha(theme.colors.error, 170)
            } else {
                color32(theme.colors.panel2)
            },
        );
    }
    let color = if control.danger && hovered {
        Color32::WHITE
    } else if hovered {
        color32(theme.colors.foreground)
    } else {
        color32(theme.colors.muted)
    };
    let icon = Rect::from_center_size(rect.center(), Vec2::splat(control.icon_size));
    (control.draw)(painter, icon, color);
    response
        .on_hover_cursor(egui::CursorIcon::Default)
        .on_hover_text(control.tooltip)
}

fn draw_minimize(painter: &egui::Painter, rect: Rect, color: Color32) {
    painter.hline(rect.x_range(), rect.center().y, Stroke::new(1.0_f32, color));
}

fn draw_maximize(painter: &egui::Painter, rect: Rect, color: Color32) {
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, color),
        StrokeKind::Inside,
    );
}

fn draw_close(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.0_f32, color);
    painter.line_segment([rect.left_top(), rect.right_bottom()], stroke);
    painter.line_segment([rect.right_top(), rect.left_bottom()], stroke);
}

fn draw_arrow_down(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.4_f32, color);
    let x = rect.center().x;
    painter.line_segment(
        [
            Pos2::new(x, rect.top() + rect.height() * 0.12),
            Pos2::new(x, rect.bottom() - rect.height() * 0.18),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(rect.left() + rect.width() * 0.28, rect.center().y),
            Pos2::new(x, rect.bottom() - rect.height() * 0.18),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(rect.right() - rect.width() * 0.28, rect.center().y),
            Pos2::new(x, rect.bottom() - rect.height() * 0.18),
        ],
        stroke,
    );
}

fn search_field(
    ui: &Ui,
    painter: &egui::Painter,
    rect: Rect,
    app: &Application,
    theme: &Theme,
) -> bool {
    let response = ui.interact(rect, ui.id().with("command-bar-search"), Sense::click());
    let hovered = response.hovered();
    let border = if hovered {
        color32_alpha(theme.colors.foreground, 80)
    } else {
        color32(theme.colors.border)
    };
    painter.rect(
        rect,
        CornerRadius::same(SEARCH_RADIUS),
        color32(theme.colors.sidebar),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    let muted = color32(theme.colors.muted);
    let icon = Rect::from_center_size(
        Pos2::new(rect.left() + 14.0, rect.center().y),
        Vec2::splat(13.0),
    );
    icons::search(painter, icon, muted);

    // The field names the open folder, mirroring the reference command centre.
    let folder = app
        .workspace()
        .and_then(|workspace| workspace.root().file_name())
        .map(|name| name.to_string_lossy().into_owned());
    let label = match &folder {
        Some(folder) => tavryne_i18n::trf!("Search files in {f}"; f => folder),
        None => "Open a folder to search its files".to_string(),
    };

    let shortcut = "Ctrl+P";
    let shortcut_font = design::ui(10.5);
    let shortcut_width = design::text_width(painter, &shortcut_font, shortcut);
    let shortcut_x = rect.right() - 10.0 - shortcut_width;
    painter.text(
        Pos2::new(rect.right() - 10.0, rect.center().y),
        Align2::RIGHT_CENTER,
        shortcut,
        shortcut_font,
        color32_alpha(theme.colors.muted, 170),
    );

    let text_left = rect.left() + 27.0;
    let clip = Rect::from_min_max(
        Pos2::new(text_left, rect.top()),
        Pos2::new((shortcut_x - 8.0).max(text_left), rect.bottom()),
    );
    painter.with_clip_rect(clip).text(
        Pos2::new(text_left, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        design::ui(SEARCH_FONT),
        if hovered {
            color32(theme.colors.foreground)
        } else {
            muted
        },
    );

    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Go to File (Ctrl+P)");
    response.clicked()
}
