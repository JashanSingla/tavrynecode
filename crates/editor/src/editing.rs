use std::collections::HashMap;

use tavryne_buffer::{EditKind, TextEdit};

use crate::bracket::{auto_close_pair, can_auto_close_quote, should_skip_over};
use crate::cursor::Cursor;
use crate::movement::{next_grapheme, prev_grapheme, visual_column};

use crate::editor::Editor;

/// One cursor's contribution to an editing transaction.
struct CursorPlan {
    edit: Option<TextEdit>,
    anchor_rel: usize,
    position_rel: usize,
    advance: usize,
}

impl CursorPlan {
    fn edit(edit: TextEdit, anchor_rel: usize, position_rel: usize) -> Self {
        Self {
            edit: Some(edit),
            anchor_rel,
            position_rel,
            advance: 0,
        }
    }

    fn unchanged() -> Self {
        Self {
            edit: None,
            anchor_rel: 0,
            position_rel: 0,
            advance: 0,
        }
    }

    fn advance(amount: usize) -> Self {
        Self {
            edit: None,
            anchor_rel: 0,
            position_rel: 0,
            advance: amount,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bias {
    Before,
    After,
}

/// Map a character position through a sorted list of non-overlapping edits.
fn map_position(position: usize, edits: &[TextEdit], bias: Bias) -> usize {
    let mut delta: isize = 0;
    for edit in edits {
        if position < edit.start {
            break;
        }
        if position > edit.end {
            delta += edit.inserted_len() as isize - edit.removed_len() as isize;
            continue;
        }
        let base = (edit.start as isize + delta).max(0) as usize;
        return match bias {
            Bias::Before => base,
            Bias::After => base + edit.inserted_len(),
        };
    }
    (position as isize + delta).max(0) as usize
}

fn indent_pasted_block(text: &str, base_indent: &str) -> String {
    if base_indent.is_empty() || !text.contains('\n') {
        return text.to_string();
    }
    let mut output = String::with_capacity(text.len() + base_indent.len() * 4);
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            output.push('\n');
        }
        if index > 0 && !line.is_empty() {
            output.push_str(base_indent);
        }
        output.push_str(line);
    }
    output
}

impl Editor {
    // Typing --------------------------------------------------------------

