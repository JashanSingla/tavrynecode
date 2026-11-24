use std::path::Path;

use tavryne_buffer::{Document, DocumentError};
use tavryne_indent::{IndentEngine, IndentOptions, LanguageProfile, profile_for_path};

use crate::bracket::{BracketMatch, matching_bracket};
use crate::cursor::Cursor;
use crate::find::{FindMatch, FindOptions, FindState};
use crate::movement::{Motion, apply_motion, move_vertical, visual_column};
use crate::selection::Selection;
use crate::viewport::Viewport;

/// Per-editor behaviour that is not part of the indentation profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorSettings {
    pub auto_close_brackets: bool,
    pub auto_close_quotes: bool,
    /// Lines kept visible above and below the caret.
    pub cursor_padding: usize,
    /// Leave blank rows below the last line.
    pub scroll_past_end: bool,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            auto_close_brackets: true,
            auto_close_quotes: true,
            cursor_padding: 0,
            scroll_past_end: false,
        }
    }
}

/// The editor engine: document plus carets, selection, search and viewport.
///
/// This type has no dependency on egui or any windowing system. The UI reads
/// snapshots and calls methods here; it never edits text directly.
pub struct Editor {
    pub(crate) document: Document,
    pub(crate) cursors: Vec<Cursor>,
    pub(crate) primary: usize,
    pub(crate) indent: IndentEngine,
    pub(crate) viewport: Viewport,
    pub(crate) find: FindState,
    pub(crate) settings: EditorSettings,
}

impl Editor {
    pub fn new(document: Document) -> Self {
        Self::with_profile(document, LanguageProfile::PLAIN)
    }

    pub fn with_profile(document: Document, profile: LanguageProfile) -> Self {
        Self::with_options(document, profile, IndentOptions::default())
    }

