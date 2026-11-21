use crate::document::{detect_newline, join_lines, normalize_newlines, split_lines};
use crate::engine::{FormatError, Formatter};
use crate::options::FormatOptions;

/// Native YAML formatter.
///
/// YAML is notoriously hard to re-emit without changing semantics, so this
/// formatter is intentionally conservative: it normalizes mapping spacing,
/// blank lines and trailing whitespace while preserving block scalars and
/// indentation exactly.
pub struct YamlFormatter;

impl Formatter for YamlFormatter {
    fn language(&self) -> &'static str {
        "yaml"
    }

    fn format(&self, source: &str, options: &FormatOptions) -> Result<String, FormatError> {
        format_yaml(source, options)
    }
}

pub fn format_yaml(source: &str, options: &FormatOptions) -> Result<String, FormatError> {
    if source.trim().is_empty() {
        return Ok(String::new());
    }

    let newline = detect_newline(source);
    let normalized = normalize_newlines(source);
    let lines = split_lines(&normalized);
    let mut output: Vec<String> = Vec::new();
    let mut block_indent: Option<usize> = None;

    for raw in lines {
        let line = if options.trim_trailing_whitespace {
            raw.trim_end()
        } else {
            raw
        };
        let indentation = line.chars().take_while(|ch| *ch == ' ').count();

        if let Some(parent_indent) = block_indent {
            if line.trim().is_empty() {
                output.push(String::new());
                continue;
            }
            if indentation > parent_indent {
                output.push(line.to_string());
                continue;
            }
            block_indent = None;
        }

        if line.trim().is_empty() {
            if output.last().map(|line| !line.is_empty()).unwrap_or(false) {
                output.push(String::new());
            }
            continue;
        }

        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            output.push(format!("{}{}", " ".repeat(indentation), trimmed));
            continue;
        }

        output.push(normalize_mapping(line));
        if is_block_scalar_start(trimmed) {
            block_indent = Some(indentation);
        }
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

fn normalize_mapping(line: &str) -> String {
    let Some(colon) = find_mapping_colon(line) else {
        return line.trim_end().to_string();
    };
    let key = line[..colon].trim_end();
    let value = line[colon + 1..].trim_start();
    if value.is_empty() {
        format!("{key}:")
    } else {
        format!("{key}: {value}")
    }
}

fn find_mapping_colon(line: &str) -> Option<usize> {
    let chars: Vec<char> = line.chars().collect();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, ch) in chars.iter().enumerate() {
        if let Some(active) = quote {
            if escaped {
                escaped = false;
            } else if *ch == '\\' && active == '"' {
                escaped = true;
            } else if *ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(*ch),
            ':' => {
                let next = chars.get(index + 1);
                if next.map(|next| next.is_whitespace()).unwrap_or(true) {
                    return Some(byte_index(line, index));
                }
            }
            _ => {}
        }
    }
    None
}

fn byte_index(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

fn is_block_scalar_start(trimmed: &str) -> bool {
    let without_comment = trimmed.split(" #").next().unwrap_or(trimmed).trim_end();
    let token = without_comment.split_whitespace().last().unwrap_or("");
    let mut chars = token.chars();
    match chars.next() {
        Some('|') | Some('>') => chars.all(|ch| ch.is_ascii_digit() || ch == '+' || ch == '-'),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_mapping_spacing() {
        let source = "name:   tavryne\nversion: 1\nurl: http://example.com\n";
        assert_eq!(
            format_yaml(source, &FormatOptions::default()).unwrap(),
            "name: tavryne\nversion: 1\nurl: http://example.com\n"
        );
    }

    #[test]
    fn preserves_comments_and_indentation() {
        let source = "root:\n  # child\n  child:   value\n";
        assert_eq!(
            format_yaml(source, &FormatOptions::default()).unwrap(),
            "root:\n  # child\n  child: value\n"
        );
    }

    #[test]
    fn preserves_block_scalars_verbatim() {
        let source = "script: |\n  line one\n  key:   keep\nnext: 1\n";
        let output = format_yaml(source, &FormatOptions::default()).unwrap();
        assert!(output.contains("  key:   keep\n"));
        assert!(output.ends_with("next: 1\n"));
    }

    #[test]
    fn collapses_extra_blank_lines() {
        let source = "a: 1\n\n\n\nb: 2\n";
        assert_eq!(
            format_yaml(source, &FormatOptions::default()).unwrap(),
            "a: 1\n\nb: 2\n"
        );
    }

    #[test]
    fn leaves_list_items_and_urls_alone() {
        let source = "items:\n  - name: first\n    url: https://example.com/a:b\n";
        let output = format_yaml(source, &FormatOptions::default()).unwrap();
        assert_eq!(output, source);
    }

    #[test]
    fn honours_trailing_newline_option() {
        let options = FormatOptions {
            trailing_newline: false,
            ..FormatOptions::default()
        };
        assert_eq!(format_yaml("a: 1\n", &options).unwrap(), "a: 1");
    }
}
