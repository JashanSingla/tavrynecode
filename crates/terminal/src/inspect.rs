//! Intelligence for terminal output: links, failure summaries and path display.
//!
//! The terminal itself is a real PTY, so shell history and completion stay with
//! the shell. This module covers the parts a raw grid cannot: recognising the
//! file, URL and traceback locations printed by tools, and turning a failed
//! Python or build command into a short explanation. Everything here is pure
//! text processing so it can be tested without spawning a shell or a window.

use std::path::{Path, PathBuf};

/// Where a link in terminal output points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// An `http`, `https` or other web URL.
    Url(String),
    /// A file, optionally at a line and column.
    File {
        path: PathBuf,
        line: Option<u32>,
        column: Option<u32>,
    },
}

/// A byte range in one line of terminal text that should behave as a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub start: usize,
    pub end: usize,
    pub target: LinkTarget,
}

impl Link {
    /// The text this link covers in its source line.
    pub fn text<'a>(&self, line: &'a str) -> &'a str {
        line.get(self.start..self.end).unwrap_or_default()
    }
}

/// A file position to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub path: PathBuf,
    pub line: u32,
    pub column: Option<u32>,
}

/// A short, readable explanation of a failed command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// A stable title such as `ModuleNotFoundError` or `Command not found`.
    pub title: String,
    /// The raw message printed by the tool.
    pub message: String,
    /// The file and line to open, when the output names one.
    pub location: Option<Location>,
    /// The offending source line, when Python printed one.
    pub code: Option<String>,
    /// One sentence explaining what to do.
    pub hint: Option<String>,
    /// A command that fixes the problem, when one is known.
    pub fix: Option<String>,
}

/// Source extensions that are safe to treat as file links in mixed output.
const SOURCE_EXTENSIONS: &[&str] = &[
    "c", "cc", "cpp", "cxx", "h", "hh", "hpp", "hxx", "cs", "fs", "vb", "java", "kt", "kts",
    "gradle", "rs", "go", "py", "pyw", "js", "jsx", "mjs", "cjs", "ts", "tsx", "vue", "svelte",
    "rb", "php", "swift", "m", "mm", "scala", "clj", "ex", "exs", "erl", "hs", "lua", "pl", "r",
    "jl", "dart", "sql", "sh", "bash", "zsh", "fish", "ps1", "bat", "cmd", "json", "jsonc", "toml",
    "yaml", "yml", "xml", "html", "htm", "css", "scss", "less", "md", "markdown", "txt", "ini",
    "cfg", "conf", "env", "lock",
];

/// Find URLs and file positions in one line of output.
///
/// The result is sorted by byte offset and never overlaps. Relative paths are
/// returned as written; callers resolve them against the terminal's working
/// directory.
pub fn links(line: &str) -> Vec<Link> {
    let mut found = Vec::new();

    // A Python or compiler frame: File "src/app.py", line 12.
    if let Some((start, end, path, number, column)) = frame_link(line) {
        found.push(Link {
            start,
            end,
            target: LinkTarget::File {
                path: PathBuf::from(path),
                line: Some(number),
                column,
            },
        });
    }

    for (start, prefix) in url_starts(line) {
        let rest = &line[start..];
        let prefix_len = prefix.len();
        let end = rest[prefix_len..]
            .find(|ch: char| {
                ch.is_whitespace()
                    || matches!(
                        ch,
                        '"' | '\'' | '<' | '>' | ')' | ']' | '}' | ',' | ';' | '`'
                    )
            })
            .map(|offset| start + prefix_len + offset)
            .unwrap_or(line.len());
        let end = trim_url_end(line, start, end);
        if end <= start + prefix_len {
            continue;
        }
        let url = &line[start..end];
        if prefix.eq_ignore_ascii_case("file://") {
            if let Some(path) = file_url_path(url) {
                found.push(Link {
                    start,
                    end,
                    target: LinkTarget::File {
                        path,
                        line: None,
                        column: None,
                    },
                });
                continue;
            }
        }
        found.push(Link {
            start,
            end,
            target: LinkTarget::Url(url.to_string()),
        });
    }

    for (start, end) in token_spans(line) {
        if found
            .iter()
            .any(|link| start < link.end && end > link.start)
        {
            continue;
        }
        let (trimmed_start, trimmed_end) = trim_token(line, start, end);
        let token = &line[trimmed_start..trimmed_end];
        if token.is_empty() || looks_like_url(token) {
            continue;
        }
        if let Some((path, number, column)) = location_token(token) {
            found.push(Link {
                start: trimmed_start,
                end: trimmed_end,
                target: LinkTarget::File {
                    path: PathBuf::from(path),
                    line: number,
                    column,
                },
            });
        }
    }

    found.sort_by_key(|link| (link.start, link.end));
    found.dedup_by(|left, right| left.start == right.start && left.end == right.end);
    let mut filtered: Vec<Link> = Vec::with_capacity(found.len());
    for link in found {
        if filtered
            .last()
            .is_some_and(|previous| link.start < previous.end)
        {
            continue;
        }
        filtered.push(link);
    }
    filtered
}

fn url_starts(line: &str) -> Vec<(usize, &'static str)> {
    const PREFIXES: &[&str] = &["https://", "http://", "file://"];
    let lower = line.to_ascii_lowercase();
    let mut starts = Vec::new();
    for prefix in PREFIXES {
        let mut from = 0;
        while let Some(offset) = lower[from..].find(prefix) {
            let start = from + offset;
            let boundary = start == 0
                || !line[..start]
                    .chars()
                    .next_back()
                    .is_some_and(|ch| ch.is_alphanumeric() || ch == '_');
            if boundary {
                starts.push((start, *prefix));
            }
            from = start + prefix.len();
        }
    }
    starts.sort_by_key(|(start, _)| *start);
    starts
}

fn trim_url_end(line: &str, start: usize, mut end: usize) -> usize {
    while end > start {
        let last = line[..end].chars().next_back().unwrap_or(' ');
        if matches!(last, '.' | ',' | ':' | ';' | '!' | '?') {
            end -= last.len_utf8();
        } else {
            break;
        }
    }
    end
}

