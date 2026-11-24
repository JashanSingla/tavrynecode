//! The quick open, command palette and go-to-line surfaces.
//!
//! The reference draws all three as one floating panel: a 600px card that
//! hangs from the title bar, a borderless query field, and a list of compact
//! rows. The shell still owns three overlay values, but they share this frame
//! so switching between them only changes the query and the list.

use std::path::PathBuf;

use egui::{
    Align2, Area, Color32, CornerRadius, Frame, Id, Key, Margin, Order, Painter, Pos2, Response,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2,
};
use tavryne_app::{Application, Overlay, QUICK_OPEN_RESULT_LIMIT};
use tavryne_commands::Command;
use tavryne_theme::Theme;

use crate::design;
use crate::file_icons;
use crate::util::{color32, color32_alpha, truncate_end};

/// A result chosen in one of the modals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteAction {
    Command(Command),
    OpenFile(PathBuf),
    GoToLine(usize),
    Close,
}

/// Query and selection state for the modals.
#[derive(Debug, Default, Clone)]
pub struct PaletteState {
    pub command_query: String,
    pub quick_open_query: String,
    pub go_to_line: String,
    pub selected: usize,
    /// The query field is focused once when the modal opens.
    focus_requested: bool,
}

impl PaletteState {
    /// Reset the query for an overlay that is about to open.
    pub fn reset(&mut self, overlay: Overlay) {
        self.selected = 0;
        self.focus_requested = false;
        match overlay {
            Overlay::CommandPalette => self.command_query.clear(),
            Overlay::QuickOpen => self.quick_open_query.clear(),
            Overlay::GoToLine => self.go_to_line.clear(),
            _ => {}
        }
    }
}

const PANEL_WIDTH: f32 = 600.0;
const PANEL_TOP_GAP: f32 = 4.0;
const PANEL_RADIUS: u8 = 8;
const MAX_LIST_HEIGHT: f32 = 420.0;
const COMMAND_ROW: f32 = 28.0;
const FILE_ROW: f32 = 26.0;

/// Draw the command palette.
pub fn command_palette(
    ctx: &egui::Context,
    app: &mut Application,
    state: &mut PaletteState,
    theme: &Theme,
) -> Option<PaletteAction> {
    let mut action = None;
    let mut close = false;
    let result = palette_shell(ctx, theme, "command-palette", |ui| {
        let input = query_field(
            ui,
            theme,
            &mut state.command_query,
            "> Run a command\u{2026}",
            &mut state.focus_requested,
        );
        if input.changed() {
            state.selected = 0;
        }

        let matches = app.command_matches(&state.command_query);
        clamp_selection(state, matches.len());
        navigate(ui, state, matches.len());

        ScrollArea::vertical()
            .id_salt("command-palette-list")
            .max_height(MAX_LIST_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                if matches.is_empty() {
                    empty_row(ui, theme, "No command matches.");
                }
                for (index, def) in matches.iter().enumerate() {
                    let shortcut = app.keybinding_display(def.command);
                    let response = command_row(
                        ui,
                        theme,
                        index == state.selected,
                        def.title,
                        shortcut.as_deref(),
                    );
                    if response.clicked() {
                        state.selected = index;
                        action = Some(PaletteAction::Command(def.command));
                    }
                }
            });

        if ui.input(|input| input.key_pressed(Key::Enter)) {
            if let Some(def) = matches.get(state.selected) {
                action = Some(PaletteAction::Command(def.command));
            }
        }
    });
    close |= result;

    if close {
        action = Some(PaletteAction::Close);
    }
    action
}

