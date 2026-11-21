use std::time::Instant;

/// A single text replacement expressed in character (not byte) offsets.
///
/// `start..end` is the range that is removed from the document and `text` is
/// what replaces it. An insertion is a replacement with `start == end`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

impl TextEdit {
    pub fn insert(start: usize, text: impl Into<String>) -> Self {
        Self {
            start,
            end: start,
            text: text.into(),
        }
    }

    pub fn remove(start: usize, end: usize) -> Self {
        Self {
            start,
            end,
            text: String::new(),
        }
    }

    pub fn replace(start: usize, end: usize, text: impl Into<String>) -> Self {
        Self {
            start,
            end,
            text: text.into(),
        }
    }

    pub fn inserted_len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn removed_len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub fn is_insertion(&self) -> bool {
        self.start == self.end && !self.text.is_empty()
    }

    pub fn is_removal(&self) -> bool {
        self.start != self.end && self.text.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end && self.text.is_empty()
    }
}

/// How an edit was produced. Used to coalesce typing and backspacing into a
/// single undo step without coalescing unrelated edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    Typing,
    Backspace,
    Other,
}

/// One undoable transaction.
///
/// `forward` edits are in the coordinate space of the document before the
/// change. `inverse` edits are in the coordinate space after the change.
#[derive(Debug, Clone)]
pub struct Change {
    pub forward: Vec<TextEdit>,
    pub inverse: Vec<TextEdit>,
    pub timestamp: Instant,
}

impl Change {
    pub fn new(forward: Vec<TextEdit>, inverse: Vec<TextEdit>) -> Self {
        Self {
            forward,
            inverse,
            timestamp: Instant::now(),
        }
    }
}

/// Minimal edit that turns `old` into `new`, expressed as a single replacement.
///
/// This is used by the formatting engine and by callers that want to preserve
/// undo granularity and cursor position when replacing a whole document.
pub fn diff_text(old: &str, new: &str) -> Option<TextEdit> {
    if old == new {
        return None;
    }

    let old_chars: Vec<char> = old.chars().collect();
    let new_chars: Vec<char> = new.chars().collect();

    let mut prefix = 0;
    while prefix < old_chars.len()
        && prefix < new_chars.len()
        && old_chars[prefix] == new_chars[prefix]
    {
        prefix += 1;
    }

    let mut suffix = 0;
    while suffix < old_chars.len().saturating_sub(prefix)
        && suffix < new_chars.len().saturating_sub(prefix)
        && old_chars[old_chars.len() - 1 - suffix] == new_chars[new_chars.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let old_end = old_chars.len() - suffix;
    let new_end = new_chars.len() - suffix;
    Some(TextEdit {
        start: prefix,
        end: old_end,
        text: new_chars[prefix..new_end].iter().collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_detects_insertion() {
        let edit = diff_text("hello world", "hello brave world").unwrap();
        assert_eq!(edit.start, 6);
        assert_eq!(edit.end, 6);
        assert_eq!(edit.text, "brave ");
    }

    #[test]
    fn diff_detects_replacement() {
        let edit = diff_text("let x = 1;", "let x = 42;").unwrap();
        assert_eq!(edit.start, 8);
        assert_eq!(edit.end, 9);
        assert_eq!(edit.text, "42");
    }

    #[test]
    fn diff_handles_unicode() {
        let edit = diff_text("héllo", "héllo wörld").unwrap();
        assert_eq!(edit.start, 5);
        assert_eq!(edit.text, " wörld");
    }

    #[test]
    fn diff_returns_none_for_equal_text() {
        assert!(diff_text("same", "same").is_none());
    }
}
