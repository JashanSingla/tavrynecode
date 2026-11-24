//! VS Code colour theme reader.
//!
//! A VS Code theme is JSON with comments, an optional chain of `include` files
//! and two colour sources: workbench `colors` and TextMate `tokenColors`. This
//! module turns that into a normalized [`ExtTheme`] and maps the scopes the
//! editor understands onto concrete code colours.
//!
//! Includes are resolved by the caller through a closure, so the same parser
//! serves a VSIX extracted to disk and theme text held in memory.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::jsonc;
use crate::{Error, Result};

/// How many `include` links are followed before the chain is cut.
pub const MAX_INCLUDE_DEPTH: u8 = 6;

/// Workbench keys that most themes define and most UIs ask for first.
pub const WORKBENCH_KEYS: &[&str] = &[
    "editor.background",
    "editor.foreground",
    "sideBar.background",
    "sideBar.foreground",
    "titleBar.activeBackground",
    "titleBar.activeForeground",
    "activityBar.background",
    "activityBar.foreground",
    "statusBar.background",
    "panel.background",
    "editorWidget.background",
    "list.hoverBackground",
    "list.activeSelectionBackground",
    "input.background",
    "button.background",
    "button.foreground",
    "textLink.foreground",
    "descriptionForeground",
    "editorLineNumber.foreground",
    "errorForeground",
];

/// The theme's declared brightness.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ThemeKind {
    /// No `type` was declared and no background could be read.
    #[default]
    Unknown,
    /// `"type": "dark"`.
    Dark,
    /// `"type": "light"`.
    Light,
    /// `"type": "hc"` (high contrast dark).
    HighContrast,
    /// `"type": "hcLight"` (high contrast light).
    HighContrastLight,
}

impl ThemeKind {
    /// Read the `type` field of a VS Code theme.
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "dark" => Self::Dark,
            "light" => Self::Light,
            "hc" | "hc-black" | "highcontrast" => Self::HighContrast,
            "hc-light" | "hclight" | "highcontrastlight" => Self::HighContrastLight,
            _ => Self::Unknown,
        }
    }

    /// The value VS Code uses for this kind.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "",
            Self::Dark => "dark",
            Self::Light => "light",
            Self::HighContrast => "hc",
            Self::HighContrastLight => "hcLight",
        }
    }

    /// Whether text on this theme's surfaces should be light.
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark | Self::HighContrast)
    }
}

/// One TextMate rule.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenColor {
    /// Selectors such as `keyword.control` or `string`.
    pub scopes: Vec<String>,
    /// Normalized foreground (`#rrggbb`), when the rule sets one.
    pub foreground: Option<String>,
    /// Normalized background (`#rrggbb`), when the rule sets one.
    pub background: Option<String>,
    /// Raw `fontStyle` value such as `"italic bold"`.
    pub font_style: Option<String>,
}

impl TokenColor {
    /// Whether the rule asks for bold text.
    pub fn bold(&self) -> bool {
        self.font_style
            .as_deref()
            .is_some_and(|style| style.to_ascii_lowercase().contains("bold"))
    }

    /// Whether the rule asks for italics.
    pub fn italic(&self) -> bool {
        self.font_style
            .as_deref()
            .is_some_and(|style| style.to_ascii_lowercase().contains("italic"))
    }
}

/// A flattened VS Code theme.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtTheme {
    /// Theme name, when declared.
    pub name: String,
    /// Declared kind.
    pub kind: ThemeKind,
    /// Workbench colours, normalized to `#rrggbb` and sorted.
    pub colors: BTreeMap<String, String>,
    /// TextMate rules, base include first.
    pub token_colors: Vec<TokenColor>,
}

/// A resolved colour and emphasis for one scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeStyle {
    /// Normalized `#rrggbb`.
    pub hex: String,
    /// The rule asks for bold text.
    pub bold: bool,
    /// The rule asks for italic text.
    pub italic: bool,
}

impl ExtTheme {
    /// A raw normalized colour for a workbench key.
    pub fn color(&self, key: &str) -> Option<&str> {
        self.colors.get(key).map(String::as_str)
    }

    /// A workbench colour as RGB.
    pub fn color_rgb(&self, key: &str) -> Option<(u8, u8, u8)> {
        let (red, green, blue, _) = parse_color(self.color(key)?)?;
        Some((red, green, blue))
    }

    /// `editor.background`, the main surface.
    pub fn editor_background(&self) -> Option<&str> {
        self.color("editor.background")
    }

