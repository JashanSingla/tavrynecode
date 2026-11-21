use tavryne_buffer::Document;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthChar;

use crate::cursor::Cursor;

/// A single caret motion, independent of any key binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    PageUp,
    PageDown,
    LineStart,
    SmartLineStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
}

/// Previous grapheme boundary, crossing line boundaries.
pub fn prev_grapheme(document: &Document, position: usize) -> usize {
    if position == 0 {
        return 0;
    }
    let (line, column) = document.line_col(position);
    if column == 0 {
        return document.line_end(line.saturating_sub(1));
    }

    let text = document.line_text(line);
    let mut boundary = 0;
    for (byte_index, _) in text.grapheme_indices(true) {
        let index = text[..byte_index].chars().count();
        if index >= column {
            break;
        }
        boundary = index;
    }
    document.line_start(line) + boundary
}

/// Next grapheme boundary, crossing line boundaries.
pub fn next_grapheme(document: &Document, position: usize) -> usize {
    let length = document.len_chars();
    if position >= length {
        return length;
    }
    let (line, column) = document.line_col(position);
    let text = document.line_text(line);
    let line_length = text.chars().count();
    if column >= line_length {
        let next_line = line + 1;
        if next_line < document.line_count() {
            return document.line_start(next_line);
        }
        return length;
    }

    for (byte_index, _) in text.grapheme_indices(true) {
        let index = text[..byte_index].chars().count();
        if index > column {
            return document.line_start(line) + index;
        }
    }
    document.line_start(line) + line_length
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Whitespace,
    Word,
    Punctuation,
}

fn classify(ch: char) -> CharClass {
    if ch.is_whitespace() {
        CharClass::Whitespace
    } else if ch.is_alphanumeric() || ch == '_' {
        CharClass::Word
    } else {
        CharClass::Punctuation
    }
}

fn class_at(document: &Document, position: usize) -> Option<CharClass> {
    document.char_at(position).map(classify)
}

/// Move to the end of the next word-like run.
pub fn word_right(document: &Document, position: usize) -> usize {
    let length = document.len_chars();
    if position >= length {
        return length;
    }

    let mut index = position;
    let mut class = class_at(document, index).unwrap_or(CharClass::Whitespace);
    if class == CharClass::Whitespace {
        while index < length && class_at(document, index) == Some(CharClass::Whitespace) {
            index += 1;
        }
        if index >= length {
            return length;
        }
        class = class_at(document, index).unwrap_or(CharClass::Whitespace);
    }
    while index < length && class_at(document, index) == Some(class) {
        index += 1;
    }
    index
}

/// Move to the start of the previous word-like run.
pub fn word_left(document: &Document, position: usize) -> usize {
    if position == 0 {
        return 0;
    }

    let mut index = position;
    let mut class = document
        .char_at(index - 1)
        .map(classify)
        .unwrap_or(CharClass::Whitespace);
    if class == CharClass::Whitespace {
        while index > 0 && class_at(document, index - 1) == Some(CharClass::Whitespace) {
            index -= 1;
        }
        if index == 0 {
            return 0;
        }
        class = document
            .char_at(index - 1)
            .map(classify)
            .unwrap_or(CharClass::Whitespace);
    }
    while index > 0 && class_at(document, index - 1) == Some(class) {
        index -= 1;
    }
    index
}

/// The word-like range around `position`.
///
/// A caret at the end of a word selects that word. Whitespace and punctuation
/// runs are selected as their own units, which matches how double-click
/// selection usually behaves in a code editor.
pub fn word_range(document: &Document, position: usize) -> (usize, usize) {
    let length = document.len_chars();
    if length == 0 {
        return (0, 0);
    }
    let position = position.min(length);
    let anchor = if position < length {
        position
    } else {
        position - 1
    };
    let Some(class) = document.char_at(anchor).map(classify) else {
        return (position, position);
    };

    let mut start = anchor;
    while start > 0 && document.char_at(start - 1).map(classify) == Some(class) {
        start -= 1;
    }
    let mut end = anchor + 1;
    while end < length && document.char_at(end).map(classify) == Some(class) {
        end += 1;
    }
    (start, end)
}

