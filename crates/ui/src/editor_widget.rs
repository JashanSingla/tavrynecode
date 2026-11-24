//! The custom egui editor widget.
//!
//! egui has no text editor engine, so Tavryne paints its own. The widget only
//! renders a snapshot of a [`Tab`] and routes pointer input back into the
//! editor engine; every text mutation still happens through
//! [`tavryne_app::Application`] and its editor.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use egui::text::LayoutJob;
use egui::{
    Align, Align2, Color32, CursorIcon, FontId, Galley, Pos2, Rect, Sense, Stroke, TextFormat, Ui,
    Vec2,
};
use tavryne_app::Tab;
use tavryne_config::EditorSettings as EditorOptions;
use tavryne_editor::{FindMatch, visual_column};
use tavryne_syntax::{TokenKind, TokenSpan};
use tavryne_theme::Theme;

use crate::design;
use crate::style;
use crate::util::{color32, color32_alpha};

/// Per-tab view state that is not part of the editor engine.
#[derive(Debug, Clone, Default)]
pub struct EditorUiState {
    /// Horizontal scroll offset in points.
    pub scroll_x: f32,
    /// Character offset where a drag selection started.
    drag_anchor: Option<usize>,
    /// Last primary cursor offset, used to keep the caret horizontally visible.
    last_cursor: Option<usize>,
    /// Last layout width, so a resize can re-reveal the caret.
    last_width: f32,
    /// Last document revision seen by the view.
    last_revision: u64,
    /// Folded blocks, keyed by their first line and ending at the stored line.
    folded: BTreeMap<usize, usize>,
}

/// What the widget observed during a frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct EditorResponse {
    /// The user clicked or dragged inside the editor.
    pub clicked: bool,
    /// The user asked to add a caret at this character offset.
    pub add_cursor: Option<usize>,
}

struct RenderedLine {
    line: usize,
    top: f32,
    height: f32,
    galley: Arc<Galley>,
    origin: Pos2,
    text: String,
    source_len: usize,
    source_to_display: Vec<usize>,
    display_to_source: Vec<usize>,
}

impl RenderedLine {
    fn display_index(&self, source: usize) -> usize {
        self.source_to_display
            .get(source)
            .copied()
            .unwrap_or_else(|| self.galley.text().chars().count())
    }

    fn source_index(&self, display: usize) -> usize {
        self.display_to_source
            .get(display)
            .copied()
            .unwrap_or(self.source_len)
    }

    fn cursor_rect(&self, source: usize) -> Rect {
        let display = self.display_index(source.min(self.source_len));
        self.galley
            .pos_from_cursor(egui::text::CCursor::new(display))
    }
}

fn indent_width(text: &str, tab_size: usize) -> usize {
    let mut width = 0usize;
    for ch in text.chars() {
        match ch {
            ' ' => width += 1,
            '\t' => width += tab_size - (width % tab_size.max(1)),
            _ => break,
        }
    }
    width
}

/// The last line of the indented block starting at `start`, when there is one.
fn fold_end(tab: &Tab, start: usize) -> Option<usize> {
    if start + 1 >= tab.line_count() {
        return None;
    }
    let first = tab.line_text(start);
    if first.trim().is_empty() {
        return None;
    }
    let tab_size = tab.editor().tab_width().max(1);
    let base = indent_width(&first, tab_size);
    let next = tab.line_text(start + 1);
    if next.trim().is_empty() || indent_width(&next, tab_size) <= base {
        return None;
    }
    let mut end = start;
    let limit = (start + 5_000).min(tab.line_count());
    for line in start + 1..limit {
        let text = tab.line_text(line);
        if text.trim().is_empty() {
            end = line;
            continue;
        }
        if indent_width(&text, tab_size) <= base {
            break;
        }
        end = line;
    }
    (end > start).then_some(end)
}

fn hidden_by_fold(folded: &BTreeMap<usize, usize>, line: usize) -> bool {
    folded
        .iter()
        .any(|(start, end)| line > *start && line <= *end)
}