/// Convert `file://host/path` into a path, decoding the escapes terminals need.
pub fn file_url_path(url: &str) -> Option<PathBuf> {
    let rest = url
        .strip_prefix("file://")
        .or_else(|| url.strip_prefix("FILE://"))?;
    let path = match rest.find('/') {
        Some(index) => &rest[index..],
        None => rest,
    };
    if path.is_empty() {
        return None;
    }
    let decoded = percent_decode(path);
    let decoded = if cfg!(windows) && decoded.len() > 2 && decoded.as_bytes()[0] == b'/' {
        decoded[1..].to_string()
    } else {
        decoded
    };
    Some(PathBuf::from(decoded))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &text[index + 1..index + 3];
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn token_spans(line: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = None;
    for (index, ch) in line.char_indices() {
        if ch.is_whitespace() {
            if let Some(begin) = start.take() {
                spans.push((begin, index));
            }
        } else if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(begin) = start {
        spans.push((begin, line.len()));
    }
    spans
}

fn trim_token(line: &str, mut start: usize, mut end: usize) -> (usize, usize) {
    while start < end {
        let ch = line[start..].chars().next().unwrap_or(' ');
        if matches!(ch, '(' | '[' | '{' | '"' | '\'' | '<' | '`' | '*') {
            start += ch.len_utf8();
        } else {
            break;
        }
    }
    while end > start {
        let ch = line[..end].chars().next_back().unwrap_or(' ');
        if matches!(
            ch,
            ')' | ']' | '}' | '"' | '\'' | '>' | '`' | ',' | ';' | '.' | ':'
        ) {
            end -= ch.len_utf8();
        } else {
            break;
        }
    }
    (start, end)
}

fn looks_like_url(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file://")
}

fn location_token(token: &str) -> Option<(&str, Option<u32>, Option<u32>)> {
    let token = token.trim().trim_end_matches(':');
    if token.len() < 3 {
        return None;
    }

    // .NET style: src/Program.cs(12,5)
    if let Some(open) = token.rfind('(') {
        if token.ends_with(')') {
            let inside = &token[open + 1..token.len() - 1];
            let mut parts = inside.split(',');
            if let (Some(line), column) = (parts.next(), parts.next()) {
                if let Ok(line) = line.trim().parse::<u32>() {
                    let column = column.and_then(|value| value.trim().parse::<u32>().ok());
                    let path = &token[..open];
                    if path_like(path) {
                        return Some((path, Some(line), column));
                    }
                }
            }
        }
    }

    // path:line and path:line:column. Skip the drive colon in C:\...
    let mut split = token;
    let mut column = None;
    let mut line = None;
    if let Some((before, last)) = split.rsplit_once(':') {
        if let Ok(value) = last.parse::<u32>() {
            line = Some(value);
            split = before;
            if let Some((before, middle)) = split.rsplit_once(':') {
                if let Ok(value) = middle.parse::<u32>() {
                    column = line;
                    line = Some(value);
                    split = before;
                }
            }
        }
    }
    if line.is_some() && path_like(split) {
        return Some((split, line, column));
    }

    if path_like(token) {
        return Some((token, None, None));
    }
    None
}

fn path_like(token: &str) -> bool {
    if token.is_empty()
        || token.starts_with("http://")
        || token.starts_with("https://")
        || token.starts_with("file://")
    {
        return false;
    }
    let lower = token.to_ascii_lowercase();
    let extension = lower.rsplit_once('.').map(|(_, extension)| extension);
    let known = extension.is_some_and(|extension| {
        let extension = extension
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .next()
            .unwrap_or(extension);
        SOURCE_EXTENSIONS.contains(&extension)
    });
    if known {
        return true;
    }
    token.starts_with('/')
        || token.starts_with("~/")
        || token.starts_with("./")
        || token.starts_with("../")
        || (token.len() > 2
            && token.as_bytes()[0].is_ascii_alphabetic()
            && token.as_bytes()[1] == b':'
            && matches!(token.as_bytes()[2], b'\\' | b'/'))
}

/// Parse `File "src/app.py", line 12, in main` into a link range.
fn frame_link(line: &str) -> Option<(usize, usize, String, u32, Option<u32>)> {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    let rest = trimmed
        .strip_prefix("File \"")
        .or_else(|| trimmed.strip_prefix("file \""))?;
    let quote = rest.find('"')?;
    let path = rest[..quote].to_string();
    let after = &rest[quote + 1..];
    let after = after.strip_prefix(", line ")?;
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    let number = digits.parse().ok()?;
    // `File "` is six bytes; include the closing quote in the clickable range.
    let end = indent + 6 + quote + 1;
    Some((indent, end, path, number, None))
}

/// Classify a line for failure parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Plain,
    Error,
    Warning,
    Frame,
    Code,
    Caret,
    Success,
}

/// A small, tool-agnostic line classifier.
pub fn classify(line: &str) -> LineKind {
    let trimmed = line.trim_start();
    if trimmed.is_empty() {
        return LineKind::Plain;
    }
    if trimmed.starts_with("Traceback (most recent call last)") {
        return LineKind::Error;
    }
    if line.len() != trimmed.len() && parse_frame(trimmed).is_some() {
        return LineKind::Frame;
    }
    if python_error_line(trimmed).is_some() {
        return LineKind::Error;
    }
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.starts_with("--> ") {
        return LineKind::Warning;
    }
    if lower.starts_with("error")
        || lower.starts_with("fatal:")
        || lower.starts_with("npm err!")
        || lower.starts_with("build failed")
        || lower.starts_with("failure:")
        || lower.starts_with("[error]")
        || trimmed.starts_with("e: ")
    {
        return LineKind::Error;
    }
    if lower.starts_with("warning")
        || lower.starts_with("w: ")
        || lower.starts_with("[warning]")
        || trimmed.starts_with("w: ")
    {
        return LineKind::Warning;
    }
    if trimmed.starts_with("BUILD SUCCESSFUL")
        || lower.starts_with("build succeeded")
        || lower.starts_with("finished `")
    {
        return LineKind::Success;
    }
    LineKind::Plain
}

/// Parse a Python traceback frame.
pub fn parse_frame(text: &str) -> Option<(String, u32, Option<String>)> {
    let text = text.trim_start();
    let rest = text
        .strip_prefix("File \"")
        .or_else(|| text.strip_prefix("file \""))?;
    let quote = rest.find('"')?;
    let path = rest[..quote].to_string();
    let after = rest[quote + 1..].strip_prefix(", line ")?;
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    let line = digits.parse().ok()?;
    let function = after[digits.len()..]
        .strip_prefix(", in ")
        .map(|value| value.trim().to_string());
    Some((path, line, function))
}

/// Recognise a Python exception line such as `ModuleNotFoundError: No module...`.
pub fn python_error_line(text: &str) -> Option<(&str, &str)> {
    if text.starts_with(char::is_whitespace) {
        return None;
    }
    let (name, message) = match text.find(':') {
        Some(index) => (&text[..index], text[index + 1..].trim()),
        None => (text.trim_end(), ""),
    };
    let leaf = name.rsplit('.').next().unwrap_or(name);
    let exception = ["Error", "Exception", "Interrupt", "Exit", "Iteration"]
        .iter()
        .any(|suffix| leaf.ends_with(suffix));
    let named = leaf.chars().next().is_some_and(char::is_uppercase)
        && leaf
            .chars()
            .all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '.');
    (exception && named).then_some((name, message))
}

