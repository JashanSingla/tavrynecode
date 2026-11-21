use crate::selection::Selection;

/// A caret with an optional selection anchor and a remembered goal column.
///
/// All offsets are character offsets into the document. The goal column is
/// stored in visual columns so moving up and down through lines with tabs or
/// wide characters keeps the caret in a stable horizontal position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    position: usize,
    anchor: usize,
    goal_column: Option<usize>,
}

impl Cursor {
    pub fn caret(position: usize) -> Self {
        Self {
            position,
            anchor: position,
            goal_column: None,
        }
    }

    pub fn new(anchor: usize, position: usize) -> Self {
        Self {
            position,
            anchor,
            goal_column: None,
        }
    }

    pub fn position(self) -> usize {
        self.position
    }

    pub fn anchor(self) -> usize {
        self.anchor
    }

    pub fn selection(self) -> Selection {
        Selection::new(self.anchor, self.position)
    }

    pub fn has_selection(self) -> bool {
        self.anchor != self.position
    }

    pub fn start(self) -> usize {
        self.anchor.min(self.position)
    }

    pub fn end(self) -> usize {
        self.anchor.max(self.position)
    }

    pub fn goal_column(self) -> Option<usize> {
        self.goal_column
    }

    pub fn set_goal_column(&mut self, column: usize) {
        self.goal_column = Some(column);
    }

    pub fn clear_goal_column(&mut self) {
        self.goal_column = None;
    }

    pub fn set_position(&mut self, position: usize) {
        self.position = position;
        self.goal_column = None;
    }

    pub fn set_anchor(&mut self, anchor: usize) {
        self.anchor = anchor;
    }

    pub fn move_to(&mut self, position: usize) {
        self.position = position;
        self.anchor = position;
        self.goal_column = None;
    }

    pub fn select_to(&mut self, position: usize) {
        self.position = position;
        self.goal_column = None;
    }

    pub fn collapse_to_start(&mut self) {
        let start = self.start();
        self.move_to(start);
    }

    pub fn collapse_to_end(&mut self) {
        let end = self.end();
        self.move_to(end);
    }

    /// Clamp both ends to the current document length after an edit or undo.
    pub fn clamp(&mut self, len: usize) {
        self.position = self.position.min(len);
        self.anchor = self.anchor.min(len);
    }
}

impl Default for Cursor {
    fn default() -> Self {
        Self::caret(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_selection_direction() {
        let cursor = Cursor::new(8, 2);
        assert!(cursor.has_selection());
        assert_eq!(cursor.start(), 2);
        assert_eq!(cursor.end(), 8);
        assert_eq!(cursor.selection(), Selection::new(2, 8));
    }

    #[test]
    fn clamping_preserves_anchor() {
        let mut cursor = Cursor::new(20, 30);
        cursor.clamp(12);
        assert_eq!(cursor.anchor(), 12);
        assert_eq!(cursor.position(), 12);
    }
}