/// Draw one editor pane.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    tab: &mut Tab,
    theme: &Theme,
    options: &EditorOptions,
    state: &mut EditorUiState,
    focused: bool,
    interactive: bool,
    ghost: Option<&str>,
    surface_alpha: u8,
) -> EditorResponse {
    let size = ui.available_size();
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return EditorResponse::default();
    }

    let response = ui.interact(
        rect,
        ui.id().with(("editor", tab.id().get())),
        Sense::click_and_drag(),
    );
    let response = response.on_hover_cursor(CursorIcon::Text);

    let font = style::editor_font(options.font_size.max(6.0));
    let row_height = ui.fonts(|fonts| fonts.row_height(&font));
    let line_height =
        (options.font_size * (design::CODE_LINE_HEIGHT / design::CODE_FONT)).max(row_height);
    let char_width = ui.fonts(|fonts| fonts.glyph_width(&font, 'M')).max(1.0);
    let tab_size = options.tab_size.max(1);

    let padding = design::CODE_PADDING_BLOCK;
    let line_count = tab.line_count().max(1);
    let gutter = if options.line_numbers {
        design::GUTTER_WIDTH
    } else {
        0.0
    };
    let scrollbar = 8.0;
    let text_left = rect.left() + gutter;
    let text_right = rect.right() - scrollbar;
    let text_width = (text_right - text_left).max(40.0);
    let text_bottom = rect.bottom() - padding;

    let visible_lines =
        (((text_bottom - (rect.top() + padding)) / line_height).floor() as usize).max(1);
    {
        let editor = tab.editor_mut();
        let count = editor.line_count();
        editor.viewport_mut().set_visible_lines(visible_lines);
        editor.viewport_mut().clamp(count);
    }

    // Horizontal scrolling is line based; keep the caret in view when it moves
    // or when the pane changes width.
    let cursor_position = tab.editor().primary_cursor().position();
    if state.last_cursor != Some(cursor_position)
        || (state.last_width - rect.width()).abs() > 1.0
        || state.last_revision != tab.revision()
    {
        let visual = visual_column(tab.editor().document(), cursor_position, tab_size);
        let caret_x = visual as f32 * char_width;
        if caret_x < state.scroll_x {
            state.scroll_x = (caret_x - char_width * 4.0).max(0.0);
        } else if caret_x > state.scroll_x + text_width - char_width * 4.0 {
            state.scroll_x = caret_x - text_width + char_width * 6.0;
        }
        state.last_cursor = Some(cursor_position);
        state.last_width = rect.width();
        if state.last_revision != tab.revision() {
            state.folded.clear();
        }
        state.last_revision = tab.revision();
    }

    if interactive && response.hovered() {
        let (scroll, shift) = ui.input(|input| (input.smooth_scroll_delta, input.modifiers.shift));
        if scroll.y.abs() > 0.01 {
            if shift && !options.word_wrap {
                state.scroll_x = (state.scroll_x - scroll.y).max(0.0);
            } else {
                let lines = (scroll.y / line_height).round();
                let lines = if lines.abs() < 1.0 {
                    scroll.y.signum()
                } else {
                    lines
                };
                tab.editor_mut()
                    .viewport_mut()
                    .scroll_lines(-(lines as isize));
                let line_count = tab.editor().line_count();
                tab.editor_mut().viewport_mut().clamp(line_count);
            }
        }
        if !options.word_wrap && scroll.x.abs() > 0.01 {
            state.scroll_x = (state.scroll_x - scroll.x).max(0.0);
        }
    }

    let matches: Vec<FindMatch> = tab.editor_mut().find_matches().to_vec();
    let current_match = tab.editor().find_state().current_index();
    let bracket = tab.editor().matching_brackets();
    let cursors = tab.editor().cursors().to_vec();
    let selections: Vec<_> = cursors.iter().map(|cursor| cursor.selection()).collect();

    let top_line = tab.editor().viewport().top_line();
    let scroll_x = if options.word_wrap {
        0.0
    } else {
        state.scroll_x
    };
    let text_origin_x = text_left - scroll_x;

    // A caret inside a folded block brings the block back, so typing never
    // hides the line it is editing.
    if focused && options.folding {
        let cursor_line = tab.editor().document().char_to_line(cursor_position);
        state
            .folded
            .retain(|start, end| !(cursor_line > *start && cursor_line <= *end));
    }

    let mut rendered: Vec<RenderedLine> = Vec::new();
    let mut y = rect.top() + padding;
    for line in top_line..line_count {
        if !rendered.is_empty() && y >= text_bottom {
            break;
        }
        if rendered.len() >= 800 {
            break;
        }
        if options.folding && hidden_by_fold(&state.folded, line) {
            continue;
        }
        let line_text = tab.line_text(line);
        let spans: Vec<TokenSpan> = tab.spans(line).to_vec();
        let (galley, source_to_display, display_to_source) = layout_line(
            ui,
            &line_text,
            &spans,
            theme,
            &font,
            line_height,
            tab_size,
            if options.word_wrap {
                text_width
            } else {
                f32::INFINITY
            },
        );
        let height = galley.rect.height().max(line_height);
        rendered.push(RenderedLine {
            line,
            top: y,
            height,
            galley,
            origin: Pos2::new(text_origin_x, y),
            text: line_text,
            source_len: source_to_display.len().saturating_sub(1),
            source_to_display,
            display_to_source,
        });
        y += height;
    }

    // Clamp horizontal scroll to the widest visible line. This keeps manual
    // scrolling from drifting into empty space.
    if !options.word_wrap {
        let max_width = rendered
            .iter()
            .map(|line| line.galley.rect.width())
            .fold(0.0_f32, f32::max);
        let max_scroll = (max_width - text_width + char_width * 2.0).max(0.0);
        state.scroll_x = state.scroll_x.clamp(0.0, max_scroll);
    }

    let painter = ui.painter_at(rect);
    let colors = &theme.colors;
    let surface = color32_alpha(colors.editor, surface_alpha);
    painter.rect_filled(rect, 0.0, surface);

    let selection_color = if focused {
        color32(colors.selection)
    } else {
        color32(colors.selection_inactive)
    };
    let find_color = color32_alpha(colors.warning, 55);
    let current_find_color = color32_alpha(colors.warning, 120);
    let bracket_color = color32_alpha(colors.accent, 90);

    // Current line highlight.
    if options.highlight_current_line {
        let cursor_line = tab
            .editor()
            .document()
            .char_to_line(tab.editor().primary_cursor().position());
        if let Some(line) = rendered.iter().find(|line| line.line == cursor_line) {
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(rect.left() + gutter, line.top),
                    Pos2::new(rect.right() - scrollbar, line.top + line.height),
                ),
                0.0,
                color32(colors.line_highlight),
            );
        }
    }

    // Find highlights, grouped by logical line.
    if !matches.is_empty() {
        for (index, found) in matches.iter().enumerate() {
            for line in &rendered {
                if let Some((start, end)) = selection_segment(tab, line, found.start, found.end) {
                    let start = line.cursor_rect(start);
                    let end = line.cursor_rect(end);
                    let x1 = line.origin.x + start.left();
                    let x2 = line.origin.x + end.left();
                    let rect = Rect::from_min_max(
                        Pos2::new(x1.min(x2), line.top),
                        Pos2::new((x1.max(x2)).max(x1 + 2.0), line.top + line.height),
                    );
                    painter.rect_filled(
                        rect,
                        1.0,
                        if Some(index) == current_match {
                            current_find_color
                        } else {
                            find_color
                        },
                    );
                }
            }
        }
    }

    // Selections.
    for selection in &selections {
        if selection.is_empty() {
            continue;
        }
        for line in &rendered {
            if let Some((start, end)) = selection_segment(tab, line, selection.start, selection.end)
            {
                let start = line.cursor_rect(start);
                let end = line.cursor_rect(end);
                let line_start = tab.editor().document().line_start(line.line);
                let line_end = line_start + line.source_len;
                let extends = selection.end > line_end;
                let x1 = line.origin.x + start.left();
                let mut x2 = line.origin.x + end.left();
                if extends {
                    x2 = text_right;
                }
                let x1 = x1.min(text_right);
                let x2 = x2.clamp(x1, text_right);
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x1, line.top),
                        Pos2::new((x2).max(x1 + 2.0), line.top + line.height),
                    ),
                    0.0,
                    selection_color,
                );
            }
        }
    }

    // Bracket matches.
    if options.bracket_matching {
        if let Some(found) = bracket {
            for position in [found.open, found.close] {
                let document = tab.editor().document();
                let line_index = document.char_to_line(position);
                let line_start = document.line_start(line_index);
                if let Some(line) = rendered.iter().find(|line| line.line == line_index) {
                    let column = position.saturating_sub(line_start);
                    let cursor = line.cursor_rect(column);
                    let x = line.origin.x + cursor.left();
                    painter.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(x, line.top),
                            Vec2::new(char_width.max(cursor.width()), line.height),
                        ),
                        2.0,
                        bracket_color,
                    );
                }
            }
        }
    }

    // Text.
    for line in &rendered {
        painter.galley(line.origin, line.galley.clone(), color32(colors.foreground));
    }

    // Whitespace marks. Spaces get a centred dot and tabs a small arrow, both
    // faint enough to sit behind the code.
    if options.show_whitespace {
        let mark = color32_alpha(theme.syntax.comment, 120);
        let mut drawn = 0usize;
        for line in &rendered {
            for (column, ch) in line.text.chars().take(line.source_len).enumerate() {
                if ch != ' ' && ch != '\t' {
                    continue;
                }
                if drawn >= 6000 {
                    break;
                }
                let caret = line.cursor_rect(column);
                let next = line.cursor_rect(column + 1);
                let x = line.origin.x + (caret.left() + next.left()) * 0.5;
                let y = line.top + caret.top() + line_height * 0.5;
                if ch == ' ' {
                    painter.circle_filled(Pos2::new(x, y), 0.9, mark);
                } else {
                    painter.line_segment(
                        [Pos2::new(x - 2.0, y), Pos2::new(x + 2.0, y)],
                        Stroke::new(1.0_f32, mark),
                    );
                    painter.line_segment(
                        [Pos2::new(x + 0.5, y - 1.5), Pos2::new(x + 2.0, y)],
                        Stroke::new(1.0_f32, mark),
                    );
                    painter.line_segment(
                        [Pos2::new(x + 0.5, y + 1.5), Pos2::new(x + 2.0, y)],
                        Stroke::new(1.0_f32, mark),
                    );
                }
                drawn += 1;
            }
            if drawn >= 6000 {
                break;
            }
        }
    }

    // Copilot ghost text. It is drawn over the line without changing layout,
    // and only when the caret is the sole, empty selection.
    if focused && let Some(ghost) = ghost.filter(|ghost| !ghost.is_empty()) {
        let document = tab.editor().document();
        let cursor = tab.editor().primary_cursor();
        if cursor.selection().is_empty() && tab.editor().cursors().len() == 1 {
            let line_index = document.char_to_line(cursor.position());
            let line_start = document.line_start(line_index);
            if let Some(line) = rendered.iter().find(|line| line.line == line_index) {
                let column = cursor.position().saturating_sub(line_start);
                let caret = line.cursor_rect(column);
                let ghost_color = color32_alpha(theme.syntax.comment, 210);
                for (index, segment) in ghost.split('\n').enumerate() {
                    let segment = segment.replace('\t', &" ".repeat(tab_size));
                    if segment.is_empty() {
                        continue;
                    }
                    let x = if index == 0 {
                        line.origin.x + caret.left()
                    } else {
                        line.origin.x
                    };
                    painter.text(
                        Pos2::new(x, line.top + caret.top() + index as f32 * line_height),
                        Align2::LEFT_TOP,
                        segment,
                        font.clone(),
                        ghost_color,
                    );
                }
            }
        }
    }

    // Carets.
    let blink_on = !options.cursor_blink || (ui.input(|input| input.time) % 1.0) < 0.5;
    if focused && blink_on {
        let caret_color = color32(colors.cursor);
        for cursor in &cursors {
            let document = tab.editor().document();
            let line_index = document.char_to_line(cursor.position());
            let line_start = document.line_start(line_index);
            if let Some(line) = rendered.iter().find(|line| line.line == line_index) {
                let column = cursor.position().saturating_sub(line_start);
                let cursor_rect = line.cursor_rect(column);
                let x = line.origin.x + cursor_rect.left();
                let top = line.top + cursor_rect.top();
                let height = cursor_rect.height().max(line_height * 0.75);
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x, top), Vec2::new(2.0, height)),
                    0.0,
                    caret_color,
                );
            }
        }
        if options.cursor_blink {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
    }

    // Line numbers and fold arrows.
    if options.line_numbers {
        let number_font = design::mono(design::GUTTER_FONT);
        let number_height = ui.fonts(|fonts| fonts.row_height(&number_font));
        let mut toggle: Option<(usize, usize)> = None;
        for line in &rendered {
            let y = line.top + (line.height - number_height).max(0.0) * 0.5;
            painter.text(
                Pos2::new(
                    rect.left() + design::GUTTER_WIDTH - design::GUTTER_PADDING_RIGHT,
                    y,
                ),
                Align2::RIGHT_TOP,
                (line.line + 1).to_string(),
                number_font.clone(),
                color32(theme.syntax.comment),
            );
            if options.folding {
                let Some(end) = fold_end(tab, line.line) else {
                    continue;
                };
                let arrow = Rect::from_min_size(
                    Pos2::new(rect.left() + 4.0, line.top),
                    Vec2::new(16.0, line.height),
                );
                let response = ui.interact(
                    arrow,
                    ui.id().with(("fold-arrow", tab.id().get(), line.line)),
                    Sense::click(),
                );
                let folded = state.folded.get(&line.line) == Some(&end);
                let glyph = if folded { "\u{25B8}" } else { "\u{25BE}" };
                painter.text(
                    arrow.center(),
                    Align2::CENTER_CENTER,
                    glyph,
                    design::ui(9.0),
                    if response.hovered() {
                        color32(theme.colors.foreground)
                    } else {
                        color32(theme.syntax.comment)
                    },
                );
                if response.clicked() {
                    toggle = Some((line.line, end));
                }
            }
        }
        if let Some((start, end)) = toggle {
            if state.folded.get(&start) == Some(&end) {
                state.folded.remove(&start);
            } else {
                state.folded.insert(start, end);
            }
        }
    }

    // Pointer input.
    let mut result = EditorResponse::default();
    if interactive {
        if let Some(pointer) = response.interact_pointer_pos() {
            // The gutter belongs to line numbers and fold arrows, not to the
            // text hit-test.
            if pointer.x >= text_left {
                if response.clicked() || response.drag_started() {
                    result.clicked = true;
                    ui.memory_mut(|memory| memory.stop_text_input());
                }
                if response.drag_started() {
                    if let Some(offset) = hit_test(tab, &rendered, pointer, text_right) {
                        let add = ui.input(|input| input.modifiers.alt || input.modifiers.command);
                        if add {
                            result.add_cursor = Some(offset);
                        } else {
                            tab.editor_mut().set_cursor(offset);
                            state.drag_anchor = Some(offset);
                        }
                    }
                } else if response.dragged() {
                    if let Some(anchor) = state.drag_anchor {
                        if let Some(offset) = hit_test(tab, &rendered, pointer, text_right) {
                            tab.editor_mut().set_selection(anchor, offset);
                        }
                    }
                } else if response.double_clicked() {
                    if let Some(offset) = hit_test(tab, &rendered, pointer, text_right) {
                        tab.editor_mut().set_cursor(offset);
                        tab.editor_mut().select_word();
                    }
                } else if response.triple_clicked() {
                    if let Some(offset) = hit_test(tab, &rendered, pointer, text_right) {
                        tab.editor_mut().set_cursor(offset);
                        tab.editor_mut().select_line();
                    }
                } else if response.clicked() {
                    if let Some(offset) = hit_test(tab, &rendered, pointer, text_right) {
                        let add = ui.input(|input| input.modifiers.alt || input.modifiers.command);
                        if add {
                            result.add_cursor = Some(offset);
                        } else {
                            tab.editor_mut().set_cursor(offset);
                        }
                    }
                }
            }
        }
        if response.drag_stopped() {
            state.drag_anchor = None;
        }
    }

    // Scrollbars.
    if interactive {
        vertical_scrollbar(ui, tab, rect, scrollbar, padding, theme);
        if !options.word_wrap {
            let max_width = rendered
                .iter()
                .map(|line| line.galley.rect.width())
                .fold(0.0_f32, f32::max);
            if max_width > text_width {
                let track = Rect::from_min_max(
                    Pos2::new(rect.left() + padding, rect.bottom() - scrollbar),
                    Pos2::new(rect.right() - scrollbar, rect.bottom() - 2.0),
                );
                horizontal_scrollbar(
                    ui,
                    state,
                    track,
                    text_width,
                    max_width,
                    tab.id().get(),
                    theme,
                );
            }
        }
    }

    result
}

