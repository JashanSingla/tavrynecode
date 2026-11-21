use crate::color::Color;
use crate::theme::{FontSettings, SyntaxColors, Theme, ThemeMeta, UiColors};

pub fn builtin_themes() -> Vec<Theme> {
    vec![default_theme(), midnight(), obsidian(), light(), ocean()]
}

pub fn default_theme() -> Theme {
    let mut theme = midnight();
    theme.meta.name = "Default".to_string();
    theme.meta.author = "Tavryne".to_string();
    theme
}

pub fn midnight() -> Theme {
    Theme {
        meta: ThemeMeta {
            name: "Tavryne Midnight".to_string(),
            author: "Tavryne".to_string(),
        },
        colors: UiColors::default(),
        syntax: SyntaxColors::default(),
        font: FontSettings::default(),
    }
}

pub fn obsidian() -> Theme {
    Theme {
        meta: ThemeMeta {
            name: "Tavryne Obsidian".to_string(),
            author: "Tavryne".to_string(),
        },
        colors: UiColors {
            background: Color::rgb(0x0D, 0x0E, 0x12),
            sidebar: Color::rgb(0x11, 0x13, 0x18),
            editor: Color::rgb(0x0D, 0x0E, 0x12),
            panel: Color::rgb(0x14, 0x16, 0x1C),
            border: Color::rgb(0x23, 0x26, 0x2E),
            foreground: Color::rgb(0xD8, 0xDA, 0xE0),
            muted: Color::rgb(0x76, 0x7C, 0x8A),
            accent: Color::rgb(0x7C, 0x8C, 0xFF),
            accent_secondary: Color::rgb(0x9A, 0x7C, 0xFF),
            success: Color::rgb(0x7A, 0xC9, 0xA4),
            error: Color::rgb(0xE0, 0x7B, 0x83),
            warning: Color::rgb(0xE6, 0xC0, 0x7C),
            info: Color::rgb(0x7C, 0x8C, 0xFF),
            selection: Color::rgb(0x25, 0x28, 0x3D),
            selection_inactive: Color::rgb(0x1C, 0x1E, 0x28),
            cursor: Color::rgb(0x9A, 0x7C, 0xFF),
            line_highlight: Color::rgb(0x12, 0x13, 0x19),
            active_line_number: Color::rgb(0xD8, 0xDA, 0xE0),
            scrollbar: Color::rgb(0x2A, 0x2D, 0x36),
            scrollbar_hover: Color::rgb(0x38, 0x3C, 0x48),
            tab_active: Color::rgb(0x0D, 0x0E, 0x12),
            tab_inactive: Color::rgb(0x11, 0x13, 0x18),
            input_background: Color::rgb(0x18, 0x1A, 0x21),
            menu_background: Color::rgb(0x17, 0x19, 0x20),
            menu_hover: Color::rgb(0x24, 0x26, 0x35),
            overlay: Color::rgba(0, 0, 0, 168),
            terminal_background: Color::rgb(0x14, 0x16, 0x1C),
            terminal_foreground: Color::rgb(0xD8, 0xDA, 0xE0),
            terminal_cursor: Color::rgb(0x9A, 0x7C, 0xFF),
            terminal_selection: Color::rgb(0x25, 0x28, 0x3D),
            ..UiColors::default()
        },
        syntax: SyntaxColors {
            keyword: Color::rgb(0xB8, 0x9B, 0xE8),
            string: Color::rgb(0xA8, 0xD8, 0xA0),
            function: Color::rgb(0x8A, 0xA9, 0xE8),
            number: Color::rgb(0xE0, 0xA0, 0x80),
            comment: Color::rgb(0x5E, 0x65, 0x73),
            type_: Color::rgb(0xE8, 0xC4, 0x8A),
            constant: Color::rgb(0xE0, 0xA0, 0x80),
            variable: Color::rgb(0xD8, 0xDA, 0xE0),
            operator: Color::rgb(0x9E, 0xC8, 0xD8),
            punctuation: Color::rgb(0x8A, 0x90, 0x9D),
            attribute: Color::rgb(0xB8, 0x9B, 0xE8),
            tag: Color::rgb(0xE0, 0x7B, 0x83),
            macro_: Color::rgb(0x8A, 0xA9, 0xE8),
            lifetime: Color::rgb(0xE8, 0xC4, 0x8A),
            plain: Color::rgb(0xD8, 0xDA, 0xE0),
        },
        font: FontSettings::default(),
    }
}

