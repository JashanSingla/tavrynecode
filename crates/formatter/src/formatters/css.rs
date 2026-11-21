use crate::document::detect_newline;
use crate::engine::{FormatError, Formatter};
use crate::options::FormatOptions;

/// Native CSS/SCSS formatter.
///
/// This is a conservative token formatter rather than a full CSS parser. It
/// normalizes indentation, declaration spacing and blank lines between rules,
/// while preserving strings, comments and data URIs.
pub struct CssFormatter;

impl Formatter for CssFormatter {
    fn language(&self) -> &'static str {
        "css"
    }

    fn format(&self, source: &str, options: &FormatOptions) -> Result<String, FormatError> {
        format_css(source, options)
    }
}

pub fn format_css(source: &str, options: &FormatOptions) -> Result<String, FormatError> {
    let newline = detect_newline(source);
    let indent = options.indent_unit();
    let chars: Vec<char> = source.chars().collect();
    let mut output = String::new();
    let mut line = String::new();
    let mut depth = 0usize;
    let mut parentheses = 0usize;
    let mut url_depth: Option<usize> = None;
    let mut index = 0usize;

    while index < chars.len() {
        let ch = chars[index];
        match ch {
            '/' if chars.get(index + 1) == Some(&'*') => {
                let mut end = index + 2;
                while end + 1 < chars.len() && !(chars[end] == '*' && chars[end + 1] == '/') {
                    end += 1;
                }
                let end = (end + 2).min(chars.len());
                let comment: String = chars[index..end].iter().collect();
                flush_line(&mut output, &mut line, depth, &indent, newline);
                write_comment(&mut output, &comment, depth, &indent, newline);
                index = end;
                continue;
            }
            '"' | '\'' => {
                let end = scan_string(&chars, index);
                line.extend(&chars[index..end]);
                index = end;
                continue;
            }
            '{' if parentheses == 0 => {
                let selector = line.trim().to_string();
                if depth == 0 && !selector.is_empty() && output.ends_with(&format!("}}{newline}")) {
                    output.push_str(newline);
                }
                output.push_str(&indent.repeat(depth));
                if !selector.is_empty() {
                    output.push_str(&selector);
                    output.push(' ');
                }
                output.push('{');
                output.push_str(newline);
                line.clear();
                depth += 1;
            }
            '}' if parentheses == 0 => {
                if !line.trim().is_empty() && !line.trim_end().ends_with(';') {
                    line.push(';');
                }
                flush_line(&mut output, &mut line, depth, &indent, newline);
                depth = depth.saturating_sub(1);
                output.push_str(&indent.repeat(depth));
                output.push('}');
                output.push_str(newline);
                line.clear();
                if chars.get(index + 1) == Some(&';') {
                    index += 1;
                }
            }
            ';' if parentheses == 0 => {
                line.push(';');
                flush_line(&mut output, &mut line, depth, &indent, newline);
            }
            ':' => {
                line.push(':');
                let property =
                    parentheses == 0 && depth > 0 && looks_like_property(&line[..line.len() - 1]);
                if property {
                    line.push(' ');
                }
            }
            '(' | '[' => {
                line.push(ch);
                parentheses += 1;
                if ch == '(' {
                    let head = line.trim_end();
                    let head = head.strip_suffix('(').unwrap_or(head);
                    if head.trim_end().to_ascii_lowercase().ends_with("url") {
                        url_depth = Some(parentheses);
                    }
                }
            }
            ')' | ']' => {
                line.push(ch);
                if url_depth == Some(parentheses) {
                    url_depth = None;
                }
                parentheses = parentheses.saturating_sub(1);
            }
            ',' => {
                line.push(',');
                if url_depth.is_none() {
                    line.push(' ');
                }
            }
            ch if ch.is_whitespace() => {
                if !line.is_empty() && !line.ends_with(' ') {
                    line.push(' ');
                }
            }
            ch => line.push(ch),
        }
        index += 1;
    }

    flush_line(&mut output, &mut line, depth, &indent, newline);

    let mut end = output.len();
    while end > 0 && matches!(output.as_bytes()[end - 1], b'\n' | b'\r') {
        end -= 1;
    }
    let mut result = output[..end].to_string();
    if options.trailing_newline && !result.is_empty() {
        result.push_str(newline);
    }
    Ok(result)
}

fn flush_line(output: &mut String, line: &mut String, depth: usize, indent: &str, newline: &str) {
    let trimmed = line.trim();
    if !trimmed.is_empty() {
        output.push_str(&indent.repeat(depth));
        output.push_str(trimmed);
        output.push_str(newline);
    }
    line.clear();
}

fn write_comment(output: &mut String, comment: &str, depth: usize, indent: &str, newline: &str) {
    let normalized = comment.replace("\r\n", "\n").replace('\r', "\n");
    for (index, part) in normalized.split('\n').enumerate() {
        if index > 0 {
            output.push_str(newline);
        }
        output.push_str(&indent.repeat(depth));
        output.push_str(part.trim());
    }
    output.push_str(newline);
}

fn scan_string(chars: &[char], start: usize) -> usize {
    let quote = chars[start];
    let mut index = start + 1;
    while index < chars.len() {
        if chars[index] == '\\' {
            index += 2;
            continue;
        }
        if chars[index] == quote {
            return index + 1;
        }
        index += 1;
    }
    chars.len()
}

fn looks_like_property(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.starts_with(['&', '.', '#', ':', '[', '@', '>', '+', '~', '*']) {
        return false;
    }
    trimmed
        .chars()
        .all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '_' | '$'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_a_simple_rule() {
        let source = "body{color:red;margin:0}";
        assert_eq!(
            format_css(source, &FormatOptions::default()).unwrap(),
            "body {\n    color: red;\n    margin: 0;\n}\n"
        );
    }

    #[test]
    fn indents_nested_at_rules() {
        let source = "@media (max-width:600px){.a{display:none;}}";
        assert_eq!(
            format_css(source, &FormatOptions::default()).unwrap(),
            "@media (max-width:600px) {\n    .a {\n        display: none;\n    }\n}\n"
        );
    }

    #[test]
    fn separates_top_level_rules_with_a_blank_line() {
        let source = "a{color:red}b{color:blue}";
        assert_eq!(
            format_css(source, &FormatOptions::default()).unwrap(),
            "a {\n    color: red;\n}\n\nb {\n    color: blue;\n}\n"
        );
    }

    #[test]
    fn preserves_strings_comments_and_data_uris() {
        let source = "a{content:\"}\";background:url(data:image/png;base64,abc)}/* note */";
        let output = format_css(source, &FormatOptions::default()).unwrap();
        assert!(output.contains("content: \"}\";"));
        assert!(output.contains("url(data:image/png;base64,abc);"));
        assert!(output.contains("/* note */"));
    }

    #[test]
    fn keeps_selector_pseudo_classes_together() {
        let source = "a:hover{color:red}";
        let output = format_css(source, &FormatOptions::default()).unwrap();
        assert!(output.starts_with("a:hover {"));
    }

    #[test]
    fn empty_input_stays_empty() {
        assert_eq!(format_css("   \n", &FormatOptions::default()).unwrap(), "");
    }
}
