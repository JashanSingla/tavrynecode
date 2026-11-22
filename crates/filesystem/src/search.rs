use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;
use ignore::overrides::OverrideBuilder;
use regex::Regex;

use crate::error::{FileSystemError, Result};
use crate::files::write_atomic;
use crate::path::canonicalize_allow_missing;

/// Default cap on workspace search results.
pub const DEFAULT_MAX_RESULTS: usize = 2_000;
/// Default cap on the size of a file considered by workspace search.
pub const DEFAULT_MAX_FILE_SIZE: u64 = 2 * 1024 * 1024;
const BINARY_SNIFF_BYTES: usize = 8 * 1024;

/// Options for a workspace search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchOptions {
    pub query: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub respect_gitignore: bool,
    pub include_hidden: bool,
    pub excludes: Vec<String>,
    pub max_results: usize,
    pub max_file_size: u64,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            query: String::new(),
            case_sensitive: false,
            whole_word: false,
            regex: false,
            respect_gitignore: true,
            include_hidden: false,
            excludes: Vec::new(),
            max_results: DEFAULT_MAX_RESULTS,
            max_file_size: DEFAULT_MAX_FILE_SIZE,
        }
    }
}

impl SearchOptions {
    pub fn new(query: impl Into<String>) -> Self {
        Self {
            query: query.into(),
            ..Self::default()
        }
    }

    pub fn max_results(&self) -> usize {
        self.max_results.max(1)
    }

    /// Compile the query into a regex, honouring the literal, whole-word and
    /// case-sensitivity options.
    pub fn compile(&self) -> Result<Option<Regex>> {
        if self.query.is_empty() {
            return Ok(None);
        }
        let mut pattern = if self.regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        if self.whole_word {
            pattern = format!(r"\b(?:{pattern})\b");
        }
        if !self.case_sensitive {
            pattern = format!("(?i){pattern}");
        }
        Regex::new(&pattern)
            .map(Some)
            .map_err(|error| FileSystemError::Pattern(error.to_string()))
    }
}

/// One matching line in a workspace search.
///
/// `line` is zero-based. `column` and `end_column` are character offsets within
/// `text`, matching the editor's offset convention. `start_byte` and `end_byte`
/// are byte offsets into the file, used when applying replacements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
    pub end_column: usize,
    pub start_byte: usize,
    pub end_byte: usize,
    pub matched: String,
    pub text: String,
}

impl SearchMatch {
    pub fn line_number(&self) -> usize {
        self.line + 1
    }
}

/// The outcome of a workspace search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchResults {
    pub matches: Vec<SearchMatch>,
    pub files_searched: usize,
    pub files_skipped: usize,
    pub truncated: bool,
}

impl SearchResults {
    pub fn is_empty(&self) -> bool {
        self.matches.is_empty()
    }

    pub fn len(&self) -> usize {
        self.matches.len()
    }

    /// Matches grouped by file, ordered by path.
    pub fn by_file(&self) -> Vec<(PathBuf, Vec<&SearchMatch>)> {
        let mut grouped: BTreeMap<PathBuf, Vec<&SearchMatch>> = BTreeMap::new();
        for found in &self.matches {
            grouped.entry(found.path.clone()).or_default().push(found);
        }
        grouped.into_iter().collect()
    }

    pub fn files(&self) -> Vec<&Path> {
        let mut files = std::collections::BTreeSet::new();
        for found in &self.matches {
            files.insert(found.path.as_path());
        }
        files.into_iter().collect()
    }
}

/// Search every file under `root`, honouring ignore files and excludes.
pub fn search_workspace(root: impl AsRef<Path>, options: &SearchOptions) -> Result<SearchResults> {
    let root = fs::canonicalize(root.as_ref())?;
    if !root.is_dir() {
        return Err(FileSystemError::NotADirectory(root));
    }

    let Some(regex) = options.compile()? else {
        return Ok(SearchResults::default());
    };

    let mut builder = WalkBuilder::new(&root);
    builder
        .hidden(!options.include_hidden)
        .git_ignore(options.respect_gitignore)
        .git_global(options.respect_gitignore)
        .git_exclude(options.respect_gitignore)
        .parents(options.respect_gitignore)
        .require_git(false)
        .follow_links(false);

    if !options.excludes.is_empty() {
        let mut overrides = OverrideBuilder::new(&root);
        for pattern in &options.excludes {
            overrides
                .add(&format!("!{pattern}"))
                .map_err(|error| FileSystemError::Pattern(error.to_string()))?;
        }
        let overrides = overrides
            .build()
            .map_err(|error| FileSystemError::Pattern(error.to_string()))?;
        builder.overrides(overrides);
    }

    let mut results = SearchResults::default();
    'walk: for entry in builder.build() {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                log::debug!("skipping unreadable search entry: {error}");
                continue;
            }
        };
        if !entry
            .file_type()
            .map(|kind| kind.is_file())
            .unwrap_or(false)
        {
            continue;
        }
        let path = entry.into_path();
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => {
                log::debug!("skipping {}: {error}", path.display());
                results.files_skipped += 1;
                continue;
            }
        };
        if metadata.len() > options.max_file_size {
            results.files_skipped += 1;
            continue;
        }

        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                log::debug!("skipping {}: {error}", path.display());
                results.files_skipped += 1;
                continue;
            }
        };
        let sniff = &bytes[..bytes.len().min(BINARY_SNIFF_BYTES)];
        if memchr::memchr(0, sniff).is_some() {
            results.files_skipped += 1;
            continue;
        }
        let Ok(content) = String::from_utf8(bytes) else {
            results.files_skipped += 1;
            continue;
        };

        results.files_searched += 1;
        let mut line_start = 0usize;
        for (line_number, segment) in content.split_inclusive('\n').enumerate() {
            let line = segment.strip_suffix('\n').unwrap_or(segment);
            let line = line.strip_suffix('\r').unwrap_or(line);
            for found in regex.find_iter(line) {
                if results.matches.len() >= options.max_results() {
                    results.truncated = true;
                    break 'walk;
                }
                let column = line[..found.start()].chars().count();
                let end_column = column + found.as_str().chars().count();
                results.matches.push(SearchMatch {
                    path: path.clone(),
                    line: line_number,
                    column,
                    end_column,
                    start_byte: line_start + found.start(),
                    end_byte: line_start + found.end(),
                    matched: found.as_str().to_string(),
                    text: line.to_string(),
                });
            }
            line_start += segment.len();
        }
    }

    Ok(results)
}