fn selection_segment(
    tab: &Tab,
    line: &RenderedLine,
    start: usize,
    end: usize,
) -> Option<(usize, usize)> {
    if start >= end {
        return None;
    }
    let document = tab.editor().document();
    let line_start = document.line_start(line.line);
    let line_end = line_start + line.source_len;
    if end < line_start || start > line_end {
        return None;
    }
    let segment_start = start.saturating_sub(line_start).min(line.source_len);
    let segment_end = end.saturating_sub(line_start).min(line.source_len);
    if segment_start == segment_end && end <= line_end {
        return None;
    }
    Some((segment_start, segment_end))
}

fn hit_test(tab: &Tab, rendered: &[RenderedLine], pos: Pos2, text_right: f32) -> Option<usize> {
    let document = tab.editor().document();
    if rendered.is_empty() {
        return None;
    }
    let first = rendered.first()?;
    let last = rendered.last()?;
    let line = if pos.y < first.top {
        first
    } else if pos.y >= last.top + last.height {
        last
    } else {
        rendered
            .iter()
            .find(|line| pos.y >= line.top && pos.y < line.top + line.height)?
    };
    let local = Vec2::new(
        (pos.x - line.origin.x).min(text_right - line.origin.x),
        pos.y - line.top,
    );
    let cursor = line.galley.cursor_from_pos(local);
    let column = line.source_index(cursor.index);
    Some(document.line_start(line.line) + column)
}

