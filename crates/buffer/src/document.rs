use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use ropey::Rope;

use crate::edit::{Change, EditKind, TextEdit};
use crate::error::{DocumentError, Result};

const TYPING_GROUP_WINDOW: Duration = Duration::from_millis(650);

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineEnding {
    #[default]
    Lf,
    CrLf,
    Cr,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
            Self::Cr => "\r",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
            Self::Cr => "CR",
        }
    }

    pub fn detect(text: &str) -> Self {
        let sample: String = text.chars().take(64 * 1024).collect();
        let bytes = sample.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            match bytes[index] {
                b'\r' => {
                    if bytes.get(index + 1) == Some(&b'\n') {
                        return Self::CrLf;
                    }
                    return Self::Cr;
                }
                b'\n' => return Self::Lf,
                _ => index += 1,
            }
        }
        Self::Lf
    }
}

/// A single source document.
///
/// The rope is the single source of truth for the text. All public offsets are
/// character offsets, which is what Ropey uses for `char_to_line`,
/// `line_to_char` and slicing. Character offsets are stable under UTF-8 edits
/// and avoid the byte/character confusion that commonly breaks editor engines.
#[derive(Debug)]
pub struct Document {
    rope: Rope,
    path: Option<PathBuf>,
    line_ending: LineEnding,
    revision: u64,
    saved_revision: u64,
    dirty: bool,
    undo: Vec<Change>,
    redo: Vec<Change>,
    last_edit: Option<(Instant, EditKind)>,
    dirty_from: Option<usize>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new("")
    }
}