    /// `editor.foreground`, falling back to the legacy `foreground` key.
    pub fn editor_foreground(&self) -> Option<&str> {
        self.color("editor.foreground")
            .or_else(|| self.color("foreground"))
    }

    /// The common workbench colours this theme actually defines.
    pub fn workbench_colors(&self) -> BTreeMap<&'static str, &str> {
        let mut out = BTreeMap::new();
        for &key in WORKBENCH_KEYS {
            if let Some(value) = self.color(key) {
                out.insert(key, value);
            }
        }
        out
    }

    /// Whether the theme is dark.
    ///
    /// A declared kind wins; otherwise the luminance of `editor.background`
    /// decides, defaulting to dark when there is no usable background.
    pub fn is_dark(&self) -> bool {
        match self.kind {
            ThemeKind::Dark | ThemeKind::HighContrast => true,
            ThemeKind::Light | ThemeKind::HighContrastLight => false,
            ThemeKind::Unknown => self
                .color_rgb("editor.background")
                .map(|(red, green, blue)| luminance(red, green, blue) < 0.5)
                .unwrap_or(true),
        }
    }

    /// Resolve one scope to a colour and emphasis.
    ///
    /// The most specific matching selector wins; ties go to the later rule,
    /// which is how VS Code lets a theme override an included base. Selectors
    /// that combine several scopes with spaces are ignored because they target
    /// grammar parents rather than a single token.
    pub fn resolve_style(&self, scope: &str) -> Option<CodeStyle> {
        let mut color: (usize, Option<&str>) = (0, None);
        let mut style: (usize, Option<&str>) = (0, None);
        let mut matched = false;
        for rule in &self.token_colors {
            let best = rule
                .scopes
                .iter()
                .map(|selector| score(selector, scope))
                .max()
                .unwrap_or(0);
            if best == 0 {
                continue;
            }
            matched = true;
            if let Some(foreground) = rule.foreground.as_deref() {
                if best >= color.0 {
                    color = (best, Some(foreground));
                }
            }
            if let Some(font_style) = rule.font_style.as_deref() {
                if best >= style.0 {
                    style = (best, Some(font_style));
                }
            }
        }
        if !matched {
            return None;
        }
        let font_style = style.1.unwrap_or("").to_ascii_lowercase();
        let hex = color
            .1
            .or_else(|| self.editor_foreground())
            .unwrap_or("#000000")
            .to_string();
        Some(CodeStyle {
            hex,
            bold: font_style.contains("bold"),
            italic: font_style.contains("italic"),
        })
    }

    /// Map the editor's code scopes onto `(scope, hex, bold, italic)`.
    ///
    /// Only scopes the theme actually styles are returned. The `scope` names
    /// are Tavryne's semantic names (`keyword`, `string`, `comment`, ...).
    pub fn syntax_map(&self) -> Vec<(&'static str, String, bool, bool)> {
        SCOPES
            .iter()
            .filter_map(|(name, selectors)| {
                selectors.iter().find_map(|selector| {
                    self.resolve_style(selector)
                        .map(|style| (*name, style.hex, style.bold, style.italic))
                })
            })
            .collect()
    }
}

/// Parse theme text without following includes.
pub fn parse(text: &str) -> Result<ExtTheme> {
    parse_with(text, |_| None)
}

/// Parse theme text, following `include` (and string `tokenColors`) through
/// `resolve`.
///
/// `resolve` receives the path exactly as written in the theme and returns the
/// included file's text. A missing or malformed include is ignored, matching
/// VS Code's tolerant behaviour. Cycles are cut at [`MAX_INCLUDE_DEPTH`].
pub fn parse_with<F>(text: &str, mut resolve: F) -> Result<ExtTheme>
where
    F: FnMut(&str) -> Option<String>,
{
    let mut resolver = |path: &str| resolve(path);
    read(text, &mut resolver, 0)
}

fn read(
    text: &str,
    resolve: &mut dyn FnMut(&str) -> Option<String>,
    depth: u8,
) -> Result<ExtTheme> {
    let value = jsonc::parse(text)
        .ok_or_else(|| Error::Theme("the theme is not valid JSON with comments".to_string()))?;
    if !value.is_object() {
        return Err(Error::Theme("the theme must be a JSON object".to_string()));
    }
    let mut theme = ExtTheme::default();
    if depth < MAX_INCLUDE_DEPTH {
        if let Some(include) = value.get("include").and_then(Value::as_str) {
            if let Some(included) = resolve(include) {
                if let Ok(base) = read(&included, resolve, depth + 1) {
                    theme = base;
                }
            }
        }
    }
    apply(&value, &mut theme, resolve, depth);
    Ok(theme)
}