#[allow(clippy::too_many_arguments)]
fn layout_line(
    ui: &Ui,
    text: &str,
    spans: &[TokenSpan],
    theme: &Theme,
    font: &FontId,
    line_height: f32,
    tab_size: usize,
    wrap_width: f32,
) -> (Arc<Galley>, Vec<usize>, Vec<usize>) {
    let source_len = text.chars().count();
    let mut byte_to_char = vec![0usize; text.len() + 1];
    let mut char_index = 0usize;
    for (byte, ch) in text.char_indices() {
        for slot in &mut byte_to_char[byte..byte + ch.len_utf8()] {
            *slot = char_index;
        }
        char_index += 1;
    }
    byte_to_char[text.len()] = char_index;

    let mut builder = LineBuilder {
        job: LayoutJob::default(),
        source_to_display: vec![0usize; source_len + 1],
        display_to_source: Vec::with_capacity(source_len + 1),
        display_column: 0,
        tab_size: tab_size.max(1),
    };
    builder.job.first_row_min_height = line_height;
    builder.job.wrap.max_width = wrap_width;
    builder.job.wrap.break_anywhere = wrap_width.is_finite();
    builder.job.break_on_newline = false;
    builder.job.halign = Align::LEFT;

    let plain_format = format_for(TokenKind::Plain, theme, font, line_height);
    let mut cursor = 0usize;
    for span in spans {
        let start = byte_to_char
            .get(span.start.min(text.len()))
            .copied()
            .unwrap_or(source_len)
            .min(source_len);
        let end = byte_to_char
            .get(span.end.min(text.len()))
            .copied()
            .unwrap_or(source_len)
            .min(source_len);
        let start = start.max(cursor);
        if end <= start {
            continue;
        }
        if start > cursor {
            builder.append(text, cursor, start, plain_format.clone());
        }
        builder.append(
            text,
            start,
            end,
            format_for(span.kind, theme, font, line_height),
        );
        cursor = end;
    }
    if cursor < source_len {
        builder.append(text, cursor, source_len, plain_format.clone());
    }
    if builder.job.sections.is_empty() {
        builder.job.append("", 0.0, plain_format);
    }
    builder.finish(source_len);
    let LineBuilder {
        job,
        source_to_display,
        display_to_source,
        ..
    } = builder;

    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    (galley, source_to_display, display_to_source)
}

