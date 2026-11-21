/// Vertical scroll state for the editor viewport.
///
/// The editor core tracks line visibility; the UI translates this into pixels.
/// Keeping it here lets caret visibility and page motions be tested without a
/// window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Viewport {
    top_line: usize,
    visible_lines: usize,
    left_column: usize,
}

impl Viewport {
    pub fn new(visible_lines: usize) -> Self {
        Self {
            top_line: 0,
            visible_lines: visible_lines.max(1),
            left_column: 0,
        }
    }

    pub fn top_line(&self) -> usize {
        self.top_line
    }

    pub fn visible_lines(&self) -> usize {
        self.visible_lines
    }

    pub fn left_column(&self) -> usize {
        self.left_column
    }

    pub fn set_visible_lines(&mut self, visible_lines: usize) {
        self.visible_lines = visible_lines.max(1);
    }

    pub fn set_left_column(&mut self, column: usize) {
        self.left_column = column;
    }

    pub fn set_top_line(&mut self, line: usize) {
        self.top_line = line;
    }

    pub fn scroll_lines(&mut self, delta: isize) {
        self.top_line = (self.top_line as isize + delta).max(0) as usize;
    }

    /// Scroll just enough to make `line` visible.
    pub fn ensure_line_visible(&mut self, line: usize) {
        if line < self.top_line {
            self.top_line = line;
        } else if line >= self.top_line + self.visible_lines {
            self.top_line = line + 1 - self.visible_lines;
        }
    }

    /// Center `line` in the viewport when possible.
    pub fn center_on_line(&mut self, line: usize) {
        self.top_line = line.saturating_sub(self.visible_lines / 2);
    }

    pub fn scroll_to_top(&mut self) {
        self.top_line = 0;
    }

    /// Clamp the scroll offset after the document shrinks.
    pub fn clamp(&mut self, line_count: usize) {
        let max_top = line_count.saturating_sub(self.visible_lines);
        self.top_line = self.top_line.min(max_top);
    }

    pub fn page_lines(&self) -> usize {
        self.visible_lines.saturating_sub(1).max(1)
    }
}

impl Default for Viewport {
    fn default() -> Self {
        Self::new(40)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensures_lines_below_are_visible() {
        let mut viewport = Viewport::new(10);
        viewport.ensure_line_visible(25);
        assert_eq!(viewport.top_line(), 16);
        viewport.ensure_line_visible(3);
        assert_eq!(viewport.top_line(), 3);
    }

    #[test]
    fn scrolling_never_goes_negative() {
        let mut viewport = Viewport::new(10);
        viewport.scroll_lines(-5);
        assert_eq!(viewport.top_line(), 0);
        viewport.scroll_lines(4);
        assert_eq!(viewport.top_line(), 4);
    }

    #[test]
    fn clamps_after_document_shrinks() {
        let mut viewport = Viewport::new(10);
        viewport.set_top_line(50);
        viewport.clamp(20);
        assert_eq!(viewport.top_line(), 10);
    }
}
