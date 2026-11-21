use crate::document::{detect_newline, join_lines, normalize_newlines, split_lines};
use crate::engine::{FormatError, Formatter};
use crate::options::FormatOptions;

/// Native TOML formatter.
///
/// The document is validated with the `toml` parser, then formatted line by
/// line so comments, key order and multi-line strings survive. A parse-and-
/// reserialize approach would silently discard all three.
pub struct TomlFormatter;

impl Formatter for TomlFormatter {
    fn language(&self) -> &'static str {
        "toml"
    }

    fn format(&self, source: &str, options: &FormatOptions) -> Result<String, FormatError> {
        format_toml(source, options)
    }
}

pub fn format_toml(source: &str, options: &FormatOptions) -> Result<String, FormatError> {
    if source.trim().is_empty() {
        return Ok(String::new());
    }

    toml::from_str::<toml::Value>(source).map_err(|error| FormatError::Syntax {
        language: "toml",
        message: error.to_string(),
    })?;

    let newline = detect_newline(source);
    let normalized = normalize_newlines(source);
    let lines = split_lines(&normalized);
    let indent = options.indent_unit();

    let mut output: Vec<String> = Vec::new();
    let mut array_depth = 0usize;
    let mut multiline: Option<&'static str> = None;

    for raw in lines {
        if let Some(delimiter) = multiline {
            output.push(raw.to_string());
            if raw.matches(delimiter).count() % 2 == 1 {
                multiline = None;
            }
            continue;
        }

        let line = if options.trim_trailing_whitespace {
            raw.trim_end()
        } else {
            raw
        };
        let trimmed = line.trim_start();

        if trimmed.is_empty() {
            if output.last().map(|line| !line.is_empty()).unwrap_or(false) {
                output.push(String::new());
            }
            continue;
        }

        if trimmed.starts_with('#') {
            let level = array_depth.saturating_sub(usize::from(trimmed.starts_with(']')));
            output.push(format!("{}{}", indent.repeat(level), trimmed));
            continue;
        }

        if array_depth == 0 && trimmed.starts_with('[') {
            let header = normalize_table_header(trimmed);
            let last_is_comment = output
                .last()
                .map(|line| line.trim_start().starts_with('#'))
                .unwrap_or(false);
            if !output.is_empty()
                && !last_is_comment
                && output.last().map(|line| !line.is_empty()).unwrap_or(false)
            {
                output.push(String::new());
            }
            output.push(header);
            continue;
        }

        if array_depth > 0 {
            let closing = trimmed.starts_with(']');
            let level = array_depth.saturating_sub(usize::from(closing));
            output.push(format!("{}{}", indent.repeat(level), trimmed));
        } else {
            output.push(normalize_key_value(trimmed));
        }

        if let Some(delimiter) = multiline_opener(trimmed) {
            multiline = Some(delimiter);
            continue;
        }
        array_depth = update_array_depth(array_depth, trimmed);
    }

    while output.last().map(|line| line.is_empty()).unwrap_or(false) {
        output.pop();
    }

    Ok(join_lines(
        output.iter().map(String::as_str),
        newline,
        options.trailing_newline,
    ))
}

fn normalize_table_header(line: &str) -> String {
    let trimmed = line.trim();
    let double = trimmed.starts_with("[[");
    let open = if double { 2 } else { 1 };
    let close = if double { 2 } else { 1 };
    if trimmed.len() <= open + close {
        return trimmed.to_string();
    }
    let inner = trimmed[open..trimmed.len() - close].trim();
    if double {
        format!("[[{inner}]]")
    } else {
        format!("[{inner}]")
    }
}

fn normalize_key_value(line: &str) -> String {
    let Some(equals) = find_assignment(line) else {
        return line.to_string();
    };
    let key = line[..equals].trim_end();
    let value = line[equals + 1..].trim();
    if value.is_empty() {
        format!("{key} =")
    } else {
        format!("{key} = {value}")
    }
}

fn find_assignment(line: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if let Some(active) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' && active == '"' {
                escaped = true;
            } else if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '=' => return Some(index),
            _ => {}
        }
    }
    None
}

fn update_array_depth(mut depth: usize, line: &str) -> usize {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in line.chars() {
        if let Some(active) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' && active == '"' {
                escaped = true;
            } else if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

fn multiline_opener(line: &str) -> Option<&'static str> {
    for delimiter in ["\"\"\"", "'''"] {
        let count = line.matches(delimiter).count();
        if count % 2 == 1 {
            return Some(delimiter);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_key_value_spacing() {
        let source = "name=\"tavryne\"\nversion= \"0.1.0\"\n";
        assert_eq!(
            format_toml(source, &FormatOptions::default()).unwrap(),
            "name = \"tavryne\"\nversion = \"0.1.0\"\n"
        );
    }

    #[test]
    fn normalizes_table_headers_and_separates_tables() {
        let source = "[ package ]\nname=\"x\"\n\n\n[ dependencies ]\nserde=\"1\"\n";
        assert_eq!(
            format_toml(source, &FormatOptions::default()).unwrap(),
            "[package]\nname = \"x\"\n\n[dependencies]\nserde = \"1\"\n"
        );
    }

    #[test]
    fn preserves_comments_and_attaches_them_to_tables() {
        let source = "# top\n[package]\n# name\nname = \"x\"\n";
        assert_eq!(
            format_toml(source, &FormatOptions::default()).unwrap(),
            "# top\n[package]\n# name\nname = \"x\"\n"
        );
    }

    #[test]
    fn indents_array_elements_and_dedents_the_closer() {
        let source = "values = [\n1,\n2,\n]\n";
        assert_eq!(
            format_toml(source, &FormatOptions::default()).unwrap(),
            "values = [\n    1,\n    2,\n]\n"
        );
    }

    #[test]
    fn preserves_multiline_strings_verbatim() {
        let source = "text = \"\"\"\n  [not.a.table]\n  value =  1\n\"\"\"\nnext = 2\n";
        let output = format_toml(source, &FormatOptions::default()).unwrap();
        assert!(output.contains("  [not.a.table]\n  value =  1"));
        assert!(output.ends_with("next = 2\n"));
    }

    #[test]
    fn supports_array_of_tables_headers() {
        let source = "[[ items ]]\nname=\"a\"\n[[items]]\nname=\"b\"\n";
        let output = format_toml(source, &FormatOptions::default()).unwrap();
        assert!(output.contains("[[items]]"));
        assert_eq!(output.matches("[[items]]").count(), 2);
    }

    #[test]
    fn rejects_invalid_toml() {
        let error = format_toml("name = ", &FormatOptions::default()).unwrap_err();
        assert!(matches!(error, FormatError::Syntax { .. }));
    }

    #[test]
    fn empty_document_stays_empty() {
        assert_eq!(
            format_toml("  \n\n", &FormatOptions::default()).unwrap(),
            ""
        );
    }
}
