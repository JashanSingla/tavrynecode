/// A replacement expressed in character offsets.
///
/// Formatting returns the smallest edit that turns the old text into the new
/// text, which lets the editor preserve undo history and caret position better
/// than replacing the whole document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatEdit {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

impl FormatEdit {
    pub fn replace(start: usize, end: usize, text: impl Into<String>) -> Self {
        Self {
            start,
            end,
            text: text.into(),
        }
    }

    pub fn inserted_len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn removed_len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }
}

/// The result of formatting a document or a range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatOutput {
    pub text: String,
    pub edit: Option<FormatEdit>,
}

impl FormatOutput {
    pub fn unchanged(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            edit: None,
        }
    }
}

/// Minimal single replacement that turns `old` into `new`.
pub fn diff_edit(old: &str, new: &str) -> Option<FormatEdit> {
    if old == new {
        return None;
    }
    let old_chars: Vec<char> = old.chars().collect();
    let new_chars: Vec<char> = new.chars().collect();

    let mut prefix = 0;
    while prefix < old_chars.len()
        && prefix < new_chars.len()
        && old_chars[prefix] == new_chars[prefix]
    {
        prefix += 1;
    }

    let mut suffix = 0;
    while suffix < old_chars.len().saturating_sub(prefix)
        && suffix < new_chars.len().saturating_sub(prefix)
        && old_chars[old_chars.len() - 1 - suffix] == new_chars[new_chars.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let old_end = old_chars.len() - suffix;
    let new_end = new_chars.len() - suffix;
    let text: String = new_chars[prefix..new_end].iter().collect();
    Some(FormatEdit {
        start: prefix,
        end: old_end,
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_text_produces_no_edit() {
        assert_eq!(diff_edit("same", "same"), None);
    }

    #[test]
    fn detects_a_small_replacement() {
        let edit = diff_edit("let x=1;", "let x = 1;").unwrap();
        assert_eq!(edit.start, 5);
        assert_eq!(edit.end, 6);
        assert_eq!(edit.text, " = ");
    }

    #[test]
    fn handles_unicode_offsets_in_characters() {
        let edit = diff_edit("let café=1;", "let café = 1;").unwrap();
        assert_eq!(edit.start, 8);
        assert_eq!(edit.end, 9);
        assert_eq!(edit.text, " = ");
    }
}