pub fn light() -> Theme {
    Theme {
        meta: ThemeMeta {
            name: "Tavryne Light".to_string(),
            author: "Tavryne".to_string(),
        },
        colors: UiColors {
            background: Color::rgb(0xFA, 0xFA, 0xFB),
            sidebar: Color::rgb(0xF0, 0xF1, 0xF4),
            editor: Color::rgb(0xFF, 0xFF, 0xFF),
            panel: Color::rgb(0xF5, 0xF6, 0xF8),
            border: Color::rgb(0xD9, 0xDC, 0xE3),
            foreground: Color::rgb(0x1F, 0x24, 0x30),
            muted: Color::rgb(0x6B, 0x72, 0x80),
            accent: Color::rgb(0x6D, 0x5B, 0xD0),
            accent_secondary: Color::rgb(0x3B, 0x6E, 0xF5),
            success: Color::rgb(0x1F, 0x9A, 0x62),
            error: Color::rgb(0xD0, 0x3A, 0x4A),
            warning: Color::rgb(0xA8, 0x6A, 0x00),
            info: Color::rgb(0x3B, 0x6E, 0xF5),
            selection: Color::rgb(0xDD, 0xD6, 0xFB),
            selection_inactive: Color::rgb(0xEC, 0xE8, 0xFA),
            cursor: Color::rgb(0x6D, 0x5B, 0xD0),
            line_highlight: Color::rgb(0xF6, 0xF5, 0xFC),
            active_line_number: Color::rgb(0x1F, 0x24, 0x30),
            scrollbar: Color::rgb(0xD2, 0xD6, 0xDE),
            scrollbar_hover: Color::rgb(0xB8, 0xBE, 0xCA),
            tab_active: Color::rgb(0xFF, 0xFF, 0xFF),
            tab_inactive: Color::rgb(0xF0, 0xF1, 0xF4),
            input_background: Color::rgb(0xFF, 0xFF, 0xFF),
            menu_background: Color::rgb(0xFF, 0xFF, 0xFF),
            menu_hover: Color::rgb(0xEF, 0xEC, 0xFC),
            overlay: Color::rgba(15, 20, 30, 90),
            terminal_background: Color::rgb(0xF5, 0xF6, 0xF8),
            terminal_foreground: Color::rgb(0x1F, 0x24, 0x30),
            terminal_cursor: Color::rgb(0x6D, 0x5B, 0xD0),
            terminal_selection: Color::rgb(0xDD, 0xD6, 0xFB),
            terminal_ansi: [
                Color::rgb(0x1F, 0x24, 0x30),
                Color::rgb(0xC0, 0x2A, 0x3A),
                Color::rgb(0x1F, 0x8A, 0x55),
                Color::rgb(0x9A, 0x62, 0x00),
                Color::rgb(0x2F, 0x5E, 0xD8),
                Color::rgb(0x8A, 0x4F, 0xC8),
                Color::rgb(0x1C, 0x7A, 0x8A),
                Color::rgb(0x6B, 0x72, 0x80),
                Color::rgb(0x4A, 0x51, 0x5E),
                Color::rgb(0xD0, 0x3A, 0x4A),
                Color::rgb(0x24, 0xA0, 0x66),
                Color::rgb(0xB0, 0x76, 0x00),
                Color::rgb(0x3B, 0x6E, 0xF5),
                Color::rgb(0x9A, 0x5E, 0xDB),
                Color::rgb(0x22, 0x8A, 0x9A),
                Color::rgb(0x8A, 0x90, 0x9D),
            ],
        },
        syntax: SyntaxColors {
            keyword: Color::rgb(0x8A, 0x3F, 0xC1),
            string: Color::rgb(0x2E, 0x7D, 0x32),
            function: Color::rgb(0x1F, 0x5F, 0xB8),
            number: Color::rgb(0xB0, 0x5A, 0x1A),
            comment: Color::rgb(0x8A, 0x90, 0x9D),
            type_: Color::rgb(0x9A, 0x62, 0x00),
            constant: Color::rgb(0xB0, 0x5A, 0x1A),
            variable: Color::rgb(0x1F, 0x24, 0x30),
            operator: Color::rgb(0x1C, 0x7A, 0x8A),
            punctuation: Color::rgb(0x6B, 0x72, 0x80),
            attribute: Color::rgb(0x8A, 0x3F, 0xC1),
            tag: Color::rgb(0xC0, 0x2A, 0x3A),
            macro_: Color::rgb(0x1F, 0x5F, 0xB8),
            lifetime: Color::rgb(0x9A, 0x62, 0x00),
            plain: Color::rgb(0x1F, 0x24, 0x30),
        },
        font: FontSettings::default(),
    }
}

