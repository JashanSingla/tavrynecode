use std::collections::BTreeSet;
use std::io::Write;
use std::process::{Command, Stdio};

use thiserror::Error;

use crate::edits::{FormatEdit, FormatOutput, diff_edit};
use crate::formatters::css::CssFormatter;
use crate::formatters::json::JsonFormatter;
use crate::formatters::markdown::MarkdownFormatter;
use crate::formatters::toml::TomlFormatter;
use crate::formatters::yaml::YamlFormatter;
use crate::options::FormatOptions;

#[derive(Debug, Error)]
pub enum FormatError {
    #[error("no formatter is available for `{0}`")]
    Unsupported(String),

    #[error("invalid {language} syntax: {message}")]
    Syntax {
        language: &'static str,
        message: String,
    },

    #[error("formatter `{program}` is not installed or could not start: {source}")]
    ExternalUnavailable {
        program: String,
        #[source]
        source: std::io::Error,
    },

    #[error("formatter `{program}` failed with status {status:?}: {stderr}")]
    ExternalFailed {
        program: String,
        status: Option<i32>,
        stderr: String,
    },

    #[error("formatter produced output that is not valid UTF-8")]
    InvalidOutput,

    #[error("failed to run formatter: {0}")]
    Io(#[from] std::io::Error),
}

/// A formatter for one language.
///
/// Implementations are synchronous and stateless. External adapters shell out
/// to an optional executable; the native formatters never do.
pub trait Formatter: Send + Sync {
    fn language(&self) -> &'static str;
    fn format(&self, source: &str, options: &FormatOptions) -> Result<String, FormatError>;
}

/// Adapter for an optional external formatter executable.
///
/// The source is written to the child's stdin and the formatted result is read
/// from stdout. A missing executable becomes a descriptive error rather than a
/// panic, so the editor can fall back to leaving the document untouched.
pub struct ExternalFormatter {
    language: &'static str,
    program: String,
    args: Vec<String>,
}

impl ExternalFormatter {
    pub fn new(
        language: &'static str,
        program: impl Into<String>,
        args: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            language,
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }

    pub fn program(&self) -> &str {
        &self.program
    }

    pub fn args(&self) -> &[String] {
        &self.args
    }
}

impl Formatter for ExternalFormatter {
    fn language(&self) -> &'static str {
        self.language
    }

    fn format(&self, source: &str, _options: &FormatOptions) -> Result<String, FormatError> {
        let mut child = Command::new(&self.program)
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|source| FormatError::ExternalUnavailable {
                program: self.program.clone(),
                source,
            })?;

        let mut stdin = child.stdin.take().expect("stdin was piped");
        let input = source.to_string();
        let writer = std::thread::spawn(move || {
            let _ = stdin.write_all(input.as_bytes());
        });

        let output = child.wait_with_output()?;
        let _ = writer.join();

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stderr = stderr.chars().take(2000).collect();
            return Err(FormatError::ExternalFailed {
                program: self.program.clone(),
                status: output.status.code(),
                stderr,
            });
        }

        String::from_utf8(output.stdout).map_err(|_| FormatError::InvalidOutput)
    }
}

/// Registry of native formatters and optional external adapters.
pub struct FormatEngine {
    native: Vec<Box<dyn Formatter>>,
    external: Vec<Box<dyn Formatter>>,
}

impl FormatEngine {
    /// An engine with only first-party formatters.
    pub fn new() -> Self {
        let mut engine = Self {
            native: Vec::new(),
            external: Vec::new(),
        };
        engine.register(Box::new(JsonFormatter));
        engine.register(Box::new(TomlFormatter));
        engine.register(Box::new(YamlFormatter));
        engine.register(Box::new(MarkdownFormatter));
        engine.register(Box::new(CssFormatter));
        engine
    }

    /// Native formatters plus the standard optional adapters.
    ///
    /// Registering an adapter does not require the executable to be installed.
    /// Running a missing adapter returns [`FormatError::ExternalUnavailable`].
    pub fn with_default_adapters() -> Self {
        let mut engine = Self::new();
        for adapter in crate::formatters::adapters::default_adapters() {
            engine.register_external(adapter);
        }
        engine
    }

    pub fn register(&mut self, formatter: Box<dyn Formatter>) {
        self.native.push(formatter);
    }

    pub fn register_external(&mut self, formatter: ExternalFormatter) {
        self.external.push(Box::new(formatter));
    }

    pub fn supports(&self, language: &str) -> bool {
        self.formatter_for(language).is_some()
    }