/// Draw quick open.
pub fn quick_open(
    ctx: &egui::Context,
    app: &mut Application,
    state: &mut PaletteState,
    theme: &Theme,
) -> Option<PaletteAction> {
    let mut action = None;
    let mut close = false;
    let result = palette_shell(ctx, theme, "quick-open", |ui| {
        let input = query_field(
            ui,
            theme,
            &mut state.quick_open_query,
            "Type part of a file name ( > commands, : a line, wsl: a distro )",
            &mut state.focus_requested,
        );
        if input.changed() {
            state.selected = 0;
        }

        let query = state.quick_open_query.clone();
        if let Some(term) = query.strip_prefix('>') {
            let matches = app.command_matches(term.trim());
            clamp_selection(state, matches.len());
            navigate(ui, state, matches.len());
            ScrollArea::vertical()
                .id_salt("quick-open-commands")
                .max_height(MAX_LIST_HEIGHT)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    if matches.is_empty() {
                        empty_row(ui, theme, "No command matches.");
                    }
                    for (index, def) in matches.iter().enumerate() {
                        let shortcut = app.keybinding_display(def.command);
                        let response = command_row(
                            ui,
                            theme,
                            index == state.selected,
                            def.title,
                            shortcut.as_deref(),
                        );
                        if response.clicked() {
                            state.selected = index;
                            action = Some(PaletteAction::Command(def.command));
                        }
                    }
                });
            if ui.input(|input| input.key_pressed(Key::Enter)) {
                if let Some(def) = matches.get(state.selected) {
                    action = Some(PaletteAction::Command(def.command));
                }
            }
            return;
        }

        if let Some(term) = query.strip_prefix(':') {
            let line_count = app
                .active_tab()
                .map(|tab| tab.line_count().max(1))
                .unwrap_or(1);
            let current = app.status().line.clamp(1, line_count);
            let parsed = term.trim().parse::<usize>().ok();
            let message = match parsed {
                Some(line) => format!("Go to line {}.", line.clamp(1, line_count)),
                None => format!(
                    "Current line: {current} of {line_count}. Type a line number to go there."
                ),
            };
            empty_row(ui, theme, &message);
            if ui.input(|input| input.key_pressed(Key::Enter)) {
                action = Some(PaletteAction::GoToLine(
                    parsed.unwrap_or(current).clamp(1, line_count),
                ));
            }
            return;
        }

        let matches = app.quick_open_matches(&query, QUICK_OPEN_RESULT_LIMIT);
        clamp_selection(state, matches.len());
        navigate(ui, state, matches.len());

        ScrollArea::vertical()
            .id_salt("quick-open-list")
            .max_height(MAX_LIST_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                if matches.is_empty() {
                    let message = if app.workspace().is_some() {
                        "No file matches. Try fewer letters."
                    } else {
                        "Open a folder to use quick open."
                    };
                    empty_row(ui, theme, message);
                }
                for (index, entry) in matches.iter().enumerate() {
                    let detail = entry
                        .relative
                        .strip_suffix(&entry.name)
                        .unwrap_or_default()
                        .trim_end_matches(['/', '\\'])
                        .to_string();
                    let response = file_row(
                        ui,
                        theme,
                        index == state.selected,
                        &entry.name,
                        &detail,
                    );
                    if response.clicked() {
                        state.selected = index;
                        action = Some(PaletteAction::OpenFile(entry.path.clone()));
                    }
                }
            });

        if ui.input(|input| input.key_pressed(Key::Enter)) {
            if let Some(entry) = matches.get(state.selected) {
                action = Some(PaletteAction::OpenFile(entry.path.clone()));
            }
        }
    });
    close |= result;

    if close {
        action = Some(PaletteAction::Close);
    }
    action
}

/// Draw the go-to-line prompt.
pub fn go_to_line(
    ctx: &egui::Context,
    app: &mut Application,
    state: &mut PaletteState,
    theme: &Theme,
) -> Option<PaletteAction> {
    let mut action = None;
    let mut close = false;
    let line_count = app
        .active_tab()
        .map(|tab| tab.line_count().max(1))
        .unwrap_or(1);
    let current = app.status().line.clamp(1, line_count);
    let result = palette_shell(ctx, theme, "go-to-line", |ui| {
        query_field(
            ui,
            theme,
            &mut state.go_to_line,
            &format!("Type a line number (1 \u{2013} {line_count})"),
            &mut state.focus_requested,
        );

        let parsed = state.go_to_line.trim().parse::<usize>().ok();
        let message = match parsed {
            Some(line) => format!("Go to line {}.", line.clamp(1, line_count)),
            None => format!(
                "Current line: {current} of {line_count}. Type a line number to go there."
            ),
        };
        empty_row(ui, theme, &message);

        if ui.input(|input| input.key_pressed(Key::Enter)) {
            let line = parsed.unwrap_or(current).clamp(1, line_count);
            action = Some(PaletteAction::GoToLine(line));
        }
    });
    close |= result;

    if close {
        action = Some(PaletteAction::Close);
    }
    action
}