pub fn ocean() -> Theme {
    Theme {
        meta: ThemeMeta {
            name: "Tavryne Ocean".to_string(),
            author: "Tavryne".to_string(),
        },
        colors: UiColors {
            background: Color::rgb(0x07, 0x10, 0x18),
            sidebar: Color::rgb(0x0B, 0x17, 0x22),
            editor: Color::rgb(0x07, 0x10, 0x18),
            panel: Color::rgb(0x0E, 0x1D, 0x2A),
            border: Color::rgb(0x1D, 0x33, 0x45),
            foreground: Color::rgb(0xDC, 0xEA, 0xF5),
            muted: Color::rgb(0x7F, 0x9B, 0xB0),
            accent: Color::rgb(0x4C, 0xC9, 0xF0),
            accent_secondary: Color::rgb(0x48, 0x95, 0xEF),
            success: Color::rgb(0x64, 0xD9, 0xA6),
            error: Color::rgb(0xF2, 0x7A, 0x88),
            warning: Color::rgb(0xF5, 0xC9, 0x6B),
            info: Color::rgb(0x48, 0x95, 0xEF),
            selection: Color::rgb(0x12, 0x35, 0x4A),
            selection_inactive: Color::rgb(0x0E, 0x27, 0x36),
            cursor: Color::rgb(0x4C, 0xC9, 0xF0),
            line_highlight: Color::rgb(0x0A, 0x16, 0x1F),
            active_line_number: Color::rgb(0xDC, 0xEA, 0xF5),
            scrollbar: Color::rgb(0x18, 0x2C, 0x3C),
            scrollbar_hover: Color::rgb(0x24, 0x40, 0x54),
            tab_active: Color::rgb(0x07, 0x10, 0x18),
            tab_inactive: Color::rgb(0x0B, 0x17, 0x22),
            input_background: Color::rgb(0x0D, 0x1D, 0x2A),
            menu_background: Color::rgb(0x0E, 0x1D, 0x2A),
            menu_hover: Color::rgb(0x13, 0x2F, 0x42),
            overlay: Color::rgba(0, 6, 12, 170),
            terminal_background: Color::rgb(0x0E, 0x1D, 0x2A),
            terminal_foreground: Color::rgb(0xDC, 0xEA, 0xF5),
            terminal_cursor: Color::rgb(0x4C, 0xC9, 0xF0),
            terminal_selection: Color::rgb(0x12, 0x35, 0x4A),
            ..UiColors::default()
        },
        syntax: SyntaxColors {
            keyword: Color::rgb(0x7F, 0xB8, 0xFF),
            string: Color::rgb(0x9B, 0xE3, 0xB8),
            function: Color::rgb(0x6C, 0xD9, 0xF5),
            number: Color::rgb(0xF5, 0xB0, 0x7A),
            comment: Color::rgb(0x5C, 0x7A, 0x8E),
            type_: Color::rgb(0xF5, 0xD0, 0x8A),
            constant: Color::rgb(0xF5, 0xB0, 0x7A),
            variable: Color::rgb(0xDC, 0xEA, 0xF5),
            operator: Color::rgb(0x8A, 0xE0, 0xE8),
            punctuation: Color::rgb(0x8A, 0xA5, 0xB8),
            attribute: Color::rgb(0x7F, 0xB8, 0xFF),
            tag: Color::rgb(0xF2, 0x7A, 0x88),
            macro_: Color::rgb(0x6C, 0xD9, 0xF5),
            lifetime: Color::rgb(0xF5, 0xD0, 0x8A),
            plain: Color::rgb(0xDC, 0xEA, 0xF5),
        },
        font: FontSettings::default(),
    }
}
