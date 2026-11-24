//! Terminal rendering and input.
//!
//! The terminal crate exposes a render-ready snapshot, so this module never
//! locks the emulator. Adjacent cells with the same style are batched into
//! text runs and the PTY is resized only when the cell grid actually changes.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use egui::{
    Align2, Color32, CursorIcon, EventFilter, Id, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2,
};
use tavryne_app::{AppRequest, Application, NotificationLevel, PanelTab};
use tavryne_terminal::{
    CursorShape, Failure, LinkTarget, NamedColor, ScrollDirection, TerminalCell, TerminalColor,
    TerminalSize, TerminalSnapshot, failure, file_url_path, fit_path_left, links, short_cwd,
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

/// Stable egui id for the terminal keyboard anchor.
///
/// The shell routes keys by application focus, while egui uses this id to keep
/// Tab, the arrow keys and Escape from moving focus out of the terminal.
pub fn focus_id() -> Id {
    Id::new("tavryne-terminal-body")
}

/// Transient terminal view state.
#[derive(Debug, Default)]
pub struct TerminalUiState {
    selections: HashMap<u64, TerminalSelection>,
    dragging: Option<u64>,
    last_wakeup: Option<Instant>,
    bell_at: Option<Instant>,
    dismissed_failure: Option<(u64, String, u64)>,
}

impl TerminalUiState {
    pub fn selection(&self, session: u64) -> Option<TerminalSelection> {
        self.selections.get(&session).copied()
    }

    pub fn set_selection(&mut self, session: u64, selection: Option<TerminalSelection>) {
        match selection {
            Some(selection) => {
                self.selections.insert(session, selection);
            }
            None => {
                self.selections.remove(&session);
            }
        }
    }

    /// Record terminal output so the shell can repaint at full rate briefly.
    pub fn note_wakeup(&mut self) {
        self.last_wakeup = Some(Instant::now());
    }

    /// Whether output arrived recently enough to justify fast repaints.
    pub fn recently_active(&self) -> bool {
        self.last_wakeup
            .is_some_and(|at| at.elapsed() < Duration::from_millis(250))
    }

    /// Flash the terminal for a visual bell.
    pub fn ring_bell(&mut self) {
        self.bell_at = Some(Instant::now());
    }

    pub fn bell_flash(&self) -> bool {
        self.bell_at
            .is_some_and(|at| at.elapsed() < Duration::from_millis(160))
    }

    fn retain_sessions(&mut self, ids: &[u64]) {
        self.selections.retain(|session, _| ids.contains(session));
        if self
            .dismissed_failure
            .as_ref()
            .is_some_and(|(session, _, _)| !ids.contains(session))
        {
            self.dismissed_failure = None;
        }
    }

    fn failure_dismissed(&self, session: u64, signature: &str, hash: u64) -> bool {
        self.dismissed_failure.as_ref().is_some_and(
            |(dismissed_session, dismissed, dismissed_hash)| {
                *dismissed_session == session && dismissed == signature && *dismissed_hash == hash
            },
        )
    }

    fn dismiss_failure(&mut self, session: u64, signature: String, hash: u64) {
        self.dismissed_failure = Some((session, signature, hash));
    }
}

/// What the terminal widget observed.
#[derive(Debug, Clone, Copy, Default)]
pub struct TerminalResponse {
    pub focus_requested: bool,
}

/// Draw the terminal panel.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    app: &mut Application,
    theme: &Theme,
    font_size: f32,
    cursor_blink: bool,
    state: &mut TerminalUiState,
    focused: bool,
    interactive: bool,
) -> TerminalResponse {
    let mut result = TerminalResponse::default();
    panel_tabs(ui, app, theme, &mut result);
    if app.panel_tab() == PanelTab::Output {
        output_view(ui, app, theme);
        return result;
    }
    let active_id = app.active_terminal_id();
    state.retain_sessions(
        &app.terminal_tabs()
            .iter()
            .map(|(id, _)| *id)
            .collect::<Vec<_>>(),
    );

    let body = ui.available_rect_before_wrap();
    if body.width() <= 2.0 || body.height() <= 2.0 {
        return result;
    }
    // Allocate the body so the panel reports its full height back to egui.
    // Painting alone would let the panel collapse to its minimum on the next
    // frame even though the resize state says otherwise.
    ui.allocate_rect(body, Sense::hover());
    let body_response = ui
        .interact(body, focus_id(), Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::Text);

    if interactive {
        let current = ui.memory(|memory| memory.focused());
        if focused {
            // Keep keyboard ownership unless a real text field (find, search,
            // settings, prompt) or another widget has deliberately taken it.
            if current.is_none() || current == Some(focus_id()) {
                ui.memory_mut(|memory| {
                    memory.request_focus(focus_id());
                    memory.set_focus_lock_filter(
                        focus_id(),
                        EventFilter {
                            tab: true,
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            escape: true,
                        },
                    );
                });
            }
        } else if current == Some(focus_id()) {
            ui.memory_mut(|memory| memory.surrender_focus(focus_id()));
        }
    }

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
    let command_modifier = ui.input(|input| input.modifiers.command || input.modifiers.ctrl);
    let hovered_link = if interactive && command_modifier {
        ui.input(|input| input.pointer.hover_pos())
            .and_then(|pointer| hit_cell(pointer, origin, cell_width, cell_height, &snapshot))
            .and_then(|(row, column)| link_at(&snapshot, row, column))
    } else {
        None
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
    if let Some(selection) = active_id.and_then(|id| state.selection(id)) {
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
    let regular_font = font.clone();
    let bold_font = style::editor_font_bold(font_size.max(6.0));
    for row in 0..snapshot.rows.min(rows) {
        let mut run = String::new();
        let mut run_start = 0usize;
        let mut run_color = Color32::WHITE;
        let mut run_underline = false;
        let mut run_strike = false;
        let mut run_bold = false;
        let mut run_italic = false;
        let mut active = false;

        let flush = |painter: &egui::Painter,
                     run: &mut String,
                     run_start: usize,
                     run_color: Color32,
                     underline: bool,
                     strike: bool,
                     bold: bool,
                     italic: bool| {
            if run.is_empty() {
                return;
            }
            let x = origin.x + run_start as f32 * cell_width;
            let top = origin.y + row as f32 * cell_height;
            let run_font = if bold {
                bold_font.clone()
            } else {
                regular_font.clone()
            };
            let galley = if italic {
                painter.layout_job(egui::text::LayoutJob::single_section(
                    run.clone(),
                    egui::TextFormat {
                        font_id: run_font,
                        color: run_color,
                        italics: true,
                        ..Default::default()
                    },
                ))
            } else {
                painter.layout_no_wrap(run.clone(), run_font, run_color)
            };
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
                    run_bold,
                    run_italic,
                );
                active = false;
                let color = cell_foreground(cell, theme);
                let x = origin.x + column as f32 * cell_width;
                let y = origin.y + row as f32 * cell_height;
                if !cell.style.hidden {
                    let cell_font = if cell.style.bold {
                        bold_font.clone()
                    } else {
                        regular_font.clone()
                    };
                    if cell.style.italic {
                        let galley =
                            ui.painter()
                                .layout_job(egui::text::LayoutJob::single_section(
                                    cell.text.clone(),
                                    egui::TextFormat {
                                        font_id: cell_font,
                                        color,
                                        italics: true,
                                        ..Default::default()
                                    },
                                ));
                        let top = y + (cell_height - galley.size().y).max(0.0) * 0.5;
                        ui.painter().galley(Pos2::new(x, top), galley, color);
                    } else {
                        ui.painter().text(
                            Pos2::new(x, y + cell_height * 0.5),
                            Align2::LEFT_CENTER,
                            &cell.text,
                            cell_font,
                            color,
                        );
                    }
                }
                continue;
            }

            let color = cell_foreground(cell, theme);
            let underline = cell.style.underline;
            let strike = cell.style.strikethrough;
            let bold = cell.style.bold;
            let italic = cell.style.italic;
            if active
                && (color != run_color
                    || underline != run_underline
                    || strike != run_strike
                    || bold != run_bold
                    || italic != run_italic)
            {
                flush(
                    ui.painter(),
                    &mut run,
                    run_start,
                    run_color,
                    run_underline,
                    run_strike,
                    run_bold,
                    run_italic,
                );
                active = false;
            }
            if !active {
                run_start = column;
                run_color = color;
                run_underline = underline;
                run_strike = strike;
                run_bold = bold;
                run_italic = italic;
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
            run_bold,
            run_italic,
        );
    }

    // Hovered link: underline it and show the hand cursor. Ctrl/Cmd is
    // required so plain clicks keep selecting text.
    if let Some(link) = &hovered_link {
        let rect = Rect::from_min_max(
            cell_rect(link.row, link.start).min,
            cell_rect(link.row, link.end).max,
        );
        ui.painter().line_segment(
            [
                Pos2::new(rect.left(), rect.bottom() - 2.0),
                Pos2::new(rect.right(), rect.bottom() - 2.0),
            ],
            Stroke::new(1.0_f32, color32(theme.colors.accent)),
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    // Cursor.
    if let Some(cursor) = snapshot.cursor {
        if cursor.row < rows && cursor.column < columns {
            let blinking = cursor_blink && cursor.blinking;
            let blink_off = blinking && (ui.input(|input| input.time) % 1.0) >= 0.5;
            if !blink_off {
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
            if blinking {
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
        }
    }

    if state.bell_flash() {
        ui.painter().rect_stroke(
            body,
            0.0,
            Stroke::new(1.5_f32, color32(theme.colors.accent)),
            egui::StrokeKind::Inside,
        );
        ui.ctx().request_repaint_after(Duration::from_millis(160));
    }

    // A failed command gets a short explanation, the location to open and,
    // when known, the command that fixes it. The card is dismissible and the
    // dismissal follows the failure signature rather than this frame.
    let mut banner_rect = None;
    if interactive {
        if let Some(session) = active_id {
            if let Some(failure) = screen_failure(&snapshot) {
                let signature = failure_signature(&failure);
                let hash = failure_hash(&snapshot);
                if !state.failure_dismissed(session, &signature, hash) {
                    banner_rect = failure_banner(
                        ui, app, theme, body, &failure, &signature, hash, session, state,
                    );
                }
            }
        }
    }

    // Input.
    if interactive {
        let pointer_in_banner = banner_rect.is_some_and(|rect| {
            ui.input(|input| input.pointer.hover_pos())
                .is_some_and(|pointer| rect.contains(pointer))
        });
        let mut link_clicked = false;
        if body_response.clicked() && command_modifier && !pointer_in_banner {
            if let Some(link) = &hovered_link {
                link_clicked = true;
                match &link.target {
                    LinkTarget::Url(url) => {
                        app.push_request(AppRequest::OpenUrl(url.clone()));
                        result.focus_requested = true;
                    }
                    LinkTarget::File { path, line, column } => {
                        app.open_location(path, line.unwrap_or(1), *column);
                    }
                }
            }
        }
        if !link_clicked && !pointer_in_banner {
            if body_response.clicked() || body_response.drag_started() {
                result.focus_requested = true;
                ui.memory_mut(|memory| memory.stop_text_input());
                body_response.request_focus();
            }
            if let (Some(pointer), Some(session)) =
                (body_response.interact_pointer_pos(), active_id)
            {
                if body_response.drag_started() || body_response.clicked() {
                    if let Some(cell) =
                        hit_cell(pointer, origin, cell_width, cell_height, &snapshot)
                    {
                        state.set_selection(
                            session,
                            Some(TerminalSelection {
                                start: cell,
                                end: cell,
                            }),
                        );
                        state.dragging = Some(session);
                    }
                } else if body_response.dragged() && state.dragging == Some(session) {
                    if let Some(cell) =
                        hit_cell(pointer, origin, cell_width, cell_height, &snapshot)
                    {
                        if let Some(mut selection) = state.selection(session) {
                            selection.end = cell;
                            state.set_selection(session, Some(selection));
                        }
                    }
                }
            }
        }
        if body_response.drag_stopped() {
            state.dragging = None;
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
                if let Some(session) = active_id {
                    state.set_selection(session, None);
                }
            }
        }
    }

    result
}

fn panel_tabs(ui: &mut Ui, app: &mut Application, theme: &Theme, result: &mut TerminalResponse) {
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
    let border = color32(theme.colors.border);
    let accent = color32(theme.colors.accent);
    let tab = app.panel_tab();
    let font = design::ui(14.0);
    let mut select = None;
    let mut x = rect.left() + 12.0;
    for (label, value) in [
        (tavryne_i18n::tr("Terminal"), PanelTab::Terminal),
        (tavryne_i18n::tr("Output"), PanelTab::Output),
    ] {
        let active = tab == value;
        let text_w = design::text_width(&painter, &font, label);
        let tab_width = text_w + 8.0;
        let tab_rect = Rect::from_min_size(
            Pos2::new(x, rect.top()),
            Vec2::new(tab_width, rect.height()),
        );
        let response = ui.interact(tab_rect, ui.id().with(("panel-tab", label)), Sense::click());
        painter.text(
            Pos2::new(x + 4.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font.clone(),
            if active { foreground } else { muted },
        );
        if active {
            painter.hline(
                (x + 4.0)..=(x + 4.0 + text_w),
                rect.bottom() - 0.5,
                Stroke::new(1.0_f32, accent),
            );
        }
        if response.clicked() {
            select = Some(value);
        }
        x += tab_width + 16.0;
    }

    painter.vline(
        x + 4.0,
        (rect.top() + 6.0)..=(rect.bottom() - 6.0),
        Stroke::new(1.0_f32, border),
    );
    if tab == PanelTab::Output {
        let clear_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 28.0, rect.center().y),
            Vec2::new(48.0, rect.height()),
        );
        let response = ui.interact(clear_rect, ui.id().with("output-clear"), Sense::click());
        painter.text(
            clear_rect.center(),
            Align2::CENTER_CENTER,
            "Clear",
            design::ui(12.0),
            if response.hovered() {
                foreground
            } else {
                muted
            },
        );
        if response.clicked() {
            app.clear_output();
        }
        response.on_hover_text("Clear the output log");
    } else {
        terminal_strip(ui, app, theme, rect, x + 12.0, result);
    }
    if let Some(value) = select {
        app.set_panel_tab(value);
    }
}

fn terminal_strip(
    ui: &mut Ui,
    app: &mut Application,
    theme: &Theme,
    rect: Rect,
    strip_left: f32,
    result: &mut TerminalResponse,
) {
    let tabs = app.terminal_tabs();
    let active = app.active_terminal_id();
    let painter = ui.painter_at(rect);

    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let accent = color32(theme.colors.accent);
    let success = color32(theme.colors.success);
    let font = design::ui(12.0);
    let close_font = design::ui(12.0);
    let mut select = None;
    let mut close = None;
    let mut new_tab = false;
    let mut next = false;
    let mut previous = false;
    let mut copy_snippet = None;
    let shell_snippet = app.terminal_shell_integration();

    struct TabMetric {
        id: u64,
        label: String,
        width: f32,
        offset: f32,
    }

    let left_padding = (strip_left - rect.left()).max(4.0);
    let add_controls = 34.0;
    let overflow_controls = 22.0;
    let mut metrics = Vec::with_capacity(tabs.len());
    let mut total = 0.0;
    for (id, title) in &tabs {
        let selected = Some(*id) == active;
        let label = crate::util::truncate_middle(title, 18);
        let text_w = design::text_width(&painter, &font, &label);
        let tab_width = text_w + if selected { 28.0 } else { 16.0 };
        metrics.push(TabMetric {
            id: *id,
            label,
            width: tab_width,
            offset: total,
        });
        total += tab_width + 12.0;
    }

    let available_without_overflow = (rect.width() - left_padding - add_controls).max(1.0);
    let overflow = total > available_without_overflow;
    let controls = add_controls + if overflow { overflow_controls } else { 0.0 };
    let tab_area_right = (rect.right() - controls).max(rect.left() + left_padding);
    let tab_area_width = (tab_area_right - (rect.left() + left_padding)).max(1.0);

    // The Python badge only appears after Python-shaped output and only when
    // the tabs leave room for it. The probe itself is cached in Application.
    let python = if overflow {
        None
    } else {
        app.terminal_python()
    };
    let badge_font = design::ui(11.0);
    let badge_label = python.as_deref().map(|label| fit_path_left(label, 30));
    let badge_width = badge_label.as_ref().map_or(0.0, |label| {
        design::text_width(&painter, &badge_font, label) + 12.0
    });
    let show_badge = badge_label.is_some() && total + badge_width + 8.0 <= tab_area_width;
    let badge_reserve = if show_badge { badge_width + 8.0 } else { 0.0 };
    let tab_clip = Rect::from_min_max(
        Pos2::new(rect.left() + left_padding, rect.top()),
        Pos2::new(tab_area_right, rect.bottom()),
    );

    // Keep the active tab inside the visible window by scrolling the strip
    // just enough to show it.
    let max_offset = (total - tab_area_width).max(0.0);
    let mut offset = 0.0;
    if overflow {
        if let Some(metric) = metrics.iter().find(|metric| Some(metric.id) == active) {
            if metric.offset < offset {
                offset = metric.offset;
            }
            if metric.offset + metric.width > offset + tab_area_width {
                offset = metric.offset + metric.width - tab_area_width;
            }
            offset = offset.clamp(0.0, max_offset);
        }
    }
    let start_x = rect.left() + left_padding - offset;
    let tabs_painter = painter.with_clip_rect(tab_clip);

    for metric in &metrics {
        let x = start_x + metric.offset;
        let selected = Some(metric.id) == active;
        let tab_rect = Rect::from_min_size(
            Pos2::new(x - 4.0, rect.top()),
            Vec2::new(metric.width, rect.height()),
        );
        let hit_rect = tab_rect.intersect(tab_clip);
        if hit_rect.width() <= 0.0 {
            continue;
        }
        let response = ui.interact(
            hit_rect,
            ui.id().with(("terminal-tab", metric.id)),
            Sense::click(),
        );
        tabs_painter.text(
            Pos2::new(x, rect.center().y),
            Align2::LEFT_CENTER,
            &metric.label,
            font.clone(),
            if selected { foreground } else { muted },
        );
        if selected {
            let text_w = design::text_width(&tabs_painter, &font, &metric.label);
            tabs_painter.hline(
                x..=(x + text_w),
                rect.bottom() - 0.5,
                Stroke::new(1.0_f32, accent),
            );
            let close_rect = Rect::from_center_size(
                Pos2::new(x + text_w + 8.0, rect.center().y),
                Vec2::new(12.0, 18.0),
            );
            if close_rect.intersects(tab_clip) {
                let close_response = ui.interact(
                    close_rect.intersect(tab_clip),
                    ui.id().with(("terminal-close", metric.id)),
                    Sense::click(),
                );
                tabs_painter.text(
                    close_rect.center(),
                    Align2::CENTER_CENTER,
                    "\u{00D7}",
                    close_font.clone(),
                    if close_response.hovered() {
                        foreground
                    } else {
                        muted
                    },
                );
                if close_response.clicked() {
                    close = Some(metric.id);
                }
            }
        }
        if response.clicked() {
            select = Some(metric.id);
        }
        response.context_menu(|ui| {
            if ui.button("Close Terminal").clicked() {
                close = Some(metric.id);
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
            if let Some(snippet) = shell_snippet {
                ui.separator();
                let response = ui.button("Copy OSC 7 snippet");
                if response.clicked() {
                    copy_snippet = Some(snippet);
                    ui.close();
                }
                response.on_hover_text(
                    "Add this to your shell startup file so new terminals track cd.",
                );
            }
        });
    }

    let add_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 16.0, rect.center().y),
        Vec2::new(22.0, rect.height()),
    );
    let add_response = ui.interact(add_rect, ui.id().with("terminal-add"), Sense::click());
    painter.text(
        add_rect.center(),
        Align2::CENTER_CENTER,
        "+",
        design::ui(13.0),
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

    let mut overflow_response = None;
    if overflow {
        let overflow_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 40.0, rect.center().y),
            Vec2::new(18.0, rect.height()),
        );
        let response = ui.interact(
            overflow_rect,
            ui.id().with("terminal-overflow"),
            Sense::click(),
        );
        painter.text(
            overflow_rect.center(),
            Align2::CENTER_CENTER,
            "\u{00BB}",
            design::ui(13.0),
            if response.hovered() {
                foreground
            } else {
                muted
            },
        );
        overflow_response = Some(response);
    }

    if let Some(snapshot) = app.terminal_snapshot() {
        if !overflow {
            let mut label = None;
            let mut tooltip = None;
            let mut label_width = 0.0;
            if snapshot.display_offset > 0 {
                label = Some(format!("scrollback +{}", snapshot.display_offset));
            } else if let Some(cwd) = snapshot.cwd.as_deref() {
                let root = app
                    .workspace()
                    .map(|workspace| workspace.root().to_path_buf());
                let short = short_cwd(cwd, root.as_deref());
                let available = (tab_area_width - total - badge_reserve - 12.0).max(0.0);
                let max_chars = (available / 6.0).floor() as usize;
                if max_chars >= 8 {
                    label = Some(fit_path_left(&short, max_chars));
                    tooltip = Some(cwd.display().to_string());
                }
            }
            if let Some(label) = label {
                let scroll_font = design::ui(11.0);
                let width = design::text_width(&painter, &scroll_font, &label);
                if total + width + 8.0 + badge_reserve <= tab_area_width {
                    label_width = width;
                    let label_rect = Rect::from_min_max(
                        Pos2::new(tab_area_right - 4.0 - width, rect.top()),
                        Pos2::new(tab_area_right - 4.0, rect.bottom()),
                    );
                    painter.text(
                        Pos2::new(tab_area_right - 4.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        label,
                        scroll_font,
                        muted,
                    );
                    let response =
                        ui.interact(label_rect, ui.id().with("terminal-cwd"), Sense::hover());
                    if let Some(tooltip) = tooltip {
                        response.on_hover_text(tooltip);
                    }
                }
            }
            if show_badge && snapshot.display_offset == 0 {
                if let Some(label) = &badge_label {
                    let text_width = design::text_width(&painter, &badge_font, label);
                    let right = tab_area_right
                        - 4.0
                        - if label_width > 0.0 {
                            label_width + 10.0
                        } else {
                            0.0
                        };
                    let left = right - text_width - 10.0;
                    if left >= rect.left() + left_padding + total + 4.0 {
                        painter.circle_filled(Pos2::new(left + 3.0, rect.center().y), 2.5, success);
                        painter.text(
                            Pos2::new(left + 9.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            badge_font.clone(),
                            muted,
                        );
                        let badge_rect = Rect::from_min_max(
                            Pos2::new(left, rect.top()),
                            Pos2::new(right, rect.bottom()),
                        );
                        let response = ui.interact(
                            badge_rect,
                            ui.id().with("terminal-python"),
                            Sense::hover(),
                        );
                        if let Some(python) = python.as_deref() {
                            response.on_hover_text(format!("Python for this project: {python}"));
                        }
                    }
                }
            }
        }
    }

    if let Some(response) = overflow_response {
        egui::Popup::menu(&response).show(|ui| {
            for (id, title) in &tabs {
                let selected = Some(*id) == active;
                if ui.selectable_label(selected, title).clicked() {
                    select = Some(*id);
                    ui.close();
                }
            }
        });
    }

    if let Some(snippet) = copy_snippet {
        app.push_request(AppRequest::CopyToClipboard(snippet.to_string()));
        app.notify_success("Shell integration snippet copied");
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

fn output_view(ui: &mut Ui, app: &mut Application, theme: &Theme) {
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let lines = app.output_lines();
    if lines.is_empty() {
        ui.add_space(14.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("Nothing logged yet.")
                    .size(10.5)
                    .color(foreground),
            );
            ui.label(
                RichText::new(
                    "Command results and notifications appear here. Running a file opens its terminal.",
                )
                .size(9.5)
                .color(muted),
            );
        });
        return;
    }

    let mut copy = None;
    egui::ScrollArea::vertical()
        .id_salt("panel-output")
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(4.0);
            for line in lines {
                let (glyph, tint) = match line.level {
                    NotificationLevel::Info => ("\u{203a}", muted),
                    NotificationLevel::Success => ("\u{2714}", color32(theme.colors.success)),
                    NotificationLevel::Warning => ("\u{25b2}", color32(theme.colors.warning)),
                    NotificationLevel::Error => ("\u{2716}", color32(theme.colors.error)),
                };
                ui.horizontal_top(|ui| {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(line.clock())
                            .monospace()
                            .size(8.5)
                            .color(muted),
                    );
                    ui.add_space(2.0);
                    ui.label(RichText::new(glyph).monospace().size(9.0).color(tint));
                    let text = ui.add(
                        egui::Label::new(
                            RichText::new(&line.message)
                                .monospace()
                                .size(10.0)
                                .color(foreground),
                        )
                        .selectable(true)
                        .wrap(),
                    );
                    text.context_menu(|ui| {
                        if ui.button("Copy Line").clicked() {
                            copy = Some(line.message.clone());
                            ui.close();
                        }
                    });
                });
            }
            ui.add_space(6.0);
        });
    if let Some(text) = copy {
        app.push_request(tavryne_app::AppRequest::CopyToClipboard(text));
    }
}