fn format_for(kind: TokenKind, theme: &Theme, font: &FontId, line_height: f32) -> TextFormat {
    TextFormat {
        font_id: font.clone(),
        color: color32(kind.color(theme)),
        line_height: Some(line_height),
        valign: Align::Center,
        ..Default::default()
    }
}

struct LineBuilder {
    job: LayoutJob,
    source_to_display: Vec<usize>,
    display_to_source: Vec<usize>,
    display_column: usize,
    tab_size: usize,
}

impl LineBuilder {
    fn append(&mut self, text: &str, start: usize, end: usize, format: TextFormat) {
        if start >= end {
            return;
        }
        let mut chunk = String::with_capacity(end - start);
        for (offset, ch) in text.chars().skip(start).take(end - start).enumerate() {
            let source = start + offset;
            self.source_to_display[source] = self.display_column;
            if ch == '\t' {
                let spaces = self.tab_size - (self.display_column % self.tab_size);
                for _ in 0..spaces {
                    chunk.push(' ');
                    self.display_to_source.push(source);
                    self.display_column += 1;
                }
            } else {
                chunk.push(ch);
                self.display_to_source.push(source);
                self.display_column += 1;
            }
        }
        self.job.append(&chunk, 0.0, format);
    }

    fn finish(&mut self, source_len: usize) {
        self.source_to_display[source_len] = self.display_column;
        self.display_to_source.push(source_len);
    }
}