/// A traceback frame: path, line, source text, and the caret span.
type PythonFrame = (String, u32, Option<String>, Option<(usize, usize)>);

/// Explain the last Python traceback in `lines`, if there is one.
pub fn python_failure(lines: &[&str], python: &str, cwd: &Path) -> Option<Failure> {
    // A Python failure is a traceback plus its final exception line. Requiring
    // both keeps Node's bare `Error: ...` lines from being mistaken for Python.
    let traceback = lines.iter().rposition(|line| {
        line.trim_start()
            .starts_with("Traceback (most recent call last)")
    })?;
    let error_index = lines
        .iter()
        .enumerate()
        .skip(traceback + 1)
        .rev()
        .find_map(|(index, line)| {
            (!line.starts_with(char::is_whitespace) && python_error_line(line).is_some())
                .then_some(index)
        })?;
    let (kind, message) = python_error_line(lines[error_index])?;
    if matches!(kind, "KeyboardInterrupt" | "SystemExit") {
        return None;
    }

    let mut frames: Vec<PythonFrame> = Vec::new();
    let mut index = error_index;
    while index > traceback {
        index -= 1;
        match classify(lines[index]) {
            LineKind::Frame => {
                if let Some((path, line, _)) = parse_frame(lines[index]) {
                    let code = lines
                        .get(index + 1)
                        .filter(|line| {
                            line.starts_with(char::is_whitespace)
                                && classify(line) == LineKind::Plain
                        })
                        .map(|line| line.trim().to_string());
                    let caret =
                        lines
                            .get(index + 1)
                            .zip(lines.get(index + 2))
                            .and_then(|(code, caret)| {
                                let start = caret.find(['^', '~'])?;
                                let end = caret.rfind(['^', '~'])? + 1;
                                let indent = code.len() - code.trim_start().len();
                                Some((start.saturating_sub(indent), end.saturating_sub(indent)))
                            });
                    frames.push((path, line, code, caret));
                }
            }
            LineKind::Code | LineKind::Caret | LineKind::Plain => {}
            _ => break,
        }
    }
    frames.reverse();

    let picked = frames
        .iter()
        .rev()
        .find(|frame| user_frame(&frame.0))
        .or_else(|| frames.last());
    let (hint, fix) = advice(kind, message, python, cwd);
    let location = picked.map(|(path, line, _, _)| Location {
        path: resolve(cwd, Path::new(path)),
        line: *line,
        column: None,
    });
    Some(Failure {
        title: kind.rsplit('.').next().unwrap_or(kind).to_string(),
        message: message.to_string(),
        location,
        code: picked.and_then(|(_, _, code, _)| code.clone()),
        hint,
        fix,
    })
}

fn user_frame(path: &str) -> bool {
    let path = path.replace('\\', "/").to_ascii_lowercase();
    !(path.starts_with('<')
        || path.contains("/site-packages/")
        || path.contains("/dist-packages/")
        || (path.contains("/lib/python") && path.ends_with(".py")))
}

fn resolve(cwd: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    }
}

/// Map a missing module to the pip package that provides it.
pub fn pip_package(module: &str) -> Option<&'static str> {
    let root = module.split('.').next().unwrap_or(module);
    Some(match root {
        "cv2" => "opencv-python",
        "PIL" => "pillow",
        "sklearn" => "scikit-learn",
        "skimage" => "scikit-image",
        "yaml" => "pyyaml",
        "bs4" => "beautifulsoup4",
        "dotenv" => "python-dotenv",
        "docx" => "python-docx",
        "pptx" => "python-pptx",
        "serial" => "pyserial",
        "usb" => "pyusb",
        "Crypto" => "pycryptodome",
        "jwt" => "PyJWT",
        "dateutil" => "python-dateutil",
        "fitz" => "pymupdf",
        "win32api" | "win32con" | "win32gui" | "win32com" | "pywintypes" => "pywin32",
        "googleapiclient" => "google-api-python-client",
        "telegram" => "python-telegram-bot",
        "discord" => "discord.py",
        "attr" => "attrs",
        "mpl_toolkits" => "matplotlib",
        "OpenGL" => "PyOpenGL",
        "gi" => "PyGObject",
        "wx" => "wxPython",
        "magic" => "python-magic",
        "Levenshtein" => "python-Levenshtein",
        "MySQLdb" => "mysqlclient",
        "psycopg2" => "psycopg2-binary",
        _ => return None,
    })
}

