use std::ops::Range;

/// A normalized text selection in character offsets.
///
/// `start` is always less than or equal to `end`, regardless of the direction
/// the user dragged. Direction is preserved separately by [`crate::Cursor`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub start: usize,
    pub end: usize,
}

impl Selection {
    pub fn new(anchor: usize, head: usize) -> Self {
        Self {
            start: anchor.min(head),
            end: anchor.max(head),
        }
    }

    pub fn caret(position: usize) -> Self {
        Self {
            start: position,
            end: position,
        }
    }

    pub fn is_empty(self) -> bool {
        self.start == self.end
    }

    pub fn len(self) -> usize {
        self.end - self.start
    }

    pub fn range(self) -> Range<usize> {
        self.start..self.end
    }

    pub fn contains(self, position: usize) -> bool {
        position >= self.start && position < self.end
    }

    /// The selection that covers whole lines touched by `self`.
    pub fn line_range(self, document: &tavryne_buffer::Document) -> Selection {
        let first = document.char_to_line(self.start);
        let last = document.char_to_line(self.end.saturating_sub(1).max(self.start));
        let start = document.line_start(first);
        let end = if last + 1 < document.line_count() {
            document.line_start(last + 1)
        } else {
            document.len_chars()
        };
        Selection { start, end }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_reversed_ranges() {
        let selection = Selection::new(9, 3);
        assert_eq!(selection.start, 3);
        assert_eq!(selection.end, 9);
        assert_eq!(selection.len(), 6);
        assert!(!selection.is_empty());
    }

    #[test]
    fn carets_are_empty() {
        let selection = Selection::caret(4);
        assert!(selection.is_empty());
        assert_eq!(selection.range(), 4..4);
    }
}