    pub fn with_options(
        document: Document,
        profile: LanguageProfile,
        options: IndentOptions,
    ) -> Self {
        let mut editor = Self {
            document,
            cursors: vec![Cursor::caret(0)],
            primary: 0,
            indent: IndentEngine::new(options, profile),
            viewport: Viewport::default(),
            find: FindState::new(),
            settings: EditorSettings::default(),
        };
        editor.ensure_cursor_valid();
        editor
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, DocumentError> {
        let path = path.as_ref();
        let document = Document::open(path)?;
        Ok(Self::with_profile(document, profile_for_path(path)))
    }

    // Document access -----------------------------------------------------

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn document_mut(&mut self) -> &mut Document {
        &mut self.document
    }

    pub fn text(&self) -> String {
        self.document.text()
    }

    pub fn line_count(&self) -> usize {
        self.document.line_count()
    }

    pub fn line_text(&self, line: usize) -> String {
        self.document.line_text(line)
    }

    pub fn revision(&self) -> u64 {
        self.document.revision()
    }

    pub fn is_dirty(&self) -> bool {
        self.document.is_dirty()
    }

    pub fn path(&self) -> Option<&Path> {
        self.document.path()
    }

    pub fn save(&mut self) -> Result<std::path::PathBuf, DocumentError> {
        self.document.save()
    }

    pub fn save_as(&mut self, path: impl AsRef<Path>) -> Result<(), DocumentError> {
        self.document.save_as(path)
    }

    pub fn language_profile(&self) -> LanguageProfile {
        self.indent.profile()
    }

    pub fn set_language_profile(&mut self, profile: LanguageProfile) {
        self.indent = self.indent.clone().with_profile(profile);
    }

    pub fn indent_options(&self) -> &IndentOptions {
        self.indent.options()
    }

    pub fn set_indent_options(&mut self, options: IndentOptions) {
        self.indent.set_options(options);
    }

    pub fn indent_engine(&self) -> &IndentEngine {
        &self.indent
    }

    pub fn settings(&self) -> EditorSettings {
        self.settings
    }

    pub fn set_settings(&mut self, settings: EditorSettings) {
        self.settings = settings;
        self.viewport.set_cursor_padding(settings.cursor_padding);
        self.viewport.set_scroll_past_end(settings.scroll_past_end);
    }

    // Cursor access -------------------------------------------------------

    pub fn cursors(&self) -> &[Cursor] {
        &self.cursors
    }

    pub fn primary_cursor(&self) -> Cursor {
        self.cursors[self.primary]
    }

    pub fn primary_index(&self) -> usize {
        self.primary
    }

    pub fn cursor_count(&self) -> usize {
        self.cursors.len()
    }

    pub fn selection(&self) -> Selection {
        self.primary_cursor().selection()
    }

    pub fn set_cursor(&mut self, position: usize) {
        let position = position.min(self.document.len_chars());
        self.install_cursors(vec![(Cursor::caret(position), true)]);
        self.ensure_cursor_visible();
    }

    pub fn set_selection(&mut self, anchor: usize, head: usize) {
        let length = self.document.len_chars();
        let anchor = anchor.min(length);
        let head = head.min(length);
        self.install_cursors(vec![(Cursor::new(anchor, head), true)]);
        self.ensure_cursor_visible();
    }

    pub fn select(&mut self, selection: Selection) {
        self.set_selection(selection.start, selection.end);
    }

    pub fn add_cursor(&mut self, position: usize) {
        let position = position.min(self.document.len_chars());
        let mut cursors: Vec<(Cursor, bool)> =
            self.cursors.iter().map(|cursor| (*cursor, false)).collect();
        cursors.push((Cursor::caret(position), true));
        self.install_cursors(cursors);
        self.ensure_cursor_visible();
    }

    pub fn collapse_cursors(&mut self) {
        let primary = self.primary_cursor();
        self.install_cursors(vec![(primary, true)]);
    }

    pub fn add_cursor_above(&mut self) -> bool {
        self.add_cursor_vertical(-1)
    }

    pub fn add_cursor_below(&mut self) -> bool {
        self.add_cursor_vertical(1)
    }

    fn add_cursor_vertical(&mut self, delta: isize) -> bool {
        let primary = self.primary_cursor();
        let (line, _) = self.document.line_col(primary.position());
        let target = line as isize + delta;
        if target < 0 || target as usize >= self.document.line_count() {
            return false;
        }
        let goal = primary
            .goal_column()
            .unwrap_or_else(|| visual_column(&self.document, primary.position(), self.tab_width()));
        let position = move_vertical(
            &self.document,
            primary.position(),
            delta,
            goal,
            self.tab_width(),
        );
        let mut cursor = Cursor::caret(position);
        cursor.set_goal_column(goal);

        let mut cursors: Vec<(Cursor, bool)> = self
            .cursors
            .iter()
            .map(|existing| (*existing, false))
            .collect();
        cursors.push((cursor, true));
        self.install_cursors(cursors);
        self.ensure_cursor_visible();
        true
    }

    pub fn select_all(&mut self) {
        self.install_cursors(vec![(Cursor::new(0, self.document.len_chars()), true)]);
        self.ensure_cursor_visible();
    }

    pub fn select_word(&mut self) {
        let cursors = self.cursors.clone();
        let primary = self.primary;
        let next: Vec<(Cursor, bool)> = cursors
            .iter()
            .enumerate()
            .map(|(index, cursor)| {
                let (start, end) = crate::movement::word_range(&self.document, cursor.position());
                (Cursor::new(start, end), index == primary)
            })
            .collect();
        self.install_cursors(next);
        self.ensure_cursor_visible();
    }

    pub fn select_line(&mut self) {
        let cursors = self.cursors.clone();
        let primary = self.primary;
        let next: Vec<(Cursor, bool)> = cursors
            .iter()
            .enumerate()
            .map(|(index, cursor)| {
                let selection = cursor.selection().line_range(&self.document);
                (
                    Cursor::new(selection.start, selection.end),
                    index == primary,
                )
            })
            .collect();
        self.install_cursors(next);
        self.ensure_cursor_visible();
    }

    // Movement ------------------------------------------------------------

    pub fn move_cursor(&mut self, motion: Motion) {
        self.move_cursors(motion, false);
    }

    pub fn extend_selection(&mut self, motion: Motion) {
        self.move_cursors(motion, true);
    }

    pub fn move_cursors(&mut self, motion: Motion, extend: bool) {
        self.normalize_cursors();
        let page = self.viewport.page_lines();
        let tab_width = self.tab_width();
        let primary = self.primary;
        let cursors = self.cursors.clone();
        let next: Vec<(Cursor, bool)> = cursors
            .iter()
            .enumerate()
            .map(|(index, cursor)| {
                (
                    apply_motion(&self.document, *cursor, motion, extend, page, tab_width),
                    index == primary,
                )
            })
            .collect();
        self.install_cursors(next);
        self.ensure_cursor_visible();
    }

    pub fn move_line_up(&mut self) -> bool {
        self.shift_lines(false)
    }

    pub fn move_line_down(&mut self) -> bool {
        self.shift_lines(true)
    }

    // Clipboard -----------------------------------------------------------

    pub fn selected_text(&self) -> Option<String> {
        let mut parts = Vec::new();
        for cursor in &self.cursors {
            if cursor.has_selection() {
                parts.push(self.document.slice(cursor.start(), cursor.end()));
            }
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("\n"))
        }
    }