fn advice(kind: &str, message: &str, python: &str, cwd: &Path) -> (Option<String>, Option<String>) {
    let kind = kind.rsplit('.').next().unwrap_or(kind);
    let quoted = |text: &str| text.split('\'').nth(1).map(str::to_string);
    match kind {
        "ModuleNotFoundError" => {
            let Some(module) = quoted(message) else {
                return (None, None);
            };
            if matches!(module.as_str(), "tkinter" | "_tkinter") {
                return (
                    Some(
                        "Tk support ships with Python; reinstall it with the tcl/tk component enabled."
                            .to_string(),
                    ),
                    None,
                );
            }
            let root = module.split('.').next().unwrap_or(&module);
            let package = pip_package(root).unwrap_or(root);
            (
                Some(format!(
                    "The '{root}' module is not installed for this Python."
                )),
                Some(format!("{} -m pip install {package}", shell_quote(python))),
            )
        }
        "ImportError" if message.contains("cannot import name") => (
            Some(
                "That name does not exist in the module. Check the spelling, or the installed version."
                    .to_string(),
            ),
            None,
        ),
        "ImportError" => (
            Some(
                "The module exists, but this name does not. Check the spelling or the installed version."
                    .to_string(),
            ),
            None,
        ),
        "SyntaxError" => {
            let message = message.to_ascii_lowercase();
            let hint = if message.contains("was never closed") {
                "A bracket or quote opened here is never closed. Add the closing one."
            } else if message.contains("unterminated") || message.contains("eol while scanning") {
                "A string here is missing its closing quote."
            } else if message.contains("expected ':'") {
                "Lines with if, elif, else, for, while, def and class need a colon at the end."
            } else if message.contains("forgot a comma") {
                "Put a comma between the items."
            } else if message.contains("invalid character") {
                "A character here cannot be read; curly quotes and long dashes are common causes."
            } else if message.contains("unmatched") {
                "Brackets do not pair up; check every ( [ { has its closing ) ] }."
            } else {
                "Python stopped at the marked line. Check brackets, quotes, colons and commas."
            };
            (Some(hint.to_string()), None)
        }
        "IndentationError" | "TabError" => (
            Some(
                "Dedent or indent consistently; mixing tabs and spaces causes this error."
                    .to_string(),
            ),
            None,
        ),
        "NameError" => {
            let hint = if message.contains("Did you mean") {
                "Python does not know this name. Use the suggested name, or define it before this line."
            } else {
                "This name is not defined yet. Check the spelling or import it before use."
            };
            (Some(hint.to_string()), None)
        }
        "TypeError" => {
            let hint = if message.contains("can only concatenate str")
                || message.contains("must be str, not")
            {
                "Text and numbers cannot be joined with +. Use str(x), or an f-string: f\"Total: {x}\"."
            } else if message.contains("unsupported operand") && message.contains("'str'") {
                "One value is text. Convert it with int(x) or float(x) first."
            } else if message.contains("required positional argument") {
                "The function needs more arguments than it received."
            } else if message.contains("takes") && message.contains("positional argument") {
                "The function received more arguments than it accepts. Inside a class the first parameter must be self."
            } else if message.contains("'NoneType'") {
                "The value is None here: a function probably returned nothing."
            } else if message.contains("not callable") {
                "Something that is not a function is being called with (). A variable may hide a function of the same name."
            } else {
                "A value has the wrong type for this operation."
            };
            (Some(hint.to_string()), None)
        }
        "AttributeError" => {
            let hint = if message.contains("'NoneType'") {
                "The value is None: something before this line returned nothing."
            } else {
                "This object has no such attribute. Check the spelling and the object's type."
            };
            (Some(hint.to_string()), None)
        }
        "KeyError" => (
            Some(if message.is_empty() {
                "The dictionary does not contain this key. Use .get() when the key is optional."
                    .to_string()
            } else {
                format!("The dictionary has no key {message}. Check the key, or use .get({message}).")
            }),
            None,
        ),
        "IndexError" => (
            Some("The index is outside the sequence; the last valid index is len(value) - 1.".to_string()),
            None,
        ),
        "ValueError"
            if message.contains("invalid literal for int()")
                || message.contains("could not convert string to float") =>
        {
            (
                Some(
                    "The text is not a number. Check the input, or catch it with try/except ValueError."
                        .to_string(),
                ),
                None,
            )
        }
        "ValueError" => (
            Some("The value has the right type but content the function cannot use.".to_string()),
            None,
        ),
        "ZeroDivisionError" => (
            Some("The divisor is zero. Check it before dividing.".to_string()),
            None,
        ),
        "FileNotFoundError" => {
            let missing = quoted(message);
            let hint = match missing.as_deref().and_then(|name| near_file(name, cwd)) {
                Some(near) => format!(
                    "No such file. Did you mean '{}'. Relative paths start in {}.",
                    near.display(),
                    cwd.display()
                ),
                None => format!(
                    "No such file. Relative paths start in {}.",
                    cwd.display()
                ),
            };
            (Some(hint), None)
        }
        "PermissionError" => (
            Some("The file is read-only or open in another program.".to_string()),
            None,
        ),
        "RecursionError" => (
            Some("A function keeps calling itself. Check its stop condition.".to_string()),
            None,
        ),
        "UnicodeDecodeError" => (
            Some("Open the file with encoding=\"utf-8\".".to_string()),
            None,
        ),
        "TclError" => (
            Some("Tk rejected a widget option, image or font. Check the value at this line.".to_string()),
            None,
        ),
        _ => (None, None),
    }
}

fn shell_quote(text: &str) -> String {
    if text.contains(' ') {
        format!("\"{text}\"")
    } else {
        text.to_string()
    }
}

fn near_file(name: &str, cwd: &Path) -> Option<PathBuf> {
    let path = Path::new(name);
    let parent = path.parent().unwrap_or(Path::new(""));
    let wanted = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    let directory = cwd.join(parent);
    let mut best: Option<(usize, PathBuf)> = None;
    for entry in std::fs::read_dir(directory).ok()?.flatten() {
        let candidate = entry.file_name().to_string_lossy().into_owned();
        if candidate.to_ascii_lowercase() == wanted {
            return Some(cwd.join(parent).join(candidate));
        }
        let distance = edit_distance(&wanted, &candidate.to_ascii_lowercase());
        if distance <= 2 && best.as_ref().is_none_or(|(score, _)| distance < *score) {
            best = Some((distance, cwd.join(parent).join(candidate)));
        }
    }
    best.map(|(_, path)| path)
}

