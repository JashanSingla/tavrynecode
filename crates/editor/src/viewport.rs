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
    cursor_padding: usize,
    scroll_past_end: bool,
}

impl Viewport {
    pub fn new(visible_lines: usize) -> Self {
        Self {
            top_line: 0,
            visible_lines: visible_lines.max(1),
            left_column: 0,
            cursor_padding: 0,
            scroll_past_end: false,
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

    pub fn set_cursor_padding(&mut self, lines: usize) {
        self.cursor_padding = lines;
    }

    pub fn cursor_padding(&self) -> usize {
        self.cursor_padding
    }

    pub fn set_scroll_past_end(&mut self, enabled: bool) {
        self.scroll_past_end = enabled;
    }

    pub fn scroll_past_end(&self) -> bool {
        self.scroll_past_end
    }

    pub fn set_top_line(&mut self, line: usize) {
        self.top_line = line;
    }

    pub fn scroll_lines(&mut self, delta: isize) {
        self.top_line = (self.top_line as isize + delta).max(0) as usize;
    }

    /// Scroll just enough to make `line` visible, keeping the configured
    /// number of context lines above and below it.
    pub fn ensure_line_visible(&mut self, line: usize) {
        let padding = self
            .cursor_padding
            .min(self.visible_lines.saturating_sub(1) / 2);
        if line < self.top_line + padding {
            self.top_line = line.saturating_sub(padding);
        } else if line + padding >= self.top_line + self.visible_lines {
            self.top_line = (line + padding + 1).saturating_sub(self.visible_lines);
        }
    }

    /// Center `line` in the viewport when possible.
    pub fn center_on_line(&mut self, line: usize) {
        self.top_line = line.saturating_sub(self.visible_lines / 2);
    }

    pub fn scroll_to_top(&mut self) {
        self.top_line = 0;
    }

    /// Highest top line the viewport may show. With scroll-past-end the last
    /// half-screen stays reachable as blank rows.
    pub fn max_top(&self, line_count: usize) -> usize {
        let base = line_count.saturating_sub(self.visible_lines);
        if self.scroll_past_end {
            base + self.visible_lines / 2
        } else {
            base
        }
    }

    /// Clamp the scroll offset after the document shrinks.
    pub fn clamp(&mut self, line_count: usize) {
        self.top_line = self.top_line.min(self.max_top(line_count));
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

    #[test]
    fn cursor_padding_keeps_context_around_the_caret() {
        let mut viewport = Viewport::new(10);
        viewport.set_cursor_padding(3);
        viewport.ensure_line_visible(5);
        assert_eq!(viewport.top_line(), 0);
        viewport.ensure_line_visible(15);
        assert_eq!(viewport.top_line(), 9);
        viewport.ensure_line_visible(9);
        assert_eq!(viewport.top_line(), 6);
    }

    #[test]
    fn scroll_past_end_adds_half_a_screen() {
        let mut viewport = Viewport::new(10);
        assert_eq!(viewport.max_top(20), 10);
        viewport.set_scroll_past_end(true);
        assert_eq!(viewport.max_top(20), 15);
        viewport.set_top_line(50);
        viewport.clamp(20);
        assert_eq!(viewport.top_line(), 15);
    }
}