    pub fn languages(&self) -> Vec<&'static str> {
        let mut languages = BTreeSet::new();
        for formatter in self.native.iter().chain(self.external.iter()) {
            languages.insert(formatter.language());
        }
        languages.into_iter().collect()
    }

    pub fn formatter_for(&self, language: &str) -> Option<&dyn Formatter> {
        self.native
            .iter()
            .chain(self.external.iter())
            .find(|formatter| formatter.language() == language)
            .map(Box::as_ref)
    }

    fn native_formatter_for(&self, language: &str) -> Option<&dyn Formatter> {
        self.native
            .iter()
            .find(|formatter| formatter.language() == language)
            .map(Box::as_ref)
    }

    /// Format an entire document and return the smallest replacement.
    pub fn format(
        &self,
        language: &str,
        source: &str,
        options: &FormatOptions,
    ) -> Result<FormatOutput, FormatError> {
        let formatter = self
            .formatter_for(language)
            .ok_or_else(|| FormatError::Unsupported(language.to_string()))?;
        let text = formatter.format(source, options)?;
        let edit = diff_edit(source, &text);
        Ok(FormatOutput { text, edit })
    }

    /// Format a character range.
    ///
    /// Native formatters format the selected fragment. External adapters format
    /// the whole document, because passing a syntactic fragment to a compiler
    /// formatter is not generally valid.
    pub fn format_range(
        &self,
        language: &str,
        source: &str,
        start: usize,
        end: usize,
        options: &FormatOptions,
    ) -> Result<FormatOutput, FormatError> {
        let count = source.chars().count();
        let start = start.min(count);
        let end = end.min(count).max(start);
        if start == end {
            return self.format(language, source, options);
        }

        let Some(formatter) = self.native_formatter_for(language) else {
            return self.format(language, source, options);
        };

        let start_byte = char_to_byte(source, start);
        let end_byte = char_to_byte(source, end);
        let selected = &source[start_byte..end_byte];
        let mut formatted = formatter.format(selected, options)?;
        if !selected.ends_with('\n') {
            if let Some(stripped) = formatted.strip_suffix('\n') {
                formatted = stripped.to_string();
            }
        }

        let mut text = String::with_capacity(source.len() + formatted.len());
        text.push_str(&source[..start_byte]);
        text.push_str(&formatted);
        text.push_str(&source[end_byte..]);
        let edit = FormatEdit::replace(start, end, formatted);
        Ok(FormatOutput {
            text,
            edit: Some(edit),
        })
    }
}

impl Default for FormatEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn char_to_byte(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_engine_supports_expected_languages() {
        let engine = FormatEngine::new();
        for language in ["json", "toml", "yaml", "markdown", "css"] {
            assert!(engine.supports(language), "{language}");
        }
        assert!(!engine.supports("rust"));
    }

    #[test]
    fn default_adapters_register_external_languages() {
        let engine = FormatEngine::with_default_adapters();
        for language in ["rust", "c", "cpp", "python", "javascript", "typescript"] {
            assert!(engine.supports(language), "{language}");
        }
    }

    #[test]
    fn unknown_language_is_an_error() {
        let engine = FormatEngine::new();
        let error = engine
            .format("brainfuck", "++", &FormatOptions::default())
            .unwrap_err();
        assert!(matches!(error, FormatError::Unsupported(_)));
    }

    #[test]
    fn formats_a_native_document() {
        let engine = FormatEngine::new();
        let output = engine
            .format("json", "{\"a\":1}", &FormatOptions::default())
            .unwrap();
        assert_eq!(output.text, "{\n    \"a\": 1\n}\n");
        assert!(output.edit.is_some());
    }

    #[test]
    fn formats_a_native_range_without_touching_the_rest() {
        let engine = FormatEngine::new();
        let source = "prefix\n{\"a\":1}\nsuffix";
        let start = "prefix\n".chars().count();
        let end = start + "{\"a\":1}".chars().count();
        let output = engine
            .format_range("json", source, start, end, &FormatOptions::default())
            .unwrap();
        assert_eq!(output.text, "prefix\n{\n    \"a\": 1\n}\nsuffix");
        assert_eq!(output.edit.unwrap().start, start);
    }

    #[test]
    fn missing_external_formatter_is_a_clean_error() {
        let mut engine = FormatEngine::new();
        engine.register_external(ExternalFormatter::new(
            "made-up",
            "tavryne-formatter-that-does-not-exist",
            Vec::<String>::new(),
        ));
        let error = engine
            .format("made-up", "x", &FormatOptions::default())
            .unwrap_err();
        assert!(matches!(error, FormatError::ExternalUnavailable { .. }));
    }
}