fn edit_distance(left: &str, right: &str) -> usize {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    let mut current = vec![0; right.len() + 1];
    for (i, a) in left.iter().enumerate() {
        current[0] = i + 1;
        for (j, b) in right.iter().enumerate() {
            let cost = usize::from(a != b);
            current[j + 1] = (previous[j + 1] + 1)
                .min(current[j] + 1)
                .min(previous[j] + cost);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[right.len()]
}

const COMMANDS: &[&str] = &[
    "python",
    "python3",
    "pip",
    "pip3",
    "uv",
    "node",
    "npm",
    "npx",
    "pnpm",
    "yarn",
    "bun",
    "deno",
    "git",
    "cargo",
    "rustc",
    "cd",
    "ls",
    "dir",
    "clear",
    "echo",
    "cat",
    "mkdir",
    "rmdir",
    "cp",
    "mv",
    "rm",
    "pytest",
    "flask",
    "streamlit",
    "ruff",
    "mypy",
    "uvicorn",
];

/// Whether recent terminal output looks like it came from Python, pip or a
/// Python tool.
///
/// A real PTY does not expose command boundaries, so this scans the most recent
/// visible lines for markers that only Python output or a Python command would
/// print. It is used to decide whether the terminal header should show which
/// interpreter the project uses.
pub fn ran_python(text: &str) -> bool {
    text.lines().rev().take(40).any(|line| {
        let trimmed = line.trim().to_ascii_lowercase();
        if trimmed.is_empty() {
            return false;
        }
        if trimmed.starts_with("traceback (most recent call last)")
            || trimmed.starts_with("python 3.")
            || trimmed.starts_with("python 2.")
            || trimmed.starts_with("requirement already satisfied:")
            || trimmed.starts_with("successfully installed")
            || trimmed.starts_with("collecting ")
        {
            return true;
        }
        let tokens: Vec<&str> = trimmed
            .split_whitespace()
            .map(|word| {
                word.trim_matches(|ch: char| {
                    matches!(
                        ch,
                        '\'' | '"' | '`' | ',' | ';' | ':' | ')' | ']' | '(' | '[' | '>' | '$'
                    )
                })
            })
            .filter(|word| !word.is_empty())
            .collect();
        let pythonish = |word: &str| {
            matches!(
                word,
                "python"
                    | "python3"
                    | "pythonw"
                    | "py"
                    | "pyw"
                    | "pip"
                    | "pip3"
                    | "pipx"
                    | "pytest"
                    | "tox"
                    | "nox"
                    | "poetry"
                    | "pipenv"
                    | "conda"
                    | "uvicorn"
                    | "gunicorn"
                    | "flask"
                    | "django-admin"
                    | "streamlit"
                    | "jupyter"
                    | "black"
                    | "ruff"
                    | "mypy"
                    | "pyinstaller"
            )
        };
        if tokens.iter().any(|word| pythonish(word)) {
            return true;
        }
        if tokens.windows(2).any(|pair| {
            pair[0] == "uv" && matches!(pair[1], "run" | "pip" | "sync" | "add" | "venv")
        }) {
            return true;
        }
        tokens.iter().any(|word| {
            word.ends_with(".py")
                || word.ends_with(".pyw")
                || word.ends_with(".py'")
                || word.ends_with(".py\"")
        })
    })
}

/// Summarise a failed command from its output.
///
/// Python tracebacks win because they carry the most specific location and
/// advice. Otherwise a missing command or the last error line is reported.
pub fn failure(lines: &[&str], command: Option<&str>, python: &str, cwd: &Path) -> Option<Failure> {
    if let Some(failure) = python_failure(lines, python, cwd) {
        return Some(failure);
    }

    for line in lines.iter().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(name) = missing_command(trimmed) {
            let typed = command.and_then(first_word).unwrap_or(name.as_str());
            let suggestion = nearest_command(typed, &name);
            let fix = suggestion.as_ref().map(|suggestion| match command {
                Some(command) => {
                    let mut parts = command.splitn(2, char::is_whitespace);
                    let _ = parts.next();
                    match parts.next() {
                        Some(rest) => format!("{suggestion} {rest}"),
                        None => suggestion.clone(),
                    }
                }
                None => suggestion.clone(),
            });
            return Some(Failure {
                title: "Command not found".to_string(),
                message: format!("'{name}' is not a program or command here."),
                location: None,
                code: None,
                hint: Some(match &suggestion {
                    Some(suggestion) => format!("Did you mean '{suggestion}'?"),
                    None => "Check the spelling, or install the program and open a new terminal."
                        .to_string(),
                }),
                fix,
            });
        }
    }

    let generic = |line: &str| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("build failed")
            || lower.starts_with("failure:")
            || lower.starts_with("[error]")
            || lower.contains("traceback")
    };
    let failure_index = lines.iter().rposition(|line| {
        let trimmed = line.trim();
        if trimmed.is_empty() || generic(trimmed) {
            return false;
        }
        let lower = trimmed.to_ascii_lowercase();
        classify(line) == LineKind::Error
            || trimmed.contains(": error")
            || lower.contains("no module named ")
            || lower.contains("improperlyconfigured")
            || lower.contains("no such table")
            || lower.contains("no such column")
            || lower.contains("no required module provides package")
            || lower.contains("error loading asgi app")
            || lower.contains("nu1101")
            || lower.contains("could not find or load main class")
            || lower.contains("undefined reference to")
            || lower.contains("fatal error:")
    })?;
    let trimmed = lines[failure_index].trim();
    let location = links(trimmed)
        .into_iter()
        .find_map(|link| match link.target {
            LinkTarget::File { path, line, column } => line.map(|line| Location {
                path: resolve(cwd, &path),
                line,
                column,
            }),
            LinkTarget::Url(_) => None,
        });
    let (hint, fix) = build_advice(trimmed, python);
    Some(Failure {
        title: "Command failed".to_string(),
        message: trimmed.to_string(),
        location,
        code: None,
        hint,
        fix,
    })
}

