use tavryne_buffer::Document;

/// A matched pair of brackets, both positions in character offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BracketMatch {
    pub open: usize,
    pub close: usize,
}

pub fn is_opening_bracket(ch: char) -> bool {
    matches!(ch, '(' | '[' | '{')
}

pub fn is_closing_bracket(ch: char) -> bool {
    matches!(ch, ')' | ']' | '}')
}

pub fn matching_closer(ch: char) -> Option<char> {
    match ch {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        _ => None,
    }
}

pub fn matching_opener(ch: char) -> Option<char> {
    match ch {
        ')' => Some('('),
        ']' => Some('['),
        '}' => Some('{'),
        _ => None,
    }
}

/// The closing character inserted by auto-close, if any.
pub fn auto_close_pair(ch: char) -> Option<char> {
    match ch {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '\'' => Some('\''),
        '`' => Some('`'),
        _ => None,
    }
}

/// Find the bracket pair adjacent to `position`.
///
/// The character at `position` is preferred; when that is not a bracket the
/// character immediately before it is tried. Scanning is intentionally lexical
/// rather than syntax-aware, which keeps this independent of the highlighter.
pub fn matching_bracket(document: &Document, position: usize) -> Option<BracketMatch> {
    if let Some(ch) = document.char_at(position) {
        if is_opening_bracket(ch) {
            return scan_forward(document, position, ch);
        }
        if is_closing_bracket(ch) {
            return scan_backward(document, position, ch);
        }
    }

    if position > 0 {
        if let Some(ch) = document.char_at(position - 1) {
            if is_opening_bracket(ch) {
                return scan_forward(document, position - 1, ch);
            }
            if is_closing_bracket(ch) {
                return scan_backward(document, position - 1, ch);
            }
        }
    }
    None
}

fn scan_forward(document: &Document, position: usize, opener: char) -> Option<BracketMatch> {
    let closer = matching_closer(opener)?;
    let length = document.len_chars();
    let mut depth = 0usize;
    let mut index = position;
    while index < length {
        match document.char_at(index) {
            Some(ch) if ch == opener => depth += 1,
            Some(ch) if ch == closer => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(BracketMatch {
                        open: position,
                        close: index,
                    });
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn scan_backward(document: &Document, position: usize, closer: char) -> Option<BracketMatch> {
    let opener = matching_opener(closer)?;
    let mut depth = 0usize;
    let mut index = position + 1;
    while index > 0 {
        index -= 1;
        match document.char_at(index) {
            Some(ch) if ch == closer => depth += 1,
            Some(ch) if ch == opener => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(BracketMatch {
                        open: index,
                        close: position,
                    });
                }
            }
            _ => {}
        }
    }
    None
}

/// Whether typing `ch` at `position` should move over an existing character
/// instead of inserting a duplicate closer.
pub fn should_skip_over(document: &Document, position: usize, ch: char) -> bool {
    matches!(ch, ')' | ']' | '}' | '"' | '\'' | '`') && document.char_at(position) == Some(ch)
}

/// Whether a quote may be auto-closed at `position`.
pub fn can_auto_close_quote(document: &Document, position: usize) -> bool {
    match position
        .checked_sub(1)
        .and_then(|index| document.char_at(index))
    {
        Some(ch) => !(ch.is_alphanumeric() || ch == '_' || ch == '\\'),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(text: &str) -> Document {
        Document::new(text)
    }

    #[test]
    fn matches_nested_brackets() {
        let document = document("fn main() { let v = [1, (2 + 3)]; }");
        let open = document.text().find('{').unwrap();
        let matched = matching_bracket(&document, open).unwrap();
        let close = document.text().rfind('}').unwrap();
        assert_eq!(matched.open, open);
        assert_eq!(matched.close, close);

        let inner = document.text().find('(').unwrap();
        let matched = matching_bracket(&document, inner).unwrap();
        assert_eq!(matched.open, inner);
        assert_eq!(matched.close, document.text().find(')').unwrap());
    }

    #[test]
    fn matches_backwards_from_a_closer() {
        let document = document("[a [b] c]");
        let outer_close = document.text().rfind(']').unwrap();
        let matched = matching_bracket(&document, outer_close).unwrap();
        assert_eq!(matched.open, 0);
        assert_eq!(matched.close, outer_close);
    }

    #[test]
    fn prefers_the_character_before_the_caret() {
        let document = document("(x)");
        let matched = matching_bracket(&document, 1).unwrap();
        assert_eq!(matched.open, 0);
        assert_eq!(matched.close, 2);
    }

    #[test]
    fn unmatched_brackets_return_none() {
        assert!(matching_bracket(&document("(x"), 0).is_none());
        assert!(matching_bracket(&document("x)"), 1).is_none());
        assert!(matching_bracket(&document("plain"), 2).is_none());
    }

    #[test]
    fn pairs_are_symmetric() {
        for ch in ['(', '[', '{'] {
            let closer = matching_closer(ch).unwrap();
            assert_eq!(matching_opener(closer), Some(ch));
            assert_eq!(auto_close_pair(ch), Some(closer));
        }
    }

    #[test]
    fn quotes_do_not_auto_close_after_word_characters() {
        let document = document("abc");
        assert!(!can_auto_close_quote(&document, 3));
        assert!(can_auto_close_quote(&document, 0));
        let space = Document::new(" ");
        assert!(can_auto_close_quote(&space, 1));
    }
}
