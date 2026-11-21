use regex::Regex;
use tavryne_buffer::Document;

/// Upper bound on matches kept in memory for a single search.
pub const MAX_MATCHES: usize = 20_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FindOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

/// A match expressed in character offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FindMatch {
    pub start: usize,
    pub end: usize,
}

impl FindMatch {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }
}

/// Document search state.
///
/// Matches are recomputed lazily whenever the document revision changes, so
/// typing never pays for an open search unless the find UI asks for results.
#[derive(Debug, Default)]
pub struct FindState {
    query: String,
    options: FindOptions,
    matches: Vec<FindMatch>,
    current: Option<usize>,
    error: Option<String>,
    revision: Option<u64>,
    regex: Option<Regex>,
}

impl FindState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn options(&self) -> FindOptions {
        self.options
    }

    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into();
        self.invalidate();
    }

    pub fn set_options(&mut self, options: FindOptions) {
        if self.options != options {
            self.options = options;
            self.invalidate();
        }
    }

    pub fn invalidate(&mut self) {
        self.revision = None;
        self.current = None;
        self.matches.clear();
        self.error = None;
        self.regex = None;
    }

    pub fn is_active(&self) -> bool {
        !self.query.is_empty()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn matches(&self) -> &[FindMatch] {
        &self.matches
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn set_current_index(&mut self, index: Option<usize>) {
        self.current = index.filter(|index| *index < self.matches.len());
    }

    pub fn current_match(&self) -> Option<FindMatch> {
        self.current
            .and_then(|index| self.matches.get(index).copied())
    }

    pub fn regex(&self) -> Option<&Regex> {
        self.regex.as_ref()
    }

    /// Recompute matches if the document changed since the last search.
    pub fn ensure(&mut self, document: &Document) {
        if self.revision == Some(document.revision()) {
            return;
        }
        self.rebuild(document);
    }

    fn rebuild(&mut self, document: &Document) {
        self.matches.clear();
        self.regex = None;
        self.error = None;
        self.revision = Some(document.revision());

        if self.query.is_empty() {
            self.current = None;
            return;
        }

        let pattern = self.build_pattern();
        let regex = match Regex::new(&pattern) {
            Ok(regex) => regex,
            Err(error) => {
                self.error = Some(error.to_string());
                self.current = None;
                return;
            }
        };

        let text = document.text();
        let rope = document.rope();
        for found in regex.find_iter(&text).take(MAX_MATCHES) {
            let start = rope.byte_to_char(found.start());
            let end = rope.byte_to_char(found.end());
            self.matches.push(FindMatch::new(start, end));
        }

        if let Some(current) = self.current {
            self.current = if self.matches.is_empty() {
                None
            } else {
                Some(current.min(self.matches.len() - 1))
            };
        }
        self.regex = Some(regex);
    }

    fn build_pattern(&self) -> String {
        let mut pattern = if self.options.regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        if self.options.whole_word {
            pattern = format!(r"\b(?:{pattern})\b");
        }
        if !self.options.case_sensitive {
            pattern = format!("(?i){pattern}");
        }
        pattern
    }

    /// Index of the first match at or after `position`, wrapping to the start.
    pub fn index_from(&self, position: usize) -> Option<usize> {
        if self.matches.is_empty() {
            return None;
        }
        self.matches
            .iter()
            .position(|found| found.start >= position)
            .or(Some(0))
    }

    /// Index of the last match ending at or before `position`, wrapping to the end.
    pub fn index_before(&self, position: usize) -> Option<usize> {
        if self.matches.is_empty() {
            return None;
        }
        self.matches
            .iter()
            .rposition(|found| found.end <= position)
            .or_else(|| Some(self.matches.len() - 1))
    }

    pub fn index_at(&self, position: usize) -> Option<usize> {
        self.matches
            .iter()
            .position(|found| found.start <= position && position <= found.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(text: &str) -> Document {
        Document::new(text)
    }

    #[test]
    fn finds_literal_text_case_insensitively() {
        let document = document("Foo foo FOO food");
        let mut find = FindState::new();
        find.set_query("foo");
        find.ensure(&document);
        assert_eq!(find.matches().len(), 4);
        assert_eq!(find.matches()[0], FindMatch::new(0, 3));
        assert_eq!(find.matches()[1], FindMatch::new(4, 7));
    }

    #[test]
    fn case_sensitive_search_is_opt_in() {
        let document = document("Foo foo FOO");
        let mut find = FindState::new();
        find.set_query("foo");
        find.set_options(FindOptions {
            case_sensitive: true,
            ..FindOptions::default()
        });
        find.ensure(&document);
        assert_eq!(find.matches().len(), 1);
        assert_eq!(find.matches()[0], FindMatch::new(4, 7));
    }

    #[test]
    fn whole_word_excludes_substrings() {
        let document = document("cat concatenate cat");
        let mut find = FindState::new();
        find.set_query("cat");
        find.set_options(FindOptions {
            whole_word: true,
            ..FindOptions::default()
        });
        find.ensure(&document);
        assert_eq!(find.matches().len(), 2);
    }

    #[test]
    fn regex_search_supports_groups() {
        let document = document("let value = 42;\nlet other = 7;");
        let mut find = FindState::new();
        find.set_query(r"let (\w+) = (\d+)");
        find.set_options(FindOptions {
            regex: true,
            ..FindOptions::default()
        });
        find.ensure(&document);
        assert_eq!(find.matches().len(), 2);
        assert_eq!(find.matches()[0], FindMatch::new(0, 14));
    }

    #[test]
    fn invalid_regex_reports_an_error() {
        let document = document("text");
        let mut find = FindState::new();
        find.set_query("(");
        find.set_options(FindOptions {
            regex: true,
            ..FindOptions::default()
        });
        find.ensure(&document);
        assert!(find.error().is_some());
        assert!(find.matches().is_empty());
    }

    #[test]
    fn results_refresh_after_edits() {
        let mut document = document("one two");
        let mut find = FindState::new();
        find.set_query("two");
        find.ensure(&document);
        assert_eq!(find.matches().len(), 1);

        document.replace(0, 3, "three").unwrap();
        find.ensure(&document);
        assert_eq!(find.matches().len(), 1);
        assert_eq!(find.matches()[0].start, 6);
    }

    #[test]
    fn index_helpers_wrap_around() {
        let document = document("a b a");
        let mut find = FindState::new();
        find.set_query("a");
        find.ensure(&document);
        assert_eq!(find.index_from(1), Some(1));
        assert_eq!(find.index_from(4), Some(1));
        assert_eq!(find.index_before(1), Some(0));
        assert_eq!(find.index_before(0), Some(1));
    }
}
