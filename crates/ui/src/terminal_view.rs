//! Terminal rendering and input.
//!
//! The terminal crate exposes a render-ready snapshot, so this module never
//! locks the emulator. Adjacent cells with the same style are batched into
//! text runs and the PTY is resized only when the cell grid actually changes.

use std::time::Duration;

use egui::{Align2, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use tavryne_app::Application;
use tavryne_terminal::{
    CursorShape, NamedColor, ScrollDirection, TerminalCell, TerminalColor, TerminalSize,
    TerminalSnapshot,
};
use tavryne_theme::Theme;

use crate::design;
use crate::style;
use crate::util::{color32, color32_alpha, shade};

/// A cell selection in terminal display coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalSelection {
    pub start: (usize, usize),
    pub end: (usize, usize),
}

impl TerminalSelection {
    fn normalized(self) -> ((usize, usize), (usize, usize)) {
        if self.start <= self.end {
            (self.start, self.end)
        } else {
            (self.end, self.start)
        }
    }
}

/// Transient terminal view state.
#[derive(Debug, Default)]
pub struct TerminalUiState {
    pub selection: Option<TerminalSelection>,
    dragging: bool,
}

/// What the terminal widget observed.
#[derive(Debug, Clone, Copy, Default)]
pub struct TerminalResponse {
    pub focus_requested: bool,
}

