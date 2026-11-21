use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::options::{IndentOptions, IndentStyle};

#[derive(Debug, Clone, Default)]
pub struct EditorConfigProperties {
    pub indent_style: Option<IndentStyle>,
    pub indent_size: Option<usize>,
    pub tab_width: Option<usize>,
    pub end_of_line: Option<String>,
    pub charset: Option<String>,
    pub trim_trailing_whitespace: Option<bool>,
    pub insert_final_newline: Option<bool>,
    pub max_line_length: Option<usize>,
}

impl EditorConfigProperties {
    pub fn apply_to(&self, options: &mut IndentOptions) {
        if let Some(style) = self.indent_style {
            options.insert_spaces = style == IndentStyle::Spaces;
        }
        if let Some(tab_width) = self.tab_width {
            if tab_width > 0 {
                options.tab_size = tab_width;
            }
        }
        if let Some(indent_size) = self.indent_size {
            if indent_size > 0 {
                options.tab_size = indent_size;
            }
        }
    }
}

#[derive(Debug, Clone)]
struct Section {
    pattern: String,
    properties: BTreeMap<String, String>,
    base: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct EditorConfig {
    root: bool,
    sections: Vec<Section>,
}

impl EditorConfig {
    pub fn parse(text: &str, base: impl Into<PathBuf>) -> Self {
        let base = base.into();
        let mut config = Self::default();
        let mut current: Option<Section> = None;

        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }

            if line.starts_with('[') && line.ends_with(']') {
                if let Some(section) = current.take() {
                    config.sections.push(section);
                }
                let pattern = line[1..line.len() - 1].trim().to_string();
                current = Some(Section {
                    pattern,
                    properties: BTreeMap::new(),
                    base: base.clone(),
                });
                continue;
            }

            if let Some((key, value)) = line.split_once('=') {
                let key = key.trim().to_ascii_lowercase();
                let value = value.trim().to_string();
                if let Some(section) = current.as_mut() {
                    section.properties.insert(key, value);
                } else if key == "root" {
                    config.root = value.eq_ignore_ascii_case("true");
                }
            }
        }

        if let Some(section) = current {
            config.sections.push(section);
        }
        config
    }

    pub fn is_root(&self) -> bool {
        self.root
    }

    /// Load `.editorconfig` files from the filesystem root down to the file's
    /// directory, stopping at a file with `root = true`.
    pub fn load_for(path: &Path) -> Self {
        let directory = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf()
        };

        let mut chain = Vec::new();
        let mut cursor = Some(directory.as_path());
        while let Some(directory) = cursor {
            let candidate = directory.join(".editorconfig");
            if candidate.is_file() {
                if let Ok(text) = fs::read_to_string(&candidate) {
                    let config = Self::parse(&text, directory.to_path_buf());
                    let is_root = config.is_root();
                    chain.push(config);
                    if is_root {
                        break;
                    }
                }
            }
            cursor = directory.parent();
        }

        chain.reverse();
        let mut merged = Self::default();
        for config in chain {
            merged.root |= config.root;
            merged.sections.extend(config.sections);
        }
        merged
    }

    pub fn properties_for(&self, path: &Path) -> EditorConfigProperties {
        let mut properties = EditorConfigProperties::default();
        let mut indent_size_is_tab = false;
        let mut pairs = BTreeMap::new();

        for section in &self.sections {
            let relative = path
                .strip_prefix(&section.base)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            let file_name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();

            let pattern = section.pattern.trim_start_matches('/');
            let candidate = if section.pattern.contains('/') {
                relative.as_str()
            } else {
                file_name.as_str()
            };

            if glob_match(pattern, candidate) {
                for (key, value) in &section.properties {
                    pairs.insert(key.clone(), value.clone());
                }
            }
        }

        for (key, value) in pairs {
            match key.as_str() {
                "indent_style" => match value.to_ascii_lowercase().as_str() {
                    "tab" => properties.indent_style = Some(IndentStyle::Tabs),
                    "space" => properties.indent_style = Some(IndentStyle::Spaces),
                    _ => {}
                },
                "indent_size" => {
                    if value.eq_ignore_ascii_case("tab") {
                        indent_size_is_tab = true;
                    } else if let Ok(size) = value.parse::<usize>() {
                        properties.indent_size = Some(size);
                    }
                }
                "tab_width" => {
                    if let Ok(width) = value.parse::<usize>() {
                        properties.tab_width = Some(width);
                    }
                }
                "end_of_line" => properties.end_of_line = Some(value),
                "charset" => properties.charset = Some(value),
                "trim_trailing_whitespace" => {
                    properties.trim_trailing_whitespace = parse_bool(&value)
                }
                "insert_final_newline" => properties.insert_final_newline = parse_bool(&value),
                "max_line_length" => {
                    if let Ok(length) = value.parse::<usize>() {
                        properties.max_line_length = Some(length);
                    }
                }
                _ => {}
            }
        }

        if indent_size_is_tab {
            properties.indent_size = properties.tab_width;
        }
        if properties.indent_size.is_none() {
            if let Some(tab_width) = properties.tab_width {
                properties.indent_size = Some(tab_width);
            }
        }
        if properties.tab_width.is_none() {
            properties.tab_width = properties.indent_size;
        }

        properties
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn glob_match(pattern: &str, text: &str) -> bool {
    for expanded in expand_braces(pattern) {
        if glob_match_inner(&expanded, text) {
            return true;
        }
    }
    false
}

fn expand_braces(pattern: &str) -> Vec<String> {
    let Some(open) = pattern.find('{') else {
        return vec![pattern.to_string()];
    };
    let Some(close_relative) = pattern[open..].find('}') else {
        return vec![pattern.to_string()];
    };
    let close = open + close_relative;
    let prefix = &pattern[..open];
    let suffix = &pattern[close + 1..];
    let alternatives = &pattern[open + 1..close];

    let mut out = Vec::new();
    for alternative in split_alternatives(alternatives) {
        let combined = format!("{prefix}{alternative}{suffix}");
        out.extend(expand_braces(&combined));
    }
    out
}

fn split_alternatives(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for (index, ch) in input.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(input[start..index].to_string());
                start = index + 1;
            }
            _ => {}
        }
    }
    out.push(input[start..].to_string());
    out
}

