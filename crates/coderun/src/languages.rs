use std::path::Path;

/// One language CodeRun can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    /// Stable identifier used by settings and tests.
    pub id: &'static str,
    /// Human-readable name.
    pub name: &'static str,
    /// Lowercase extensions, without the leading dot.
    pub extensions: &'static [&'static str],
    /// Whether CodeRun compiles the file before running it.
    pub compiled: bool,
}

impl Language {
    pub fn matches_extension(&self, extension: &str) -> bool {
        self.extensions
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(extension))
    }

    /// Whether `-o` / `--output` is accepted for this language.
    ///
    /// CodeRun supports custom output for every compiled language except Java,
    /// which runs directly from source.
    pub fn supports_output(&self) -> bool {
        self.compiled && self.id != "java"
    }

    /// Whether `--runtime node|bun|deno` is accepted.
    pub fn supports_runtime(&self) -> bool {
        matches!(self.id, "javascript" | "typescript")
    }
}

/// Every language supported by CodeRun 2.4, in the order CodeRun lists them.
pub const LANGUAGES: &[Language] = &[
    Language {
        id: "c",
        name: "C",
        extensions: &["c"],
        compiled: true,
    },
    Language {
        id: "cpp",
        name: "C++",
        extensions: &["cpp", "cc", "cxx", "c++"],
        compiled: true,
    },
    Language {
        id: "python",
        name: "Python",
        extensions: &["py"],
        compiled: false,
    },
    Language {
        id: "r",
        name: "R",
        extensions: &["r"],
        compiled: false,
    },
    Language {
        id: "java",
        name: "Java",
        extensions: &["java"],
        compiled: true,
    },
    Language {
        id: "rust",
        name: "Rust",
        extensions: &["rs"],
        compiled: true,
    },
    Language {
        id: "javascript",
        name: "JavaScript",
        extensions: &["js", "mjs", "cjs"],
        compiled: false,
    },
    Language {
        id: "typescript",
        name: "TypeScript",
        extensions: &["ts", "mts", "cts"],
        compiled: false,
    },
    Language {
        id: "go",
        name: "Go",
        extensions: &["go"],
        compiled: true,
    },
    Language {
        id: "php",
        name: "PHP",
        extensions: &["php"],
        compiled: false,
    },
    Language {
        id: "ruby",
        name: "Ruby",
        extensions: &["rb"],
        compiled: false,
    },
    Language {
        id: "bash",
        name: "Bash",
        extensions: &["sh"],
        compiled: false,
    },
    Language {
        id: "swift",
        name: "Swift",
        extensions: &["swift"],
        compiled: true,
    },
    Language {
        id: "kotlin",
        name: "Kotlin",
        extensions: &["kt", "kts"],
        compiled: true,
    },
    Language {
        id: "lua",
        name: "Lua",
        extensions: &["lua"],
        compiled: false,
    },
    Language {
        id: "perl",
        name: "Perl",
        extensions: &["pl", "pm"],
        compiled: false,
    },
    Language {
        id: "julia",
        name: "Julia",
        extensions: &["jl"],
        compiled: false,
    },
    Language {
        id: "dart",
        name: "Dart",
        extensions: &["dart"],
        compiled: false,
    },
    Language {
        id: "elixir",
        name: "Elixir",
        extensions: &["exs", "ex"],
        compiled: false,
    },
    Language {
        id: "zig",
        name: "Zig",
        extensions: &["zig"],
        compiled: true,
    },
    Language {
        id: "nim",
        name: "Nim",
        extensions: &["nim"],
        compiled: true,
    },
    Language {
        id: "fortran",
        name: "Fortran",
        extensions: &["f90", "f95", "f03", "f08", "for", "f"],
        compiled: true,
    },
    Language {
        id: "pascal",
        name: "Pascal",
        extensions: &["pas", "pp"],
        compiled: true,
    },
    Language {
        id: "crystal",
        name: "Crystal",
        extensions: &["cr"],
        compiled: true,
    },
    Language {
        id: "csharp",
        name: "C#",
        extensions: &["cs"],
        compiled: false,
    },
    Language {
        id: "fsharp",
        name: "F#",
        extensions: &["fsx", "fs"],
        compiled: false,
    },
];

/// Look up a language from a source path's extension.
///
/// Extensions are matched case-insensitively, matching CodeRun itself.
pub fn language_for_path(path: &Path) -> Option<&'static Language> {
    let extension = path.extension()?.to_str()?;
    LANGUAGES
        .iter()
        .find(|language| language.matches_extension(extension))
}

/// Look up a language by stable id or name, case-insensitively.
pub fn language_by_id(id: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|language| {
        language.id.eq_ignore_ascii_case(id) || language.name.eq_ignore_ascii_case(id)
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn registers_all_twenty_six_coderun_languages() {
        assert_eq!(LANGUAGES.len(), 26);
    }

    #[test]
    fn matches_extensions_case_insensitively() {
        assert_eq!(language_for_path(Path::new("main.CPP")).unwrap().id, "cpp");
        assert_eq!(
            language_for_path(Path::new("main.Py")).unwrap().id,
            "python"
        );
        assert_eq!(language_for_path(Path::new("main.R")).unwrap().id, "r");
        assert_eq!(
            language_for_path(Path::new("main.F90")).unwrap().id,
            "fortran"
        );
    }

    #[test]
    fn handles_multi_extension_languages() {
        for name in [
            "main.f90", "main.f95", "main.f03", "main.f08", "main.for", "main.f",
        ] {
            assert_eq!(language_for_path(Path::new(name)).unwrap().id, "fortran");
        }
        assert_eq!(
            language_for_path(Path::new("app.ts")).unwrap().id,
            "typescript"
        );
        assert_eq!(
            language_for_path(Path::new("app.js")).unwrap().id,
            "javascript"
        );
    }

    #[test]
    fn rejects_unknown_and_missing_extensions() {
        assert!(language_for_path(Path::new("README")).is_none());
        assert!(language_for_path(Path::new("main.txt")).is_none());
        assert!(language_for_path(Path::new("archive.tar.gz")).is_none());
    }

    #[test]
    fn output_is_only_supported_for_compiled_non_java_languages() {
        assert!(language_by_id("c").unwrap().supports_output());
        assert!(language_by_id("rust").unwrap().supports_output());
        assert!(!language_by_id("java").unwrap().supports_output());
        assert!(!language_by_id("python").unwrap().supports_output());
    }

    #[test]
    fn runtime_is_only_supported_for_javascript_and_typescript() {
        assert!(language_by_id("javascript").unwrap().supports_runtime());
        assert!(language_by_id("typescript").unwrap().supports_runtime());
        assert!(!language_by_id("python").unwrap().supports_runtime());
    }
}