/// Draw the terminal panel.
pub fn show(
    ui: &mut Ui,
    app: &mut Application,
    theme: &Theme,
    font_size: f32,
    state: &mut TerminalUiState,
    _focused: bool,
    interactive: bool,
) -> TerminalResponse {
    let mut result = TerminalResponse::default();
    terminal_tabs(ui, app, theme, &mut result);

    let body = ui.available_rect_before_wrap();
    if body.width() <= 2.0 || body.height() <= 2.0 {
        return result;
    }
    // Allocate the body so the panel reports its full height back to egui.
    // Painting alone would let the panel collapse to its minimum on the next
    // frame even though the resize state says otherwise.
    let body_response = ui.allocate_rect(body, Sense::click_and_drag());
    let body_response = body_response.on_hover_cursor(CursorIcon::Text);

    let font = style::editor_font(font_size.max(6.0));
    let cell_width = ui.fonts(|fonts| fonts.glyph_width(&font, 'M')).max(1.0);
    // The reference sets line-height 1.7 on the 10px terminal face.
    let cell_height = (font_size.max(6.0) * 1.7).max(1.0);
    // Padding: 8px top, 12px sides, 10px bottom.
    let padding_x = 12.0;
    let padding_top = 8.0;
    let padding_bottom = 10.0;
    let columns = (((body.width() - padding_x * 2.0) / cell_width).floor() as usize).max(2);
    let rows =
        (((body.height() - padding_top - padding_bottom) / cell_height).floor() as usize).max(2);

    if interactive && app.active_terminal_id().is_some() {
        let wanted =
            TerminalSize::new(columns, rows).with_pixels(body.width() as u16, body.height() as u16);
        let current = app.terminal_size();
        if current != Some(wanted) {
            app.terminal_resize(wanted);
        }
    }

    ui.painter()
        .rect_filled(body, 0.0, color32(theme.colors.terminal_background));

    let Some(snapshot) = app.terminal_snapshot() else {
        let text = if app.active_terminal_id().is_some() {
            "Waiting for terminal output…"
        } else {
            "No terminal session. Press Ctrl+` to start one."
        };
        ui.painter().text(
            body.center(),
            Align2::CENTER_CENTER,
            text,
            font.clone(),
            color32(theme.colors.muted),
        );
        if body_response.clicked() {
            result.focus_requested = true;
        }
        return result;
    };

    let origin = Pos2::new(body.left() + padding_x, body.top() + padding_top);
    let cell_rect = |row: usize, column: usize| -> Rect {
        Rect::from_min_size(
            Pos2::new(
                origin.x + column as f32 * cell_width,
                origin.y + row as f32 * cell_height,
            ),
            Vec2::new(cell_width, cell_height),
        )
    };

    // Cell backgrounds, batched by colour.
    for row in 0..snapshot.rows.min(rows) {
        let mut run: Option<(usize, Color32)> = None;
        for column in 0..snapshot.columns.min(columns) {
            let Some(cell) = snapshot.cell(row, column) else {
                continue;
            };
            let background = cell_background(cell, theme);
            let default = color32(theme.colors.terminal_background);
            if background == default {
                if let Some((start, color)) = run.take() {
                    let rect = Rect::from_min_max(
                        cell_rect(row, start).min,
                        cell_rect(row, column.saturating_sub(1)).max,
                    );
                    ui.painter().rect_filled(rect, 0.0, color);
                }
                continue;
            }
            match run {
                Some((_, color)) if color == background => {}
                Some((start, color)) => {
                    let rect = Rect::from_min_max(
                        cell_rect(row, start).min,
                        cell_rect(row, column.saturating_sub(1)).max,
                    );
                    ui.painter().rect_filled(rect, 0.0, color);
                    run = Some((column, background));
                }
                None => run = Some((column, background)),
            }
        }
        if let Some((start, color)) = run {
            let rect = Rect::from_min_max(
                cell_rect(row, start).min,
                cell_rect(row, snapshot.columns.min(columns).saturating_sub(1)).max,
            );
            ui.painter().rect_filled(rect, 0.0, color);
        }
    }

    // Selection above cell backgrounds but below text.
    if let Some(selection) = state.selection {
        let ((start_row, start_col), (end_row, end_col)) = selection.normalized();
        let selection_color = color32(theme.colors.terminal_selection);
        for row in start_row..=end_row.min(snapshot.rows.saturating_sub(1)) {
            let first = if row == start_row { start_col } else { 0 };
            let last = if row == end_row {
                end_col.min(snapshot.columns.saturating_sub(1))
            } else {
                snapshot.columns.saturating_sub(1)
            };
            if first > last {
                continue;
            }
            let rect = Rect::from_min_max(cell_rect(row, first).min, cell_rect(row, last).max);
            ui.painter().rect_filled(rect, 0.0, selection_color);
        }
    }

    // Text runs.
    for row in 0..snapshot.rows.min(rows) {
        let mut run = String::new();
        let mut run_start = 0usize;
        let mut run_color = Color32::WHITE;
        let mut run_underline = false;
        let mut run_strike = false;
        let mut active = false;

        let flush = |painter: &egui::Painter,
                     run: &mut String,
                     run_start: usize,
                     run_color: Color32,
                     underline: bool,
                     strike: bool| {
            if run.is_empty() {
                return;
            }
            let x = origin.x + run_start as f32 * cell_width;
            let top = origin.y + row as f32 * cell_height;
            let galley = painter.layout_no_wrap(run.clone(), font.clone(), run_color);
            let y = top + (cell_height - galley.size().y).max(0.0) * 0.5;
            let rect = Rect::from_min_size(Pos2::new(x, y), galley.size());
            painter.galley(rect.min, galley, run_color);
            if underline {
                painter.line_segment(
                    [
                        Pos2::new(x, top + cell_height - 2.0),
                        Pos2::new(x + rect.width(), top + cell_height - 2.0),
                    ],
                    Stroke::new(1.0_f32, run_color),
                );
            }
            if strike {
                painter.line_segment(
                    [
                        Pos2::new(x, top + cell_height * 0.5),
                        Pos2::new(x + rect.width(), top + cell_height * 0.5),
                    ],
                    Stroke::new(1.0_f32, run_color),
                );
            }
            run.clear();
        };

        for column in 0..snapshot.columns.min(columns) {
            let Some(cell) = snapshot.cell(row, column) else {
                continue;
            };
            if cell.wide_spacer {
                continue;
            }
            if cell.wide {
                flush(
                    ui.painter(),
                    &mut run,
                    run_start,
                    run_color,
                    run_underline,
                    run_strike,
                );
                active = false;
                let color = cell_foreground(cell, theme);
                let x = origin.x + column as f32 * cell_width;
                let y = origin.y + row as f32 * cell_height;
                if !cell.style.hidden {
                    ui.painter().text(
                        Pos2::new(x, y + cell_height * 0.5),
                        Align2::LEFT_CENTER,
                        &cell.text,
                        font.clone(),
                        color,
                    );
                }
                continue;
            }

            let color = cell_foreground(cell, theme);
            let underline = cell.style.underline;
            let strike = cell.style.strikethrough;
            if active && (color != run_color || underline != run_underline || strike != run_strike)
            {
                flush(
                    ui.painter(),
                    &mut run,
                    run_start,
                    run_color,
                    run_underline,
                    run_strike,
                );
                active = false;
            }
            if !active {
                run_start = column;
                run_color = color;
                run_underline = underline;
                run_strike = strike;
                active = true;
            }
            if !cell.style.hidden {
                run.push_str(&cell.text);
            } else {
                run.push(' ');
            }
        }
        flush(
            ui.painter(),
            &mut run,
            run_start,
            run_color,
            run_underline,
            run_strike,
        );
    }

    // Cursor.
    if let Some(cursor) = snapshot.cursor {
        if cursor.row < rows && cursor.column < columns {
            let blinking = cursor.blinking && (ui.input(|input| input.time) % 1.0) >= 0.5;
            if !blinking {
                let rect = cell_rect(cursor.row, cursor.column);
                let color = color32(theme.colors.terminal_cursor);
                match cursor.shape {
                    CursorShape::Block => {
                        ui.painter().rect_filled(
                            rect,
                            0.0,
                            color32_alpha(theme.colors.terminal_cursor, 150),
                        );
                    }
                    CursorShape::Underline => {
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                Pos2::new(rect.left(), rect.bottom() - 2.0),
                                rect.right_bottom(),
                            ),
                            0.0,
                            color,
                        );
                    }
                    CursorShape::Beam => {
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                Pos2::new(rect.left(), rect.top()),
                                Pos2::new(rect.left() + 2.0, rect.bottom()),
                            ),
                            0.0,
                            color,
                        );
                    }
                    CursorShape::HollowBlock => {
                        ui.painter().rect_stroke(
                            rect,
                            0.0,
                            Stroke::new(1.0_f32, color),
                            egui::StrokeKind::Inside,
                        );
                    }
                    CursorShape::Hidden => {}
                }
            }
            if cursor.blinking {
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
        }
    }

    // Input.
    if interactive {
        if body_response.clicked() || body_response.drag_started() {
            result.focus_requested = true;
            ui.memory_mut(|memory| memory.stop_text_input());
        }
        if let Some(pointer) = body_response.interact_pointer_pos() {
            if body_response.drag_started() || body_response.clicked() {
                if let Some(cell) = hit_cell(pointer, origin, cell_width, cell_height, &snapshot) {
                    state.selection = Some(TerminalSelection {
                        start: cell,
                        end: cell,
                    });
                    state.dragging = true;
                }
            } else if body_response.dragged() && state.dragging {
                if let Some(cell) = hit_cell(pointer, origin, cell_width, cell_height, &snapshot) {
                    if let Some(selection) = state.selection.as_mut() {
                        selection.end = cell;
                    }
                }
            }
        }
        if body_response.drag_stopped() {
            state.dragging = false;
        }

        if body_response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta);
            if scroll.y.abs() > 0.01 {
                let lines = (scroll.y.abs() / cell_height).ceil().max(1.0) as usize;
                app.terminal_scroll(if scroll.y > 0.0 {
                    ScrollDirection::Up(lines)
                } else {
                    ScrollDirection::Down(lines)
                });
                state.selection = None;
            }
        }
    }

    result
}

