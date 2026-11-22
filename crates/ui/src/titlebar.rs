//! The custom window title bar and command bar.
//!
//! The window is borderless, so this strip owns dragging, the application
//! menus, the command search field, layout controls and the window buttons.
//! Everything is painted on one fixed-height bar that stays visible above the
//! activity rail, the sidebar and the editor.

use egui::{
    Align, Align2, Button, Color32, ColorImage, Context, CornerRadius, Layout, Pos2, Rect,
    Response, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, UiBuilder,
    Vec2, ViewportCommand,
};
use tavryne_app::Application;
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
    Command(Command),
}

const FILE_MENU: &[Option<Command>] = &[
    Some(Command::NewFile),
    Some(Command::OpenFile),
    Some(Command::OpenFolder),
    Some(Command::CloneRepository),
    None,
    Some(Command::Save),
    Some(Command::SaveAs),
    Some(Command::SaveAll),
    None,
    Some(Command::CloseTab),
    Some(Command::ReopenClosedTab),
    None,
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
    Some(Command::Replace),
    Some(Command::FindInFiles),
    None,
    Some(Command::ToggleComment),
    Some(Command::FormatDocument),
    Some(Command::FormatSelection),
    Some(Command::PreviewFormat),
    None,
    Some(Command::DuplicateLine),
    Some(Command::DeleteLine),
    Some(Command::MoveLineUp),
    Some(Command::MoveLineDown),
    None,
    Some(Command::Indent),
    Some(Command::Outdent),
];

const SELECTION_MENU: &[Option<Command>] = &[
    Some(Command::SelectAll),
    Some(Command::SelectLine),
    Some(Command::SelectWord),
    None,
    Some(Command::AddCursorAbove),
    Some(Command::AddCursorBelow),
];

const VIEW_MENU: &[Option<Command>] = &[
    Some(Command::CommandPalette),
    Some(Command::QuickOpen),
    None,
    Some(Command::ToggleSidebar),
    Some(Command::ToggleTerminal),
    Some(Command::SplitEditor),
    None,
    Some(Command::ToggleWordWrap),
    Some(Command::ToggleLineNumbers),
    None,
    Some(Command::ZoomIn),
    Some(Command::ZoomOut),
    Some(Command::ZoomReset),
    None,
    Some(Command::NextTheme),
    Some(Command::PreviousTheme),
    None,
    Some(Command::Welcome),
    Some(Command::Walkthroughs),
];

const GO_MENU: &[Option<Command>] = &[
    Some(Command::GoToLine),
    None,
    Some(Command::NextTab),
    Some(Command::PreviousTab),
    None,
    Some(Command::FocusExplorer),
    Some(Command::FocusSourceControl),
    Some(Command::FocusEditor),
    Some(Command::FocusTerminal),
];

const RUN_MENU: &[Option<Command>] = &[
    Some(Command::RunFile),
    Some(Command::RunWithoutDebugging),
    Some(Command::RunWithArgs),
    Some(Command::StopRun),
];

const TERMINAL_MENU: &[Option<Command>] = &[
    Some(Command::NewTerminal),
    Some(Command::KillTerminal),
    Some(Command::ClearTerminal),
    None,
    Some(Command::NextTerminal),
    Some(Command::PreviousTerminal),
];

const HELP_MENU: &[Option<Command>] = &[
    Some(Command::OpenSettings),
    Some(Command::OpenKeybindings),
    Some(Command::KeyboardShortcuts),
    None,
    Some(Command::Welcome),
    Some(Command::Walkthroughs),
    Some(Command::Documentation),
    None,
    Some(Command::About),
];

const LAYOUT_MENU: &[Option<Command>] = &[
    Some(Command::ToggleSidebar),
    Some(Command::ToggleTerminal),
    Some(Command::SplitEditor),
    None,
    Some(Command::ToggleWordWrap),
    Some(Command::ToggleLineNumbers),
    None,
    Some(Command::ZoomIn),
    Some(Command::ZoomOut),
    Some(Command::ZoomReset),
];

/// The title-bar mark is the shipped application icon, decoded once and
/// cached in egui's temporary data.
const TITLEBAR_LOGO_SIZE: u32 = 128;