/// Draw the shared scrim and floating panel. Returns true when the user asked
/// to dismiss the overlay by clicking away or pressing Escape.
fn palette_shell(
    ctx: &egui::Context,
    theme: &Theme,
    id: &str,
    body: impl FnOnce(&mut Ui),
) -> bool {
    let screen = ctx.screen_rect();
    let width = PANEL_WIDTH.min((screen.width() * 0.92).max(280.0));
    let position = Pos2::new(
        screen.center().x - width * 0.5,
        screen.top() + design::TITLEBAR_HEIGHT + PANEL_TOP_GAP,
    );
    let mut dismiss = false;
    let mut clicked = None;

    Area::new(Id::new((id, "scrim")))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(97));
            if response.clicked() {
                clicked = ctx.input(|input| input.pointer.interact_pos());
            }
        });

    let mut panel_rect = egui::Rect::NOTHING;
    Area::new(Id::new((id, "panel")))
        .order(Order::Foreground)
        .fixed_pos(position)
        .interactable(true)
        .show(ctx, |ui| {
            ui.set_width(width);
            let inner = Frame::new()
                .fill(color32(theme.colors.panel2))
                .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                .corner_radius(CornerRadius::same(PANEL_RADIUS))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 12],
                    blur: 32,
                    spread: 0,
                    color: Color32::from_black_alpha(150),
                })
                .show(ui, |ui| {
                    ui.set_width(width - 2.0);
                    body(ui);
                });
            panel_rect = inner.response.rect;
        });

    if let Some(pos) = clicked {
        if !panel_rect.contains(pos) {
            dismiss = true;
        }
    }
    if ctx.input(|input| input.key_pressed(Key::Escape)) {
        dismiss = true;
    }
    dismiss
}

/// The rounded query field at the top of the panel.
fn query_field(
    ui: &mut Ui,
    theme: &Theme,
    text: &mut String,
    hint: &str,
    focus_requested: &mut bool,
) -> Response {
    ui.add_space(8.0);
    let width = ui.available_width();
    let mut response = None;
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        let frame = Frame::new()
            .fill(color32(theme.colors.input_background))
            .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(8, 5));
        let inner = frame.show(ui, |ui| {
            ui.set_width((width - 18.0).max(1.0));
            ui.add(
                TextEdit::singleline(text)
                    .frame(false)
                    .hint_text(hint)
                    .desired_width(f32::INFINITY)
                    .font(design::ui(13.0)),
            )
        });
        if inner.inner.has_focus() {
            ui.painter().rect_stroke(
                inner.response.rect,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, color32(theme.colors.accent)),
                StrokeKind::Inside,
            );
        }
        focus_if_needed(&inner.inner, focus_requested);
        response = Some(inner.inner);
    });
    ui.add_space(4.0);
    response.expect("query field was drawn")
}

fn focus_if_needed(response: &Response, requested: &mut bool) {
    if !*requested {
        response.request_focus();
        *requested = true;
    }
}

fn clamp_selection(state: &mut PaletteState, len: usize) {
    if len == 0 {
        state.selected = 0;
    } else {
        state.selected = state.selected.min(len - 1);
    }
}

fn navigate(ui: &Ui, state: &mut PaletteState, len: usize) {
    if len == 0 {
        return;
    }
    let (up, down) = ui.input(|input| {
        (
            input.key_pressed(Key::ArrowUp),
            input.key_pressed(Key::ArrowDown),
        )
    });
    if up {
        state.selected = if state.selected == 0 {
            len - 1
        } else {
            state.selected - 1
        };
    }
    if down {
        state.selected = (state.selected + 1) % len;
    }
}

fn command_row(
    ui: &mut Ui,
    theme: &Theme,
    selected: bool,
    title: &str,
    shortcut: Option<&str>,
) -> Response {
    let (rect, response) = row_background(ui, theme, selected, COMMAND_ROW);
    let painter = ui.painter();
    let keys_width = shortcut
        .map(|keys| draw_key_chips(painter, theme, rect, keys))
        .unwrap_or(0.0);
    let text_left = rect.left() + 8.0;
    let text_right = rect.right() - 8.0 - keys_width - if keys_width > 0.0 { 8.0 } else { 0.0 };
    let clip = egui::Rect::from_min_max(
        Pos2::new(text_left, rect.top()),
        Pos2::new(text_right.max(text_left), rect.bottom()),
    );
    painter.with_clip_rect(clip).text(
        Pos2::new(text_left, rect.center().y),
        Align2::LEFT_CENTER,
        truncate_end(title, 90),
        design::ui(13.0),
        color32(theme.colors.foreground),
    );
    response
}

