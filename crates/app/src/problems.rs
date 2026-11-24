//! Diagnostics collected from terminal output.
//!
//! Compilers, linters and language runtimes all print a location in a handful
//! of shapes. This module recognises the common ones and keeps a deduplicated
//! list the Run view and status bar can show. It deliberately ignores lines
//! without a repository-looking path so an interactive shell cannot fill the
//! list with noise.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// How bad a diagnostic is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemSeverity {
    Error,
    Warning,
}

/// One diagnostic with a place to jump to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub path: PathBuf,
    pub line: u32,
    pub column: Option<u32>,
    pub message: String,
    pub severity: ProblemSeverity,
    /// Parsed from a terminal; cleared when a new run starts.
    pub terminal: bool,
}

impl Problem {
    /// `path:line` label shown in the Run view.
    pub fn location(&self, root: Option<&Path>) -> String {
        let path = root
            .and_then(|root| self.path.strip_prefix(root).ok())
            .unwrap_or(self.path.as_path());
        match self.column {
            Some(column) => format!("{}:{}:{}", path.display(), self.line, column),
            None => format!("{}:{}", path.display(), self.line),
        }
    }
}

type Key = (PathBuf, u32, Option<u32>, String);

/// The current diagnostic list.
#[derive(Debug, Default)]
pub struct ProblemsState {
    items: Vec<Problem>,
    seen: BTreeSet<Key>,
    scan: Option<(u64, u64)>,
}

/// Cap on stored diagnostics; compiler output can be enormous.
const MAX_PROBLEMS: usize = 500;

impl ProblemsState {
    pub fn items(&self) -> &[Problem] {
        &self.items
    }

    /// Error and warning totals.
    pub fn counts(&self) -> (usize, usize) {
        let mut errors = 0;
        let mut warnings = 0;
        for item in &self.items {
            match item.severity {
                ProblemSeverity::Error => errors += 1,
                ProblemSeverity::Warning => warnings += 1,
            }
        }
        (errors, warnings)
    }

    /// Parse terminal text once per content change and merge new diagnostics.
    pub fn scan_terminal(&mut self, terminal: u64, text: &str, root: Option<&Path>) {
        let hash = hash_text(text);
        if self.scan == Some((terminal, hash)) {
            return;
        }
        self.scan = Some((terminal, hash));
        for mut problem in parse(text, root) {
            problem.terminal = true;
            self.insert(problem);
        }
    }

    /// Drop diagnostics that came from a terminal run.
    pub fn clear_terminal(&mut self) {
        self.items.retain(|problem| !problem.terminal);
        self.seen = self
            .items
            .iter()
            .map(|problem| {
                (
                    problem.path.clone(),
                    problem.line,
                    problem.column,
                    problem.message.clone(),
                )
            })
            .collect();
    }

    /// Drop every diagnostic.
    pub fn clear(&mut self) {
        self.items.clear();
        self.seen.clear();
    }

    fn insert(&mut self, problem: Problem) {
        if self.items.len() >= MAX_PROBLEMS {
            return;
        }
        let key = (
            problem.path.clone(),
            problem.line,
            problem.column,
            problem.message.clone(),
        );
        if self.seen.insert(key) {
            self.items.push(problem);
        }
    }
}

