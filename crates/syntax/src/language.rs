use std::fmt;
use std::path::Path;

use syntect::parsing::{SyntaxReference, SyntaxSet};

/// Languages with a curated, embedded syntax definition.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Language {
    Rust,
    C,
    Cpp,
    Python,
    Java,
    JavaScript,
    TypeScript,
    Html,
    Css,
    Json,
    Toml,
    Yaml,
    Markdown,
    Bash,
    Sql,
    R,
    #[default]
    PlainText,
}

pub const SUPPORTED_LANGUAGES: [Language; 16] = [
    Language::Rust,
    Language::C,
    Language::Cpp,
    Language::Python,
    Language::Java,
    Language::JavaScript,
    Language::TypeScript,
    Language::Html,
    Language::Css,
    Language::Json,
    Language::Toml,
    Language::Yaml,
    Language::Markdown,
    Language::Bash,
    Language::Sql,
    Language::R,
];

impl Language {
    pub fn from_path(path: &Path) -> Self {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default();
        Self::from_extension(extension)
    }

    pub fn from_extension(extension: &str) -> Self {
        match extension
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "rs" => Self::Rust,
            "c" | "h" => Self::C,
            "cc" | "cpp" | "cxx" | "c++" | "hpp" | "hh" | "hxx" => Self::Cpp,
            "py" | "pyw" | "pyi" => Self::Python,
            "java" => Self::Java,
            "js" | "mjs" | "cjs" | "jsx" => Self::JavaScript,
            "ts" | "tsx" | "mts" | "cts" => Self::TypeScript,
            "html" | "htm" | "xhtml" => Self::Html,
            "css" | "scss" | "less" => Self::Css,
            "json" | "jsonc" => Self::Json,
            "toml" => Self::Toml,
            "yaml" | "yml" => Self::Yaml,
            "md" | "markdown" | "mdown" | "mkd" => Self::Markdown,
            "sh" | "bash" | "zsh" | "fish" | "ksh" => Self::Bash,
            "sql" => Self::Sql,
            "r" => Self::R,
            _ => Self::PlainText,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim().to_ascii_lowercase();
        let language = match name.as_str() {
            "rust" | "rs" => Self::Rust,
            "c" => Self::C,
            "c++" | "cpp" | "cxx" => Self::Cpp,
            "python" | "py" => Self::Python,
            "java" => Self::Java,
            "javascript" | "js" | "jsx" => Self::JavaScript,
            "typescript" | "ts" | "tsx" => Self::TypeScript,
            "html" | "htm" => Self::Html,
            "css" | "scss" | "less" => Self::Css,
            "json" | "jsonc" => Self::Json,
            "toml" => Self::Toml,
            "yaml" | "yml" => Self::Yaml,
            "markdown" | "md" => Self::Markdown,
            "bash" | "shell" | "sh" | "zsh" => Self::Bash,
            "sql" => Self::Sql,
            "r" => Self::R,
            "plain" | "plaintext" | "text" | "txt" => Self::PlainText,
            _ => return None,
        };
        Some(language)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Python => "python",
            Self::Java => "java",
            Self::JavaScript => "javascript",
            Self::TypeScript => "typescript",
            Self::Html => "html",
            Self::Css => "css",
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Yaml => "yaml",
            Self::Markdown => "markdown",
            Self::Bash => "bash",
            Self::Sql => "sql",
            Self::R => "r",
            Self::PlainText => "plain",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::Python => "Python",
            Self::Java => "Java",
            Self::JavaScript => "JavaScript",
            Self::TypeScript => "TypeScript",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::Json => "JSON",
            Self::Toml => "TOML",
            Self::Yaml => "YAML",
            Self::Markdown => "Markdown",
            Self::Bash => "Bash",
            Self::Sql => "SQL",
            Self::R => "R",
            Self::PlainText => "Plain Text",
        }
    }

    /// The indentation profile id used by `tavryne-indent`.
    pub fn indent_profile_id(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Python => "python",
            Self::Java => "java",
            Self::JavaScript => "javascript",
            Self::TypeScript => "typescript",
            Self::Html => "html",
            Self::Css => "css",
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Yaml => "yaml",
            Self::Markdown => "markdown",
            Self::Bash => "bash",
            Self::Sql => "sql",
            Self::R => "r",
            Self::PlainText => "plain",
        }
    }

    pub fn is_plain_text(self) -> bool {
        self == Self::PlainText
    }

    /// Resolve the embedded syntect syntax, falling back to plain text.
    pub fn syntax(self, syntax_set: &SyntaxSet) -> SyntaxReference {
        if self == Self::PlainText {
            return syntax_set.find_syntax_plain_text().clone();
        }

        for extension in self.syntax_extensions() {
            if let Some(syntax) = syntax_set.find_syntax_by_extension(extension) {
                return syntax.clone();
            }
        }
        for name in self.syntax_names() {
            if let Some(syntax) = syntax_set.find_syntax_by_name(name) {
                return syntax.clone();
            }
        }
        syntax_set.find_syntax_plain_text().clone()
    }

    fn syntax_extensions(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &["rs"],
            Self::C => &["c"],
            Self::Cpp => &["cpp", "c++", "cc"],
            Self::Python => &["py"],
            Self::Java => &["java"],
            Self::JavaScript => &["js"],
            Self::TypeScript => &["ts"],
            Self::Html => &["html"],
            Self::Css => &["css"],
            Self::Json => &["json"],
            Self::Toml => &["toml"],
            Self::Yaml => &["yaml"],
            Self::Markdown => &["md", "markdown"],
            Self::Bash => &["sh", "bash"],
            Self::Sql => &["sql"],
            Self::R => &["r"],
            Self::PlainText => &["txt"],
        }
    }

    fn syntax_names(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &["Rust"],
            Self::C => &["C"],
            Self::Cpp => &["C++"],
            Self::Python => &["Python"],
            Self::Java => &["Java"],
            Self::JavaScript => &["JavaScript"],
            Self::TypeScript => &["TypeScript"],
            Self::Html => &["HTML"],
            Self::Css => &["CSS"],
            Self::Json => &["JSON"],
            Self::Toml => &["TOML"],
            Self::Yaml => &["YAML"],
            Self::Markdown => &["Markdown"],
            Self::Bash => &["Bash", "Shell-Unix-Generic"],
            Self::Sql => &["SQL"],
            Self::R => &["R"],
            Self::PlainText => &["Plain Text"],
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_languages_from_paths() {
        assert_eq!(Language::from_path(Path::new("main.rs")), Language::Rust);
        assert_eq!(Language::from_path(Path::new("main.py")), Language::Python);
        assert_eq!(
            Language::from_path(Path::new("index.tsx")),
            Language::TypeScript
        );
        assert_eq!(Language::from_path(Path::new("Cargo.toml")), Language::Toml);
        assert_eq!(
            Language::from_path(Path::new("README.md")),
            Language::Markdown
        );
        assert_eq!(Language::from_path(Path::new("main.c")), Language::C);
        assert_eq!(Language::from_path(Path::new("main.cpp")), Language::Cpp);
        assert_eq!(
            Language::from_path(Path::new("unknown.xyz")),
            Language::PlainText
        );
    }

    #[test]
    fn detects_languages_from_names() {
        assert_eq!(Language::from_name("Rust"), Some(Language::Rust));
        assert_eq!(Language::from_name("c++"), Some(Language::Cpp));
        assert_eq!(Language::from_name("TS"), Some(Language::TypeScript));
        assert_eq!(Language::from_name("nope"), None);
    }

    #[test]
    fn ids_and_labels_are_unique() {
        let mut ids = std::collections::BTreeSet::new();
        for language in SUPPORTED_LANGUAGES {
            assert!(ids.insert(language.id()));
            assert!(!language.label().is_empty());
        }
        assert_eq!(ids.len(), 16);
    }
}
