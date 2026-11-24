//! Small JSONC reader used by VS Code theme files and tolerant manifest
//! loading. VS Code writes comments and trailing commas in both, even though
//! neither is valid JSON.

use serde_json::Value;

/// Parse JSON-with-comments, a UTF-8 byte order mark and trailing commas.
pub fn parse(text: &str) -> Option<Value> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let stripped = strip_comments(text);
    serde_json::from_str(&drop_trailing_commas(&stripped)).ok()
}

/// Remove `//` and `/* */` comments while preserving string contents.
pub fn strip_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let (mut index, mut in_string) = (0, false);
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            out.push(byte);
            if byte == b'\\' && index + 1 < bytes.len() {
                out.push(bytes[index + 1]);
                index += 2;
                continue;
            }
            in_string = byte != b'"';
            index += 1;
        } else if byte == b'"' {
            in_string = true;
            out.push(byte);
            index += 1;
        } else if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
        } else if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
            index += 2;
            while index + 1 < bytes.len() && !(bytes[index] == b'*' && bytes[index + 1] == b'/') {
                index += 1;
            }
            index += 2;
        } else {
            out.push(byte);
            index += 1;
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Remove commas directly before a closing `}` or `]`.
pub fn drop_trailing_commas(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let (mut index, mut in_string) = (0, false);
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            out.push(byte);
            if byte == b'\\' && index + 1 < bytes.len() {
                out.push(bytes[index + 1]);
                index += 2;
                continue;
            }
            in_string = byte != b'"';
        } else if byte == b'"' {
            in_string = true;
            out.push(byte);
        } else if byte == b',' {
            let next = bytes[index + 1..].iter().find(|c| !c.is_ascii_whitespace());
            if !matches!(next, Some(b'}') | Some(b']')) {
                out.push(byte);
            }
        } else {
            out.push(byte);
        }
        index += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn comments_and_trailing_commas_are_ignored() {
        let value = parse("\u{feff}{ \"a\": [1, 2,], // x\n \"b\": \"//, ]\", }").unwrap();
        assert_eq!(value, json!({ "a": [1, 2], "b": "//, ]" }));
    }

    #[test]
    fn block_comments_do_not_eat_strings() {
        let value = parse(r#"{ /* before */ "url": "https://x/y", /* after */ "n": 1 }"#).unwrap();
        assert_eq!(value, json!({ "url": "https://x/y", "n": 1 }));
    }
}