fn hash_text(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Parse every diagnostic-like line in `text`.
pub fn parse(text: &str, root: Option<&Path>) -> Vec<Problem> {
    let lines: Vec<&str> = text.lines().collect();
    let mut problems: Vec<Problem> = Vec::new();
    let mut seen: BTreeSet<Key> = BTreeSet::new();
    let mut hint: Option<(ProblemSeverity, String)> = None;
    // Python prints one `File` frame per call; only the deepest frame is
    // useful, so hold it until the exception message arrives.
    let mut python: Option<(String, u32)> = None;

    for raw in &lines {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if python.is_some() && !line.starts_with("File \"") && location(line).is_none() {
            if let Some(severity) = severity_of(line) {
                if starts_with_severity(line) || python_exception(line) {
                    let (path, number) = python.take().unwrap_or_default();
                    push(
                        &mut problems,
                        &mut seen,
                        path,
                        number,
                        None,
                        line.to_string(),
                        severity,
                        root,
                    );
                }
            }
        }
        if let Some(severity) = severity_of(line) {
            if starts_with_severity(line) {
                hint = Some((severity, line.to_string()));
            }
        }
        if line.starts_with("File \"") {
            if let Some((path, number, _, _)) = location(line) {
                python = Some((path, number));
            }
            continue;
        }
        let Some((path, number, column, suffix)) = location(line) else {
            continue;
        };
        if number == 0 || number > 1_000_000 {
            continue;
        }
        let arrow = line.starts_with("-->");
        let mut severity = severity_of(&suffix)
            .or_else(|| severity_of(line))
            .or_else(|| hint.as_ref().map(|(severity, _)| *severity))
            .unwrap_or(ProblemSeverity::Error);
        let mut message = clean_message(&suffix);
        if message.is_empty() {
            if arrow {
                if let Some((severity_hint, message_hint)) = &hint {
                    severity = *severity_hint;
                    message = message_hint.clone();
                }
            }
        }
        if message.is_empty() {
            message = match severity {
                ProblemSeverity::Error => "Error".to_string(),
                ProblemSeverity::Warning => "Warning".to_string(),
            };
        }
        push(
            &mut problems,
            &mut seen,
            path,
            number,
            column,
            message,
            severity,
            root,
        );
    }
    if let Some((path, number)) = python {
        let (severity, message) = hint
            .clone()
            .unwrap_or((ProblemSeverity::Error, "Error".to_string()));
        push(
            &mut problems,
            &mut seen,
            path,
            number,
            None,
            message,
            severity,
            root,
        );
    }
    problems
}

#[allow(clippy::too_many_arguments)]
fn push(
    problems: &mut Vec<Problem>,
    seen: &mut BTreeSet<Key>,
    path: String,
    line: u32,
    column: Option<u32>,
    message: String,
    severity: ProblemSeverity,
    root: Option<&Path>,
) {
    let path = resolve_path(&path, root);
    let key = (path.clone(), line, column, message.clone());
    if seen.insert(key) {
        problems.push(Problem {
            path,
            line,
            column,
            message,
            severity,
            terminal: false,
        });
    }
}

fn starts_with_severity(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.starts_with("error")
        || lower.starts_with("warning")
        || lower.starts_with("fatal")
        || lower.starts_with("panic")
        || lower.starts_with("failed")
}

fn python_exception(line: &str) -> bool {
    let head = line.split(':').next().unwrap_or("");
    let name = head.rsplit('.').next().unwrap_or(head).trim();
    name.ends_with("Error") || name.ends_with("Exception") || name.ends_with("Warning")
}

fn severity_of(text: &str) -> Option<ProblemSeverity> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("error")
        || lower.contains("fatal")
        || lower.contains("panic")
        || lower.contains("exception")
        || lower.contains("failed")
    {
        Some(ProblemSeverity::Error)
    } else if lower.contains("warning") || lower.contains("warn:") {
        Some(ProblemSeverity::Warning)
    } else {
        None
    }
}

fn clean_message(suffix: &str) -> String {
    suffix
        .trim()
        .trim_start_matches(|ch: char| ch == ':' || ch == ',' || ch == '-')
        .trim()
        .to_string()
}

/// Recognised shapes:
///
/// * `src/main.rs:12:5: error: ...`
/// * `src/main.rs:12: error: ...`
/// * `src/main.rs(12,5): error CS...`
/// * `  File "/tmp/x.py", line 12`
/// * `--> src/main.rs:12:5`
fn location(line: &str) -> Option<(String, u32, Option<u32>, String)> {
    let line = line.trim();
    if let Some(rest) = line.strip_prefix("File \"") {
        if let Some((path, after)) = rest.split_once('"') {
            let after = after.trim_start_matches(',').trim_start();
            if let Some(rest) = after.strip_prefix("line ") {
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                if let Some(number) = digits.parse().ok() {
                    return Some((path.to_string(), number, None, String::new()));
                }
            }
        }
    }
    let line = line
        .strip_prefix("-->")
        .map(str::trim_start)
        .unwrap_or(line);
    let bytes = line.as_bytes();

    // `path(line,col): message` used by TypeScript and C#.
    for (index, byte) in bytes.iter().enumerate() {
        if *byte != b'(' {
            continue;
        }
        let mut cursor = index + 1;
        let line_start = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if cursor == line_start || bytes.get(cursor) != Some(&b',') {
            continue;
        }
        let line_text = &line[line_start..cursor];
        cursor += 1;
        let column_start = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if cursor == column_start || bytes.get(cursor) != Some(&b')') {
            continue;
        }
        let column_text = &line[column_start..cursor];
        let prefix = line[..index].trim();
        if !plausible_path(prefix) {
            continue;
        }
        let suffix = line[cursor + 1..].trim().trim_start_matches(':').trim();
        return Some((
            prefix.trim_matches('(').to_string(),
            line_text.parse().ok()?,
            column_text.parse().ok(),
            suffix.to_string(),
        ));
    }

    // `path:line[:column]: message`.
    for (index, byte) in bytes.iter().enumerate() {
        if *byte != b':' {
            continue;
        }
        let mut cursor = index + 1;
        let line_start = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if cursor == line_start {
            continue;
        }
        let line_text = &line[index + 1..cursor];
        let mut column = None;
        let mut end = cursor;
        if bytes.get(cursor) == Some(&b':') {
            let column_start = cursor + 1;
            cursor = column_start;
            while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
                cursor += 1;
            }
            if cursor > column_start {
                column = line[column_start..cursor].parse().ok();
                end = cursor;
            }
        }
        let prefix = line[..index].trim();
        if !plausible_path(prefix) {
            continue;
        }
        let suffix = line[end..]
            .trim()
            .trim_start_matches(|ch: char| ch == ':' || ch == ',' || ch == '-')
            .trim();
        return Some((
            prefix.trim_matches('(').to_string(),
            line_text.parse().ok()?,
            column,
            suffix.to_string(),
        ));
    }
    None
}