fn titlebar_logo(ctx: &Context) -> TextureHandle {
    let id = egui::Id::new("tavryne-titlebar-logo");
    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return texture;
    }

    let bytes = include_bytes!("../../../assets/icons/tavryne-512.png");
    let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .expect("embedded Tavryne icon is a valid PNG")
        .to_rgba8();
    let resized = image::imageops::resize(
        &decoded,
        TITLEBAR_LOGO_SIZE,
        TITLEBAR_LOGO_SIZE,
        image::imageops::FilterType::Lanczos3,
    );
    let image =
        ColorImage::from_rgba_unmultiplied([TITLEBAR_LOGO_SIZE as usize; 2], resized.as_raw());
    let texture = ctx.load_texture("tavryne-titlebar-logo", image, TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    texture
}

/// Draw the title bar and return any window or editor command the user asked
/// for. The shell applies the action after the panel has finished drawing.
pub fn show(ui: &mut Ui, ctx: &Context, app: &Application, theme: &Theme) -> Option<TitleAction> {
    let rect = ui.max_rect();
    let painter = ui.painter().clone();
    let panel = color32(theme.colors.panel);
    let line = color32(theme.colors.border);

    painter.rect_filled(rect, 0.0, panel);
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

    // Window buttons fill the right edge, like the reference title bar.
    let mut x = rect.right();
    let close = take_right(&mut x, 34.0, rect.top(), rect.height());
    let maximize = take_right(&mut x, 34.0, rect.top(), rect.height());
    let minimize = take_right(&mut x, 34.0, rect.top(), rect.height());
    x -= 10.0;

    // Layout controls sit just before the window buttons: customize layout,
    // primary side bar, split editor and the bottom panel.
    let control_height = 26.0;
    let control_y = rect.center().y - control_height * 0.5;
    let panel_toggle = take_right(&mut x, 28.0, control_y, control_height);
    x -= 2.0;
    let split_editor = take_right(&mut x, 28.0, control_y, control_height);
    x -= 2.0;
    let sidebar_toggle = take_right(&mut x, 28.0, control_y, control_height);
    x -= 2.0;
    let customize = take_right(&mut x, 28.0, control_y, control_height);
    let controls_left = x;

    let customize_response = control_button(
        ui,
        &painter,
        customize,
        theme,
        Control {
            id: "customize-layout",
            tooltip: "Customize Layout",
            danger: false,
            icon_size: 16.0,
            rounded: true,
            draw: icons::layout,
        },
    );
    let _ = egui::Popup::menu(&customize_response).show(|ui| {
        menu_contents(ui, app, LAYOUT_MENU, &mut action);
    });

    if control_button(
        ui,
        &painter,
        sidebar_toggle,
        theme,
        Control {
            id: "toggle-sidebar",
            tooltip: "Toggle Primary Side Bar (Ctrl+B)",
            danger: false,
            icon_size: 16.0,
            rounded: true,
            draw: icons::sidebar,
        },
    )
    .clicked()
    {
        action = Some(TitleAction::Command(Command::ToggleSidebar));
    }

    if control_button(
        ui,
        &painter,
        split_editor,
        theme,
        Control {
            id: "split-editor",
            tooltip: "Split Editor (Ctrl+\\)",
            danger: false,
            icon_size: 16.0,
            rounded: true,
            draw: icons::sidebar_right,
        },
    )
    .clicked()
    {
        action = Some(TitleAction::Command(Command::SplitEditor));
    }

    if control_button(
        ui,
        &painter,
        panel_toggle,
        theme,
        Control {
            id: "toggle-panel",
            tooltip: "Toggle Panel (Ctrl+J)",
            danger: false,
            icon_size: 16.0,
            rounded: true,
            draw: icons::panel,
        },
    )
    .clicked()
    {
        action = Some(TitleAction::Command(Command::ToggleTerminal));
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
            icon_size: 10.0,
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
            icon_size: 10.0,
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
            icon_size: 10.0,
            rounded: false,
            draw: draw_close,
        },
    )
    .clicked()
    {
        action = Some(TitleAction::Close);
    }

    // Brand mark at the far left, then the application menus.
    let logo = Rect::from_center_size(
        Pos2::new(rect.left() + 12.0 + 11.0, rect.center().y),
        Vec2::splat(22.0),
    );
    let logo_texture = titlebar_logo(ctx);
    painter.image(
        logo_texture.id(),
        logo,
        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );

    let menus_rect = Rect::from_min_max(
        Pos2::new(logo.right() + 14.0, rect.top()),
        Pos2::new((controls_left - 12.0).max(logo.right()), rect.bottom()),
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
        menu_ui.spacing_mut().button_padding = Vec2::new(8.0, 4.0);
        menu_bar(&mut menu_ui, app, theme, &mut action);
        menus_right = menu_ui.min_rect().right();
    }

    // Command centre: history arrows immediately left of a wide search field
    // that is anchored against the layout controls.
    let search_right = controls_left - 24.0;
    let desired_width = (rect.width() * 0.30).clamp(280.0, 520.0);
    let arrow_size = 24.0;
    let arrows_width = arrow_size * 2.0 + 3.0 + 8.0;
    let search_width = desired_width.min(search_right - menus_right - 12.0 - arrows_width);
    if search_width >= 200.0 {
        let search_rect = Rect::from_center_size(
            Pos2::new(search_right - search_width * 0.5, rect.center().y),
            Vec2::new(search_width, 26.0),
        );
        let forward = Rect::from_center_size(
            Pos2::new(search_rect.left() - 8.0 - arrow_size * 0.5, rect.center().y),
            Vec2::splat(arrow_size),
        );
        let back = Rect::from_center_size(
            Pos2::new(forward.left() - 3.0 - arrow_size * 0.5, rect.center().y),
            Vec2::splat(arrow_size),
        );

        if control_button(
            ui,
            &painter,
            back,
            theme,
            Control {
                id: "go-back",
                tooltip: "Previous Tab",
                danger: false,
                icon_size: 16.0,
                rounded: true,
                draw: icons::arrow_left,
            },
        )
        .clicked()
        {
            action = Some(TitleAction::Command(Command::PreviousTab));
        }

        if control_button(
            ui,
            &painter,
            forward,
            theme,
            Control {
                id: "go-forward",
                tooltip: "Next Tab",
                danger: false,
                icon_size: 16.0,
                rounded: true,
                draw: icons::arrow_right,
            },
        )
        .clicked()
        {
            action = Some(TitleAction::Command(Command::NextTab));
        }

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
    menu(ui, "File", app, theme, FILE_MENU, action);
    menu(ui, "Edit", app, theme, EDIT_MENU, action);
    menu(ui, "Selection", app, theme, SELECTION_MENU, action);
    menu(ui, "View", app, theme, VIEW_MENU, action);
    menu(ui, "Go", app, theme, GO_MENU, action);
    menu(ui, "Run", app, theme, RUN_MENU, action);
    menu(ui, "Terminal", app, theme, TERMINAL_MENU, action);
    menu(ui, "Help", app, theme, HELP_MENU, action);
}