fn vertical_scrollbar(
    ui: &mut Ui,
    tab: &mut Tab,
    rect: Rect,
    width: f32,
    padding: f32,
    theme: &Theme,
) {
    let line_count = tab.line_count().max(1);
    let visible = tab.editor().viewport().visible_lines().max(1);
    if line_count <= visible {
        return;
    }
    let track = Rect::from_min_max(
        Pos2::new(rect.right() - width, rect.top() + padding),
        Pos2::new(rect.right() - 2.0, rect.bottom() - padding),
    );
    let thumb_height = (track.height() * visible as f32 / line_count as f32)
        .max(24.0)
        .min(track.height());
    let max_top = tab.editor().viewport().max_top(line_count);
    let top_line = tab.editor().viewport().top_line().min(max_top);
    let fraction = top_line as f32 / max_top.max(1) as f32;
    let thumb = Rect::from_min_size(
        Pos2::new(
            track.left(),
            track.top() + (track.height() - thumb_height) * fraction,
        ),
        Vec2::new(track.width(), thumb_height),
    );
    let response = ui.interact(
        track,
        ui.id().with(("editor-vscroll", tab.id().get())),
        Sense::click_and_drag(),
    );
    let color = if response.hovered() || response.dragged() {
        color32(theme.colors.scrollbar_hover)
    } else {
        color32(theme.colors.scrollbar)
    };
    ui.painter().rect_filled(track, 4.0, Color32::TRANSPARENT);
    ui.painter().rect_filled(thumb, 4.0, color);
    if response.dragged() || response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let local = (pointer.y - track.top() - thumb_height / 2.0)
                .clamp(0.0, (track.height() - thumb_height).max(1.0));
            let fraction = local / (track.height() - thumb_height).max(1.0);
            let line = (fraction * max_top as f32).round() as usize;
            tab.editor_mut().viewport_mut().set_top_line(line);
        }
    }
}