    pub fn copy(&self) -> Option<String> {
        self.selected_text()
    }

    pub fn cut(&mut self) -> Option<String> {
        let text = self.selected_text()?;
        self.delete_selection();
        Some(text)
    }

    // Search --------------------------------------------------------------

    pub fn find_state(&self) -> &FindState {
        &self.find
    }

    pub fn find_state_mut(&mut self) -> &mut FindState {
        &mut self.find
    }

    pub fn set_find_query(&mut self, query: impl Into<String>) {
        self.find.set_query(query);
    }

    pub fn set_find_options(&mut self, options: FindOptions) {
        self.find.set_options(options);
    }

    pub fn find_matches(&mut self) -> &[FindMatch] {
        self.find.ensure(&self.document);
        self.find.matches()
    }

    pub fn find_next(&mut self) -> Option<FindMatch> {
        self.find.ensure(&self.document);
        let from = self.primary_cursor().end();
        let index = self.find.index_from(from)?;
        self.find.set_current_index(Some(index));
        let found = *self.find.matches().get(index)?;
        self.set_selection(found.start, found.end);
        Some(found)
    }

    pub fn find_previous(&mut self) -> Option<FindMatch> {
        self.find.ensure(&self.document);
        let from = self.primary_cursor().start();
        let index = self.find.index_before(from)?;
        self.find.set_current_index(Some(index));
        let found = *self.find.matches().get(index)?;
        self.set_selection(found.start, found.end);
        Some(found)
    }

    pub fn replace_current(&mut self, replacement: &str) -> bool {
        self.find.ensure(&self.document);
        let index = self
            .find
            .current_index()
            .or_else(|| self.find.index_at(self.primary_cursor().start()));
        let Some(index) = index else {
            return false;
        };
        let Some(found) = self.find.matches().get(index).copied() else {
            return false;
        };
        let replacement = self.expand_replacement(found, replacement);
        let length = replacement.chars().count();
        let edit = tavryne_buffer::TextEdit::replace(found.start, found.end, replacement);
        if self
            .document
            .apply_edits([edit], tavryne_buffer::EditKind::Other)
            .is_err()
        {
            return false;
        }
        self.find.invalidate();
        self.set_cursor(found.start + length);
        self.find_next();
        true
    }

    pub fn replace_all(&mut self, replacement: &str) -> usize {
        self.find.ensure(&self.document);
        let matches = self.find.matches().to_vec();
        if matches.is_empty() {
            return 0;
        }
        let edits: Vec<tavryne_buffer::TextEdit> = matches
            .iter()
            .map(|found| {
                let text = self.expand_replacement(*found, replacement);
                tavryne_buffer::TextEdit::replace(found.start, found.end, text)
            })
            .collect();
        let count = edits.len();
        if self
            .document
            .apply_edits(edits, tavryne_buffer::EditKind::Other)
            .is_err()
        {
            return 0;
        }
        self.find.invalidate();
        self.clamp_cursors();
        self.ensure_cursor_visible();
        count
    }

