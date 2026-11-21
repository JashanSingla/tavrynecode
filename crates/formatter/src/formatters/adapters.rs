use crate::engine::ExternalFormatter;

/// The standard optional external formatters.
///
/// None of these are required at build time or runtime. They are registered so
/// that formatting a language with a native formatter missing can use the
/// ecosystem tool when the user has it installed. A missing executable surfaces
/// as [`crate::FormatError::ExternalUnavailable`].
pub fn default_adapters() -> Vec<ExternalFormatter> {
    vec![
        rustfmt(),
        clang_format_c(),
        clang_format_cpp(),
        black(),
        prettier_javascript(),
        prettier_typescript(),
    ]
}

/// `rustfmt` reads from stdin and writes to stdout when given no file paths.
pub fn rustfmt() -> ExternalFormatter {
    ExternalFormatter::new("rust", "rustfmt", ["--edition", "2024", "--emit", "stdout"])
}

/// `clang-format` needs a filename hint to pick the C language dialect.
pub fn clang_format_c() -> ExternalFormatter {
    ExternalFormatter::new("c", "clang-format", ["-assume-filename=main.c"])
}

/// C++ shares the adapter shape but uses a `.cpp` filename hint.
pub fn clang_format_cpp() -> ExternalFormatter {
    ExternalFormatter::new("cpp", "clang-format", ["-assume-filename=main.cpp"])
}

/// `black` reads from stdin when the filename is `-` and prints to stdout.
pub fn black() -> ExternalFormatter {
    ExternalFormatter::new("python", "black", ["--quiet", "-"])
}

/// Prettier needs a filepath to infer the parser for stdin input.
pub fn prettier_javascript() -> ExternalFormatter {
    ExternalFormatter::new("javascript", "prettier", ["--stdin-filepath", "main.js"])
}

/// TypeScript uses the same executable with a `.ts` filename hint.
pub fn prettier_typescript() -> ExternalFormatter {
    ExternalFormatter::new("typescript", "prettier", ["--stdin-filepath", "main.ts"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Formatter;

    #[test]
    fn registers_every_supported_external_language() {
        let adapters = default_adapters();
        let languages: Vec<&str> = adapters.iter().map(|adapter| adapter.language()).collect();
        for language in ["rust", "c", "cpp", "python", "javascript", "typescript"] {
            assert!(languages.contains(&language), "{language}");
        }
    }

    #[test]
    fn adapters_pass_their_program_and_arguments() {
        let rustfmt = rustfmt();
        assert_eq!(rustfmt.program(), "rustfmt");
        assert!(rustfmt.args().iter().any(|arg| arg == "--emit"));

        let prettier = prettier_typescript();
        assert_eq!(prettier.program(), "prettier");
        assert!(prettier.args().iter().any(|arg| arg == "main.ts"));
    }
}
