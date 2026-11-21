//! Line-oriented helpers shared by the native formatters.
//!
//! Formatting operates on plain `&str`, never on the editor buffer, which keeps
//! the formatter usable from the CLI and from tests without a window.

/// The dominant line ending in a document. Defaults to `\n`.
pub fn detect_newline(text: &str) -> &'static str {
    let mut crlf = 0usize;
    let mut lf = 0usize;
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\n' {
            if index > 0 && bytes[index - 1] == b'\r' {
                crlf += 1;
            } else {
                lf += 1;
            }
        }
        index += 1;
    }
    if crlf > lf { "\r\n" } else { "\n" }
}

/// Split into logical lines without their endings.
pub fn split_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    for line in &mut lines {
        if let Some(stripped) = line.strip_suffix('\r') {
            *line = stripped;
        }
    }
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
}

/// Join lines with the given newline, optionally ending with one.
pub fn join_lines<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    newline: &str,
    trailing_newline: bool,
) -> String {
    let mut output = String::new();
    for (index, line) in lines.into_iter().enumerate() {
        if index > 0 {
            output.push_str(newline);
        }
        output.push_str(line);
    }
    if trailing_newline && !output.ends_with('\n') {
        output.push_str(newline);
    }
    output
}

/// Replace every line ending with `\n` so formatters can work uniformly.
pub fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_dominant_line_ending() {
        assert_eq!(detect_newline("a\nb\n"), "\n");
        assert_eq!(detect_newline("a\r\nb\r\n"), "\r\n");
        assert_eq!(detect_newline("a\r\nb\nc\r\n"), "\r\n");
        assert_eq!(detect_newline(""), "\n");
    }

    #[test]
    fn splits_and_joins_without_a_phantom_line() {
        let lines = split_lines("a\nb\n");
        assert_eq!(lines, vec!["a", "b"]);
        assert_eq!(join_lines(lines, "\n", true), "a\nb\n");
    }

    #[test]
    fn normalizes_mixed_endings() {
        assert_eq!(normalize_newlines("a\r\nb\rc\n"), "a\nb\nc\n");
    }
}