/// Explain common build and package-manager failures.
fn build_advice(message: &str, python: &str) -> (Option<String>, Option<String>) {
    let lower = message.to_ascii_lowercase();
    let hint = |text: &str| Some(text.to_string());
    if lower.contains("eaddrinuse") || lower.contains("address already in use") {
        return (
            hint("That port is already in use. Stop the other process or choose another port."),
            None,
        );
    }
    if lower.contains("err_ossl_evp_unsupported") {
        return (
            hint("This tool expects the legacy OpenSSL provider."),
            Some("export NODE_OPTIONS=--openssl-legacy-provider".to_string()),
        );
    }
    if lower.contains("cannot find module") || lower.contains("module not found") {
        if let Some(module) = quoted_value(message) {
            if let Some(package) = npm_package(module) {
                return (
                    hint("A module imported by this project is not installed."),
                    Some(format!("npm install {package}")),
                );
            }
        }
        return (
            hint("A module imported by this project is not installed. Run npm install."),
            None,
        );
    }
    if lower.contains("can't resolve") || lower.contains("cannot resolve") {
        return (
            hint("The bundler cannot resolve an import. Check the path, or install the package."),
            None,
        );
    }
    if lower.contains("err_module_not_found") {
        return (
            hint("Node cannot find that import. Check the relative path, or run npm install."),
            None,
        );
    }
    if lower.contains("ejsonparse")
        || (lower.contains("unexpected token") && lower.contains("json"))
    {
        return (
            hint("A JSON file is invalid. Check the line and column in the error."),
            None,
        );
    }
    if lower.contains("enoent") {
        return (
            hint("A file or folder in the command does not exist. Check the path."),
            None,
        );
    }
    if let Some(index) = lower.find("no module named ") {
        let module = message[index + "no module named ".len()..]
            .trim()
            .trim_matches(['\'', '"'])
            .split_whitespace()
            .next()
            .unwrap_or("");
        let root = module.split('.').next().unwrap_or(module);
        if !root.is_empty() {
            let package = pip_package(root).unwrap_or(root);
            return (
                Some(format!(
                    "The '{root}' module is not installed for this Python."
                )),
                Some(format!("{} -m pip install {package}", shell_quote(python))),
            );
        }
    }
    if lower.contains("improperlyconfigured") {
        return (
            hint(
                "Django settings are incomplete. Check the settings module and required environment variables.",
            ),
            None,
        );
    }
    if lower.contains("no such table") && (lower.contains("django") || lower.contains("manage.py"))
    {
        return (
            hint("The database has no table for this model. Apply the project's migrations."),
            Some("python manage.py migrate".to_string()),
        );
    }
    if lower.contains("no such column") && lower.contains("django") {
        return (
            hint("The database schema is behind the models. Apply the project's migrations."),
            Some("python manage.py migrate".to_string()),
        );
    }
    if lower.contains("error loading asgi app") {
        return (
            hint(
                "Uvicorn cannot import the app. Check the module:attribute path and run from the project root.",
            ),
            None,
        );
    }
    if let Some(index) = lower.find("no required module provides package ") {
        let package = message[index + "no required module provides package ".len()..]
            .split([';', '\n', ' '])
            .next()
            .unwrap_or("")
            .trim();
        if !package.is_empty() {
            return (
                hint("Go needs this module in go.mod."),
                Some(format!("go get {package}")),
            );
        }
        return (
            hint("Go needs this module in go.mod. Run go get for the package, or go mod tidy."),
            None,
        );
    }
    if lower.contains("fatal error:") && lower.contains("no such file or directory") {
        let header = message
            .split("fatal error:")
            .nth(1)
            .and_then(|rest| rest.split(':').next())
            .unwrap_or("")
            .trim();
        let text = if header.is_empty() {
            "A C/C++ header is missing. Install the development package, or add its include directory."
                .to_string()
        } else {
            format!(
                "The header '{header}' is missing. Install the development package, or add its include directory."
            )
        };
        return (Some(text), None);
    }
    if lower.contains("undefined reference to") {
        return (
            hint(
                "The linker cannot find a function or library. Add the library to the build, or check the symbol name.",
            ),
            None,
        );
    }
    if lower.contains("could not find or load main class") {
        return (
            hint(
                "Java cannot find the entry class. Check the class name and run from the folder that contains it.",
            ),
            None,
        );
    }
    if lower.contains("package ") && lower.contains(" does not exist") {
        let package = message
            .split("package ")
            .nth(1)
            .and_then(|rest| rest.split(" does not exist").next())
            .unwrap_or("")
            .trim();
        let text = if package.is_empty() {
            "A Java package is missing. Add its dependency to the build.".to_string()
        } else {
            format!("The Java package '{package}' is missing. Add its dependency to the build.")
        };
        return (Some(text), None);
    }
    if lower.contains("nu1101")
        || (lower.contains("unable to find package") && lower.contains("nuget"))
    {
        return (
            hint("NuGet cannot find a package. Check the name, version and configured feeds."),
            None,
        );
    }
    if lower.contains("e0463") || lower.contains("can't find crate for") {
        return (
            hint(
                "Cargo cannot find a dependency or a crate for this target. Check Cargo.toml and installed targets.",
            ),
            None,
        );
    }
    if lower.contains("sdk location not found") || lower.contains("android_home") {
        return (
            hint(
                "Gradle cannot find the Android SDK. Set ANDROID_HOME, or add sdk.dir to local.properties.",
            ),
            None,
        );
    }
    if lower.contains("unsupported class file major version") {
        return (
            hint("Gradle is running on a JDK it does not support. Point it at JDK 17 or 21."),
            None,
        );
    }
    if lower.contains("could not determine java version") || lower.contains("no java installations")
    {
        return (
            hint("Gradle cannot find a usable JDK. Install one and set JAVA_HOME."),
            None,
        );
    }
    if lower.contains("linker `cc` not found")
        || lower.contains("linker 'cc' not found")
        || lower.contains("linker `gcc` not found")
        || lower.contains("linker 'gcc' not found")
    {
        return (
            hint("The C toolchain is missing. Install a C compiler and the system linker."),
            None,
        );
    }
    if lower.contains("externally-managed-environment") {
        return (
            hint(
                "This Python is managed by the OS. Install project packages in a virtual environment.",
            ),
            Some("python3 -m venv .venv && . .venv/bin/activate".to_string()),
        );
    }
    if lower.contains("no matching distribution found")
        || lower.contains("could not find a version that satisfies")
    {
        return (
            hint(
                "The package name or version is wrong, or it does not support this Python version.",
            ),
            None,
        );
    }
    if lower.contains("permission denied") || lower.contains("eacces") {
        return (
            hint("The file or folder is not writable by this user. Fix its permissions."),
            None,
        );
    }
    if lower.contains("missing script:") {
        return (
            hint("package.json has no script with that name. Check its scripts section."),
            None,
        );
    }
    if lower.contains("gyp err!") || lower.contains("node-gyp") {
        return (
            hint("A native Node module needs Python and a C++ build toolchain."),
            None,
        );
    }
    if lower.contains("is not a git repository") {
        return (
            hint("This command needs a Git repository. Run it inside one, or run git init first."),
            None,
        );
    }
    (None, None)
}

fn quoted_value(text: &str) -> Option<&str> {
    let single = text.split('\'').nth(1);
    let double = text.split('"').nth(1);
    match (single, double) {
        (Some(left), Some(right)) => Some(if left.len() <= right.len() {
            left
        } else {
            right
        }),
        (Some(value), None) | (None, Some(value)) => Some(value),
        (None, None) => None,
    }
}

fn npm_package(module: &str) -> Option<String> {
    if module.is_empty()
        || module.starts_with('.')
        || module.starts_with('/')
        || module.starts_with("@/")
        || module.starts_with("node:")
    {
        return None;
    }
    let mut parts = module.split('/');
    let first = parts.next()?;
    if let Some(scope) = first.strip_prefix('@') {
        if scope.is_empty() {
            return None;
        }
        let name = parts.next()?;
        return Some(format!("@{scope}/{name}"));
    }
    Some(first.to_string())
}

