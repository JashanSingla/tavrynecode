//! The command palette, quick open and go-to-line modals.
//!
//! All three share the same shape: a query field, a filtered list, and a
//! single result. The shell owns the overlay flag; this module owns the query
//! and selection state so opening a modal always starts clean.

use std::path::PathBuf;

use egui::{
    Align2, FontFamily, FontId, Id, Key, Modal, Response, RichText, ScrollArea, Sense, TextEdit, Ui,
};
use tavryne_app::{Application, Overlay, QUICK_OPEN_RESULT_LIMIT};
use tavryne_commands::Command;
use tavryne_theme::Theme;

use crate::util::{color32, color32_alpha};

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

/// Draw the command palette.
pub fn command_palette(
    ctx: &egui::Context,
    app: &mut Application,
    state: &mut PaletteState,
    theme: &Theme,
) -> Option<PaletteAction> {
    let mut action = None;
    let modal = Modal::new(Id::new("command-palette")).show(ctx, |ui| {
        ui.set_width(540.0);
        ui.label(
            RichText::new("Command Palette")
                .strong()
                .size(13.0)
                .color(color32(theme.colors.foreground)),
        );
        let response = ui.add(
            TextEdit::singleline(&mut state.command_query)
                .hint_text("Type a command")
                .desired_width(f32::INFINITY)
                .font(egui::TextStyle::Monospace),
        );
        if response.changed() {
            state.selected = 0;
        }
        focus_if_needed(&response, &mut state.focus_requested);

        let matches = app.command_matches(&state.command_query);
        clamp_selection(state, matches.len());
        navigate(ui, state, matches.len());

        ScrollArea::vertical()
            .id_salt("command-palette-list")
            .max_height(340.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                if matches.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("No matching commands")
                            .italics()
                            .size(11.5)
                            .color(color32(theme.colors.muted)),
                    );
                }
                for (index, def) in matches.iter().enumerate() {
                    let shortcut = app.keybinding_display(def.command);
                    let detail = match shortcut {
                        Some(shortcut) => format!("{}   {}", def.category.label(), shortcut),
                        None => def.category.label().to_string(),
                    };
                    let response =
                        palette_row(ui, index == state.selected, def.title, &detail, theme);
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

        hint_row(ui, theme, "Enter to run", "Esc to close");
    });

    if modal.backdrop_response.clicked() {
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
    let modal = Modal::new(Id::new("quick-open")).show(ctx, |ui| {
        ui.set_width(580.0);
        ui.label(
            RichText::new("Quick Open")
                .strong()
                .size(13.0)
                .color(color32(theme.colors.foreground)),
        );
        let response = ui.add(
            TextEdit::singleline(&mut state.quick_open_query)
                .hint_text("Search files by name")
                .desired_width(f32::INFINITY)
                .font(egui::TextStyle::Monospace),
        );
        if response.changed() {
            state.selected = 0;
        }
        focus_if_needed(&response, &mut state.focus_requested);

        let matches = app.quick_open_matches(&state.quick_open_query, QUICK_OPEN_RESULT_LIMIT);
        clamp_selection(state, matches.len());
        navigate(ui, state, matches.len());

        ScrollArea::vertical()
            .id_salt("quick-open-list")
            .max_height(360.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                if matches.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(if app.workspace().is_some() {
                            "No matching files"
                        } else {
                            "Open a folder to use quick open"
                        })
                        .italics()
                        .size(11.5)
                        .color(color32(theme.colors.muted)),
                    );
                }
                for (index, entry) in matches.iter().enumerate() {
                    let detail = entry
                        .relative
                        .strip_suffix(&entry.name)
                        .unwrap_or_default()
                        .trim_end_matches(['/', '\\'])
                        .to_string();
                    let response =
                        palette_row(ui, index == state.selected, &entry.name, &detail, theme);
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

        hint_row(ui, theme, "Enter to open", "Esc to close");
    });

    if modal.backdrop_response.clicked() {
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
    let line_count = app
        .active_tab()
        .map(|tab| tab.line_count().max(1))
        .unwrap_or(1);
    let modal = Modal::new(Id::new("go-to-line")).show(ctx, |ui| {
        ui.set_width(300.0);
        ui.label(
            RichText::new("Go to Line")
                .strong()
                .size(13.0)
                .color(color32(theme.colors.foreground)),
        );
        let response = ui.add(
            TextEdit::singleline(&mut state.go_to_line)
                .hint_text(format!("1 – {line_count}"))
                .desired_width(f32::INFINITY)
                .font(egui::TextStyle::Monospace),
        );
        focus_if_needed(&response, &mut state.focus_requested);

        let submitted = ui.input(|input| input.key_pressed(Key::Enter));
        let mut go = false;
        ui.horizontal(|ui| {
            if ui.button("Go").clicked() {
                go = true;
            }
            if ui.button("Cancel").clicked() {
                action = Some(PaletteAction::Close);
            }
            ui.label(
                RichText::new(format!("of {line_count} lines"))
                    .size(10.5)
                    .color(color32(theme.colors.muted)),
            );
        });

        if submitted || go {
            let text = state.go_to_line.trim();
            if text.is_empty() {
                action = Some(PaletteAction::GoToLine(app.status().line));
            } else if let Ok(line) = text.parse::<usize>() {
                action = Some(PaletteAction::GoToLine(line.clamp(1, line_count)));
            }
        }
    });

    if modal.backdrop_response.clicked() {
        action = Some(PaletteAction::Close);
    }
    action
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

fn palette_row(ui: &mut Ui, selected: bool, title: &str, detail: &str, theme: &Theme) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 24.0), Sense::click());
    if selected || response.hovered() {
        let fill = if selected {
            color32_alpha(theme.colors.accent, 55)
        } else {
            color32_alpha(theme.colors.accent, 22)
        };
        ui.painter().rect_filled(rect, 3.0, fill);
    }
    let text_color = color32(theme.colors.foreground);
    ui.painter().text(
        rect.left_center() + egui::vec2(7.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        FontId::new(12.5, FontFamily::Proportional),
        text_color,
    );
    if !detail.is_empty() {
        ui.painter().text(
            rect.right_center() + egui::vec2(-7.0, 0.0),
            Align2::RIGHT_CENTER,
            detail,
            FontId::new(10.5, FontFamily::Monospace),
            color32(theme.colors.muted),
        );
    }
    response
}

fn hint_row(ui: &mut Ui, theme: &Theme, left: &str, right: &str) {
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(left)
                .size(10.5)
                .color(color32(theme.colors.muted)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(right)
                    .size(10.5)
                    .color(color32(theme.colors.muted)),
            );
        });
    });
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
