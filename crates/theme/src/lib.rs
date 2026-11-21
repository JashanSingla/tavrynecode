//! Semantic theme tokens for Tavryne Code.
//!
//! Widgets never invent colours. They ask for a semantic token such as
//! `background`, `accent` or `syntax.keyword`, which keeps every surface of the
//! application consistent and makes instant theme switching possible.

mod builtin;
mod color;
mod manager;
mod theme;

pub use color::{Color, ColorParseError};
pub use manager::{ThemeError, ThemeManager};
pub use theme::{DEFAULT_THEME_NAME, FontSettings, SyntaxColors, Theme, ThemeMeta, UiColors};