fn menu(
    ui: &mut Ui,
    label: &str,
    app: &Application,
    theme: &Theme,
    entries: &[Option<Command>],
    action: &mut Option<TitleAction>,
) {
    let button = Button::new(
        RichText::new(label)
            .size(11.5)
            .color(color32(theme.colors.foreground)),
    )
    .frame_when_inactive(false)
    .frame(true)
    .min_size(Vec2::new(0.0, 30.0));
    let _ = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
        menu_contents(ui, app, entries, action);
    });
}

fn menu_contents(
    ui: &mut Ui,
    app: &Application,
    entries: &[Option<Command>],
    action: &mut Option<TitleAction>,
) {
    ui.set_min_width(250.0);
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
    let mut button = Button::new(RichText::new(command.title()).size(11.0));
    if let Some(shortcut) = app.keybinding_display(command) {
        button = button.shortcut_text(RichText::new(shortcut).size(9.0));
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
    response.on_hover_text(control.tooltip)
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
        color32(theme.colors.accent)
    } else {
        color32(theme.colors.border)
    };
    painter.rect(
        rect,
        CornerRadius::same(5),
        color32(theme.colors.input_background),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    // The field shows the open workspace, mirroring the reference's command
    // centre. Without a folder it falls back to the product name.
    let name = app
        .workspace()
        .and_then(|workspace| workspace.root().file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Tavryne Code".to_owned());
    painter
        .with_clip_rect(rect.shrink2(Vec2::new(9.0, 0.0)))
        .text(
            Pos2::new(rect.left() + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            name,
            design::mono(11.0),
            color32(if hovered {
                theme.colors.foreground
            } else {
                theme.colors.muted
            }),
        );

    let response = response.on_hover_text("Search files (Ctrl+P)");
    response.clicked()
}