/// A link under the pointer: its grid range and what it opens.
#[derive(Debug, Clone)]
struct HoverLink {
    row: usize,
    start: usize,
    end: usize,
    target: LinkTarget,
}

/// Find the link covering a grid cell.
///
/// OSC 8 hyperlinks are attached to cells, so they work in full-screen
/// programs too. Plain text links are only scanned on the normal screen; an
/// editor or pager drawing its own UI should not sprout file links.
fn link_at(snapshot: &TerminalSnapshot, row: usize, column: usize) -> Option<HoverLink> {
    if let Some(uri) = snapshot
        .cell(row, column)
        .and_then(|cell| cell.hyperlink.clone())
    {
        let mut start = column;
        while start > 0
            && snapshot
                .cell(row, start - 1)
                .and_then(|cell| cell.hyperlink.as_deref())
                == Some(uri.as_str())
        {
            start -= 1;
        }
        let mut end = column;
        while end + 1 < snapshot.columns
            && snapshot
                .cell(row, end + 1)
                .and_then(|cell| cell.hyperlink.as_deref())
                == Some(uri.as_str())
        {
            end += 1;
        }
        return Some(HoverLink {
            row,
            start,
            end,
            target: link_target_for_uri(&uri),
        });
    }
    if snapshot.alternate_screen {
        return None;
    }
    row_links(snapshot, row)
        .into_iter()
        .find(|link| column >= link.start && column <= link.end)
}

