use alacritty_terminal::grid::Dimensions;
use portable_pty::PtySize;

/// Minimum columns Alacritty accepts.
pub const MIN_COLUMNS: usize = 2;
/// Minimum visible rows.
pub const MIN_ROWS: usize = 1;

/// The visible size of a terminal in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalSize {
    pub columns: usize,
    pub rows: usize,
    pub pixel_width: u16,
    pub pixel_height: u16,
}

impl TerminalSize {
    pub fn new(columns: usize, rows: usize) -> Self {
        Self {
            columns: columns.max(MIN_COLUMNS),
            rows: rows.max(MIN_ROWS),
            pixel_width: 0,
            pixel_height: 0,
        }
    }

    pub fn with_pixels(mut self, width: u16, height: u16) -> Self {
        self.pixel_width = width;
        self.pixel_height = height;
        self
    }

    /// Clamp to the minimum dimensions the emulator supports.
    pub fn clamped(self) -> Self {
        Self {
            columns: self.columns.max(MIN_COLUMNS),
            rows: self.rows.max(MIN_ROWS),
            ..self
        }
    }

    pub fn pty_size(self) -> PtySize {
        let size = self.clamped();
        PtySize {
            rows: size.rows.min(u16::MAX as usize) as u16,
            cols: size.columns.min(u16::MAX as usize) as u16,
            pixel_width: size.pixel_width,
            pixel_height: size.pixel_height,
        }
    }
}

impl Default for TerminalSize {
    fn default() -> Self {
        Self::new(80, 24)
    }
}

impl Dimensions for TerminalSize {
    fn total_lines(&self) -> usize {
        self.rows.max(MIN_ROWS)
    }

    fn screen_lines(&self) -> usize {
        self.rows.max(MIN_ROWS)
    }

    fn columns(&self) -> usize {
        self.columns.max(MIN_COLUMNS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_to_supported_minimums() {
        let size = TerminalSize::new(0, 0);
        assert_eq!(size.columns, MIN_COLUMNS);
        assert_eq!(size.rows, MIN_ROWS);
        assert_eq!(Dimensions::columns(&size), MIN_COLUMNS);
        assert_eq!(Dimensions::screen_lines(&size), MIN_ROWS);
    }

    #[test]
    fn converts_to_pty_dimensions() {
        let size = TerminalSize::new(120, 40).with_pixels(960, 800);
        let pty = size.pty_size();
        assert_eq!(pty.cols, 120);
        assert_eq!(pty.rows, 40);
        assert_eq!(pty.pixel_width, 960);
        assert_eq!(pty.pixel_height, 800);
    }
}