fn plausible_path(text: &str) -> bool {
    let text = text.trim().trim_start_matches('(');
    if text.is_empty() || text.contains("://") || text.eq_ignore_ascii_case("http") {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("error")
        || lower.starts_with("warning")
        || lower.starts_with("fatal")
        || lower == "file"
    {
        return false;
    }
    let file = text.rsplit(['/', '\\']).next().unwrap_or(text);
    let has_extension = file
        .rsplit_once('.')
        .is_some_and(|(stem, extension)| !stem.is_empty() && !extension.is_empty());
    has_extension || text.contains('/') || text.contains('\\')
}

fn resolve_path(raw: &str, root: Option<&Path>) -> PathBuf {
    let cleaned = raw
        .trim()
        .trim_matches('"')
        .trim_start_matches("file://")
        .trim();
    let path = PathBuf::from(cleaned);
    if path.is_absolute() || is_windows_absolute(cleaned) {
        return path;
    }
    match root {
        Some(root) => root.join(path),
        None => path,
    }
}

fn is_windows_absolute(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

#[cfg(test)]
mod tests {
    use super::{ProblemSeverity, parse};
    use std::path::Path;

    #[test]
    fn parses_common_compiler_locations() {
        let text = "\
src/main.rs:12:5: error[E0308]: mismatched types
src/lib.rs:3: warning: unused import
src/app.ts(7,2): error TS2304: Cannot find name 'x'.
";
        let problems = parse(text, Some(Path::new("/repo")));
        assert_eq!(problems.len(), 3);
        assert_eq!(problems[0].path, Path::new("/repo/src/main.rs"));
        assert_eq!(problems[0].line, 12);
        assert_eq!(problems[0].column, Some(5));
        assert_eq!(problems[0].severity, ProblemSeverity::Error);
        assert_eq!(problems[1].severity, ProblemSeverity::Warning);
        assert_eq!(problems[2].path, Path::new("/repo/src/app.ts"));
        assert_eq!(problems[2].column, Some(2));
        assert!(problems[2].message.contains("TS2304"));
    }

    #[test]
    fn parses_python_headers_with_the_exception_below() {
        let text = "\
Traceback (most recent call last):
  File \"/repo/main.py\", line 4, in <module>
    run()
  File \"/repo/main.py\", line 2, in run
    print(missing)
NameError: name 'missing' is not defined
";
        let problems = parse(text, Some(Path::new("/repo")));
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].path, Path::new("/repo/main.py"));
        assert_eq!(problems[0].line, 2);
        assert_eq!(problems[0].severity, ProblemSeverity::Error);
        assert!(problems[0].message.contains("NameError"));
    }

    #[test]
    fn rust_arrows_use_the_message_above() {
        let text = "\
error[E0425]: cannot find value `x` in this scope
 --> src/main.rs:9:5
";
        let problems = parse(text, Some(Path::new("/repo")));
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].line, 9);
        assert!(problems[0].message.contains("cannot find value"));
    }

    #[test]
    fn ignores_times_urls_and_plain_sentences() {
        let text = "\
12:34:56 hello
https://example.com:443/path
error: something went wrong without a file
";
        assert!(parse(text, Some(Path::new("/repo"))).is_empty());
    }

    #[test]
    fn keeps_absolute_paths_untouched() {
        let problems = parse("/tmp/x.py:3:1: error: boom", None);
        assert_eq!(problems[0].path, Path::new("/tmp/x.py"));
    }
}