fn link_target_for_uri(uri: &str) -> LinkTarget {
    let lower = uri.to_ascii_lowercase();
    if lower.starts_with("file://") {
        if let Some(path) = file_url_path(uri) {
            return LinkTarget::File {
                path,
                line: None,
                column: None,
            };
        }
    }
    LinkTarget::Url(uri.to_string())
}

/// Scan one row for plain-text URLs and file positions.
fn row_links(snapshot: &TerminalSnapshot, row: usize) -> Vec<HoverLink> {
    let Some(cells) = snapshot.row(row) else {
        return Vec::new();
    };
    let text: String = cells.iter().map(|cell| cell.text.as_str()).collect();
    let text = text.trim_end();
    if text.is_empty() {
        return Vec::new();
    }
    links(text)
        .into_iter()
        .map(|link| {
            let start = byte_column(cells, link.start);
            let end = byte_column(cells, link.end.saturating_sub(1)).max(start);
            HoverLink {
                row,
                start,
                end,
                target: link.target,
            }
        })
        .collect()
}

/// Map a byte offset in a row to its grid column.
fn byte_column(cells: &[TerminalCell], offset: usize) -> usize {
    let mut bytes = 0;
    for (index, cell) in cells.iter().enumerate() {
        if bytes >= offset {
            return index;
        }
        bytes += cell.text.len();
    }
    cells.len().saturating_sub(1)
}