impl Document {
    pub fn new(text: impl AsRef<str>) -> Self {
        let text = text.as_ref();
        let rope = Rope::from_str(text);
        let line_ending = LineEnding::detect(text);
        Self {
            rope,
            path: None,
            line_ending,
            revision: 0,
            saved_revision: 0,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            dirty_from: None,
        }
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|source| DocumentError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let text = String::from_utf8(bytes).map_err(|_| DocumentError::InvalidUtf8 {
            path: path.to_path_buf(),
        })?;
        let mut document = Self::new(text);
        document.path = Some(path.to_path_buf());
        Ok(document)
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn set_path(&mut self, path: impl Into<PathBuf>) {
        self.path = Some(path.into());
    }

    pub fn take_path(&mut self) -> Option<PathBuf> {
        self.path.take()
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    pub fn set_line_ending(&mut self, line_ending: LineEnding) {
        self.line_ending = line_ending;
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn saved_revision(&self) -> u64 {
        self.saved_revision
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty || self.revision != self.saved_revision
    }

    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
        self.dirty = false;
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn is_empty(&self) -> bool {
        self.rope.len_chars() == 0
    }

    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    pub fn text_for_save(&self) -> String {
        match self.line_ending {
            LineEnding::Lf => self.rope.to_string(),
            ending => {
                let mut out = String::with_capacity(self.rope.len_bytes() + 64);
                for (index, line) in self.rope.lines().enumerate() {
                    let raw = line.to_string();
                    let content = raw
                        .strip_suffix("\r\n")
                        .or_else(|| raw.strip_suffix('\n'))
                        .or_else(|| raw.strip_suffix('\r'))
                        .unwrap_or(&raw);
                    out.push_str(content);
                    if index + 1 < self.rope.len_lines()
                        || raw.ends_with('\n')
                        || raw.ends_with('\r')
                    {
                        out.push_str(ending.as_str());
                    }
                }
                out
            }
        }
    }

    pub fn char_at(&self, index: usize) -> Option<char> {
        if index < self.rope.len_chars() {
            Some(self.rope.char(index))
        } else {
            None
        }
    }

    pub fn slice(&self, start: usize, end: usize) -> String {
        let start = start.min(self.rope.len_chars());
        let end = end.min(self.rope.len_chars()).max(start);
        self.rope.slice(start..end).to_string()
    }

    pub fn line_count(&self) -> usize {
        self.rope.len_lines()
    }

    pub fn line_start(&self, line: usize) -> usize {
        let line = line.min(self.rope.len_lines().saturating_sub(1));
        self.rope.line_to_char(line)
    }

    /// Length of a line in characters, excluding its line ending.
    pub fn line_len_chars(&self, line: usize) -> usize {
        if line >= self.rope.len_lines() {
            return 0;
        }
        let raw = self.rope.line(line);
        let mut len = raw.len_chars();
        if len > 0 && raw.char(len - 1) == '\n' {
            len -= 1;
            if len > 0 && raw.char(len - 1) == '\r' {
                len -= 1;
            }
        } else if len > 0 && raw.char(len - 1) == '\r' {
            len -= 1;
        }
        len
    }

    pub fn line_end(&self, line: usize) -> usize {
        self.line_start(line) + self.line_len_chars(line)
    }

    pub fn line_text(&self, line: usize) -> String {
        if line >= self.rope.len_lines() {
            return String::new();
        }
        let raw = self.rope.line(line);
        let len = self.line_len_chars(line);
        raw.slice(0..len).to_string()
    }

    pub fn line_text_with_newline(&self, line: usize) -> String {
        if line >= self.rope.len_lines() {
            return String::new();
        }
        self.rope.line(line).to_string()
    }

    pub fn char_to_line(&self, index: usize) -> usize {
        let index = index.min(self.rope.len_chars());
        self.rope.char_to_line(index)
    }

    pub fn line_to_char(&self, line: usize) -> usize {
        self.line_start(line)
    }

    pub fn line_col(&self, index: usize) -> (usize, usize) {
        let index = index.min(self.rope.len_chars());
        let line = self.rope.char_to_line(index);
        let col = index - self.rope.line_to_char(line);
        (line, col)
    }

    pub fn offset_of_line_col(&self, line: usize, col: usize) -> usize {
        let line = line.min(self.rope.len_lines().saturating_sub(1));
        let start = self.rope.line_to_char(line);
        let max_col = self.line_len_chars(line);
        start + col.min(max_col)
    }

    pub fn is_line_empty(&self, line: usize) -> bool {
        self.line_len_chars(line) == 0
    }

    pub fn take_dirty_from(&mut self) -> Option<usize> {
        self.dirty_from.take()
    }

    pub fn mark_dirty_from(&mut self, char_index: usize) {
        let line = self.char_to_line(char_index);
        self.dirty_from = Some(match self.dirty_from {
            Some(existing) => existing.min(line),
            None => line,
        });
    }

    pub fn insert(&mut self, index: usize, text: impl Into<String>) -> Result<()> {
        self.apply_edits([TextEdit::insert(index, text)], EditKind::Other)
    }

    pub fn remove(&mut self, start: usize, end: usize) -> Result<()> {
        self.apply_edits([TextEdit::remove(start, end)], EditKind::Other)
    }

    pub fn replace(&mut self, start: usize, end: usize, text: impl Into<String>) -> Result<()> {
        self.apply_edits([TextEdit::replace(start, end, text)], EditKind::Other)
    }

    /// Apply a set of non-overlapping edits as one undoable transaction.
    pub fn apply_edits(
        &mut self,
        edits: impl IntoIterator<Item = TextEdit>,
        kind: EditKind,
    ) -> Result<()> {
        let mut edits: Vec<TextEdit> = edits.into_iter().filter(|edit| !edit.is_empty()).collect();
        if edits.is_empty() {
            return Ok(());
        }
        edits.sort_by_key(|edit| edit.start);

        let len = self.rope.len_chars();
        let mut previous_end = 0;
        for edit in &edits {
            if edit.end < edit.start || edit.end > len {
                return Err(DocumentError::OutOfBounds {
                    start: edit.start,
                    end: edit.end,
                    len,
                });
            }
            if edit.start < previous_end {
                return Err(DocumentError::OverlappingEdits);
            }
            previous_end = edit.end;
        }

        let first_line = self.char_to_line(edits[0].start);

        let mut inverse = Vec::with_capacity(edits.len());
        let mut delta: isize = 0;
        for edit in &edits {
            let removed = self.rope.slice(edit.start..edit.end).to_string();
            let final_start = (edit.start as isize + delta).max(0) as usize;
            let inserted_len = edit.inserted_len();
            inverse.push(TextEdit {
                start: final_start,
                end: final_start + inserted_len,
                text: removed,
            });
            delta += inserted_len as isize - edit.removed_len() as isize;
        }

        self.apply_raw(&edits);

        let now = Instant::now();
        let mut grouped = false;
        if let Some((last_at, last_kind)) = self.last_edit {
            if last_kind == kind && now.duration_since(last_at) <= TYPING_GROUP_WINDOW {
                grouped = self.try_group(kind, &edits, &inverse);
            }
        }

        if !grouped {
            self.undo.push(Change::new(edits, inverse));
            self.redo.clear();
        }
        self.last_edit = Some((now, kind));
        self.revision += 1;
        self.dirty = true;
        self.dirty_from = Some(match self.dirty_from {
            Some(existing) => existing.min(first_line),
            None => first_line,
        });
        Ok(())
    }

    fn try_group(&mut self, kind: EditKind, edits: &[TextEdit], inverse: &[TextEdit]) -> bool {
        if edits.len() != 1 || inverse.len() != 1 {
            return false;
        }
        let Some(last) = self.undo.last_mut() else {
            return false;
        };
        if last.forward.len() != 1 || last.inverse.len() != 1 {
            return false;
        }

        match kind {
            EditKind::Typing => {
                let previous = &last.forward[0];
                let next = &edits[0];
                if previous.is_insertion()
                    && next.is_insertion()
                    && previous.start + previous.inserted_len() == next.start
                {
                    last.forward[0].text.push_str(&next.text);
                    last.inverse[0].end += next.inserted_len();
                    last.timestamp = Instant::now();
                    return true;
                }
            }
            EditKind::Backspace => {
                let previous = &last.forward[0];
                let next = &edits[0];
                if previous.is_removal()
                    && next.is_removal()
                    && next.end == previous.start
                    && !last.inverse[0].text.is_empty()
                {
                    let combined = format!("{}{}", inverse[0].text, last.inverse[0].text);
                    last.forward[0].start = next.start;
                    last.inverse[0].start = next.start;
                    last.inverse[0].end = next.start;
                    last.inverse[0].text = combined;
                    last.timestamp = Instant::now();
                    return true;
                }
            }
            EditKind::Other => {}
        }
        false
    }

    fn apply_raw(&mut self, edits: &[TextEdit]) {
        for edit in edits.iter().rev() {
            if edit.start < edit.end {
                self.rope.remove(edit.start..edit.end);
            }
            if !edit.text.is_empty() {
                self.rope.insert(edit.start, &edit.text);
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(change) = self.undo.pop() else {
            return false;
        };
        let first_line = change
            .inverse
            .first()
            .map(|edit| self.char_to_line(edit.start))
            .unwrap_or(0);
        self.apply_raw(&change.inverse);
        self.redo.push(change);
        self.revision += 1;
        self.dirty = true;
        self.dirty_from = Some(match self.dirty_from {
            Some(existing) => existing.min(first_line),
            None => first_line,
        });
        self.last_edit = None;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(change) = self.redo.pop() else {
            return false;
        };
        let first_line = change
            .forward
            .first()
            .map(|edit| self.char_to_line(edit.start))
            .unwrap_or(0);
        self.apply_raw(&change.forward);
        self.undo.push(change);
        self.revision += 1;
        self.dirty = true;
        self.dirty_from = Some(match self.dirty_from {
            Some(existing) => existing.min(first_line),
            None => first_line,
        });
        self.last_edit = None;
        true
    }

    pub fn clear_history(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.last_edit = None;
    }

    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    /// Save to the current path, or return an error when the document is
    /// untitled. The write is atomic on Unix: a temporary file in the same
    /// directory is fsynced and then renamed over the destination.
    pub fn save(&mut self) -> Result<PathBuf> {
        let Some(path) = self.path.clone() else {
            return Err(DocumentError::PlainIo(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "document has no path",
            )));
        };
        self.save_as(path.clone())?;
        Ok(path)
    }

    pub fn save_as(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }

        let text = self.text_for_save();
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
        let dir = parent.unwrap_or_else(|| Path::new("."));
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("tavryne-document");
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = dir.join(format!(
            ".{file_name}.tavryne-{}-{counter}.tmp",
            std::process::id()
        ));

        let result = (|| -> std::io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_path)?;
            file.write_all(text.as_bytes())?;
            file.flush()?;
            file.sync_all()?;
            drop(file);

            #[cfg(windows)]
            if path.exists() {
                let _ = fs::remove_file(path);
            }
            fs::rename(&temp_path, path)?;
            if let Some(parent) = parent {
                if let Ok(directory) = File::open(parent) {
                    let _ = directory.sync_all();
                }
            }
            Ok(())
        })();

        if let Err(error) = result {
            let _ = fs::remove_file(&temp_path);
            return Err(DocumentError::Io {
                path: path.to_path_buf(),
                source: error,
            });
        }

        self.path = Some(path.to_path_buf());
        self.mark_saved();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_remove_and_undo() {
        let mut doc = Document::new("hello");
        doc.insert(5, " world").unwrap();
        assert_eq!(doc.text(), "hello world");
        doc.remove(5, 11).unwrap();
        assert_eq!(doc.text(), "hello");
        assert!(doc.undo());
        assert_eq!(doc.text(), "hello world");
        assert!(doc.undo());
        assert_eq!(doc.text(), "hello");
        assert!(!doc.undo());
    }

    #[test]
    fn redo_restores_edits() {
        let mut doc = Document::new("abc");
        doc.insert(1, "X").unwrap();
        assert_eq!(doc.text(), "aXbc");
        assert!(doc.undo());
        assert_eq!(doc.text(), "abc");
        assert!(doc.redo());
        assert_eq!(doc.text(), "aXbc");
    }

    #[test]
    fn typing_is_grouped() {
        let mut doc = Document::new("");
        for (index, ch) in "hello".chars().enumerate() {
            doc.apply_edits([TextEdit::insert(index, ch.to_string())], EditKind::Typing)
                .unwrap();
        }
        assert_eq!(doc.text(), "hello");
        assert_eq!(doc.undo_len(), 1);
        assert!(doc.undo());
        assert_eq!(doc.text(), "");
    }

    #[test]
    fn multiple_edits_apply_and_undo() {
        let mut doc = Document::new("abcdef");
        doc.apply_edits(
            [TextEdit::replace(0, 1, "A"), TextEdit::replace(3, 4, "D")],
            EditKind::Other,
        )
        .unwrap();
        assert_eq!(doc.text(), "AbcDef");
        assert!(doc.undo());
        assert_eq!(doc.text(), "abcdef");
    }

    #[test]
    fn line_helpers_strip_line_endings() {
        let doc = Document::new("one\r\ntwo\r\n");
        assert_eq!(doc.line_text(0), "one");
        assert_eq!(doc.line_text(1), "two");
        assert_eq!(doc.line_text_with_newline(0), "one\r\n");
        assert_eq!(doc.line_count(), 3);
        assert_eq!(doc.line_len_chars(0), 3);
    }

    #[test]
    fn line_col_round_trip() {
        let doc = Document::new("alpha\nbeta\ngamma");
        for (offset, ch) in doc.text().chars().enumerate() {
            let (line, col) = doc.line_col(offset);
            assert_eq!(
                doc.offset_of_line_col(line, col),
                offset,
                "offset {offset} {ch}"
            );
        }
    }

    #[test]
    fn unicode_offsets_are_characters() {
        let mut doc = Document::new("aé🙂z");
        assert_eq!(doc.len_chars(), 4);
        doc.insert(3, "!").unwrap();
        assert_eq!(doc.text(), "aé🙂!z");
        assert_eq!(doc.line_col(4), (0, 4));
    }

    #[test]
    fn atomic_save_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.rs");
        let mut doc = Document::new("fn main() {}\n");
        doc.set_path(&path);
        doc.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "fn main() {}\n");
        assert!(!doc.is_dirty());
    }

    #[test]
    fn dirty_state_tracks_edits_and_saves() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.txt");
        let mut doc = Document::new("x");
        assert!(!doc.is_dirty());
        doc.insert(1, "y").unwrap();
        assert!(doc.is_dirty());
        doc.set_path(&path);
        doc.save().unwrap();
        assert!(!doc.is_dirty());
    }

    #[test]
    fn rejects_overlapping_edits() {
        let mut doc = Document::new("abcdef");
        let error = doc
            .apply_edits(
                [TextEdit::remove(1, 3), TextEdit::remove(2, 4)],
                EditKind::Other,
            )
            .unwrap_err();
        assert!(matches!(error, DocumentError::OverlappingEdits));
    }

    #[test]
    fn preserves_crlf_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("crlf.txt");
        let mut doc = Document::new("a\r\nb\r\n");
        doc.insert(1, "X").unwrap();
        doc.set_path(&path);
        doc.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "aX\r\nb\r\n");
    }
}