/// Replace every match in one file.
///
/// Matches are applied from the end of the file backwards so earlier offsets
/// stay valid. A stale match (the file changed since the search) is rejected
/// rather than silently corrupting the document.
pub fn replace_in_file(
    path: impl AsRef<Path>,
    matches: &[SearchMatch],
    replacement: &str,
    preserve_case: bool,
) -> Result<usize> {
    let path = path.as_ref();
    let canonical = canonicalize_allow_missing(path);
    let mut relevant: Vec<&SearchMatch> = matches
        .iter()
        .filter(|found| found.path == path || found.path == canonical)
        .collect();
    if relevant.is_empty() {
        return Ok(0);
    }
    relevant.sort_by_key(|found| std::cmp::Reverse(found.start_byte));

    let bytes = fs::read(path)?;
    let mut content =
        String::from_utf8(bytes).map_err(|_| FileSystemError::NotUtf8 { path: path.into() })?;
    let mut applied = 0usize;
    for found in relevant {
        if found.start_byte > found.end_byte
            || found.end_byte > content.len()
            || !content.is_char_boundary(found.start_byte)
            || !content.is_char_boundary(found.end_byte)
            || content[found.start_byte..found.end_byte] != found.matched
        {
            return Err(FileSystemError::StaleMatch { path: path.into() });
        }
        let replacement = if preserve_case {
            apply_preserved_case(&found.matched, replacement)
        } else {
            replacement.to_string()
        };
        content.replace_range(found.start_byte..found.end_byte, &replacement);
        applied += 1;
    }

    if applied > 0 {
        write_atomic(path, &content)?;
    }
    Ok(applied)
}