/// Build the failure card for the visible screen, if the last command failed.
fn screen_failure(snapshot: &TerminalSnapshot) -> Option<Failure> {
    if snapshot.alternate_screen {
        return None;
    }
    let text = snapshot.text();
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.is_empty() {
        return None;
    }
    let tail_start = lines.len().saturating_sub(80);
    let tail = &lines[tail_start..];
    let cwd = snapshot.cwd.as_deref()?;
    let python = if cfg!(windows) { "python" } else { "python3" };
    let failure = failure(tail, None, python, cwd)?;
    let anchor = match failure.title.as_str() {
        "Command not found" => "command not found".to_string(),
        "Command failed" => failure.message.trim().to_string(),
        title => title.to_string(),
    };
    if anchor.is_empty() || !tail.iter().rev().take(2).any(|line| line.contains(&anchor)) {
        return None;
    }
    Some(failure)
}

/// Hash the visible text so a dismissal only applies to the output it saw.
fn failure_hash(snapshot: &TerminalSnapshot) -> u64 {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    snapshot.text().hash(&mut hasher);
    hasher.finish()
}

fn failure_signature(failure: &Failure) -> String {
    let mut signature = format!("{}|{}", failure.title, failure.message);
    if let Some(location) = &failure.location {
        signature.push('|');
        signature.push_str(&location.path.display().to_string());
        signature.push(':');
        signature.push_str(&location.line.to_string());
    }
    signature
}

