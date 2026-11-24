use crate::color::Color;
use crate::theme::{FontSettings, SyntaxColors, Theme, ThemeMeta, UiColors};

pub fn builtin_themes() -> Vec<Theme> {
    vec![
        midnight(),
        obsidian(),
        cream(),
        mono(),
        oxblood(),
        muara(),
        muara_dark(),
        sky(),
        light(),
        ocean(),
    ]
}

/// The compact palette description the reference uses for its built-ins.
///
/// One spec expands into a complete [`Theme`]: UI surfaces, derived syntax
/// colours and a matching 16-colour terminal palette.
struct PaletteSpec {
    name: &'static str,
    note: &'static str,
    dark: bool,
    title: u32,
    side: u32,
    editor: u32,
    elevated: u32,
    hover: u32,
    border: u32,
    border_strong: u32,
    fg: u32,
    strong: u32,
    muted: u32,
    dim: u32,
    accent: u32,
    accent_text: u32,
    blue: u32,
    green: u32,
    warn: u32,
    danger: u32,
    selection: u32,
}

fn c(hex: u32) -> Color {
    Color::rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn palette_theme(spec: PaletteSpec) -> Theme {
    let editor = c(spec.editor);
    let elevated = c(spec.elevated);
    let foreground = c(spec.fg);
    let strong = c(spec.strong);
    let lift = if spec.dark {
        Color::WHITE
    } else {
        Color::BLACK
    };
    let bright = |color: Color| color.blend(lift, 0.25);
    let syntax = SyntaxColors {
        keyword: c(spec.accent),
        string: c(spec.green),
        function: if spec.dark { foreground } else { c(spec.blue) },
        number: if spec.dark {
            c(spec.accent_text)
        } else {
            c(spec.warn)
        },
        comment: c(spec.dim),
        type_: c(spec.blue),
        constant: c(spec.accent_text),
        variable: foreground,
        operator: c(spec.muted),
        punctuation: c(spec.muted),
        attribute: c(spec.accent_text),
        tag: c(spec.danger),
        macro_: if spec.dark { foreground } else { c(spec.blue) },
        lifetime: c(spec.accent),
        plain: foreground,
    };
    Theme {
        meta: ThemeMeta {
            name: spec.name.to_string(),
            author: "Tavryne".to_string(),
            note: spec.note.to_string(),
        },
        colors: UiColors {
            background: editor,
            sidebar: c(spec.side),
            editor,
            panel: c(spec.title),
            panel2: elevated,
            border: c(spec.border),
            foreground,
            muted: c(spec.muted),
            accent: c(spec.accent),
            accent_secondary: c(spec.accent_text),
            success: c(spec.green),
            error: c(spec.danger),
            warning: c(spec.warn),
            info: c(spec.blue),
            selection: c(spec.selection),
            selection_inactive: c(spec.selection).blend(editor, 0.6),
            cursor: c(spec.accent),
            line_highlight: editor.blend(elevated, 0.45),
            active_line_number: strong,
            scrollbar: c(spec.border),
            scrollbar_hover: c(spec.border_strong),
            tab_active: editor,
            tab_inactive: c(spec.side),
            input_background: elevated,
            menu_background: elevated,
            menu_hover: c(spec.hover),
            overlay: if spec.dark {
                Color::rgba(0, 0, 0, 160)
            } else {
                Color::rgba(15, 20, 30, 90)
            },
            terminal_background: c(spec.title),
            terminal_foreground: foreground,
            terminal_cursor: c(spec.accent),
            terminal_selection: c(spec.selection),
            terminal_ansi: [
                c(spec.title).blend(elevated, 0.5),
                c(spec.danger),
                c(spec.green),
                c(spec.warn),
                c(spec.blue),
                c(spec.accent_text),
                c(spec.blue).blend(c(spec.green), 0.5),
                foreground,
                c(spec.muted),
                bright(c(spec.danger)),
                bright(c(spec.green)),
                bright(c(spec.warn)),
                bright(c(spec.blue)),
                bright(c(spec.accent_text)),
                bright(c(spec.blue).blend(c(spec.green), 0.5)),
                strong,
            ],
        },
        syntax,
        font: FontSettings::default(),
    }
}

pub fn cream() -> Theme {
    palette_theme(PaletteSpec {
        name: "Tavryne Cream",
        note: "Paper and ink, umber accent",
        dark: false,
        title: 0xE6E1D6,
        side: 0xEDE9E0,
        editor: 0xF6F3EC,
        elevated: 0xFFFFFF,
        hover: 0xE2DDD1,
        border: 0xD5CFC2,
        border_strong: 0xC2BBAB,
        fg: 0x2B2925,
        strong: 0x15130F,
        muted: 0x534E46,
        dim: 0x58534A,
        accent: 0x7D5230,
        accent_text: 0x6C4526,
        blue: 0x2A5282,
        green: 0x285C33,
        warn: 0x6B4C0E,
        danger: 0x95322A,
        selection: 0xE5D5BB,
    })
}

pub fn mono() -> Theme {
    palette_theme(PaletteSpec {
        name: "Tavryne Mono",
        note: "Grey UI, red only for errors",
        dark: true,
        title: 0x0B0B0B,
        side: 0x121212,
        editor: 0x161616,
        elevated: 0x202020,
        hover: 0x282828,
        border: 0x383838,
        border_strong: 0x444444,
        fg: 0xE6E6E6,
        strong: 0xFFFFFF,
        muted: 0xA9A9A9,
        dim: 0xA2A2A2,
        accent: 0xE2E2E2,
        accent_text: 0xFFFFFF,
        blue: 0xC4C4C4,
        green: 0xD4D4D4,
        warn: 0xD9C38C,
        danger: 0xFF6670,
        selection: 0x3D3D3D,
    })
}

pub fn oxblood() -> Theme {
    palette_theme(PaletteSpec {
        name: "Tavryne Oxblood",
        note: "Dark oxblood, clay accent",
        dark: true,
        title: 0x150F10,
        side: 0x1B1314,
        editor: 0x1F1617,
        elevated: 0x2A1F20,
        hover: 0x35282A,
        border: 0x3D2E2F,
        border_strong: 0x4B393A,
        fg: 0xE6DAD6,
        strong: 0xF7EFEC,
        muted: 0xB7A7A2,
        dim: 0xAE9E99,
        accent: 0xC26E62,
        accent_text: 0xDC8F83,
        blue: 0x9BB8D8,
        green: 0x9CC79F,
        warn: 0xDCBC7A,
        danger: 0xF0A27A,
        selection: 0x55393A,
    })
}

pub fn muara() -> Theme {
    palette_theme(PaletteSpec {
        name: "Tavryne Muara",
        note: "Mist canvas, river-blue accent",
        dark: false,
        title: 0xEAF3F9,
        side: 0xF0F7FB,
        editor: 0xFFFFFF,
        elevated: 0xFFFFFF,
        hover: 0xF0F7FB,
        border: 0xD9E5ED,
        border_strong: 0xB9CFE0,
        fg: 0x072033,
        strong: 0x031A28,
        muted: 0x3B5A70,
        dim: 0x47627A,
        accent: 0x0369A1,
        accent_text: 0x0369A1,
        blue: 0x075985,
        green: 0x0F766E,
        warn: 0x9A3412,
        danger: 0xBE123C,
        selection: 0xDCEBF5,
    })
}

pub fn muara_dark() -> Theme {
    palette_theme(PaletteSpec {
        name: "Tavryne Muara Dark",
        note: "Night water, river-blue accent",
        dark: true,
        title: 0x0E1922,
        side: 0x111E2A,
        editor: 0x131B26,
        elevated: 0x1A2836,
        hover: 0x223140,
        border: 0x263848,
        border_strong: 0x354B5E,
        fg: 0xCDD6F4,
        strong: 0xE8EEFB,
        muted: 0x9AABC0,
        dim: 0x8DA0B4,
        accent: 0x358FCC,
        accent_text: 0x7CC7EF,
        blue: 0x7DD3FC,
        green: 0x5FC9AB,
        warn: 0xE8B06A,
        danger: 0xEF7D92,
        selection: 0x28496B,
    })
}

pub fn sky() -> Theme {
    palette_theme(PaletteSpec {
        name: "Tavryne Sky",
        note: "Dusk sky and clouds, peach accent",
        dark: true,
        title: 0x15131F,
        side: 0x191626,
        editor: 0x1C1929,
        elevated: 0x252136,
        hover: 0x2E2942,
        border: 0x332D47,
        border_strong: 0x433B5A,
        fg: 0xE4DEF0,
        strong: 0xF6F2FC,
        muted: 0xB3ABC6,
        dim: 0xA9A1BD,
        accent: 0xE9A07C,
        accent_text: 0xF2B896,
        blue: 0x9FB6EC,
        green: 0x93CFA8,
        warn: 0xE8C27A,
        danger: 0xF08A9A,
        selection: 0x4A3A58,
    })
}

pub fn midnight() -> Theme {
    Theme {
        meta: ThemeMeta {
            name: "Tavryne Midnight".to_string(),
            author: "Tavryne".to_string(),
            note: "Blueprint navy with a violet accent".to_string(),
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
            note: "Ink and ivory, ochre accent".to_string(),
        },
        colors: UiColors {
            background: Color::rgb(0x18, 0x19, 0x1C),
            sidebar: Color::rgb(0x15, 0x16, 0x19),
            editor: Color::rgb(0x18, 0x19, 0x1C),
            panel: Color::rgb(0x11, 0x12, 0x14),
            panel2: Color::rgb(0x20, 0x22, 0x26),
            border: Color::rgb(0x2C, 0x2E, 0x33),
            foreground: Color::rgb(0xDC, 0xD7, 0xCD),
            muted: Color::rgb(0xAA, 0xA5, 0x9B),
            accent: Color::rgb(0xC2, 0x94, 0x66),
            accent_secondary: Color::rgb(0xD6, 0xAA, 0x7C),
            success: Color::rgb(0x92, 0xC7, 0x9A),
            error: Color::rgb(0xE8, 0x86, 0x7A),
            warning: Color::rgb(0xDC, 0xB8, 0x6E),
            info: Color::rgb(0x93, 0xB6, 0xDC),
            selection: Color::rgb(0x3D, 0x34, 0x26),
            selection_inactive: Color::rgba(0xC2, 0x94, 0x66, 28),
            cursor: Color::rgb(0xC2, 0x94, 0x66),
            line_highlight: Color::rgb(0x1C, 0x1D, 0x21),
            active_line_number: Color::rgb(0xF3, 0xEE, 0xE4),
            scrollbar: Color::rgb(0x2C, 0x2E, 0x33),
            scrollbar_hover: Color::rgb(0x3A, 0x3D, 0x43),
            tab_active: Color::rgb(0x18, 0x19, 0x1C),
            tab_inactive: Color::rgb(0x15, 0x16, 0x19),
            input_background: Color::rgb(0x20, 0x22, 0x26),
            menu_background: Color::rgb(0x20, 0x22, 0x26),
            menu_hover: Color::rgb(0x2A, 0x2C, 0x31),
            overlay: Color::rgba(0, 0, 0, 160),
            terminal_background: Color::rgb(0x11, 0x12, 0x14),
            terminal_foreground: Color::rgb(0xDC, 0xD7, 0xCD),
            terminal_cursor: Color::rgb(0xC2, 0x94, 0x66),
            terminal_selection: Color::rgba(0xC2, 0x94, 0x66, 41),
            terminal_ansi: [
                Color::rgb(0x17, 0x17, 0x1A),
                Color::rgb(0xFF, 0x7A, 0x7A),
                Color::rgb(0xA8, 0xD0, 0x8D),
                Color::rgb(0xFF, 0xB8, 0x6B),
                Color::rgb(0x9D, 0xB4, 0xD0),
                Color::rgb(0xD8, 0xC3, 0xA5),
                Color::rgb(0xA8, 0xD0, 0x8D),
                Color::rgb(0xEC, 0xE9, 0xE2),
                Color::rgb(0x66, 0x63, 0x5C),
                Color::rgb(0xFF, 0x9C, 0x9C),
                Color::rgb(0xC4, 0xE3, 0xB3),
                Color::rgb(0xFF, 0xD0, 0xA0),
                Color::rgb(0xBD, 0xD0, 0xE6),
                Color::rgb(0xE8, 0xD8, 0xC0),
                Color::rgb(0xC4, 0xE3, 0xB3),
                Color::rgb(0xFF, 0xFF, 0xFF),
            ],
        },
        syntax: SyntaxColors {
            keyword: Color::rgb(0xC2, 0x94, 0x66),
            string: Color::rgb(0x92, 0xC7, 0x9A),
            function: Color::rgb(0xDC, 0xD7, 0xCD),
            number: Color::rgb(0xD6, 0xAA, 0x7C),
            comment: Color::rgb(0x7E, 0x79, 0x6F),
            type_: Color::rgb(0x93, 0xB6, 0xDC),
            constant: Color::rgb(0xD6, 0xAA, 0x7C),
            variable: Color::rgb(0xDC, 0xD7, 0xCD),
            operator: Color::rgb(0xAA, 0xA5, 0x9B),
            punctuation: Color::rgb(0xAA, 0xA5, 0x9B),
            attribute: Color::rgb(0xD6, 0xAA, 0x7C),
            tag: Color::rgb(0xE8, 0x86, 0x7A),
            macro_: Color::rgb(0xDC, 0xD7, 0xCD),
            lifetime: Color::rgb(0xC2, 0x94, 0x66),
            plain: Color::rgb(0xDC, 0xD7, 0xCD),
        },
        font: FontSettings {
            family: "JetBrains Mono, monospace".to_string(),
            size: 15.0,
            line_height: 1.6,
            ligatures: false,
        },
    }
}

pub fn light() -> Theme {
    Theme {
        meta: ThemeMeta {
            name: "Tavryne Light".to_string(),
            author: "Tavryne".to_string(),
            note: "Paper white, violet accent".to_string(),
        },
        colors: UiColors {
            background: Color::rgb(0xFA, 0xFA, 0xFB),
            sidebar: Color::rgb(0xF0, 0xF1, 0xF4),
            editor: Color::rgb(0xFF, 0xFF, 0xFF),
            panel: Color::rgb(0xF5, 0xF6, 0xF8),
            panel2: Color::rgb(0xE9, 0xEB, 0xEF),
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
            note: "Deep water, cyan accent".to_string(),
        },
        colors: UiColors {
            background: Color::rgb(0x07, 0x10, 0x18),
            sidebar: Color::rgb(0x0B, 0x17, 0x22),
            editor: Color::rgb(0x07, 0x10, 0x18),
            panel: Color::rgb(0x0E, 0x1D, 0x2A),
            panel2: Color::rgb(0x12, 0x24, 0x33),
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