fn apply(
    value: &Value,
    theme: &mut ExtTheme,
    resolve: &mut dyn FnMut(&str) -> Option<String>,
    depth: u8,
) {
    if let Some(name) = value
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        theme.name = name.to_string();
    }
    if let Some(raw) = value.get("type").and_then(Value::as_str) {
        let kind = ThemeKind::parse(raw);
        if kind != ThemeKind::Unknown {
            theme.kind = kind;
        }
    }
    if let Some(colors) = value.get("colors").and_then(Value::as_object) {
        for (key, color) in colors {
            if let Some(hex) = color.as_str().and_then(normalize_color) {
                theme.colors.insert(key.clone(), hex);
            }
        }
    }
    match value.get("tokenColors") {
        Some(Value::Array(rules)) => {
            theme
                .token_colors
                .extend(rules.iter().filter_map(token_color));
        }
        Some(Value::String(relative))
            if !relative.to_ascii_lowercase().ends_with(".tmtheme")
                && depth < MAX_INCLUDE_DEPTH =>
        {
            if let Some(text) = resolve(relative) {
                if let Some(included) = jsonc::parse(&text) {
                    let rules = included.get("tokenColors").unwrap_or(&included);
                    if let Some(rules) = rules.as_array() {
                        theme
                            .token_colors
                            .extend(rules.iter().filter_map(token_color));
                    }
                }
            }
        }
        _ => {}
    }
    if let Some(settings) = value.get("settings").and_then(Value::as_array) {
        theme
            .token_colors
            .extend(settings.iter().filter_map(token_color));
    }
}

fn token_color(value: &Value) -> Option<TokenColor> {
    let settings = value.get("settings")?;
    let scopes = match value.get("scope") {
        Some(Value::String(scope)) => split_scopes(scope),
        Some(Value::Array(scopes)) => scopes
            .iter()
            .filter_map(Value::as_str)
            .flat_map(split_scopes)
            .collect(),
        _ => Vec::new(),
    };
    let foreground = settings
        .get("foreground")
        .and_then(Value::as_str)
        .and_then(normalize_color);
    let background = settings
        .get("background")
        .and_then(Value::as_str)
        .and_then(normalize_color);
    let font_style = settings
        .get("fontStyle")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|style| !style.is_empty())
        .map(String::from);
    (foreground.is_some() || background.is_some() || font_style.is_some()).then_some(TokenColor {
        scopes,
        foreground,
        background,
        font_style,
    })
}

fn split_scopes(scope: &str) -> Vec<String> {
    scope
        .split(',')
        .map(str::trim)
        .filter(|scope| !scope.is_empty())
        .map(String::from)
        .collect()
}

fn score(selector: &str, scope: &str) -> usize {
    if selector.contains(char::is_whitespace) {
        return 0;
    }
    let hit = scope == selector
        || scope
            .strip_prefix(selector)
            .is_some_and(|rest| rest.starts_with('.'));
    if hit { selector.split('.').count() } else { 0 }
}

/// Normalize `#rgb`, `#rgba`, `#rrggbb` and `#rrggbbaa` to lower-case
/// `#rrggbb`.
///
/// Alpha is dropped: the editor composites theme colours over opaque surfaces,
/// so an eight-digit colour keeps its RGB part.
pub fn normalize_color(input: &str) -> Option<String> {
    let (red, green, blue, _) = parse_color(input)?;
    Some(format!("#{red:02x}{green:02x}{blue:02x}"))
}

/// Parse a hex colour into RGBA.
pub fn parse_color(input: &str) -> Option<(u8, u8, u8, u8)> {
    let hex = input.trim().strip_prefix('#')?;
    if hex.is_empty() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let nibble = |byte: u8| (byte as char).to_digit(16).unwrap_or(0) as u8;
    let pair = |index: usize| {
        let bytes = hex.as_bytes();
        nibble(bytes[index]) * 16 + nibble(bytes[index + 1])
    };
    match hex.len() {
        3 | 4 => {
            let bytes = hex.as_bytes();
            let red = nibble(bytes[0]) * 17;
            let green = nibble(bytes[1]) * 17;
            let blue = nibble(bytes[2]) * 17;
            let alpha = if hex.len() == 4 {
                nibble(bytes[3]) * 17
            } else {
                255
            };
            Some((red, green, blue, alpha))
        }
        6 | 8 => {
            let alpha = if hex.len() == 8 { pair(6) } else { 255 };
            Some((pair(0), pair(2), pair(4), alpha))
        }
        _ => None,
    }
}