/// Draw the failure card. Returns its rectangle so terminal clicks under it
/// can be ignored.
#[allow(clippy::too_many_arguments)]
fn failure_banner(
    ui: &mut Ui,
    app: &mut Application,
    theme: &Theme,
    body: Rect,
    failure: &Failure,
    signature: &str,
    hash: u64,
    session: u64,
    state: &mut TerminalUiState,
) -> Option<Rect> {
    let hint = failure.hint.as_deref();
    let fix = failure.fix.as_deref();
    let height = if hint.is_some() { 88.0 } else { 68.0 };
    if body.height() < height + 20.0 || body.width() < 240.0 {
        return None;
    }
    let rect = Rect::from_min_max(
        Pos2::new(body.left() + 12.0, body.bottom() - height - 10.0),
        Pos2::new(body.right() - 12.0, body.bottom() - 10.0),
    );
    let painter = ui.painter().with_clip_rect(rect);
    let panel = color32(theme.colors.panel);
    let danger = color32(theme.colors.error);
    let accent = color32(theme.colors.accent);
    let accent_hover = color32(theme.colors.accent_secondary);
    let foreground = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);
    painter.rect_filled(rect, 6.0, panel);
    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0_f32, danger),
        egui::StrokeKind::Inside,
    );

    let title_font = design::ui(12.0);
    let small_font = design::ui(11.0);
    let close_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 15.0, rect.top() + 15.0),
        Vec2::new(20.0, 20.0),
    );
    let close = ui.interact(
        close_rect,
        ui.id().with(("terminal-failure-close", session)),
        Sense::click(),
    );
    if close.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    painter.text(
        close_rect.center(),
        Align2::CENTER_CENTER,
        "\u{00D7}",
        small_font.clone(),
        if close.hovered() { foreground } else { muted },
    );
    if close.clicked() {
        state.dismiss_failure(session, signature.to_string(), hash);
        return Some(rect);
    }

    let text_right = close_rect.left() - 6.0;
    let title_area = Rect::from_min_max(
        Pos2::new(rect.left() + 12.0, rect.top() + 8.0),
        Pos2::new(text_right, rect.top() + 26.0),
    );
    ui.painter().with_clip_rect(title_area).text(
        title_area.left_top(),
        Align2::LEFT_TOP,
        format!("{}: {}", failure.title, failure.message),
        title_font,
        foreground,
    );
    if let Some(hint) = hint {
        let hint_area = Rect::from_min_max(
            Pos2::new(rect.left() + 12.0, rect.top() + 28.0),
            Pos2::new(text_right, rect.top() + 50.0),
        );
        ui.painter().with_clip_rect(hint_area).text(
            hint_area.left_top(),
            Align2::LEFT_TOP,
            hint,
            small_font.clone(),
            muted,
        );
    }

    let footer_top = rect.bottom() - 28.0;
    let footer_bottom = rect.bottom() - 7.0;
    let fix_rect = fix.map(|_| {
        Rect::from_min_max(
            Pos2::new(rect.right() - 88.0, footer_top),
            Pos2::new(rect.right() - 10.0, footer_bottom),
        )
    });
    if let (Some(command), Some(fix_rect)) = (fix, fix_rect) {
        let response = ui.interact(
            fix_rect,
            ui.id().with(("terminal-failure-fix", session)),
            Sense::click(),
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        painter.rect_filled(
            fix_rect,
            4.0,
            if response.hovered() {
                accent_hover
            } else {
                accent
            },
        );
        painter.text(
            fix_rect.center(),
            Align2::CENTER_CENTER,
            "Run fix",
            small_font.clone(),
            color32(theme.colors.terminal_background),
        );
        if response.clicked() {
            app.run_terminal_command(command);
        }
    }

    if let Some(location) = &failure.location {
        let right = fix_rect.map_or(rect.right() - 10.0, |rect| rect.left() - 8.0);
        let available = (right - (rect.left() + 12.0)).max(0.0);
        let max_chars = (available / 6.0).floor() as usize;
        if max_chars >= 8 {
            let label = format!("{}:{}", location.path.display(), location.line);
            let label = crate::util::truncate_middle(&label, max_chars);
            let width = design::text_width(&painter, &small_font, &label);
            let location_rect = Rect::from_min_max(
                Pos2::new(rect.left() + 12.0, footer_top),
                Pos2::new((rect.left() + 12.0 + width).min(right), footer_bottom),
            );
            let response = ui.interact(
                location_rect,
                ui.id().with(("terminal-failure-location", session)),
                Sense::click(),
            );
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            painter.text(
                Pos2::new(location_rect.left(), location_rect.center().y),
                Align2::LEFT_CENTER,
                label,
                small_font,
                if response.hovered() { accent } else { muted },
            );
            if response.clicked() {
                app.open_location(&location.path, location.line, location.column);
            }
        }
    }
    Some(rect)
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

    #[test]
    fn selections_are_kept_per_session() {
        let mut state = TerminalUiState::default();
        let first = TerminalSelection {
            start: (0, 0),
            end: (1, 2),
        };
        state.set_selection(7, Some(first));
        assert_eq!(state.selection(7), Some(first));
        assert_eq!(state.selection(8), None);

        state.set_selection(7, None);
        assert_eq!(state.selection(7), None);
    }

    #[test]
    fn bell_flash_expires() {
        let mut state = TerminalUiState::default();
        assert!(!state.bell_flash());
        state.ring_bell();
        assert!(state.bell_flash());
    }

    fn write_row(snapshot: &mut TerminalSnapshot, row: usize, text: &str) {
        for (column, ch) in text.chars().enumerate() {
            if let Some(cell) = snapshot.cells.get_mut(row * snapshot.columns + column) {
                cell.text = ch.to_string();
            }
        }
    }

    #[test]
    fn maps_link_offsets_to_grid_columns() {
        let mut snapshot = TerminalSnapshot::blank(40, 1);
        write_row(&mut snapshot, 0, "error: src/main.rs:12:5: bad");
        let found = row_links(&snapshot, 0);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].start, found[0].end), (7, 22));
        assert!(matches!(
            &found[0].target,
            LinkTarget::File {
                line: Some(12),
                column: Some(5),
                ..
            }
        ));
    }

    #[test]
    fn builds_a_failure_card_for_a_python_traceback() {
        let mut snapshot = TerminalSnapshot::blank(80, 8);
        let lines = [
            "Traceback (most recent call last):",
            "  File \"/work/app.py\", line 4, in <module>",
            "    main()",
            "ModuleNotFoundError: No module named 'requests'",
        ];
        for (row, text) in lines.iter().enumerate() {
            write_row(&mut snapshot, row, text);
        }
        snapshot.cwd = Some(std::path::PathBuf::from("/work"));
        let failure = screen_failure(&snapshot).unwrap();
        assert_eq!(failure.title, "ModuleNotFoundError");
        assert_eq!(
            failure
                .location
                .as_ref()
                .map(|location| location.path.clone()),
            Some(std::path::PathBuf::from("/work/app.py"))
        );
        assert!(
            failure
                .fix
                .as_deref()
                .is_some_and(|fix| fix.contains("pip install requests"))
        );
    }
}