fn terminal_tabs(ui: &mut Ui, app: &mut Application, theme: &Theme, result: &mut TerminalResponse) {
    let tabs = app.terminal_tabs();
    let active = app.active_terminal_id();
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(width, design::TERMINAL_HEAD_HEIGHT),
        Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, color32(theme.colors.panel));
    design::panel_line(
        &painter,
        rect,
        design::Edge::Bottom,
        color32(theme.colors.border),
    );

    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let accent = color32(theme.colors.accent);
    let font = design::mono(9.0);
    let mut x = rect.left() + 12.0;
    let mut select = None;
    let mut close = None;
    let mut new_tab = false;
    let mut next = false;
    let mut previous = false;

    for (id, title) in &tabs {
        let selected = Some(*id) == active;
        let label = crate::util::truncate_middle(title, 18);
        let text_w = design::text_width(&painter, &font, &label);
        let tab_width = text_w + if selected { 28.0 } else { 16.0 };
        let tab_rect = Rect::from_min_size(
            Pos2::new(x - 4.0, rect.top()),
            Vec2::new(tab_width, rect.height()),
        );
        let response = ui.interact(
            tab_rect,
            ui.id().with(("terminal-tab", *id)),
            Sense::click(),
        );
        painter.text(
            Pos2::new(x, rect.center().y),
            Align2::LEFT_CENTER,
            &label,
            font.clone(),
            if selected { foreground } else { muted },
        );
        if selected {
            painter.hline(
                x..=(x + text_w),
                rect.bottom() - 0.5,
                Stroke::new(1.0_f32, accent),
            );
            let close_rect = Rect::from_center_size(
                Pos2::new(x + text_w + 8.0, rect.center().y),
                Vec2::new(12.0, 18.0),
            );
            let close_response = ui.interact(
                close_rect,
                ui.id().with(("terminal-close", *id)),
                Sense::click(),
            );
            painter.text(
                close_rect.center(),
                Align2::CENTER_CENTER,
                "\u{00D7}",
                design::mono(9.5),
                if close_response.hovered() {
                    foreground
                } else {
                    muted
                },
            );
            if close_response.clicked() {
                close = Some(*id);
            }
        }
        if response.clicked() {
            select = Some(*id);
        }
        response.context_menu(|ui| {
            if ui.button("Close Terminal").clicked() {
                close = Some(*id);
                ui.close();
            }
            if ui.button("New Terminal").clicked() {
                new_tab = true;
                ui.close();
            }
            if tabs.len() > 1 {
                if ui.button("Next Terminal").clicked() {
                    next = true;
                    ui.close();
                }
                if ui.button("Previous Terminal").clicked() {
                    previous = true;
                    ui.close();
                }
            }
        });
        x += tab_width + 12.0;
    }

    let add_rect = Rect::from_min_size(
        Pos2::new(x - 8.0, rect.top()),
        Vec2::new(22.0, rect.height()),
    );
    let add_response = ui.interact(add_rect, ui.id().with("terminal-add"), Sense::click());
    painter.text(
        add_rect.center(),
        Align2::CENTER_CENTER,
        "+",
        design::mono(12.0),
        if add_response.hovered() {
            foreground
        } else {
            muted
        },
    );
    if add_response.clicked() {
        new_tab = true;
    }
    add_response.on_hover_text("New terminal");

    if let Some(snapshot) = app.terminal_snapshot() {
        if snapshot.display_offset > 0 {
            painter.text(
                Pos2::new(rect.right() - 12.0, rect.center().y),
                Align2::RIGHT_CENTER,
                format!("scrollback +{}", snapshot.display_offset),
                design::mono(8.5),
                muted,
            );
        }
    }

    if let Some(id) = select {
        app.set_active_terminal(id);
        result.focus_requested = true;
    }
    if let Some(id) = close {
        app.set_active_terminal(id);
        app.kill_terminal();
    }
    if new_tab {
        app.new_terminal();
        result.focus_requested = true;
    }
    if previous {
        app.previous_terminal();
    }
    if next {
        app.next_terminal();
    }
}