fn file_row(
    ui: &mut Ui,
    theme: &Theme,
    selected: bool,
    name: &str,
    directory: &str,
) -> Response {
    let (rect, response) = row_background(ui, theme, selected, FILE_ROW);
    let painter = ui.painter();
    let icon_center = Pos2::new(rect.left() + 15.0, rect.center().y);
    file_icons::draw(
        painter,
        egui::Rect::from_center_size(icon_center, Vec2::splat(14.0)),
        file_icons::for_name(name),
    );
    let name_left = rect.left() + 28.0;
    let dir_width = design::text_width(painter, &design::ui(11.0), directory);
    let dir_left = rect.right() - 8.0 - dir_width;
    let clip = egui::Rect::from_min_max(
        Pos2::new(name_left, rect.top()),
        Pos2::new((dir_left - 8.0).max(name_left), rect.bottom()),
    );
    painter.with_clip_rect(clip).text(
        Pos2::new(name_left, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        design::ui(13.0),
        color32(theme.colors.foreground),
    );
    painter.text(
        Pos2::new(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        directory,
        design::ui(11.0),
        color32(theme.colors.muted),
    );
    response
}

fn row_background(ui: &mut Ui, theme: &Theme, selected: bool, height: f32) -> (egui::Rect, Response) {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let rect = rect.shrink2(Vec2::new(4.0, 0.0));
    if selected {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), color32(theme.colors.menu_hover));
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), design::hover_overlay());
    }
    (rect, response)
}

fn empty_row(ui: &mut Ui, theme: &Theme, message: &str) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.label(
            RichText::new(message)
                .size(13.0)
                .color(color32(theme.colors.muted)),
        );
    });
    ui.add_space(6.0);
}

/// Right-aligned keyboard chips, drawn like the reference's key caps.
fn draw_key_chips(painter: &Painter, theme: &Theme, rect: egui::Rect, keys: &str) -> f32 {
    let font = design::ui(11.0);
    let border = color32(theme.colors.border);
    let muted = color32(theme.colors.muted);
    let mut right = rect.right() - 8.0;
    let mut total = 0.0;
    let parts: Vec<&str> = keys
        .split([' ', '+'])
        .filter(|part| !part.is_empty())
        .collect();
    for part in parts.iter().rev() {
        let text_width = design::text_width(painter, &font, part);
        let chip_width = (text_width + 10.0).max(18.0);
        let chip = egui::Rect::from_min_size(
            Pos2::new(right - chip_width, rect.center().y - 8.0),
            Vec2::new(chip_width, 16.0),
        );
        painter.rect_filled(
            chip,
            CornerRadius::same(3),
            color32_alpha(theme.colors.background, 120),
        );
        painter.rect_stroke(
            chip,
            CornerRadius::same(3),
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        painter.text(
            chip.center(),
            Align2::CENTER_CENTER,
            *part,
            font.clone(),
            muted,
        );
        right -= chip_width + 3.0;
        total += chip_width + 3.0;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_clears_only_the_opening_overlay() {
        let mut state = PaletteState {
            command_query: "save".to_string(),
            quick_open_query: "main".to_string(),
            go_to_line: "42".to_string(),
            selected: 3,
            focus_requested: true,
        };
        state.reset(Overlay::CommandPalette);
        assert!(state.command_query.is_empty());
        assert_eq!(state.quick_open_query, "main");
        assert_eq!(state.go_to_line, "42");
        assert_eq!(state.selected, 0);
        assert!(!state.focus_requested);
    }

    #[test]
    fn selection_is_clamped_to_results() {
        let mut state = PaletteState {
            selected: 12,
            ..Default::default()
        };
        clamp_selection(&mut state, 3);
        assert_eq!(state.selected, 2);
        clamp_selection(&mut state, 0);
        assert_eq!(state.selected, 0);
    }
}