    fn expand_replacement(&self, found: FindMatch, replacement: &str) -> String {
        if !self.find.options().regex {
            return replacement.to_string();
        }
        let Some(regex) = self.find.regex() else {
            return replacement.to_string();
        };
        let text = self.document.text();
        let rope = self.document.rope();
        let start = rope.char_to_byte(found.start);
        let end = rope.char_to_byte(found.end);
        if let Some(captures) = regex.captures_at(&text, start) {
            if let Some(whole) = captures.get(0) {
                if whole.start() == start && whole.end() == end {
                    let mut expanded = String::new();
                    captures.expand(replacement, &mut expanded);
                    return expanded;
                }
            }
        }
        replacement.to_string()
    }

    // Brackets ------------------------------------------------------------

    pub fn matching_brackets(&self) -> Option<BracketMatch> {
        matching_bracket(&self.document, self.primary_cursor().position())
    }

    // Viewport ------------------------------------------------------------

    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    pub fn viewport_mut(&mut self) -> &mut Viewport {
        &mut self.viewport
    }

    pub fn ensure_cursor_visible(&mut self) {
        let line = self.document.char_to_line(self.primary_cursor().position());
        self.viewport.ensure_line_visible(line);
    }

    pub fn scroll_to_cursor(&mut self) {
        let line = self.document.char_to_line(self.primary_cursor().position());
        self.viewport.center_on_line(line);
    }

    pub fn tab_width(&self) -> usize {
        self.indent.tab_size()
    }

    // Undo / redo ---------------------------------------------------------

    pub fn undo(&mut self) -> bool {
        if !self.document.undo() {
            return false;
        }
        self.after_history_change();
        true
    }

    pub fn redo(&mut self) -> bool {
        if !self.document.redo() {
            return false;
        }
        self.after_history_change();
        true
    }

    pub fn can_undo(&self) -> bool {
        self.document.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.document.can_redo()
    }

    fn after_history_change(&mut self) {
        self.clamp_cursors();
        self.find.invalidate();
        self.viewport.clamp(self.document.line_count());
        self.ensure_cursor_visible();
    }

    // Internal helpers ----------------------------------------------------

