use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::{Cell, Flags};
use std::path::PathBuf;

pub use alacritty_terminal::vte::ansi::{CursorShape, NamedColor};

use alacritty_terminal::vte::ansi::Color;

/// A terminal colour, independent of any renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalColor {
    Named(NamedColor),
    Indexed(u8),
    Rgb { r: u8, g: u8, b: u8 },
}

impl From<Color> for TerminalColor {
    fn from(color: Color) -> Self {
        match color {
            Color::Named(named) => Self::Named(named),
            Color::Indexed(index) => Self::Indexed(index),
            Color::Spec(rgb) => Self::Rgb {
                r: rgb.r,
                g: rgb.g,
                b: rgb.b,
            },
        }
    }
}

/// Character attributes needed by the renderer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CellStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub dim: bool,
    pub inverse: bool,
    pub hidden: bool,
}

/// One cell of the visible terminal grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalCell {
    /// The cell's text, including combining characters. Empty for the spacer
    /// cell that follows a wide character.
    pub text: String,
    pub fg: TerminalColor,
    pub bg: TerminalColor,
    pub style: CellStyle,
    pub wide: bool,
    pub wide_spacer: bool,
    /// URI attached with an OSC 8 hyperlink sequence.
    pub hyperlink: Option<String>,
}

impl Default for TerminalCell {
    fn default() -> Self {
        Self {
            text: " ".to_string(),
            fg: TerminalColor::Named(NamedColor::Foreground),
            bg: TerminalColor::Named(NamedColor::Background),
            style: CellStyle::default(),
            wide: false,
            wide_spacer: false,
            hyperlink: None,
        }
    }
}

impl TerminalCell {
    fn from_cell(cell: &Cell) -> Self {
        let flags = cell.flags;
        let wide_spacer =
            flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER);
        let mut text = String::new();
        if !wide_spacer {
            text.push(cell.c);
            if let Some(zerowidth) = cell.zerowidth() {
                text.extend(zerowidth);
            }
        }

        Self {
            text,
            fg: cell.fg.into(),
            bg: cell.bg.into(),
            style: CellStyle {
                bold: flags.contains(Flags::BOLD),
                italic: flags.contains(Flags::ITALIC),
                underline: flags.intersects(Flags::ALL_UNDERLINES),
                strikethrough: flags.contains(Flags::STRIKEOUT),
                dim: flags.contains(Flags::DIM),
                inverse: flags.contains(Flags::INVERSE),
                hidden: flags.contains(Flags::HIDDEN),
            },
            wide: flags.contains(Flags::WIDE_CHAR),
            wide_spacer,
            hyperlink: cell.hyperlink().map(|link| link.uri().to_string()),
        }
    }
}

/// The cursor position within the visible snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalCursor {
    pub row: usize,
    pub column: usize,
    pub shape: CursorShape,
    pub blinking: bool,
}

/// A render-ready view of the visible terminal screen.
///
/// The UI draws this without holding the terminal lock. Snapshots are cheap
/// enough to build once per frame and make terminal rendering testable without
/// a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalSnapshot {
    pub columns: usize,
    pub rows: usize,
    pub cells: Vec<TerminalCell>,
    pub cursor: Option<TerminalCursor>,
    pub display_offset: usize,
    pub alternate_screen: bool,
    pub title: String,
    /// The directory the shell reported, falling back to the spawn directory.
    pub cwd: Option<PathBuf>,
}

impl TerminalSnapshot {
    pub fn blank(columns: usize, rows: usize) -> Self {
        let columns = columns.max(1);
        let rows = rows.max(1);
        Self {
            columns,
            rows,
            cells: vec![TerminalCell::default(); columns * rows],
            cursor: None,
            display_offset: 0,
            alternate_screen: false,
            title: String::new(),
            cwd: None,
        }
    }

    pub(crate) fn from_term<T: EventListener>(
        term: &Term<T>,
        title: String,
        cwd: Option<PathBuf>,
    ) -> Self {
        let columns = term.columns().max(1);
        let rows = term.screen_lines().max(1);
        let content = term.renderable_content();
        let display_offset = content.display_offset;
        let cursor = content.cursor;
        let mode = content.mode;

        let mut cells = vec![TerminalCell::default(); columns * rows];
        for indexed in content.display_iter {
            let row = indexed.point.line.0 + display_offset as i32;
            let column = indexed.point.column.0;
            if row < 0 || column >= columns {
                continue;
            }
            let row = row as usize;
            if row >= rows {
                continue;
            }
            cells[row * columns + column] = TerminalCell::from_cell(indexed.cell);
        }

        let cursor = {
            let row = cursor.point.line.0 + display_offset as i32;
            if row >= 0 && (row as usize) < rows && cursor.shape != CursorShape::Hidden {
                Some(TerminalCursor {
                    row: row as usize,
                    column: cursor.point.column.0.min(columns - 1),
                    shape: cursor.shape,
                    blinking: term.cursor_style().blinking,
                })
            } else {
                None
            }
        };

        Self {
            columns,
            rows,
            cells,
            cursor,
            display_offset,
            alternate_screen: mode.contains(alacritty_terminal::term::TermMode::ALT_SCREEN),
            title,
            cwd,
        }
    }

    pub fn cell(&self, row: usize, column: usize) -> Option<&TerminalCell> {
        if row >= self.rows || column >= self.columns {
            return None;
        }
        self.cells.get(row * self.columns + column)
    }

    pub fn row(&self, row: usize) -> Option<&[TerminalCell]> {
        if row >= self.rows {
            return None;
        }
        self.cells.get(row * self.columns..(row + 1) * self.columns)
    }

    /// The visible text with trailing spaces removed from each line.
    pub fn text(&self) -> String {
        let mut output = String::new();
        for row in 0..self.rows {
            if row > 0 {
                output.push('\n');
            }
            if let Some(cells) = self.row(row) {
                let line: String = cells.iter().map(|cell| cell.text.as_str()).collect();
                output.push_str(line.trim_end());
            }
        }
        output
    }

    pub fn contains(&self, needle: &str) -> bool {
        self.text().contains(needle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_snapshot_has_expected_dimensions() {
        let snapshot = TerminalSnapshot::blank(80, 24);
        assert_eq!(snapshot.columns, 80);
        assert_eq!(snapshot.rows, 24);
        assert_eq!(snapshot.cells.len(), 80 * 24);
        assert_eq!(snapshot.cell(0, 0).unwrap().text, " ");
        assert!(snapshot.cell(24, 0).is_none());
        assert!(snapshot.cell(0, 80).is_none());
    }

    #[test]
    fn text_trims_trailing_spaces_per_line() {
        let mut snapshot = TerminalSnapshot::blank(4, 2);
        snapshot.cells[0].text = "a".to_string();
        snapshot.cells[1].text = "b".to_string();
        snapshot.cells[4].text = "c".to_string();
        assert_eq!(snapshot.text(), "ab\nc");
        assert!(snapshot.contains("ab"));
    }

    #[test]
    fn colors_convert_from_alacritty() {
        assert_eq!(
            TerminalColor::from(Color::Named(NamedColor::Red)),
            TerminalColor::Named(NamedColor::Red)
        );
        assert_eq!(
            TerminalColor::from(Color::Indexed(42)),
            TerminalColor::Indexed(42)
        );
        assert_eq!(
            TerminalColor::from(Color::Spec(alacritty_terminal::vte::ansi::Rgb {
                r: 1,
                g: 2,
                b: 3
            })),
            TerminalColor::Rgb { r: 1, g: 2, b: 3 }
        );
    }
}
