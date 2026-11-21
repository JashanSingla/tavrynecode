use crate::document::{detect_newline, join_lines, normalize_newlines, split_lines};
use crate::engine::{FormatError, Formatter};
use crate::options::FormatOptions;

/// Native Markdown formatter.
///
/// The formatter normalizes trailing whitespace and blank-line runs while
/// leaving fenced code blocks untouched. Markdown hard line breaks (two or more
/// trailing spaces) are preserved because removing them would change meaning.
pub struct MarkdownFormatter;

impl Formatter for MarkdownFormatter {
    fn language(&self) -> &'static str {
        "markdown"
    }

    fn format(&self, source: &str, options: &FormatOptions) -> Result<String, FormatError> {
        format_markdown(source, options)
    }
}

pub fn format_markdown(source: &str, options: &FormatOptions) -> Result<String, FormatError> {
    let newline = detect_newline(source);
    let normalized = normalize_newlines(source);
    let lines = split_lines(&normalized);
    let mut output: Vec<String> = Vec::new();
    let mut fence: Option<&'static str> = None;
    let mut blank_run = 0usize;

    for raw in lines {
        if let Some(active) = fence {
            output.push(raw.to_string());
            if fence_marker(raw) == Some(active) {
                fence = None;
            }
            blank_run = 0;
            continue;
        }

        if let Some(marker) = fence_marker(raw) {
            output.push(raw.to_string());
            fence = Some(marker);
            blank_run = 0;
            continue;
        }

        if raw.trim().is_empty() {
            blank_run += 1;
            if blank_run == 1 && !output.is_empty() {
                output.push(String::new());
            }
            continue;
        }

        blank_run = 0;
        output.push(normalize_line(raw, options));
    }

    while output.first().map(|line| line.is_empty()).unwrap_or(false) {
        output.remove(0);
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

fn normalize_line(line: &str, options: &FormatOptions) -> String {
    if !options.trim_trailing_whitespace {
        return line.to_string();
    }
    let trimmed = line.trim_end();
    let trailing_spaces = line.chars().rev().take_while(|ch| *ch == ' ').count();
    if trailing_spaces >= 2 {
        format!("{trimmed}  ")
    } else {
        trimmed.to_string()
    }
}

fn fence_marker(line: &str) -> Option<&'static str> {
    let trimmed = line.trim_start();
    if trimmed.starts_with("```") {
        Some("```")
    } else if trimmed.starts_with("~~~") {
        Some("~~~")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_blank_line_runs() {
        let source = "# Title\n\n\n\nText\n\n\n\n\nMore\n";
        assert_eq!(
            format_markdown(source, &FormatOptions::default()).unwrap(),
            "# Title\n\nText\n\nMore\n"
        );
    }

    #[test]
    fn preserves_fenced_code_verbatim() {
        let source = "Text\n```rust\nfn main() {   \n\n\n}\n```\nEnd\n";
        let output = format_markdown(source, &FormatOptions::default()).unwrap();
        assert!(output.contains("fn main() {   \n\n\n}\n"));
    }

    #[test]
    fn preserves_markdown_hard_breaks() {
        let source = "first line  \nsecond line   \nthird\n";
        let output = format_markdown(source, &FormatOptions::default()).unwrap();
        assert_eq!(output, "first line  \nsecond line  \nthird\n");
    }

    #[test]
    fn removes_leading_and_trailing_blank_lines() {
        let source = "\n\n# Title\n\nText\n\n\n";
        assert_eq!(
            format_markdown(source, &FormatOptions::default()).unwrap(),
            "# Title\n\nText\n"
        );
    }

    #[test]
    fn can_disable_trailing_newline() {
        let options = FormatOptions {
            trailing_newline: false,
            ..FormatOptions::default()
        };
        assert_eq!(format_markdown("# Title\n", &options).unwrap(), "# Title");
    }
}