fn horizontal_scrollbar(
    ui: &mut Ui,
    state: &mut EditorUiState,
    track: Rect,
    text_width: f32,
    max_width: f32,
    tab_id: u64,
    theme: &Theme,
) {
    let max_scroll = (max_width - text_width + 16.0).max(1.0);
    let thumb_width = (track.width() * text_width / max_width)
        .max(32.0)
        .min(track.width());
    let fraction = (state.scroll_x / max_scroll).clamp(0.0, 1.0);
    let thumb = Rect::from_min_size(
        Pos2::new(
            track.left() + (track.width() - thumb_width) * fraction,
            track.top(),
        ),
        Vec2::new(thumb_width, track.height()),
    );
    let response = ui.interact(
        track,
        ui.id().with(("editor-hscroll", tab_id)),
        Sense::click_and_drag(),
    );
    let color = if response.hovered() || response.dragged() {
        color32(theme.colors.scrollbar_hover)
    } else {
        color32(theme.colors.scrollbar)
    };
    ui.painter().rect_filled(thumb, 4.0, color);
    if response.dragged() || response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let local = (pointer.x - track.left() - thumb_width / 2.0)
                .clamp(0.0, (track.width() - thumb_width).max(1.0));
            let fraction = local / (track.width() - thumb_width).max(1.0);
            state.scroll_x = fraction * max_scroll;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_builder_expands_tabs_and_maps_offsets() {
        let mut builder = LineBuilder {
            job: LayoutJob::default(),
            source_to_display: vec![0; 3],
            display_to_source: Vec::new(),
            display_column: 0,
            tab_size: 4,
        };
        builder.append("\ta", 0, 2, TextFormat::default());
        builder.finish(2);
        assert_eq!(builder.job.text, "    a");
        assert_eq!(builder.source_to_display, vec![0, 4, 5]);
        assert_eq!(builder.display_to_source, vec![0, 0, 0, 0, 1, 2]);
    }
}