fn hit_cell(
    pointer: Pos2,
    origin: Pos2,
    cell_width: f32,
    cell_height: f32,
    snapshot: &TerminalSnapshot,
) -> Option<(usize, usize)> {
    if pointer.x < origin.x || pointer.y < origin.y {
        return None;
    }
    let column = ((pointer.x - origin.x) / cell_width).floor() as usize;
    let row = ((pointer.y - origin.y) / cell_height).floor() as usize;
    if column >= snapshot.columns || row >= snapshot.rows {
        return None;
    }
    Some((row, column))
}

/// Extract the selected text from a snapshot.
pub fn selection_text(snapshot: &TerminalSnapshot, selection: TerminalSelection) -> Option<String> {
    let ((start_row, start_col), (end_row, end_col)) = selection.normalized();
    let mut lines = Vec::new();
    for row in start_row..=end_row.min(snapshot.rows.saturating_sub(1)) {
        let first = if row == start_row { start_col } else { 0 };
        let last = if row == end_row {
            end_col.min(snapshot.columns.saturating_sub(1))
        } else {
            snapshot.columns.saturating_sub(1)
        };
        let mut line = String::new();
        for column in first..=last {
            if let Some(cell) = snapshot.cell(row, column) {
                if !cell.wide_spacer {
                    line.push_str(&cell.text);
                }
            }
        }
        lines.push(line.trim_end().to_string());
    }
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

fn cell_foreground(cell: &TerminalCell, theme: &Theme) -> Color32 {
    let mut color = if cell.style.inverse {
        resolve_color(cell.bg, theme, true)
    } else {
        resolve_color(cell.fg, theme, false)
    };
    if cell.style.dim {
        color = shade(color, 0.65);
    }
    if cell.style.hidden {
        color = cell_background(cell, theme);
    }
    color
}

fn cell_background(cell: &TerminalCell, theme: &Theme) -> Color32 {
    let mut color = if cell.style.inverse {
        resolve_color(cell.fg, theme, false)
    } else {
        resolve_color(cell.bg, theme, true)
    };
    if cell.style.dim {
        color = shade(color, 0.8);
    }
    color
}

fn resolve_color(color: TerminalColor, theme: &Theme, background: bool) -> Color32 {
    match color {
        TerminalColor::Named(named) => resolve_named(named, theme, background),
        TerminalColor::Indexed(index) => indexed(index, theme),
        TerminalColor::Rgb { r, g, b } => Color32::from_rgb(r, g, b),
    }
}

fn resolve_named(named: NamedColor, theme: &Theme, background: bool) -> Color32 {
    let ansi = &theme.colors.terminal_ansi;
    match named {
        NamedColor::Black
        | NamedColor::Red
        | NamedColor::Green
        | NamedColor::Yellow
        | NamedColor::Blue
        | NamedColor::Magenta
        | NamedColor::Cyan
        | NamedColor::White
        | NamedColor::BrightBlack
        | NamedColor::BrightRed
        | NamedColor::BrightGreen
        | NamedColor::BrightYellow
        | NamedColor::BrightBlue
        | NamedColor::BrightMagenta
        | NamedColor::BrightCyan
        | NamedColor::BrightWhite => {
            let index = named as usize;
            color32(ansi[index.min(15)])
        }
        NamedColor::DimBlack => shade(color32(ansi[0]), 0.6),
        NamedColor::DimRed => shade(color32(ansi[1]), 0.6),
        NamedColor::DimGreen => shade(color32(ansi[2]), 0.6),
        NamedColor::DimYellow => shade(color32(ansi[3]), 0.6),
        NamedColor::DimBlue => shade(color32(ansi[4]), 0.6),
        NamedColor::DimMagenta => shade(color32(ansi[5]), 0.6),
        NamedColor::DimCyan => shade(color32(ansi[6]), 0.6),
        NamedColor::DimWhite => shade(color32(ansi[7]), 0.6),
        NamedColor::Foreground => color32(theme.colors.terminal_foreground),
        NamedColor::BrightForeground => {
            let color = color32(theme.colors.terminal_foreground);
            if background {
                color
            } else {
                shade(color, 1.15)
            }
        }
        NamedColor::DimForeground => shade(color32(theme.colors.terminal_foreground), 0.65),
        NamedColor::Background => color32(theme.colors.terminal_background),
        NamedColor::Cursor => color32(theme.colors.terminal_cursor),
    }
}

fn indexed(index: u8, theme: &Theme) -> Color32 {
    match index {
        0..=15 => color32(theme.colors.terminal_ansi[index as usize]),
        16..=231 => {
            let index = index - 16;
            let r = index / 36;
            let g = (index % 36) / 6;
            let b = index % 6;
            let levels = [0u8, 95, 135, 175, 215, 255];
            Color32::from_rgb(levels[r as usize], levels[g as usize], levels[b as usize])
        }
        _ => {
            let level = 8 + (index - 232) * 10;
            Color32::from_rgb(level, level, level)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_backwards_selections() {
        let selection = TerminalSelection {
            start: (2, 4),
            end: (0, 1),
        };
        assert_eq!(selection.normalized(), ((0, 1), (2, 4)));
    }
}