fn missing_command(line: &str) -> Option<String> {
    if let Some(rest) = line.strip_prefix("command not found: ") {
        return Some(rest.split_whitespace().next()?.to_string());
    }
    if let Some(index) = line.find("command not found") {
        let after = line[index + "command not found".len()..]
            .trim_start()
            .trim_start_matches(':')
            .trim_start();
        if let Some(name) = after.split_whitespace().next() {
            let name = name.trim_matches(|ch: char| matches!(ch, '\'' | '"' | '`' | ':' | '.'));
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
        let before = line[..index].trim_end_matches([':', ' ']);
        let name = before
            .split(|ch: char| ch.is_whitespace() || matches!(ch, '\'' | '"' | '`'))
            .next_back()
            .unwrap_or("")
            .trim_matches(|ch: char| matches!(ch, '\'' | '"' | '`' | ':' | '.'));
        if !name.is_empty() && name != "command" {
            return Some(name.to_string());
        }
    }
    for marker in [
        "is not recognized as an internal or external command",
        "is not recognized as a name of a cmdlet",
    ] {
        if let Some(index) = line.find(marker) {
            let before = &line[..index];
            let name = before
                .split(|ch: char| ch.is_whitespace() || matches!(ch, '\'' | '"' | '`'))
                .next_back()
                .unwrap_or("")
                .trim_matches(|ch: char| matches!(ch, '\'' | '"' | '`' | ':' | '.'));
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn first_word(text: &str) -> Option<&str> {
    text.split_whitespace().next()
}

fn nearest_command(typed: &str, missing: &str) -> Option<String> {
    let needle = if missing.is_empty() { typed } else { missing };
    let needle = needle.to_ascii_lowercase();
    let mut best: Option<(usize, &str)> = None;
    for command in COMMANDS {
        let distance = edit_distance(&needle, command);
        if distance == 0 || distance > 2 {
            continue;
        }
        if best.as_ref().is_none_or(|(score, _)| distance < *score) {
            best = Some((distance, command));
        }
    }
    best.map(|(_, command)| command.to_string())
}

/// Shorten a working directory relative to the workspace, then to `~`.
pub fn short_cwd(cwd: &Path, root: Option<&Path>) -> String {
    if let Some(root) = root {
        if let Ok(relative) = cwd.strip_prefix(root) {
            let name = root
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if relative.as_os_str().is_empty() {
                return name;
            }
            return Path::new(&name).join(relative).display().to_string();
        }
    }
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        if let Ok(relative) = cwd.strip_prefix(&home) {
            return Path::new("~").join(relative).display().to_string();
        }
    }
    cwd.display().to_string()
}

/// Trim a path from the left until it fits in `max` characters.
pub fn fit_path_left(path: &str, max: usize) -> String {
    let count = path.chars().count();
    if count <= max {
        return path.to_string();
    }
    let keep = max.saturating_sub(1).max(1);
    let skip = count.saturating_sub(keep);
    let tail: String = path.chars().skip(skip).collect();
    let tail = match tail.find(['/', '\\']) {
        Some(index) if index + 1 < tail.len() => &tail[index..],
        _ => tail.as_str(),
    };
    format!("…{tail}")
}

/// The final component of a path, ignoring trailing separators.
pub fn last_folder(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|part| !part.is_empty())
        .unwrap_or(path)
}

/// Watches a raw PTY byte stream for the working directory reported with
/// OSC 7 (`ESC ] 7 ; file://host/path BEL`).
///
/// The terminal emulator does not surface this sequence, so the reader thread
/// observes it before handing the same bytes to Alacritty. State is kept across
/// reads because an escape sequence can be split across two chunks.
#[derive(Debug, Default)]
pub struct CwdScanner {
    state: ScannerState,
    command: Vec<u8>,
    payload: Vec<u8>,
    cwd: Option<PathBuf>,
}

#[derive(Debug, Default, PartialEq, Eq)]
enum ScannerState {
    #[default]
    Ground,
    Escape,
    Command,
    Payload,
    PayloadEscape,
    Ignore,
    IgnoreEscape,
}

impl CwdScanner {
    /// Feed bytes read from the PTY. Returns the new directory when this chunk
    /// completed an OSC 7 sequence.
    pub fn feed(&mut self, bytes: &[u8]) -> Option<PathBuf> {
        let mut changed = false;
        for &byte in bytes {
            match self.state {
                ScannerState::Ground => {
                    if byte == 0x1b {
                        self.state = ScannerState::Escape;
                    }
                }
                ScannerState::Escape => match byte {
                    b']' => {
                        self.command.clear();
                        self.state = ScannerState::Command;
                    }
                    0x1b => {}
                    _ => self.state = ScannerState::Ground,
                },
                ScannerState::Command => match byte {
                    0x07 => self.state = ScannerState::Ground,
                    0x1b => self.state = ScannerState::IgnoreEscape,
                    b';' => {
                        if self.command == b"7" {
                            self.payload.clear();
                            self.state = ScannerState::Payload;
                        } else {
                            self.state = ScannerState::Ignore;
                        }
                    }
                    b'0'..=b'9' if self.command.len() < 8 => self.command.push(byte),
                    _ => self.state = ScannerState::Ignore,
                },
                ScannerState::Payload => match byte {
                    0x07 => changed |= self.finish_payload(),
                    0x1b => self.state = ScannerState::PayloadEscape,
                    _ if self.payload.len() < 8192 => self.payload.push(byte),
                    _ => self.state = ScannerState::Ignore,
                },
                ScannerState::PayloadEscape => {
                    if byte == b'\\' {
                        changed |= self.finish_payload();
                    } else {
                        self.payload.push(0x1b);
                        self.payload.push(byte);
                        self.state = ScannerState::Payload;
                    }
                }
                ScannerState::Ignore => {
                    if byte == 0x07 {
                        self.state = ScannerState::Ground;
                    } else if byte == 0x1b {
                        self.state = ScannerState::IgnoreEscape;
                    }
                }
                ScannerState::IgnoreEscape => {
                    self.state = if byte == b'\\' {
                        ScannerState::Ground
                    } else {
                        ScannerState::Ignore
                    };
                }
            }
        }
        changed.then(|| self.cwd.clone()).flatten()
    }

    /// The last directory reported by the shell.
    pub fn cwd(&self) -> Option<&Path> {
        self.cwd.as_deref()
    }

    fn finish_payload(&mut self) -> bool {
        self.state = ScannerState::Ground;
        let payload = std::mem::take(&mut self.payload);
        let text = String::from_utf8_lossy(&payload);
        let text = text.trim_matches('\0').trim();
        if text.is_empty() {
            return false;
        }
        let lower = text.to_ascii_lowercase();
        let path = if lower.starts_with("file://") {
            file_url_path(text)
        } else {
            Some(PathBuf::from(text))
        };
        let Some(path) = path.filter(|path| path.is_absolute()) else {
            return false;
        };
        if self.cwd.as_ref() == Some(&path) {
            return false;
        }
        self.cwd = Some(path);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_compiler_locations() {
        let found = links("error: src/main.rs:12:5: expected expression");
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].target,
            LinkTarget::File {
                path: PathBuf::from("src/main.rs"),
                line: Some(12),
                column: Some(5)
            }
        );
        assert_eq!(
            found[0].text("error: src/main.rs:12:5: expected expression"),
            "src/main.rs:12:5"
        );
    }

    #[test]
    fn finds_python_frames_and_file_urls() {
        let line = "  File \"/tmp/app.py\", line 7, in run";
        let found = links(line);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].target,
            LinkTarget::File {
                path: PathBuf::from("/tmp/app.py"),
                line: Some(7),
                column: None
            }
        );
        assert_eq!(found[0].text(line), "File \"/tmp/app.py\"");
        assert!(
            file_url_path("file:///tmp/a%20b.py")
                .unwrap()
                .ends_with("a b.py")
        );
    }

    #[test]
    fn finds_web_urls_without_trailing_punctuation() {
        let found = links("see https://example.com/docs).");
        assert_eq!(found.len(), 1);
        match &found[0].target {
            LinkTarget::Url(url) => assert_eq!(url, "https://example.com/docs"),
            other => panic!("expected a URL, got {other:?}"),
        }
    }

    #[test]
    fn resolves_python_failure_to_the_user_frame() {
        let lines = [
            "Traceback (most recent call last):",
            "  File \"/usr/lib/python3.12/site-packages/flask/app.py\", line 1, in run",
            "  File \"app.py\", line 4, in <module>",
            "    main()",
            "ModuleNotFoundError: No module named 'requests'",
        ];
        let failure = python_failure(&lines, "python3", Path::new("/work")).unwrap();
        assert_eq!(failure.title, "ModuleNotFoundError");
        assert_eq!(
            failure
                .location
                .as_ref()
                .map(|location| location.path.clone()),
            Some(PathBuf::from("/work/app.py"))
        );
        assert!(
            failure
                .fix
                .as_deref()
                .is_some_and(|fix| fix.contains("pip install requests"))
        );
    }

    #[test]
    fn explains_an_unknown_command() {
        let lines = ["zsh: command not found: gti"];
        let with_command =
            failure(&lines, Some("gti status"), "python3", Path::new("/work")).unwrap();
        assert_eq!(with_command.title, "Command not found");
        assert_eq!(with_command.fix.as_deref(), Some("git status"));

        let inferred = failure(&lines, None, "python3", Path::new("/work")).unwrap();
        assert_eq!(inferred.fix.as_deref(), Some("git"));
    }

    #[test]
    fn explains_common_python_errors() {
        let cases = [
            ("NameError", "name 'value' is not defined", "not defined"),
            ("SyntaxError", "'(' was never closed", "never closed"),
            (
                "TypeError",
                "can only concatenate str (not \"int\") to str",
                "f-string",
            ),
            ("TypeError", "object is not callable", "not a function"),
            (
                "AttributeError",
                "'NoneType' object has no attribute 'value'",
                "none",
            ),
            ("KeyError", "'missing'", "missing"),
            (
                "ValueError",
                "invalid literal for int() with base 10: 'x'",
                "not a number",
            ),
            (
                "RecursionError",
                "maximum recursion depth exceeded",
                "calling itself",
            ),
            (
                "UnicodeDecodeError",
                "'utf-8' codec can't decode byte",
                "utf-8",
            ),
        ];
        for (kind, message, needle) in cases {
            let (hint, _) = advice(kind, message, "python3", Path::new("/work"));
            assert!(
                hint.unwrap_or_default()
                    .to_ascii_lowercase()
                    .contains(needle),
                "{kind}: {message}"
            );
        }
    }

    #[test]
    fn explains_python_and_toolchain_startup_failures() {
        let missing = failure(
            &["/usr/bin/python3: No module named django"],
            None,
            "python3",
            Path::new("/work"),
        )
        .expect("a missing module without a traceback is still a failure");
        assert_eq!(
            missing.fix.as_deref(),
            Some("python3 -m pip install django")
        );

        let migrate = build_advice(
            "django.db.utils.OperationalError: no such table: app_item",
            "python3",
        );
        assert!(
            migrate
                .1
                .as_deref()
                .is_some_and(|fix| fix.contains("manage.py migrate"))
        );

        let go = build_advice(
            "no required module provides package github.com/acme/lib; to add it:",
            "python3",
        );
        assert_eq!(go.1.as_deref(), Some("go get github.com/acme/lib"));

        let header = build_advice(
            "fatal error: openssl/ssl.h: No such file or directory",
            "python3",
        );
        assert!(header.0.unwrap_or_default().contains("openssl/ssl.h"));

        let java = build_advice(
            "error: package javafx.application does not exist",
            "python3",
        );
        assert!(java.0.unwrap_or_default().contains("javafx.application"));
    }

    #[test]
    fn explains_common_build_failures() {
        let module = failure(
            &["Error: Cannot find module 'express'"],
            None,
            "python3",
            Path::new("/work"),
        )
        .unwrap();
        assert_eq!(module.fix.as_deref(), Some("npm install express"));
        assert!(module.hint.is_some());

        let port = failure(
            &["Error: listen EADDRINUSE: address already in use :::3000"],
            None,
            "python3",
            Path::new("/work"),
        )
        .unwrap();
        assert!(
            port.hint
                .unwrap_or_default()
                .contains("port is already in use")
        );
        assert!(port.fix.is_none());
    }

    #[test]
    fn recognises_python_output() {
        assert!(ran_python("$ python app.py\nhello"));
        assert!(ran_python(
            "Traceback (most recent call last):\n  File \"app.py\", line 1"
        ));
        assert!(ran_python("Requirement already satisfied: requests"));
        assert!(ran_python("(venv) user@host ~ % pytest -q"));
        assert!(ran_python("uv run main.py"));
        assert!(!ran_python("$ git status\nOn branch main"));
        assert!(!ran_python("$ npm install\nadded 3 packages"));
    }

    #[test]
    fn shortens_and_fits_paths() {
        assert_eq!(fit_path_left("short/path", 20), "short/path");
        assert!(
            fit_path_left("/a/very/long/workspace/path", 12)
                .chars()
                .count()
                <= 12
        );
        assert_eq!(last_folder("/a/b/c/"), "c");
    }

    #[test]
    fn display_helpers_keep_utf8_boundaries() {
        let path = "/tmp/ěščř/žluťoučký";
        assert!(fit_path_left(path, 10).chars().count() <= 10);
    }

    #[test]
    fn cwd_scanner_reads_osc_7() {
        let mut scanner = CwdScanner::default();
        let bytes = b"\x1b]7;file://localhost/tmp/a%20b\x07";
        assert_eq!(
            scanner.feed(bytes),
            Some(PathBuf::from("/tmp/a b")),
            "the scanner must decode the URI"
        );
        assert_eq!(scanner.cwd(), Some(Path::new("/tmp/a b")));
    }

    #[test]
    fn cwd_scanner_handles_split_and_st_terminated_sequences() {
        let mut scanner = CwdScanner::default();
        let sequence = b"\x1b]7;file:///work/src\x1b\\";
        let mut updates = Vec::new();
        for byte in sequence {
            updates.extend(scanner.feed(std::slice::from_ref(byte)));
        }
        assert_eq!(updates, vec![PathBuf::from("/work/src")]);
    }

    #[test]
    fn cwd_scanner_ignores_other_osc_sequences() {
        let mut scanner = CwdScanner::default();
        assert_eq!(scanner.feed(b"\x1b]0;a title\x07"), None);
        assert_eq!(scanner.cwd(), None);
        assert_eq!(
            scanner.feed(b"\x1b]7;file:///work\x07\x1b]2;title\x07"),
            Some(PathBuf::from("/work"))
        );
    }

    #[test]
    fn cwd_scanner_rejects_relative_payloads() {
        let mut scanner = CwdScanner::default();
        assert_eq!(scanner.feed(b"\x1b]7;relative/path\x07"), None);
        assert_eq!(scanner.cwd(), None);
    }
}