/// Adapt a replacement to the casing of the text it replaces.
///
/// This mirrors the usual editor behaviour: all-uppercase and all-lowercase
/// matches force the replacement's case, while a capitalised word only
/// capitalises the replacement's first letter. Mixed casing is left alone
/// because there is no unambiguous answer.
fn apply_preserved_case(matched: &str, replacement: &str) -> String {
    let letters: Vec<char> = matched.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return replacement.to_string();
    }
    if letters.iter().all(|c| c.is_uppercase()) {
        return replacement.to_uppercase();
    }
    if letters.iter().all(|c| c.is_lowercase()) {
        return replacement.to_lowercase();
    }
    let mut rest = letters[1..].iter();
    if letters[0].is_uppercase() && rest.all(|c| c.is_lowercase()) {
        let mut chars = replacement.chars();
        let Some(first) = chars.next() else {
            return String::new();
        };
        let mut result = first.to_uppercase().collect::<String>();
        result.push_str(&chars.as_str().to_lowercase());
        return result;
    }
    replacement.to_string()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    fn workspace() -> TempDir {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir(directory.path().join("src")).unwrap();
        fs::write(
            directory.path().join("src").join("main.rs"),
            "fn main() {\n    let value = 42;\n}\n",
        )
        .unwrap();
        fs::write(
            directory.path().join("notes.md"),
            "# Notes\nValue and value.\n",
        )
        .unwrap();
        directory
    }

    fn query(text: &str) -> SearchOptions {
        SearchOptions::new(text)
    }

    #[test]
    fn finds_literal_text_case_insensitively() {
        let workspace = workspace();
        let results = search_workspace(workspace.path(), &query("value")).unwrap();
        assert_eq!(results.len(), 3);
        assert_eq!(results.files_searched, 2);
        let files = results.files();
        assert_eq!(files.len(), 2);
    }

    #[test]
    fn reports_line_and_character_columns() {
        let workspace = workspace();
        let results = search_workspace(workspace.path(), &query("42")).unwrap();
        assert_eq!(results.len(), 1);
        let found = &results.matches[0];
        assert_eq!(found.line, 1);
        assert_eq!(found.line_number(), 2);
        assert_eq!(found.column, 16);
        assert_eq!(found.end_column, 18);
        assert_eq!(found.text, "    let value = 42;");
        assert_eq!(found.matched, "42");
    }

    #[test]
    fn supports_case_sensitive_and_whole_word_search() {
        let workspace = workspace();
        let mut options = query("Value");
        options.case_sensitive = true;
        let results = search_workspace(workspace.path(), &options).unwrap();
        assert_eq!(results.len(), 1);

        let mut options = query("value");
        options.whole_word = true;
        let results = search_workspace(workspace.path(), &options).unwrap();
        assert_eq!(results.len(), 3);
    }

    #[test]
    fn supports_regular_expressions() {
        let workspace = workspace();
        let mut options = query(r"let\s+(\w+)");
        options.regex = true;
        let results = search_workspace(workspace.path(), &options).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results.matches[0].matched, "let value");
    }

    #[test]
    fn invalid_regex_is_a_clean_error() {
        let workspace = workspace();
        let mut options = query("(");
        options.regex = true;
        assert!(matches!(
            search_workspace(workspace.path(), &options),
            Err(FileSystemError::Pattern(_))
        ));
    }

    #[test]
    fn empty_query_returns_no_results() {
        let workspace = workspace();
        let results = search_workspace(workspace.path(), &query("")).unwrap();
        assert!(results.is_empty());
        assert_eq!(results.files_searched, 0);
    }

    #[test]
    fn respects_gitignore_and_excludes() {
        let workspace = workspace();
        fs::write(workspace.path().join(".gitignore"), "ignored/\n").unwrap();
        fs::create_dir(workspace.path().join("ignored")).unwrap();
        fs::write(workspace.path().join("ignored").join("skip.txt"), "value\n").unwrap();

        let results = search_workspace(workspace.path(), &query("value")).unwrap();
        assert!(
            !results
                .matches
                .iter()
                .any(|found| found.path.to_string_lossy().contains("ignored"))
        );

        let mut options = query("value");
        options.excludes = vec!["notes.md".to_string()];
        let results = search_workspace(workspace.path(), &options).unwrap();
        assert!(
            !results
                .matches
                .iter()
                .any(|found| found.path.to_string_lossy().contains("notes.md"))
        );
    }

    #[test]
    fn skips_binary_and_oversized_files() {
        let workspace = workspace();
        fs::write(workspace.path().join("binary.dat"), b"value\0value").unwrap();
        fs::write(workspace.path().join("large.txt"), "value ".repeat(100)).unwrap();

        let mut options = query("value");
        options.max_file_size = 64;
        let results = search_workspace(workspace.path(), &options).unwrap();
        assert!(
            !results
                .matches
                .iter()
                .any(|found| found.path.to_string_lossy().contains("binary.dat"))
        );
        assert!(
            !results
                .matches
                .iter()
                .any(|found| found.path.to_string_lossy().contains("large.txt"))
        );
        assert!(results.files_skipped >= 2);
    }

    #[test]
    fn caps_results_and_marks_truncation() {
        let workspace = workspace();
        let mut options = query("value");
        options.max_results = 2;
        let results = search_workspace(workspace.path(), &options).unwrap();
        assert_eq!(results.len(), 2);
        assert!(results.truncated);
    }

    #[test]
    fn replaces_matches_in_reverse_order() {
        let workspace = workspace();
        let path = workspace.path().join("notes.md");
        let results = search_workspace(workspace.path(), &query("value")).unwrap();
        let replaced = replace_in_file(&path, &results.matches, "number", false).unwrap();
        assert_eq!(replaced, 2);
        let content = fs::read_to_string(&path).unwrap();
        assert_eq!(content, "# Notes\nnumber and number.\n");
    }

    #[test]
    fn rejects_stale_replacements() {
        let workspace = workspace();
        let path = workspace.path().join("notes.md");
        let results = search_workspace(workspace.path(), &query("value")).unwrap();
        fs::write(&path, "# Changed\n").unwrap();
        assert!(matches!(
            replace_in_file(&path, &results.matches, "number", false),
            Err(FileSystemError::StaleMatch { .. })
        ));
    }

    #[test]
    fn applies_preserved_case_during_replacement() {
        let workspace = workspace();
        let path = workspace.path().join("notes.md");
        let results = search_workspace(workspace.path(), &query("value")).unwrap();
        let replaced = replace_in_file(&path, &results.matches, "NUMBER", true).unwrap();
        assert_eq!(replaced, 2);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# Notes\nNumber and number.\n"
        );
    }

    #[test]
    fn preserves_case_when_replacing() {
        assert_eq!(apply_preserved_case("VALUE", "number"), "NUMBER");
        assert_eq!(apply_preserved_case("value", "NUMBER"), "number");
        assert_eq!(apply_preserved_case("Value", "nUMBER"), "Number");
        assert_eq!(apply_preserved_case("vAlue", "NuMbEr"), "NuMbEr");
        assert_eq!(apply_preserved_case("123", "NuMbEr"), "NuMbEr");
    }
}