    /// Insert one typed character, honouring auto-close and skip-over rules.
    pub fn type_char(&mut self, ch: char) -> bool {
        if ch == '\n' || ch == '\r' {
            return self.insert_newline();
        }
        if ch == '\t' {
            return self.insert_tab();
        }

        self.normalize_cursors();
        let mut plans = Vec::with_capacity(self.cursors.len());
        for cursor in self.cursors.clone() {
            let selection = cursor.selection();
            let pair = auto_close_pair(ch);
            let is_quote = matches!(ch, '"' | '\'' | '`');
            let pair_enabled = match ch {
                '(' | '[' | '{' => self.settings.auto_close_brackets,
                '"' | '\'' | '`' => self.settings.auto_close_quotes,
                _ => false,
            };
            let allow_pair = if is_quote && selection.is_empty() {
                pair_enabled && can_auto_close_quote(&self.document, cursor.position())
            } else {
                pair_enabled
            };

            if !selection.is_empty() {
                if allow_pair {
                    let closer = pair.unwrap_or(ch);
                    let selected = self.document.slice(selection.start, selection.end);
                    let text = format!("{ch}{selected}{closer}");
                    let selected_len = selection.len();
                    plans.push(CursorPlan::edit(
                        TextEdit::replace(selection.start, selection.end, text),
                        1,
                        1 + selected_len,
                    ));
                } else {
                    plans.push(CursorPlan::edit(
                        TextEdit::replace(selection.start, selection.end, ch.to_string()),
                        1,
                        1,
                    ));
                }
                continue;
            }

            if should_skip_over(&self.document, cursor.position(), ch) {
                plans.push(CursorPlan::advance(1));
                continue;
            }

            if allow_pair {
                let closer = pair.unwrap_or(ch);
                let text = format!("{ch}{closer}");
                plans.push(CursorPlan::edit(
                    TextEdit::insert(cursor.position(), text),
                    1,
                    1,
                ));
            } else {
                plans.push(CursorPlan::edit(
                    TextEdit::insert(cursor.position(), ch.to_string()),
                    1,
                    1,
                ));
            }
        }

        let simple_insert = plans.iter().all(|plan| {
            plan.edit
                .as_ref()
                .map(|edit| edit.is_insertion() && edit.inserted_len() == 1)
                .unwrap_or(false)
        });
        let kind = if simple_insert {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        self.apply_planned(plans, kind)
    }

    /// Insert a block of text at every cursor. Used for paste.
    pub fn insert_text(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        self.normalize_cursors();

        let mut plans = Vec::with_capacity(self.cursors.len());
        for cursor in self.cursors.clone() {
            let selection = cursor.selection();
            let line = self.document.char_to_line(selection.start);
            let line_text = self.document.line_text(line);
            let base_indent: String = line_text
                .chars()
                .take_while(|ch| *ch == ' ' || *ch == '\t')
                .collect();
            let text = indent_pasted_block(&normalized, &base_indent);
            let length = text.chars().count();
            plans.push(CursorPlan::edit(
                TextEdit::replace(selection.start, selection.end, text),
                length,
                length,
            ));
        }
        self.apply_planned(plans, EditKind::Other)
    }

    /// Apply one externally computed document edit and move every cursor
    /// through it.
    ///
    /// Formatters compute edits from a whole-document transformation. Routing
    /// them through this method keeps carets valid, keeps multi-cursor
    /// selections coherent and records a normal undo entry.
    pub fn apply_text_edit(&mut self, edit: TextEdit, kind: EditKind) -> bool {
        if edit.is_empty() {
            return false;
        }
        let edits = vec![edit];
        let cursors: Vec<(Cursor, bool)> = self
            .cursors
            .iter()
            .enumerate()
            .map(|(index, cursor)| {
                let anchor = map_position(cursor.anchor(), &edits, Bias::After);
                let position = map_position(cursor.position(), &edits, Bias::After);
                (Cursor::new(anchor, position), index == self.primary)
            })
            .collect();
        if self.document.apply_edits(edits, kind).is_err() {
            return false;
        }
        self.install_cursors(cursors);
        self.ensure_cursor_visible();
        true
    }

    pub fn insert_newline(&mut self) -> bool {
        self.normalize_cursors();
        let newline = self.newline();
        let mut plans = Vec::with_capacity(self.cursors.len());

        for cursor in self.cursors.clone() {
            let selection = cursor.selection();
            let start_line = self.document.char_to_line(selection.start);
            let end_line = self.document.char_to_line(selection.end);
            let start_start = self.document.line_start(start_line);
            let end_start = self.document.line_start(end_line);
            let start_text = self.document.line_text(start_line);
            let end_text = self.document.line_text(end_line);
            let start_column = selection.start.saturating_sub(start_start);
            let end_column = selection.end.saturating_sub(end_start);
            let prefix: String = start_text.chars().take(start_column).collect();
            let suffix: String = end_text.chars().skip(end_column).collect();

            let plan = self.indent.new_line_plan(&prefix, &suffix);
            let mut text = String::new();
            text.push_str(newline);
            text.push_str(&plan.indent);
            let cursor_offset = newline.chars().count() + plan.indent.chars().count();
            if let Some(closing) = plan.closing_indent {
                text.push_str(newline);
                text.push_str(&closing);
            }

            plans.push(CursorPlan::edit(
                TextEdit::replace(selection.start, selection.end, text),
                cursor_offset,
                cursor_offset,
            ));
        }
        self.apply_planned(plans, EditKind::Other)
    }

    pub fn insert_tab(&mut self) -> bool {
        if self.cursors.iter().any(|cursor| cursor.has_selection()) {
            return self.indent_lines();
        }
        self.normalize_cursors();
        let tab_width = self.tab_width();
        let use_spaces = self.indent.options().insert_spaces;
        let mut plans = Vec::with_capacity(self.cursors.len());
        for cursor in self.cursors.clone() {
            let position = cursor.position();
            let text = if use_spaces {
                let column = visual_column(&self.document, position, tab_width);
                let width = tab_width - (column % tab_width);
                " ".repeat(width)
            } else {
                "\t".to_string()
            };
            let length = text.chars().count();
            plans.push(CursorPlan::edit(
                TextEdit::insert(position, text),
                length,
                length,
            ));
        }
        self.apply_planned(plans, EditKind::Other)
    }

    // Deleting ------------------------------------------------------------

    pub fn backspace(&mut self) -> bool {
        self.normalize_cursors();
        let tab_width = self.tab_width();
        let mut plans = Vec::with_capacity(self.cursors.len());

        for cursor in self.cursors.clone() {
            let selection = cursor.selection();
            if !selection.is_empty() {
                plans.push(CursorPlan::edit(
                    TextEdit::remove(selection.start, selection.end),
                    0,
                    0,
                ));
                continue;
            }

            let position = cursor.position();
            if position == 0 {
                plans.push(CursorPlan::unchanged());
                continue;
            }

            let (line, column) = self.document.line_col(position);
            let line_start = self.document.line_start(line);
            let leading: String = self
                .document
                .line_text(line)
                .chars()
                .take_while(|ch| *ch == ' ' || *ch == '\t')
                .collect();
            let in_indentation = column <= leading.chars().count() && column > 0;
            let start = if in_indentation {
                let previous_stop = if column % tab_width == 0 {
                    column.saturating_sub(tab_width)
                } else {
                    column - (column % tab_width)
                };
                line_start + previous_stop
            } else {
                prev_grapheme(&self.document, position)
            };

            if start < position {
                plans.push(CursorPlan::edit(TextEdit::remove(start, position), 0, 0));
            } else {
                plans.push(CursorPlan::unchanged());
            }
        }
        self.apply_planned(plans, EditKind::Backspace)
    }

    pub fn delete(&mut self) -> bool {
        self.normalize_cursors();
        let mut plans = Vec::with_capacity(self.cursors.len());
        for cursor in self.cursors.clone() {
            let selection = cursor.selection();
            if !selection.is_empty() {
                plans.push(CursorPlan::edit(
                    TextEdit::remove(selection.start, selection.end),
                    0,
                    0,
                ));
                continue;
            }
            let position = cursor.position();
            let end = next_grapheme(&self.document, position);
            if end > position {
                plans.push(CursorPlan::edit(TextEdit::remove(position, end), 0, 0));
            } else {
                plans.push(CursorPlan::unchanged());
            }
        }
        self.apply_planned(plans, EditKind::Other)
    }

    pub fn delete_selection(&mut self) -> bool {
        self.normalize_cursors();
        let mut changed = false;
        let plans: Vec<CursorPlan> = self
            .cursors
            .clone()
            .into_iter()
            .map(|cursor| {
                let selection = cursor.selection();
                if selection.is_empty() {
                    CursorPlan::unchanged()
                } else {
                    changed = true;
                    CursorPlan::edit(TextEdit::remove(selection.start, selection.end), 0, 0)
                }
            })
            .collect();
        if !changed {
            return false;
        }
        self.apply_planned(plans, EditKind::Other)
    }

    // Line operations -----------------------------------------------------

    /// Lines touched by any cursor, sorted and de-duplicated.
    fn affected_lines(&self) -> Vec<usize> {
        let mut lines = Vec::new();
        for cursor in &self.cursors {
            let selection = cursor.selection();
            let first = self.document.char_to_line(selection.start);
            let last = if selection.is_empty() {
                first
            } else {
                self.document
                    .char_to_line(selection.end.saturating_sub(1).max(selection.start))
            };
            lines.extend(first..=last);
        }
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    pub fn indent_lines(&mut self) -> bool {
        self.normalize_cursors();
        let lines = self.affected_lines();
        let unit = self.indent.indent_unit();
        let edits: Vec<TextEdit> = lines
            .into_iter()
            .map(|line| TextEdit::insert(self.document.line_start(line), unit.clone()))
            .collect();
        self.apply_external_edits(edits, EditKind::Other, Bias::After)
    }

    pub fn outdent_lines(&mut self) -> bool {
        self.normalize_cursors();
        let lines = self.affected_lines();
        let tab_width = self.tab_width();
        let mut edits = Vec::new();
        for line in lines {
            let text = self.document.line_text(line);
            let leading: String = text
                .chars()
                .take_while(|ch| *ch == ' ' || *ch == '\t')
                .collect();
            if leading.is_empty() {
                continue;
            }
            let mut columns = 0usize;
            let mut chars = 0usize;
            for ch in leading.chars() {
                if columns >= tab_width {
                    break;
                }
                columns += if ch == '\t' {
                    tab_width - (columns % tab_width)
                } else {
                    1
                };
                chars += 1;
            }
            if chars > 0 {
                let start = self.document.line_start(line);
                edits.push(TextEdit::remove(start, start + chars));
            }
        }
        self.apply_external_edits(edits, EditKind::Other, Bias::Before)
    }

    pub fn toggle_comment(&mut self) -> bool {
        self.normalize_cursors();
        let lines = self.affected_lines();
        if lines.is_empty() {
            return false;
        }

        let comment = self.indent.line_comment();
        if !comment.is_empty() {
            let non_empty: Vec<usize> = lines
                .iter()
                .copied()
                .filter(|line| !self.document.line_text(*line).trim().is_empty())
                .collect();
            let targets = if non_empty.is_empty() {
                lines
            } else {
                non_empty
            };
            let all_commented = targets.iter().all(|line| {
                self.document
                    .line_text(*line)
                    .trim_start()
                    .starts_with(comment)
            });

            let mut edits = Vec::new();
            if all_commented {
                for line in &targets {
                    let text = self.document.line_text(*line);
                    let indentation = text.chars().take_while(|ch| ch.is_whitespace()).count();
                    let start = self.document.line_start(*line) + indentation;
                    let mut length = comment.chars().count();
                    if self.document.char_at(start + length) == Some(' ') {
                        length += 1;
                    }
                    edits.push(TextEdit::remove(start, start + length));
                }
                self.apply_external_edits(edits, EditKind::Other, Bias::Before)
            } else {
                for line in &targets {
                    let text = self.document.line_text(*line);
                    let indentation = text.chars().take_while(|ch| ch.is_whitespace()).count();
                    let start = self.document.line_start(*line) + indentation;
                    edits.push(TextEdit::insert(start, format!("{comment} ")));
                }
                self.apply_external_edits(edits, EditKind::Other, Bias::After)
            }
        } else if let Some((open, close)) = self.indent.profile().block_comment {
            self.toggle_block_comment(&lines, open, close)
        } else {
            false
        }
    }

    fn toggle_block_comment(&mut self, lines: &[usize], open: &str, close: &str) -> bool {
        let first = lines[0];
        let last = *lines.last().unwrap();
        let first_text = self.document.line_text(first);
        let last_text = self.document.line_text(last);
        let indentation = first_text
            .chars()
            .take_while(|ch| ch.is_whitespace())
            .count();
        let open_start = self.document.line_start(first) + indentation;
        let last_end = self.document.line_end(last);
        let already =
            first_text.trim_start().starts_with(open) && last_text.trim_end().ends_with(close);

        if already {
            let open_length = open.chars().count();
            let close_length = close.chars().count();
            let mut edits = vec![TextEdit::remove(open_start, open_start + open_length)];
            if self.document.char_at(open_start + open_length) == Some(' ') {
                edits[0].end += 1;
            }
            let close_start = last_end.saturating_sub(close_length);
            let mut removal_start = close_start;
            if close_start > 0 && self.document.char_at(close_start - 1) == Some(' ') {
                removal_start -= 1;
            }
            edits.push(TextEdit::remove(removal_start, last_end));
            self.apply_external_edits(edits, EditKind::Other, Bias::Before)
        } else {
            let edits = vec![
                TextEdit::insert(open_start, format!("{open} ")),
                TextEdit::insert(last_end, format!(" {close}")),
            ];
            self.apply_external_edits(edits, EditKind::Other, Bias::After)
        }
    }

    /// (first line, last line) blocks covered by each cursor, de-duplicated.
    fn cursor_blocks(&self) -> Vec<(usize, usize)> {
        let mut blocks: Vec<(usize, usize)> = self
            .cursors
            .iter()
            .map(|cursor| {
                let selection = cursor.selection();
                let first = self.document.char_to_line(selection.start);
                let last = if selection.is_empty() {
                    first
                } else {
                    self.document
                        .char_to_line(selection.end.saturating_sub(1).max(selection.start))
                };
                (first, last)
            })
            .collect();
        blocks.sort_unstable();
        blocks.dedup();
        blocks
    }

    pub fn duplicate_line(&mut self) -> bool {
        self.normalize_cursors();
        let blocks = self.cursor_blocks();
        if blocks.is_empty() {
            return false;
        }
        let newline = self.newline();
        let newline_len = newline.chars().count();

        struct BlockEdit {
            first: usize,
            last: usize,
            block_start: usize,
            edit: TextEdit,
        }

        let mut block_edits = Vec::new();
        for (first, last) in blocks {
            let block_start = self.document.line_start(first);
            let block_end = self.document.line_end(last);
            let block_text = self.document.slice(block_start, block_end);
            let text = format!("{newline}{block_text}");
            block_edits.push(BlockEdit {
                first,
                last,
                block_start,
                edit: TextEdit::insert(block_end, text),
            });
        }
        block_edits.sort_by_key(|block| block.edit.start);

        let mut delta: isize = 0;
        let mut starts = Vec::with_capacity(block_edits.len());
        for block in &block_edits {
            starts.push((block.edit.start as isize + delta).max(0) as usize);
            delta += block.edit.inserted_len() as isize - block.edit.removed_len() as isize;
        }

        let edits: Vec<TextEdit> = block_edits.iter().map(|block| block.edit.clone()).collect();
        if self.document.apply_edits(edits, EditKind::Other).is_err() {
            return false;
        }

        let primary = self.primary;
        let cursors: Vec<(Cursor, bool)> = self
            .cursors
            .iter()
            .enumerate()
            .map(|(index, cursor)| {
                let line = self.document.char_to_line(cursor.start());
                let block_index = block_edits
                    .iter()
                    .position(|block| line >= block.first && line <= block.last)
                    .unwrap_or(0);
                let block = &block_edits[block_index];
                let offset = cursor.position().saturating_sub(block.block_start);
                let anchor_offset = cursor.anchor().saturating_sub(block.block_start);
                let new_start = starts[block_index];
                let base = new_start + newline_len;
                (
                    Cursor::new(base + anchor_offset, base + offset),
                    index == primary,
                )
            })
            .collect();
        self.install_cursors(cursors);
        self.ensure_cursor_visible();
        true
    }

    /// Copy the selected lines above the current block.
    pub fn copy_line_up(&mut self) -> bool {
        self.copy_lines_up()
    }

    fn copy_lines_up(&mut self) -> bool {
        self.normalize_cursors();
        let blocks = self.cursor_blocks();
        if blocks.is_empty() {
            return false;
        }
        let newline = self.newline();

        struct BlockEdit {
            first: usize,
            last: usize,
            block_start: usize,
            edit: TextEdit,
        }

        let mut block_edits = Vec::new();
        for (first, last) in blocks {
            let block_start = self.document.line_start(first);
            let block_end = self.document.line_end(last);
            let block_text = self.document.slice(block_start, block_end);
            let text = format!("{block_text}{newline}");
            block_edits.push(BlockEdit {
                first,
                last,
                block_start,
                edit: TextEdit::insert(block_start, text),
            });
        }
        block_edits.sort_by_key(|block| block.edit.start);
        let block_of_cursor: Vec<usize> = self
            .cursors
            .iter()
            .map(|cursor| {
                let line = self.document.char_to_line(cursor.start());
                block_edits
                    .iter()
                    .position(|block| line >= block.first && line <= block.last)
                    .unwrap_or(0)
            })
            .collect();

        let mut delta: isize = 0;
        let mut starts = Vec::with_capacity(block_edits.len());
        for block in &block_edits {
            starts.push((block.edit.start as isize + delta).max(0) as usize);
            delta += block.edit.inserted_len() as isize;
        }

        let edits: Vec<TextEdit> = block_edits.iter().map(|block| block.edit.clone()).collect();
        if self.document.apply_edits(edits, EditKind::Other).is_err() {
            return false;
        }

        let primary = self.primary;
        let cursors: Vec<(Cursor, bool)> = self
            .cursors
            .iter()
            .enumerate()
            .map(|(index, cursor)| {
                let block_index = block_of_cursor[index];
                let block = &block_edits[block_index];
                let inserted = block.edit.inserted_len() as isize;
                let offset = cursor.position() as isize - block.block_start as isize;
                let anchor_offset = cursor.anchor() as isize - block.block_start as isize;
                let base = starts[block_index] as isize + inserted;
                (
                    Cursor::new(
                        (base + anchor_offset.min(offset)).max(0) as usize,
                        (base + anchor_offset.max(offset)).max(0) as usize,
                    ),
                    index == primary,
                )
            })
            .collect();
        self.install_cursors(cursors);
        self.ensure_cursor_visible();
        true
    }

    /// Insert a blank line above the selected blocks.
    pub fn insert_line_above(&mut self) -> bool {
        self.insert_blank_line(false)
    }

    /// Insert a blank line below the selected blocks.
    pub fn insert_line_below(&mut self) -> bool {
        self.insert_blank_line(true)
    }

    fn insert_blank_line(&mut self, below: bool) -> bool {
        self.normalize_cursors();
        let blocks = self.cursor_blocks();
        if blocks.is_empty() {
            return false;
        }
        let newline = self.newline();
        let newline_len = newline.chars().count();

        struct BlockEdit {
            first: usize,
            last: usize,
            block_start: usize,
            block_end: usize,
            indent_len: usize,
            edit: TextEdit,
        }

        let mut block_edits = Vec::new();
        for (first, last) in blocks {
            let block_start = self.document.line_start(first);
            let block_end = self.document.line_end(last);
            let line = self.document.line_text(first);
            let indent = line
                .chars()
                .take_while(|ch| *ch == ' ' || *ch == '\t')
                .collect::<String>();
            let indent_len = indent.chars().count();
            let (at, text) = if below {
                (block_end, format!("{newline}{indent}"))
            } else {
                (block_start, format!("{indent}{newline}"))
            };
            block_edits.push(BlockEdit {
                first,
                last,
                block_start,
                block_end,
                indent_len,
                edit: TextEdit::insert(at, text),
            });
        }
        block_edits.sort_by_key(|block| block.edit.start);
        let block_of_cursor: Vec<usize> = self
            .cursors
            .iter()
            .map(|cursor| {
                let line = self.document.char_to_line(cursor.start());
                block_edits
                    .iter()
                    .position(|block| line >= block.first && line <= block.last)
                    .unwrap_or(0)
            })
            .collect();

        let mut delta: isize = 0;
        let mut starts = Vec::with_capacity(block_edits.len());
        for block in &block_edits {
            starts.push((block.edit.start as isize + delta).max(0) as usize);
            delta += block.edit.inserted_len() as isize;
        }

        let edits: Vec<TextEdit> = block_edits.iter().map(|block| block.edit.clone()).collect();
        if self.document.apply_edits(edits, EditKind::Other).is_err() {
            return false;
        }

        let primary = self.primary;
        let cursors: Vec<(Cursor, bool)> = self
            .cursors
            .iter()
            .enumerate()
            .map(|(index, _)| {
                let block_index = block_of_cursor[index];
                let block = &block_edits[block_index];
                let position = if below {
                    starts[block_index] + newline_len + block.indent_len
                } else {
                    starts[block_index] + block.indent_len
                };
                (Cursor::caret(position), index == primary)
            })
            .collect();
        self.install_cursors(cursors);
        self.ensure_cursor_visible();
        true
    }

    pub fn delete_line(&mut self) -> bool {
        self.normalize_cursors();
        let blocks = self.cursor_blocks();
        if blocks.is_empty() {
            return false;
        }
        let line_count = self.document.line_count();
        let length = self.document.len_chars();

        let mut ranges: Vec<(usize, usize)> = Vec::new();
        for (first, last) in blocks {
            let start = if last + 1 < line_count {
                self.document.line_start(first)
            } else if first > 0 {
                self.document.line_end(first - 1)
            } else {
                self.document.line_start(first)
            };
            let end = if last + 1 < line_count {
                self.document.line_start(last + 1)
            } else {
                length
            };
            if end > start {
                ranges.push((start, end));
            }
        }
        if ranges.is_empty() {
            return false;
        }
        ranges.sort_unstable();

        let mut merged: Vec<(usize, usize)> = Vec::new();
        for (start, end) in ranges {
            if let Some(last) = merged.last_mut() {
                if start <= last.1 {
                    last.1 = last.1.max(end);
                    continue;
                }
            }
            merged.push((start, end));
        }

        let mut delta: isize = 0;
        let mut starts = Vec::with_capacity(merged.len());
        for (start, end) in &merged {
            starts.push((*start as isize + delta).max(0) as usize);
            delta -= (end - start) as isize;
        }

        let edits: Vec<TextEdit> = merged
            .iter()
            .map(|(start, end)| TextEdit::remove(*start, *end))
            .collect();
        if self.document.apply_edits(edits, EditKind::Other).is_err() {
            return false;
        }

        let primary = self.primary;
        let cursors: Vec<(Cursor, bool)> = self
            .cursors
            .iter()
            .enumerate()
            .map(|(index, cursor)| {
                let line_start = self
                    .document
                    .line_start(self.document.char_to_line(cursor.start()));
                let position = merged
                    .iter()
                    .position(|(start, end)| line_start >= *start && line_start <= *end)
                    .map(|range| starts[range])
                    .unwrap_or_else(|| cursor.position().min(self.document.len_chars()));
                (Cursor::caret(position), index == primary)
            })
            .collect();
        self.install_cursors(cursors);
        self.ensure_cursor_visible();
        true
    }

    pub(crate) fn shift_lines(&mut self, down: bool) -> bool {
        self.normalize_cursors();
        let blocks = self.cursor_blocks();
        let line_count = self.document.line_count();
        let newline = self.newline();
        let newline_len = newline.chars().count();

        struct BlockShift {
            first: usize,
            last: usize,
            block_start: usize,
            next_text_len: usize,
            edit: TextEdit,
        }

        let mut shifts = Vec::new();
        for (first, last) in blocks {
            let block_start = self.document.line_start(first);
            let block_end = self.document.line_end(last);
            let block_text = self.document.slice(block_start, block_end);
            if down {
                if last + 1 >= line_count {
                    continue;
                }
                let next = last + 1;
                let next_text = self.document.line_text(next);
                let next_end = self.document.line_end(next);
                let next_text_len = next_text.chars().count();
                let replacement = format!("{next_text}{newline}{block_text}");
                shifts.push(BlockShift {
                    first,
                    last,
                    block_start,
                    next_text_len,
                    edit: TextEdit::replace(block_start, next_end, replacement),
                });
            } else {
                if first == 0 {
                    continue;
                }
                let previous = first - 1;
                let previous_start = self.document.line_start(previous);
                let previous_text = self.document.line_text(previous);
                let replacement = format!("{block_text}{newline}{previous_text}");
                shifts.push(BlockShift {
                    first,
                    last,
                    block_start,
                    next_text_len: 0,
                    edit: TextEdit::replace(previous_start, block_end, replacement),
                });
            }
        }
        if shifts.is_empty() {
            return false;
        }
        shifts.sort_by_key(|shift| shift.edit.start);

        // Adjacent blocks would produce overlapping replacements. Fall back to
        // the primary cursor's block rather than corrupting the document.
        let overlaps = shifts
            .windows(2)
            .any(|pair| pair[1].edit.start < pair[0].edit.end);
        if overlaps {
            let primary_line = self.document.char_to_line(self.primary_cursor().start());
            shifts.retain(|shift| primary_line >= shift.first && primary_line <= shift.last);
        }
        if shifts.is_empty() {
            return false;
        }

        let mut delta: isize = 0;
        let mut starts = Vec::with_capacity(shifts.len());
        for shift in &shifts {
            starts.push((shift.edit.start as isize + delta).max(0) as usize);
            delta += shift.edit.inserted_len() as isize - shift.edit.removed_len() as isize;
        }

        let edits: Vec<TextEdit> = shifts.iter().map(|shift| shift.edit.clone()).collect();
        if self.document.apply_edits(edits, EditKind::Other).is_err() {
            return false;
        }

        let primary = self.primary;
        let cursors: Vec<(Cursor, bool)> = self
            .cursors
            .iter()
            .enumerate()
            .map(|(index, cursor)| {
                let line = self.document.char_to_line(cursor.start());
                let shift_index = shifts
                    .iter()
                    .position(|shift| line >= shift.first && line <= shift.last);
                let Some(shift_index) = shift_index else {
                    return (
                        Cursor::new(
                            cursor.anchor().min(self.document.len_chars()),
                            cursor.position().min(self.document.len_chars()),
                        ),
                        index == primary,
                    );
                };
                let shift = &shifts[shift_index];
                let base = starts[shift_index];
                let offset = cursor.position().saturating_sub(shift.block_start);
                let anchor_offset = cursor.anchor().saturating_sub(shift.block_start);
                let (position, anchor) = if down {
                    let content = base + shift.next_text_len + newline_len;
                    (content + offset, content + anchor_offset)
                } else {
                    (base + offset, base + anchor_offset)
                };
                (Cursor::new(anchor, position), index == primary)
            })
            .collect();
        self.install_cursors(cursors);
        self.ensure_cursor_visible();
        true
    }

    // Transactions --------------------------------------------------------

    fn apply_planned(&mut self, plans: Vec<CursorPlan>, kind: EditKind) -> bool {
        let primary = self.primary.min(self.cursors.len().saturating_sub(1));
        let mut edits: Vec<(usize, TextEdit)> = plans
            .iter()
            .enumerate()
            .filter_map(|(index, plan)| {
                plan.edit
                    .clone()
                    .filter(|edit| !edit.is_empty())
                    .map(|edit| (index, edit))
            })
            .collect();
        edits.sort_by_key(|(_, edit)| (edit.start, edit.end));

        let overlaps = edits.windows(2).any(|pair| pair[1].1.start < pair[0].1.end);
        if overlaps {
            edits.retain(|(index, _)| *index == primary);
        }
        if edits.windows(2).any(|pair| pair[1].1.start < pair[0].1.end) {
            return false;
        }

        let mut starts: HashMap<usize, usize> = HashMap::new();
        let mut delta: isize = 0;
        for (index, edit) in &edits {
            starts.insert(*index, (edit.start as isize + delta).max(0) as usize);
            delta += edit.inserted_len() as isize - edit.removed_len() as isize;
        }

        let document_edits: Vec<TextEdit> = edits.iter().map(|(_, edit)| edit.clone()).collect();
        if !document_edits.is_empty()
            && self
                .document
                .apply_edits(document_edits.clone(), kind)
                .is_err()
        {
            return false;
        }

        let cursors: Vec<(Cursor, bool)> = plans
            .iter()
            .enumerate()
            .map(|(index, plan)| {
                let cursor = if let Some(start) = starts.get(&index) {
                    Cursor::new(start + plan.anchor_rel, start + plan.position_rel)
                } else {
                    let anchor =
                        map_position(self.cursors[index].anchor(), &document_edits, Bias::Before);
                    let position =
                        map_position(self.cursors[index].position(), &document_edits, Bias::After)
                            + plan.advance;
                    Cursor::new(anchor, position)
                };
                (cursor, index == primary)
            })
            .collect();

        self.install_cursors(cursors);
        self.ensure_cursor_visible();
        true
    }

    fn apply_external_edits(
        &mut self,
        mut edits: Vec<TextEdit>,
        kind: EditKind,
        bias: Bias,
    ) -> bool {
        if edits.is_empty() {
            return false;
        }
        edits.sort_by_key(|edit| (edit.start, edit.end));
        if edits.windows(2).any(|pair| pair[1].start < pair[0].end) {
            return false;
        }

        let cursors = self.cursors.clone();
        let primary = self.primary;
        if self.document.apply_edits(edits.clone(), kind).is_err() {
            return false;
        }

        let next: Vec<(Cursor, bool)> = cursors
            .iter()
            .enumerate()
            .map(|(index, cursor)| {
                let anchor = map_position(cursor.anchor(), &edits, bias);
                let position = map_position(cursor.position(), &edits, bias);
                (Cursor::new(anchor, position), index == primary)
            })
            .collect();
        self.install_cursors(next);
        self.ensure_cursor_visible();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::Selection;
    use tavryne_buffer::Document;
    use tavryne_indent::{IndentOptions, language_profile};

    fn editor(text: &str) -> Editor {
        Editor::new(Document::new(text))
    }

    fn rust_editor(text: &str) -> Editor {
        Editor::with_profile(Document::new(text), language_profile("rust"))
    }

    fn type_text(editor: &mut Editor, text: &str) {
        for ch in text.chars() {
            editor.type_char(ch);
        }
    }

    #[test]
    fn typing_and_backspace_edit_the_document() {
        let mut editor = editor("");
        type_text(&mut editor, "hello");
        assert_eq!(editor.text(), "hello");
        assert_eq!(editor.primary_cursor().position(), 5);
        editor.backspace();
        assert_eq!(editor.text(), "hell");
    }

    #[test]
    fn typing_replaces_selections() {
        let mut editor = editor("hello world");
        editor.set_selection(0, 5);
        type_text(&mut editor, "goodbye");
        assert_eq!(editor.text(), "goodbye world");
    }

    #[test]
    fn multi_cursor_typing_inserts_everywhere() {
        let mut editor = editor("a\nb\nc");
        editor.set_cursor(0);
        editor.add_cursor(2);
        editor.add_cursor(4);
        type_text(&mut editor, "x");
        assert_eq!(editor.text(), "xa\nxb\nxc");
        assert_eq!(editor.cursor_count(), 3);
    }

    #[test]
    fn auto_closes_brackets_and_skips_closers() {
        let mut editor = editor("");
        type_text(&mut editor, "(");
        assert_eq!(editor.text(), "()");
        assert_eq!(editor.primary_cursor().position(), 1);
        editor.type_char(')');
        assert_eq!(editor.text(), "()");
        assert_eq!(editor.primary_cursor().position(), 2);
    }

    #[test]
    fn wraps_selections_in_pairs() {
        let mut editor = editor("value");
        editor.set_selection(0, 5);
        editor.type_char('"');
        assert_eq!(editor.text(), "\"value\"");
        assert_eq!(editor.selection(), Selection::new(1, 6));
    }

    #[test]
    fn quotes_are_not_auto_closed_mid_word() {
        let mut editor = editor("abc");
        editor.set_cursor(3);
        editor.type_char('\'');
        assert_eq!(editor.text(), "abc'");
    }

    #[test]
    fn newline_auto_indents_and_places_closing_braces() {
        let mut editor = rust_editor("fn main() {}");
        editor.set_cursor(11);
        editor.insert_newline();
        assert_eq!(editor.text(), "fn main() {\n    \n}");
        assert_eq!(editor.primary_cursor().position(), 16);

        let mut editor = rust_editor("if x {");
        editor.set_cursor(6);
        editor.insert_newline();
        assert_eq!(editor.text(), "if x {\n    ");
    }

    #[test]
    fn backspace_removes_indentation_to_previous_tab_stop() {
        let mut editor = editor("        value");
        editor.set_cursor(8);
        editor.backspace();
        assert_eq!(editor.text(), "    value");
        editor.backspace();
        assert_eq!(editor.text(), "value");
    }

    #[test]
    fn copy_line_up_keeps_the_caret_in_the_original() {
        let mut editor = editor("a\n  b\nc");
        editor.set_cursor(4);
        assert!(editor.copy_line_up());
        assert_eq!(editor.text(), "a\n  b\n  b\nc");
        assert_eq!(editor.primary_cursor().position(), 8);
    }

    #[test]
    fn insert_line_below_moves_the_caret_to_the_blank_line() {
        let mut editor = editor("a\n  b\nc");
        editor.set_cursor(4);
        assert!(editor.insert_line_below());
        assert_eq!(editor.text(), "a\n  b\n  \nc");
        assert_eq!(editor.primary_cursor().position(), 8);
    }

    #[test]
    fn insert_line_above_keeps_the_current_line_below() {
        let mut editor = editor("a\n  b\nc");
        editor.set_cursor(4);
        assert!(editor.insert_line_above());
        assert_eq!(editor.text(), "a\n  \n  b\nc");
        assert_eq!(editor.primary_cursor().position(), 4);
    }

    #[test]
    fn indent_and_outdent_lines() {
        let mut editor = editor("a\nb\nc");
        editor.set_selection(0, 5);
        editor.indent_lines();
        assert_eq!(editor.text(), "    a\n    b\n    c");
        editor.outdent_lines();
        assert_eq!(editor.text(), "a\nb\nc");
    }

    #[test]
    fn tab_inserts_to_the_next_stop() {
        let mut editor = editor("ab");
        editor.set_cursor(2);
        editor.insert_tab();
        assert_eq!(editor.text(), "ab  ");
        assert_eq!(editor.primary_cursor().position(), 4);
    }

    #[test]
    fn toggles_line_comments_for_every_selected_line() {
        let mut editor = rust_editor("fn main() {\n    let x = 1;\n}");
        editor.set_selection(0, 13);
        assert!(editor.toggle_comment());
        assert_eq!(editor.text(), "// fn main() {\n    // let x = 1;\n}");
        assert!(editor.toggle_comment());
        assert_eq!(editor.text(), "fn main() {\n    let x = 1;\n}");
    }

    #[test]
    fn toggles_block_comments_when_line_comments_are_unavailable() {
        let mut editor = Editor::with_profile(
            Document::new("body { color: red; }"),
            language_profile("css"),
        );
        editor.set_cursor(0);
        assert!(editor.toggle_comment());
        assert_eq!(editor.text(), "/* body { color: red; } */");
        assert!(editor.toggle_comment());
        assert_eq!(editor.text(), "body { color: red; }");
    }

    #[test]
    fn duplicates_and_deletes_lines() {
        let mut editor = editor("one\ntwo\nthree");
        editor.set_cursor(5);
        assert!(editor.duplicate_line());
        assert_eq!(editor.text(), "one\ntwo\ntwo\nthree");
        assert_eq!(editor.primary_cursor().position(), 9);

        assert!(editor.delete_line());
        assert_eq!(editor.text(), "one\ntwo\nthree");
    }

    #[test]
    fn deletes_the_last_line_without_leaving_a_trailing_newline() {
        let mut editor = editor("one\ntwo");
        editor.set_cursor(5);
        assert!(editor.delete_line());
        assert_eq!(editor.text(), "one");
    }

    #[test]
    fn moves_lines_up_and_down() {
        let mut editor = editor("one\ntwo\nthree");
        editor.set_cursor(5);
        assert!(editor.move_line_up());
        assert_eq!(editor.text(), "two\none\nthree");
        assert_eq!(editor.primary_cursor().position(), 1);

        assert!(editor.move_line_down());
        assert_eq!(editor.text(), "one\ntwo\nthree");
        assert_eq!(editor.primary_cursor().position(), 5);
    }

    #[test]
    fn multi_cursor_duplicate_and_delete() {
        let mut editor = editor("a\nb\nc");
        editor.set_cursor(0);
        editor.add_cursor(2);
        assert!(editor.duplicate_line());
        assert_eq!(editor.text(), "a\na\nb\nb\nc");

        editor.set_cursor(0);
        editor.add_cursor(4);
        assert!(editor.delete_line());
        assert_eq!(editor.text(), "a\nb\nc");
    }

    #[test]
    fn undo_groups_typing_and_redo_restores_it() {
        let mut editor = editor("");
        type_text(&mut editor, "hello");
        assert!(editor.undo());
        assert_eq!(editor.text(), "");
        assert!(editor.redo());
        assert_eq!(editor.text(), "hello");
    }

    #[test]
    fn paste_indents_following_lines() {
        let mut editor = editor("    ");
        editor.set_cursor(4);
        editor.insert_text("first\nsecond\n\nthird");
        assert_eq!(editor.text(), "    first\n    second\n\n    third");
    }

    #[test]
    fn cut_removes_selected_text() {
        let mut editor = editor("hello world");
        editor.set_selection(0, 6);
        assert_eq!(editor.cut().as_deref(), Some("hello "));
        assert_eq!(editor.text(), "world");
    }

    #[test]
    fn newline_after_colon_indents_python() {
        let mut editor =
            Editor::with_profile(Document::new("def run():"), language_profile("python"));
        editor.set_cursor(10);
        editor.insert_newline();
        assert_eq!(editor.text(), "def run():\n    ");
    }

    #[test]
    fn external_edits_move_cursors_and_are_undoable() {
        let mut editor = editor("one two three");
        editor.set_cursor(7);
        let edit = TextEdit::replace(4, 7, "TWO");
        assert!(editor.apply_text_edit(edit, EditKind::Other));
        assert_eq!(editor.text(), "one TWO three");
        assert_eq!(editor.primary_cursor().position(), 7);
        assert!(editor.undo());
        assert_eq!(editor.text(), "one two three");
    }

    #[test]
    fn respects_custom_indent_options() {
        let mut editor = Editor::with_options(
            Document::new("x"),
            language_profile("rust"),
            IndentOptions {
                tab_size: 2,
                insert_spaces: true,
                ..IndentOptions::default()
            },
        );
        editor.set_selection(0, 1);
        editor.indent_lines();
        assert_eq!(editor.text(), "  x");
    }
}