/// Visual column of a character offset, expanding tabs and wide characters.
pub fn visual_column(document: &Document, position: usize, tab_width: usize) -> usize {
    let (line, column) = document.line_col(position);
    let text = document.line_text(line);
    let tab_width = tab_width.max(1);
    let mut visual = 0;
    for ch in text.chars().take(column) {
        visual += char_width(ch, visual, tab_width);
    }
    visual
}

fn char_width(ch: char, column: usize, tab_width: usize) -> usize {
    match ch {
        '\t' => tab_width - (column % tab_width),
        _ => ch.width().unwrap_or(0).max(1),
    }
}

/// Character column whose visual column is closest to `target` without
/// passing it. A target inside a tab or wide character snaps before it.
pub fn column_for_visual(line: &str, target: usize, tab_width: usize) -> usize {
    let tab_width = tab_width.max(1);
    let mut visual = 0;
    for (index, ch) in line.chars().enumerate() {
        if visual >= target {
            return index;
        }
        let width = char_width(ch, visual, tab_width);
        if visual + width > target {
            return index;
        }
        visual += width;
    }
    line.chars().count()
}

/// Move vertically while preserving the visual goal column.
pub fn move_vertical(
    document: &Document,
    position: usize,
    line_delta: isize,
    goal_column: usize,
    tab_width: usize,
) -> usize {
    let (line, _) = document.line_col(position);
    let last_line = document.line_count().saturating_sub(1);
    let target_line = (line as isize + line_delta).clamp(0, last_line as isize) as usize;
    let text = document.line_text(target_line);
    let column = column_for_visual(&text, goal_column, tab_width);
    document.offset_of_line_col(target_line, column)
}

fn line_start_position(document: &Document, position: usize, smart: bool) -> usize {
    let line = document.char_to_line(position);
    let start = document.line_start(line);
    if !smart {
        return start;
    }
    let text = document.line_text(line);
    let indentation = text.chars().take_while(|ch| ch.is_whitespace()).count();
    let first_non_whitespace = start + indentation;
    if position != first_non_whitespace {
        first_non_whitespace
    } else {
        start
    }
}

