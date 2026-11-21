use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LanguageProfile {
    pub id: &'static str,
    pub line_comment: &'static str,
    pub block_comment: Option<(&'static str, &'static str)>,
    pub brace_based: bool,
    pub colon_based: bool,
    pub auto_indent: bool,
    pub dedent_on_closing: bool,
    pub preserve_leading_whitespace: bool,
}

impl LanguageProfile {
    pub const PLAIN: Self = Self {
        id: "plain",
        line_comment: "//",
        block_comment: Some(("/*", "*/")),
        brace_based: true,
        colon_based: false,
        auto_indent: true,
        dedent_on_closing: true,
        preserve_leading_whitespace: false,
    };

    pub fn is_opener(self, ch: char) -> bool {
        if self.brace_based {
            matches!(ch, '{' | '[' | '(')
        } else if self.colon_based {
            ch == ':'
        } else {
            false
        }
    }

    pub fn is_closer(self, ch: char) -> bool {
        if self.brace_based {
            matches!(ch, '}' | ']' | ')')
        } else {
            false
        }
    }

    pub fn matching_closer(self, ch: char) -> Option<char> {
        match ch {
            '{' => Some('}'),
            '[' => Some(']'),
            '(' => Some(')'),
            _ => None,
        }
    }
}

const RUST: LanguageProfile = LanguageProfile {
    id: "rust",
    line_comment: "//",
    block_comment: Some(("/*", "*/")),
    brace_based: true,
    colon_based: false,
    auto_indent: true,
    dedent_on_closing: true,
    preserve_leading_whitespace: false,
};

const C_LIKE: LanguageProfile = LanguageProfile {
    id: "c",
    line_comment: "//",
    block_comment: Some(("/*", "*/")),
    brace_based: true,
    colon_based: false,
    auto_indent: true,
    dedent_on_closing: true,
    preserve_leading_whitespace: false,
};

const PYTHON: LanguageProfile = LanguageProfile {
    id: "python",
    line_comment: "#",
    block_comment: None,
    brace_based: false,
    colon_based: true,
    auto_indent: true,
    dedent_on_closing: false,
    preserve_leading_whitespace: false,
};

const YAML: LanguageProfile = LanguageProfile {
    id: "yaml",
    line_comment: "#",
    block_comment: None,
    brace_based: false,
    colon_based: true,
    auto_indent: true,
    dedent_on_closing: false,
    preserve_leading_whitespace: true,
};

const MARKDOWN: LanguageProfile = LanguageProfile {
    id: "markdown",
    line_comment: "<!--",
    block_comment: Some(("<!--", "-->")),
    brace_based: false,
    colon_based: false,
    auto_indent: false,
    dedent_on_closing: false,
    preserve_leading_whitespace: true,
};

const SHELL: LanguageProfile = LanguageProfile {
    id: "shell",
    line_comment: "#",
    block_comment: None,
    brace_based: true,
    colon_based: false,
    auto_indent: true,
    dedent_on_closing: true,
    preserve_leading_whitespace: false,
};

const SQL: LanguageProfile = LanguageProfile {
    id: "sql",
    line_comment: "--",
    block_comment: Some(("/*", "*/")),
    brace_based: false,
    colon_based: false,
    auto_indent: true,
    dedent_on_closing: false,
    preserve_leading_whitespace: false,
};

pub fn language_profile(id: &str) -> LanguageProfile {
    match id {
        "rust" => RUST,
        "c" | "cpp" | "java" | "javascript" | "typescript" | "css" | "json" => {
            let mut profile = C_LIKE;
            profile.id = match id {
                "cpp" => "cpp",
                "java" => "java",
                "javascript" => "javascript",
                "typescript" => "typescript",
                "css" => "css",
                "json" => "json",
                _ => "c",
            };
            if id == "css" {
                profile.line_comment = "";
                profile.block_comment = Some(("/*", "*/"));
            }
            if id == "json" {
                profile.line_comment = "";
                profile.block_comment = None;
            }
            profile
        }
        "python" => PYTHON,
        "yaml" => YAML,
        "markdown" => MARKDOWN,
        "bash" => SHELL,
        "sql" => SQL,
        "html" => LanguageProfile {
            id: "html",
            line_comment: "<!--",
            block_comment: Some(("<!--", "-->")),
            ..C_LIKE
        },
        "toml" => LanguageProfile {
            id: "toml",
            line_comment: "#",
            block_comment: None,
            brace_based: false,
            colon_based: false,
            auto_indent: true,
            dedent_on_closing: false,
            preserve_leading_whitespace: false,
        },
        "r" => LanguageProfile {
            id: "r",
            line_comment: "#",
            block_comment: None,
            brace_based: true,
            colon_based: false,
            auto_indent: true,
            dedent_on_closing: true,
            preserve_leading_whitespace: false,
        },
        _ => LanguageProfile::PLAIN,
    }
}

pub fn profile_for_path(path: &Path) -> LanguageProfile {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let id = match extension.as_str() {
        "rs" => "rust",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" => "cpp",
        "py" | "pyw" => "python",
        "java" => "java",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" | "tsx" | "mts" | "cts" => "typescript",
        "html" | "htm" => "html",
        "css" | "scss" | "less" => "css",
        "json" | "jsonc" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "md" | "markdown" => "markdown",
        "sh" | "bash" | "zsh" | "fish" => "bash",
        "sql" => "sql",
        "r" => "r",
        _ => "plain",
    };
    language_profile(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_are_selected_by_extension() {
        assert_eq!(profile_for_path(Path::new("main.rs")).id, "rust");
        assert_eq!(profile_for_path(Path::new("main.py")).id, "python");
        assert_eq!(profile_for_path(Path::new("index.tsx")).id, "typescript");
        assert_eq!(profile_for_path(Path::new("README.md")).id, "markdown");
    }

    #[test]
    fn matching_closers() {
        assert_eq!(RUST.matching_closer('{'), Some('}'));
        assert_eq!(RUST.matching_closer('x'), None);
    }
}