fn glob_match_inner(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    match_from(&pattern, &text, 0, 0)
}

fn match_from(pattern: &[char], text: &[char], mut pi: usize, mut ti: usize) -> bool {
    while pi < pattern.len() {
        match pattern[pi] {
            '*' => {
                let double = pattern.get(pi + 1) == Some(&'*');
                let next = if double { pi + 2 } else { pi + 1 };
                if double {
                    // Consume an optional following slash so `**/foo` also matches `foo`.
                    if pattern.get(next) == Some(&'/') && match_from(pattern, text, next + 1, ti) {
                        return true;
                    }
                    for skip in ti..=text.len() {
                        if match_from(pattern, text, next, skip) {
                            return true;
                        }
                    }
                } else {
                    for skip in ti..=text.len() {
                        if skip > ti && text[skip - 1] == '/' {
                            break;
                        }
                        if match_from(pattern, text, next, skip) {
                            return true;
                        }
                    }
                }
                return false;
            }
            '?' => {
                if ti >= text.len() || text[ti] == '/' {
                    return false;
                }
                pi += 1;
                ti += 1;
            }
            '[' => {
                if ti >= text.len() {
                    return false;
                }
                let Some(close_relative) = pattern[pi + 1..].iter().position(|ch| *ch == ']')
                else {
                    return false;
                };
                let close = pi + 1 + close_relative;
                let class = &pattern[pi + 1..close];
                if !class_matches(class, text[ti]) {
                    return false;
                }
                pi = close + 1;
                ti += 1;
            }
            '\\' => {
                if pi + 1 >= pattern.len() {
                    return false;
                }
                if ti >= text.len() || pattern[pi + 1] != text[ti] {
                    return false;
                }
                pi += 2;
                ti += 1;
            }
            ch => {
                if ti >= text.len() || text[ti] != ch {
                    return false;
                }
                pi += 1;
                ti += 1;
            }
        }
    }
    ti == text.len()
}

fn class_matches(class: &[char], ch: char) -> bool {
    let (negated, class) = match class.first() {
        Some('!') | Some('^') => (true, &class[1..]),
        _ => (false, class),
    };
    let mut matched = false;
    let mut index = 0;
    while index < class.len() {
        if index + 2 < class.len() && class[index + 1] == '-' {
            if ch >= class[index] && ch <= class[index + 2] {
                matched = true;
            }
            index += 3;
        } else {
            if class[index] == ch {
                matched = true;
            }
            index += 1;
        }
    }
    if negated { !matched } else { matched }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sections_and_root() {
        let config = EditorConfig::parse(
            "root = true\n\n[*]\nindent_style = space\nindent_size = 2\n\n[*.rs]\nindent_size = 4\n",
            "/project",
        );
        assert!(config.is_root());
        let properties = config.properties_for(Path::new("/project/src/main.rs"));
        assert_eq!(properties.indent_size, Some(4));
        assert_eq!(properties.indent_style, Some(IndentStyle::Spaces));
    }

    #[test]
    fn glob_matches_basename_and_paths() {
        assert!(glob_match("*.rs", "main.rs"));
        assert!(!glob_match("*.rs", "main.py"));
        assert!(glob_match("**/*.rs", "src/main.rs"));
        assert!(glob_match("src/**/*.rs", "src/a/b/main.rs"));
        assert!(glob_match("*.{js,ts}", "index.ts"));
        assert!(glob_match("[abc].rs", "a.rs"));
        assert!(!glob_match("[!abc].rs", "a.rs"));
    }

    #[test]
    fn tab_indentation_is_supported() {
        let config = EditorConfig::parse(
            "[*]\nindent_style = tab\ntab_width = 8\nindent_size = tab\n",
            "/p",
        );
        let properties = config.properties_for(Path::new("/p/file.txt"));
        assert_eq!(properties.indent_style, Some(IndentStyle::Tabs));
        assert_eq!(properties.tab_width, Some(8));
        let mut options = IndentOptions::default();
        properties.apply_to(&mut options);
        assert!(!options.insert_spaces);
        assert_eq!(options.tab_size, 8);
    }

    #[test]
    fn later_sections_override_earlier_ones() {
        let config = EditorConfig::parse("[*]\nindent_size = 2\n[*.rs]\nindent_size = 4\n", "/p");
        let properties = config.properties_for(Path::new("/p/main.rs"));
        assert_eq!(properties.indent_size, Some(4));
    }

    #[test]
    fn loads_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("src");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(
            dir.path().join(".editorconfig"),
            "root = true\n[*.rs]\nindent_size = 3\n",
        )
        .unwrap();
        let config = EditorConfig::load_for(&nested.join("main.rs"));
        let properties = config.properties_for(&nested.join("main.rs"));
        assert_eq!(properties.indent_size, Some(3));
    }
}