fn luminance(red: u8, green: u8, blue: u8) -> f64 {
    let channel = |value: u8| {
        let value = value as f64 / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(red) + 0.7152 * channel(green) + 0.0722 * channel(blue)
}

/// Semantic scope names and the TextMate selectors that feed them, most
/// specific first.
const SCOPES: &[(&str, &[&str])] = &[
    (
        "comment",
        &["comment.line.double-slash", "comment.block", "comment"],
    ),
    ("comment.doc", &["comment.block.documentation"]),
    ("string", &["string.quoted.double", "string"]),
    ("string.escape", &["constant.character.escape"]),
    ("string.regex", &["string.regexp"]),
    ("number", &["constant.numeric.integer", "constant.numeric"]),
    ("boolean", &["constant.language.boolean"]),
    (
        "constant",
        &[
            "constant.language",
            "support.constant",
            "variable.other.constant",
            "constant.other",
        ],
    ),
    ("operator", &["keyword.operator"]),
    ("preproc", &["keyword.control.import", "meta.preprocessor"]),
    (
        "keyword",
        &[
            "keyword.control",
            "storage.type",
            "keyword",
            "storage.modifier",
        ],
    ),
    (
        "type",
        &[
            "entity.name.type",
            "support.type",
            "entity.name.class",
            "storage.type.primitive",
        ],
    ),
    (
        "function",
        &[
            "entity.name.function",
            "support.function",
            "meta.function-call",
        ],
    ),
    ("tag", &["entity.name.tag"]),
    ("attribute", &["entity.other.attribute-name"]),
    ("label", &["entity.name.label"]),
    ("title", &["markup.heading", "entity.name.section"]),
    ("variable.special", &["variable.language"]),
    (
        "property",
        &[
            "variable.other.property",
            "variable.other.object.property",
            "support.variable.property",
            "meta.object-literal.key",
        ],
    ),
    (
        "variable",
        &["variable.other.readwrite", "variable.other", "variable"],
    ),
    ("enum", &["entity.name.type.enum"]),
    ("variant", &["variable.other.enummember"]),
    ("emphasis.strong", &["markup.bold"]),
    ("emphasis", &["markup.italic"]),
    ("link_uri", &["markup.underline.link"]),
    ("link_text", &["string.other.link"]),
    ("text.literal", &["markup.inline.raw", "markup.raw"]),
    (
        "punctuation.list_marker",
        &["punctuation.definition.list.begin.markdown", "markup.list"],
    ),
    (
        "punctuation.bracket",
        &["punctuation.section.block", "meta.brace"],
    ),
    (
        "punctuation.delimiter",
        &["punctuation.separator", "punctuation.terminator"],
    ),
    ("punctuation", &["punctuation"]),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const DRACULA: &str = r##"{
        "name": "Dracula",
        "type": "dark",
        "colors": {
            "editor.background": "#282A36",
            "editor.foreground": "#F8F8F2",
            "sideBar.background": "#21222C",
            "titleBar.activeBackground": "#21222C",
            "list.hoverBackground": "#44475A75",
            "list.activeSelectionBackground": "#44475A",
            "editorLineNumber.foreground": "#6272A4",
            "editor.selectionBackground": "#44475A",
            "button.background": "#44475A",
            "button.foreground": "#F8F8F2",
            "activityBarBadge.background": "#FF79C6",
            "activityBarBadge.foreground": "#F8F8F2",
            "textLink.foreground": "#8BE9FD",
            "errorForeground": "#FF5555",
            "terminal.ansiGreen": "#50FA7B",
            "terminal.ansiYellow": "#F1FA8C",
            "editorGutter.addedBackground": "#50FA7B80"
        },
        "tokenColors": [
            { "scope": ["comment", "punctuation.definition.comment"], "settings": { "foreground": "#6272A4" } },
            { "scope": "string", "settings": { "foreground": "#F1FA8C" } },
            { "scope": "keyword, storage.type, storage.modifier", "settings": { "foreground": "#FF79C6" } },
            { "scope": "keyword.operator", "settings": { "foreground": "#FF79C6" } },
            { "scope": ["entity.name.function", "support.function"], "settings": { "foreground": "#50FA7B" } },
            { "scope": "constant.numeric", "settings": { "foreground": "#BD93F9" } },
            { "scope": "entity.name.type, support.type", "settings": { "fontStyle": "italic", "foreground": "#8BE9FD" } },
            { "scope": "source.python keyword", "settings": { "foreground": "#000000" } },
            { "scope": "variable.parameter", "settings": { "fontStyle": "italic", "foreground": "#FFB86C" } }
        ]
    }"##;

    fn theme(text: &str) -> ExtTheme {
        parse(text).unwrap()
    }

    #[test]
    fn reads_json_with_comments_bom_and_trailing_commas() {
        let text = "\u{feff}{ /* c */ \"name\": \"X\", // x\n \"colors\": { \"editor.background\": \"#fff\", }, }";
        let parsed = theme(text);
        assert_eq!(parsed.name, "X");
        assert_eq!(parsed.color("editor.background"), Some("#ffffff"));
        assert!(parse("not a theme").is_err());
        assert!(parse("[]").is_err());
    }

    #[test]
    fn normalizes_short_and_alpha_hex() {
        assert_eq!(normalize_color("#282A36").as_deref(), Some("#282a36"));
        assert_eq!(normalize_color("#fff").as_deref(), Some("#ffffff"));
        assert_eq!(normalize_color("#FFF0").as_deref(), Some("#ffffff"));
        assert_eq!(normalize_color("#44475A80").as_deref(), Some("#44475a"));
        assert_eq!(parse_color("#44475A80"), Some((0x44, 0x47, 0x5a, 0x80)));
        assert_eq!(normalize_color("red"), None);
        assert_eq!(normalize_color("#12345"), None);
        assert_eq!(normalize_color("#"), None);
    }

    #[test]
    fn dracula_kind_colors_and_rules() {
        let parsed = theme(DRACULA);
        assert_eq!(parsed.name, "Dracula");
        assert_eq!(parsed.kind, ThemeKind::Dark);
        assert!(parsed.is_dark());
        assert_eq!(parsed.editor_background(), Some("#282a36"));
        assert_eq!(parsed.editor_foreground(), Some("#f8f8f2"));
        assert_eq!(parsed.color("list.hoverBackground"), Some("#44475a"));
        assert_eq!(parsed.token_colors[1].scopes, ["string".to_string()]);
        assert_eq!(
            parsed.token_colors[2].scopes,
            [
                "keyword".to_string(),
                "storage.type".to_string(),
                "storage.modifier".to_string()
            ]
        );
        let workbench = parsed.workbench_colors();
        assert_eq!(workbench.get("editor.background"), Some(&"#282a36"));
        assert!(!workbench.contains_key("missing"));
    }

    #[test]
    fn kind_falls_back_to_the_background() {
        let dark = theme(r##"{ "colors": { "editor.background": "#101010" } }"##);
        assert_eq!(dark.kind, ThemeKind::Unknown);
        assert!(dark.is_dark());
        let light = theme(r##"{ "colors": { "editor.background": "#fafafa" } }"##);
        assert!(!light.is_dark());
        assert!(!theme(r#"{ "type": "light" }"#).is_dark());
        assert!(theme(r#"{ "type": "hc" }"#).is_dark());
        assert_eq!(ThemeKind::parse("hcLight"), ThemeKind::HighContrastLight);
        assert_eq!(ThemeKind::Dark.as_str(), "dark");
    }

    #[test]
    fn includes_merge_base_first() {
        let base = r##"{ "name": "Base", "type": "dark",
            "colors": { "editor.background": "#101010", "editor.foreground": "#eeeeee" },
            "tokenColors": [{ "scope": "string", "settings": { "foreground": "#00ff00" } }] }"##;
        let top = r##"{ "name": "Top", "include": "./base.json",
            "colors": { "editor.background": "#202020" },
            "tokenColors": [{ "scope": "string", "settings": { "foreground": "#ff0000" } }] }"##;
        let files: HashMap<&str, &str> = HashMap::from([("./base.json", base)]);
        let parsed = parse_with(top, |path| files.get(path).map(|text| text.to_string())).unwrap();
        assert_eq!(parsed.name, "Top");
        assert_eq!(parsed.kind, ThemeKind::Dark);
        assert_eq!(parsed.color("editor.background"), Some("#202020"));
        assert_eq!(parsed.color("editor.foreground"), Some("#eeeeee"));
        assert_eq!(parsed.token_colors.len(), 2);
        assert_eq!(
            parsed.resolve_style("string").map(|style| style.hex),
            Some("#ff0000".to_string())
        );

        let missing = parse_with(top, |_| None).unwrap();
        assert_eq!(missing.color("editor.background"), Some("#202020"));
        assert_eq!(missing.token_colors.len(), 1);
    }

    #[test]
    fn include_cycles_stop() {
        let files: HashMap<&str, &str> = HashMap::from([
            ("a.json", r##"{"include":"b.json","colors":{"a":"#000"}}"##),
            ("b.json", r##"{"include":"a.json","colors":{"b":"#fff"}}"##),
        ]);
        let parsed = parse_with(
            r##"{"include":"a.json","colors":{"c":"#123456"}}"##,
            |path| files.get(path).map(|text| text.to_string()),
        )
        .unwrap();
        assert_eq!(parsed.color("c"), Some("#123456"));
        assert!(parsed.color("a").is_some());
    }

    #[test]
    fn token_colors_can_be_a_resolved_file() {
        let files: HashMap<&str, &str> = HashMap::from([(
            "./colors.json",
            r##"{ "tokenColors": [{ "scope": "keyword", "settings": { "foreground": "#ff00ff" } }] }"##,
        )]);
        let parsed = parse_with(
            r##"{ "tokenColors": "./colors.json", "settings": [{ "scope": "string", "settings": { "foreground": "#00ff00" } }] }"##,
            |path| files.get(path).map(|text| text.to_string()),
        )
        .unwrap();
        assert_eq!(parsed.token_colors.len(), 2);
        assert_eq!(
            parsed.resolve_style("keyword").map(|style| style.hex),
            Some("#ff00ff".to_string())
        );
    }

    #[test]
    fn scopes_resolve_like_vs_code() {
        let parsed = theme(DRACULA);
        assert_eq!(
            parsed
                .resolve_style("keyword.control")
                .map(|style| style.hex),
            Some("#ff79c6".to_string())
        );
        assert_eq!(
            parsed
                .resolve_style("entity.name.type")
                .map(|style| style.hex),
            Some("#8be9fd".to_string())
        );
        assert!(parsed.resolve_style("entity.name.type").unwrap().italic);
        assert_eq!(parsed.resolve_style("keywords"), None);
        let rules = vec![
            serde_json::json!({ "scope": "string", "settings": { "foreground": "#111111" } }),
            serde_json::json!({ "scope": "string", "settings": { "foreground": "#222222" } }),
            serde_json::json!({ "scope": "string.quoted", "settings": { "fontStyle": "bold" } }),
        ];
        let parsed = ExtTheme {
            token_colors: rules.iter().filter_map(token_color).collect(),
            colors: BTreeMap::from([("editor.foreground".to_string(), "#abcdef".to_string())]),
            ..Default::default()
        };
        let style = parsed.resolve_style("string.quoted.double").unwrap();
        assert_eq!((style.hex.as_str(), style.bold), ("#222222", true));
    }

    #[test]
    fn syntax_map_maps_common_scopes() {
        let parsed = theme(DRACULA);
        let map: HashMap<&str, (String, bool, bool)> = parsed
            .syntax_map()
            .into_iter()
            .map(|(scope, hex, bold, italic)| (scope, (hex, bold, italic)))
            .collect();
        assert_eq!(map["keyword"].0, "#ff79c6");
        assert_eq!(map["string"].0, "#f1fa8c");
        assert_eq!(map["comment"].0, "#6272a4");
        assert_eq!(map["function"].0, "#50fa7b");
        assert_eq!(map["number"].0, "#bd93f9");
        assert_eq!(map["type"].0, "#8be9fd");
        assert!(map["type"].1 || map["type"].2);
        assert!(map["type"].2);
        assert!(!map.contains_key("tag"));
        assert!(parsed.syntax_map().len() >= 6);
    }

    #[test]
    fn a_bold_only_rule_keeps_the_editor_foreground() {
        let parsed = theme(
            r##"{ "colors": { "editor.foreground": "#abcdef" },
                 "tokenColors": [{ "scope": "keyword", "settings": { "fontStyle": "bold" } }] }"##,
        );
        let style = parsed.resolve_style("keyword.control").unwrap();
        assert_eq!(
            (style.hex.as_str(), style.bold, style.italic),
            ("#abcdef", true, false)
        );
    }
}