/// Apply a motion to a cursor, extending the selection when requested.
pub fn apply_motion(
    document: &Document,
    cursor: Cursor,
    motion: Motion,
    extend: bool,
    page_lines: usize,
    tab_width: usize,
) -> Cursor {
    let mut goal = None;
    let position = match motion {
        Motion::Left => prev_grapheme(document, cursor.position()),
        Motion::Right => next_grapheme(document, cursor.position()),
        Motion::WordLeft => word_left(document, cursor.position()),
        Motion::WordRight => word_right(document, cursor.position()),
        Motion::Up => {
            let goal_column = cursor
                .goal_column()
                .unwrap_or_else(|| visual_column(document, cursor.position(), tab_width));
            goal = Some(goal_column);
            move_vertical(document, cursor.position(), -1, goal_column, tab_width)
        }
        Motion::Down => {
            let goal_column = cursor
                .goal_column()
                .unwrap_or_else(|| visual_column(document, cursor.position(), tab_width));
            goal = Some(goal_column);
            move_vertical(document, cursor.position(), 1, goal_column, tab_width)
        }
        Motion::PageUp => {
            let goal_column = cursor
                .goal_column()
                .unwrap_or_else(|| visual_column(document, cursor.position(), tab_width));
            goal = Some(goal_column);
            move_vertical(
                document,
                cursor.position(),
                -(page_lines.max(1) as isize),
                goal_column,
                tab_width,
            )
        }
        Motion::PageDown => {
            let goal_column = cursor
                .goal_column()
                .unwrap_or_else(|| visual_column(document, cursor.position(), tab_width));
            goal = Some(goal_column);
            move_vertical(
                document,
                cursor.position(),
                page_lines.max(1) as isize,
                goal_column,
                tab_width,
            )
        }
        Motion::LineStart => line_start_position(document, cursor.position(), false),
        Motion::SmartLineStart => line_start_position(document, cursor.position(), true),
        Motion::LineEnd => {
            let line = document.char_to_line(cursor.position());
            document.line_end(line)
        }
        Motion::DocumentStart => 0,
        Motion::DocumentEnd => document.len_chars(),
    };

    let mut moved = if extend {
        Cursor::new(cursor.anchor(), position)
    } else {
        Cursor::caret(position)
    };
    if let Some(goal) = goal {
        moved.set_goal_column(goal);
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(text: &str) -> Document {
        Document::new(text)
    }

    #[test]
    fn grapheme_movement_respects_combining_marks() {
        let document = document("e\u{301}x");
        assert_eq!(next_grapheme(&document, 0), 2);
        assert_eq!(next_grapheme(&document, 2), 3);
        assert_eq!(prev_grapheme(&document, 3), 2);
        assert_eq!(prev_grapheme(&document, 2), 0);
    }

    #[test]
    fn grapheme_movement_crosses_lines() {
        let document = document("one\ntwo\n");
        assert_eq!(next_grapheme(&document, 3), 4);
        assert_eq!(prev_grapheme(&document, 4), 3);
        assert_eq!(next_grapheme(&document, 7), 8);
    }

    #[test]
    fn word_movement_skips_whitespace_and_punctuation() {
        let document = document("fn main() { value_1 }");
        assert_eq!(word_right(&document, 0), 2);
        assert_eq!(word_right(&document, 3), 7);
        assert_eq!(word_right(&document, 7), 9);
        assert_eq!(word_left(&document, 19), 12);
        assert_eq!(word_left(&document, 10), 7);
    }

    #[test]
    fn vertical_movement_preserves_visual_goal() {
        let document = document("abcdef\nab\nabcdef");
        let cursor = Cursor::caret(4);
        let down = apply_motion(&document, cursor, Motion::Down, false, 10, 4);
        assert_eq!(down.position(), 9);
        assert_eq!(down.goal_column(), Some(4));
        let down_again = apply_motion(&document, down, Motion::Down, false, 10, 4);
        assert_eq!(down_again.position(), 14);
    }

    #[test]
    fn smart_home_toggles_between_indent_and_column_zero() {
        let document = document("    indented");
        let cursor = Cursor::caret(10);
        let first = apply_motion(&document, cursor, Motion::SmartLineStart, false, 10, 4);
        assert_eq!(first.position(), 4);
        let second = apply_motion(&document, first, Motion::SmartLineStart, false, 10, 4);
        assert_eq!(second.position(), 0);
    }

    #[test]
    fn extends_selection_in_place() {
        let document = document("hello world");
        let cursor = Cursor::caret(0);
        let selected = apply_motion(&document, cursor, Motion::WordRight, true, 10, 4);
        assert_eq!(selected.anchor(), 0);
        assert_eq!(selected.position(), 5);
        assert!(selected.has_selection());
    }

    #[test]
    fn word_range_selects_words_whitespace_and_punctuation() {
        let document = document("fn main() {}");
        assert_eq!(word_range(&document, 0), (0, 2));
        assert_eq!(word_range(&document, 2), (2, 3));
        assert_eq!(word_range(&document, 7), (7, 9));
        assert_eq!(word_range(&document, 10), (10, 12));
    }

    #[test]
    fn wide_characters_occupy_two_columns() {
        let document = document("日本語\nabc");
        assert_eq!(visual_column(&document, 3, 4), 6);
        assert_eq!(column_for_visual("日本語", 3, 4), 1);
    }
}
