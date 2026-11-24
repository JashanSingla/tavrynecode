use serde::{Deserialize, Serialize};

use crate::color::Color;

pub const DEFAULT_THEME_NAME: &str = "Tavryne Obsidian";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeMeta {
    pub name: String,
    pub author: String,
    /// One-line description shown in the theme picker.
    #[serde(default)]
    pub note: String,
}

impl Default for ThemeMeta {
    fn default() -> Self {
        Self {
            name: "Tavryne Midnight".to_string(),
            author: "Tavryne".to_string(),
            note: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiColors {
    pub background: Color,
    pub sidebar: Color,
    pub editor: Color,
    pub panel: Color,
    pub panel2: Color,
    pub border: Color,
    pub foreground: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_secondary: Color,
    pub success: Color,
    pub error: Color,
    pub warning: Color,
    pub info: Color,
    pub selection: Color,
    pub selection_inactive: Color,
    pub cursor: Color,
    pub line_highlight: Color,
    pub active_line_number: Color,
    pub scrollbar: Color,
    pub scrollbar_hover: Color,
    pub tab_active: Color,
    pub tab_inactive: Color,
    pub input_background: Color,
    pub menu_background: Color,
    pub menu_hover: Color,
    pub overlay: Color,
    pub terminal_background: Color,
    pub terminal_foreground: Color,
    pub terminal_cursor: Color,
    pub terminal_selection: Color,
    pub terminal_ansi: [Color; 16],
}

impl Default for UiColors {
    fn default() -> Self {
        Self {
            background: Color::rgb(0x10, 0x11, 0x14),
            sidebar: Color::rgb(0x15, 0x17, 0x1B),
            editor: Color::rgb(0x10, 0x11, 0x14),
            panel: Color::rgb(0x17, 0x19, 0x1F),
            panel2: Color::rgb(0x1B, 0x1E, 0x24),
            border: Color::rgb(0x28, 0x2B, 0x32),
            foreground: Color::rgb(0xE5, 0xE7, 0xEB),
            muted: Color::rgb(0x85, 0x8B, 0x98),
            accent: Color::rgb(0x98, 0x75, 0xFF),
            accent_secondary: Color::rgb(0x6D, 0x8D, 0xFF),
            success: Color::rgb(0x65, 0xC9, 0x95),
            error: Color::rgb(0xF0, 0x71, 0x78),
            warning: Color::rgb(0xFF, 0xCB, 0x6B),
            info: Color::rgb(0x6D, 0x8D, 0xFF),
            selection: Color::rgb(0x2C, 0x26, 0x48),
            selection_inactive: Color::rgb(0x22, 0x20, 0x32),
            cursor: Color::rgb(0x98, 0x75, 0xFF),
            line_highlight: Color::rgb(0x15, 0x16, 0x1B),
            active_line_number: Color::rgb(0xE5, 0xE7, 0xEB),
            scrollbar: Color::rgb(0x2E, 0x31, 0x39),
            scrollbar_hover: Color::rgb(0x3C, 0x40, 0x4A),
            tab_active: Color::rgb(0x10, 0x11, 0x14),
            tab_inactive: Color::rgb(0x15, 0x17, 0x1B),
            input_background: Color::rgb(0x1B, 0x1E, 0x24),
            menu_background: Color::rgb(0x1A, 0x1C, 0x22),
            menu_hover: Color::rgb(0x25, 0x22, 0x36),
            overlay: Color::rgba(0, 0, 0, 160),
            terminal_background: Color::rgb(0x17, 0x19, 0x1F),
            terminal_foreground: Color::rgb(0xE5, 0xE7, 0xEB),
            terminal_cursor: Color::rgb(0x98, 0x75, 0xFF),
            terminal_selection: Color::rgb(0x2C, 0x26, 0x48),
            terminal_ansi: [
                Color::rgb(0x1A, 0x1C, 0x22),
                Color::rgb(0xF0, 0x71, 0x78),
                Color::rgb(0x65, 0xC9, 0x95),
                Color::rgb(0xFF, 0xCB, 0x6B),
                Color::rgb(0x6D, 0x8D, 0xFF),
                Color::rgb(0xC7, 0x92, 0xEA),
                Color::rgb(0x89, 0xDD, 0xEB),
                Color::rgb(0xE5, 0xE7, 0xEB),
                Color::rgb(0x4A, 0x4E, 0x59),
                Color::rgb(0xFF, 0x9C, 0xA1),
                Color::rgb(0x9B, 0xE8, 0xBD),
                Color::rgb(0xFF, 0xE0, 0x99),
                Color::rgb(0x9D, 0xB2, 0xFF),
                Color::rgb(0xE0, 0xB8, 0xFF),
                Color::rgb(0xB8, 0xF0, 0xF8),
                Color::rgb(0xFF, 0xFF, 0xFF),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyntaxColors {
    pub keyword: Color,
    pub string: Color,
    pub function: Color,
    pub number: Color,
    pub comment: Color,
    #[serde(rename = "type")]
    pub type_: Color,
    pub constant: Color,
    pub variable: Color,
    pub operator: Color,
    pub punctuation: Color,
    pub attribute: Color,
    pub tag: Color,
    pub macro_: Color,
    pub lifetime: Color,
    pub plain: Color,
}

impl Default for SyntaxColors {
    fn default() -> Self {
        Self {
            keyword: Color::rgb(0xC7, 0x92, 0xEA),
            string: Color::rgb(0xC3, 0xE8, 0x8D),
            function: Color::rgb(0x82, 0xAA, 0xFF),
            number: Color::rgb(0xF7, 0x8C, 0x6C),
            comment: Color::rgb(0x69, 0x70, 0x80),
            type_: Color::rgb(0xFF, 0xCB, 0x6B),
            constant: Color::rgb(0xF7, 0x8C, 0x6C),
            variable: Color::rgb(0xE5, 0xE7, 0xEB),
            operator: Color::rgb(0x89, 0xDD, 0xEB),
            punctuation: Color::rgb(0x9A, 0xA0, 0xAD),
            attribute: Color::rgb(0xC7, 0x92, 0xEA),
            tag: Color::rgb(0xF0, 0x71, 0x78),
            macro_: Color::rgb(0x82, 0xAA, 0xFF),
            lifetime: Color::rgb(0xFF, 0xCB, 0x6B),
            plain: Color::rgb(0xE5, 0xE7, 0xEB),
        }
    }
}

impl UiColors {
    /// Linear blend of two palettes, used during a theme fade.
    pub fn blend(&self, other: &UiColors, factor: f32) -> UiColors {
        let mut colors = self.clone();
        colors.background = self.background.blend(other.background, factor);
        colors.sidebar = self.sidebar.blend(other.sidebar, factor);
        colors.editor = self.editor.blend(other.editor, factor);
        colors.panel = self.panel.blend(other.panel, factor);
        colors.panel2 = self.panel2.blend(other.panel2, factor);
        colors.border = self.border.blend(other.border, factor);
        colors.foreground = self.foreground.blend(other.foreground, factor);
        colors.muted = self.muted.blend(other.muted, factor);
        colors.accent = self.accent.blend(other.accent, factor);
        colors.accent_secondary = self.accent_secondary.blend(other.accent_secondary, factor);
        colors.success = self.success.blend(other.success, factor);
        colors.error = self.error.blend(other.error, factor);
        colors.warning = self.warning.blend(other.warning, factor);
        colors.info = self.info.blend(other.info, factor);
        colors.selection = self.selection.blend(other.selection, factor);
        colors.selection_inactive = self
            .selection_inactive
            .blend(other.selection_inactive, factor);
        colors.cursor = self.cursor.blend(other.cursor, factor);
        colors.line_highlight = self.line_highlight.blend(other.line_highlight, factor);
        colors.active_line_number = self
            .active_line_number
            .blend(other.active_line_number, factor);
        colors.scrollbar = self.scrollbar.blend(other.scrollbar, factor);
        colors.scrollbar_hover = self.scrollbar_hover.blend(other.scrollbar_hover, factor);
        colors.tab_active = self.tab_active.blend(other.tab_active, factor);
        colors.tab_inactive = self.tab_inactive.blend(other.tab_inactive, factor);
        colors.input_background = self.input_background.blend(other.input_background, factor);
        colors.menu_background = self.menu_background.blend(other.menu_background, factor);
        colors.menu_hover = self.menu_hover.blend(other.menu_hover, factor);
        colors.overlay = self.overlay.blend(other.overlay, factor);
        colors.terminal_background = self
            .terminal_background
            .blend(other.terminal_background, factor);
        colors.terminal_foreground = self
            .terminal_foreground
            .blend(other.terminal_foreground, factor);
        colors.terminal_cursor = self.terminal_cursor.blend(other.terminal_cursor, factor);
        colors.terminal_selection = self
            .terminal_selection
            .blend(other.terminal_selection, factor);
        for (index, color) in colors.terminal_ansi.iter_mut().enumerate() {
            *color = self.terminal_ansi[index].blend(other.terminal_ansi[index], factor);
        }
        colors
    }
}

impl SyntaxColors {
    /// Linear blend of two syntax palettes, used during a theme fade.
    pub fn blend(&self, other: &SyntaxColors, factor: f32) -> SyntaxColors {
        SyntaxColors {
            keyword: self.keyword.blend(other.keyword, factor),
            string: self.string.blend(other.string, factor),
            function: self.function.blend(other.function, factor),
            number: self.number.blend(other.number, factor),
            comment: self.comment.blend(other.comment, factor),
            type_: self.type_.blend(other.type_, factor),
            constant: self.constant.blend(other.constant, factor),
            variable: self.variable.blend(other.variable, factor),
            operator: self.operator.blend(other.operator, factor),
            punctuation: self.punctuation.blend(other.punctuation, factor),
            attribute: self.attribute.blend(other.attribute, factor),
            tag: self.tag.blend(other.tag, factor),
            macro_: self.macro_.blend(other.macro_, factor),
            lifetime: self.lifetime.blend(other.lifetime, factor),
            plain: self.plain.blend(other.plain, factor),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FontSettings {
    pub family: String,
    pub size: f32,
    pub line_height: f32,
    pub ligatures: bool,
}

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            family: "JetBrains Mono, Fira Code, Source Code Pro, monospace".to_string(),
            size: 13.5,
            line_height: 1.55,
            ligatures: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub meta: ThemeMeta,
    pub colors: UiColors,
    pub syntax: SyntaxColors,
    pub font: FontSettings,
}

impl Theme {
    pub fn name(&self) -> &str {
        &self.meta.name
    }

    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    pub fn line_height_px(&self) -> f32 {
        (self.font.size * self.font.line_height).max(self.font.size)
    }

    /// Blend every colour toward `other`, for animated theme changes.
    ///
    /// Names, fonts and metadata stay those of `self` so the frame in flight
    /// keeps a stable title and metrics while only the palette moves.
    pub fn blend(&self, other: &Theme, factor: f32) -> Theme {
        let factor = factor.clamp(0.0, 1.0);
        let mut theme = self.clone();
        theme.colors = self.colors.blend(&other.colors, factor);
        theme.syntax = self.syntax.blend(&other.syntax, factor);
        theme
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_theme_uses_the_blueprint_palette() {
        let theme = Theme::default();
        assert_eq!(theme.colors.background.to_hex(), "#101114");
        assert_eq!(theme.colors.sidebar.to_hex(), "#15171B");
        assert_eq!(theme.colors.accent.to_hex(), "#9875FF");
        assert_eq!(theme.syntax.keyword.to_hex(), "#C792EA");
    }

    #[test]
    fn round_trips_through_toml() {
        let mut theme = Theme::default();
        theme.meta.note = "A short note".to_string();
        let text = theme.to_toml().unwrap();
        let parsed = Theme::from_toml(&text).unwrap();
        assert_eq!(parsed.meta.name, theme.meta.name);
        assert_eq!(parsed.meta.note, "A short note");
        assert_eq!(parsed.colors.accent, theme.colors.accent);
    }

    #[test]
    fn blending_reaches_both_palettes() {
        let dark = Theme::default();
        let mut light = Theme::default();
        light.colors.editor = Color::rgb(255, 255, 255);
        light.syntax.plain = Color::rgb(0, 0, 0);
        assert_eq!(dark.blend(&light, 0.0).colors.editor, dark.colors.editor);
        assert_eq!(dark.blend(&light, 1.0).colors.editor, light.colors.editor);
        assert_eq!(
            dark.blend(&light, 0.5).colors.editor,
            Color::rgb(136, 136, 138)
        );
        assert_eq!(
            dark.blend(&light, 0.5).syntax.plain,
            Color::rgb(115, 116, 118)
        );
        assert_eq!(dark.blend(&light, 0.5).meta.name, dark.meta.name);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let text = "[meta]\nname = \"Tiny\"\n\n[colors]\naccent = \"#FF0000\"\n";
        let theme = Theme::from_toml(text).unwrap();
        assert_eq!(theme.meta.name, "Tiny");
        assert_eq!(theme.colors.accent.to_hex(), "#FF0000");
        assert_eq!(theme.colors.background, UiColors::default().background);
    }
}