    pub(crate) fn newline(&self) -> &'static str {
        self.document.line_ending().as_str()
    }

    pub(crate) fn normalize_cursors(&mut self) {
        let cursors: Vec<(Cursor, bool)> = self
            .cursors
            .iter()
            .enumerate()
            .map(|(index, cursor)| (*cursor, index == self.primary))
            .collect();
        self.install_cursors(cursors);
    }

    pub(crate) fn clamp_cursors(&mut self) {
        let length = self.document.len_chars();
        for cursor in &mut self.cursors {
            cursor.clamp(length);
        }
        self.normalize_cursors();
    }

    fn ensure_cursor_valid(&mut self) {
        if self.cursors.is_empty() {
            self.cursors.push(Cursor::caret(0));
            self.primary = 0;
        }
        self.primary = self.primary.min(self.cursors.len() - 1);
        self.clamp_cursors();
    }

    /// Sort, merge overlapping selections and clamp to the document.
    pub(crate) fn install_cursors(&mut self, cursors: Vec<(Cursor, bool)>) {
        let length = self.document.len_chars();
        let mut entries: Vec<(Cursor, bool)> = cursors
            .into_iter()
            .map(|(mut cursor, primary)| {
                cursor.clamp(length);
                (cursor, primary)
            })
            .collect();
        if entries.is_empty() {
            entries.push((Cursor::caret(0), true));
        }
        entries.sort_by_key(|(cursor, _)| (cursor.start(), cursor.end()));

        let mut merged: Vec<(Cursor, bool)> = Vec::with_capacity(entries.len());
        for (cursor, primary) in entries {
            if let Some((last, last_primary)) = merged.last_mut() {
                let last_selection = last.selection();
                let selection = cursor.selection();
                let touches = selection.start < last_selection.end
                    || (selection.start == last_selection.end
                        && (selection.is_empty() || last_selection.is_empty()));
                if touches {
                    let start = last_selection.start.min(selection.start);
                    let end = last_selection.end.max(selection.end);
                    last.set_anchor(start);
                    last.set_position(end);
                    *last_primary = *last_primary || primary;
                    continue;
                }
            }
            merged.push((cursor, primary));
        }

        self.primary = merged.iter().position(|(_, primary)| *primary).unwrap_or(0);
        self.cursors = merged.into_iter().map(|(cursor, _)| cursor).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movement::Motion;

    fn editor(text: &str) -> Editor {
        Editor::new(Document::new(text))
    }

    #[test]
    fn settings_reach_the_viewport() {
        let mut editor = editor("a\nb");
        editor.set_settings(EditorSettings {
            cursor_padding: 4,
            scroll_past_end: true,
            ..EditorSettings::default()
        });
        assert_eq!(editor.viewport().cursor_padding(), 4);
        assert!(editor.viewport().scroll_past_end());
    }

    #[test]
    fn starts_with_a_single_caret() {
        let editor = editor("hello");
        assert_eq!(editor.cursor_count(), 1);
        assert_eq!(editor.primary_cursor().position(), 0);
        assert!(!editor.primary_cursor().has_selection());
    }

    #[test]
    fn selection_is_normalized() {
        let mut editor = editor("hello world");
        editor.set_selection(8, 2);
        assert_eq!(editor.selection(), Selection::new(2, 8));
    }

    #[test]
    fn add_cursor_above_and_below_uses_goal_column() {
        let mut editor = editor("abcdef\nabc\nabcdef");
        editor.set_cursor(3);
        assert!(editor.add_cursor_below());
        assert_eq!(editor.cursor_count(), 2);
        assert_eq!(editor.primary_cursor().position(), 10);
        assert!(editor.add_cursor_below());
        assert_eq!(editor.primary_cursor().position(), 14);
    }

    #[test]
    fn select_word_and_line_expand_the_selection() {
        let mut editor = editor("hello world\nsecond line");
        editor.set_cursor(2);
        editor.select_word();
        assert_eq!(editor.selection(), Selection::new(0, 5));

        editor.select_line();
        assert_eq!(editor.selection(), Selection::new(0, 12));
    }

    #[test]
    fn movement_merges_carets_that_meet() {
        let mut editor = editor("abc");
        editor.set_cursor(0);
        editor.add_cursor(1);
        assert_eq!(editor.cursor_count(), 2);
        editor.move_cursor(Motion::Left);
        assert_eq!(editor.cursor_count(), 1);
        assert_eq!(editor.primary_cursor().position(), 0);
    }

    #[test]
    fn find_next_wraps_and_selects() {
        let mut editor = editor("one two one");
        editor.set_find_query("one");
        let first = editor.find_next().unwrap();
        assert_eq!(first, FindMatch::new(0, 3));
        let second = editor.find_next().unwrap();
        assert_eq!(second, FindMatch::new(8, 11));
        let wrapped = editor.find_next().unwrap();
        assert_eq!(wrapped, FindMatch::new(0, 3));
    }

    #[test]
    fn replace_all_replaces_every_match() {
        let mut editor = editor("cat cat cat");
        editor.set_find_query("cat");
        let replaced = editor.replace_all("dog");
        assert_eq!(replaced, 3);
        assert_eq!(editor.text(), "dog dog dog");
    }

    #[test]
    fn regex_replace_expands_capture_groups() {
        let mut editor = editor("let a = 1;\nlet b = 2;");
        editor.set_find_query(r"let (\w+) = (\d+);");
        editor.set_find_options(FindOptions {
            regex: true,
            ..FindOptions::default()
        });
        editor.replace_all("const $1: i32 = $2;");
        assert_eq!(editor.text(), "const a: i32 = 1;\nconst b: i32 = 2;");
    }

    #[test]
    fn bracket_matching_follows_the_caret() {
        let mut editor = editor("fn main() {}");
        editor.set_cursor(10);
        let matched = editor.matching_brackets().unwrap();
        assert_eq!(matched.open, 10);
        assert_eq!(matched.close, 11);
    }
}
