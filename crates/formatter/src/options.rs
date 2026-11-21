use serde::{Deserialize, Serialize};

/// Formatting behaviour shared by every formatter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatOptions {
    pub tab_size: usize,
    pub use_tabs: bool,
    pub max_width: usize,
    pub trailing_newline: bool,
    pub trim_trailing_whitespace: bool,
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            tab_size: 4,
            use_tabs: false,
            max_width: 100,
            trailing_newline: true,
            trim_trailing_whitespace: true,
        }
    }
}

impl FormatOptions {
    pub fn tab_size(&self) -> usize {
        self.tab_size.max(1)
    }

    pub fn indent_unit(&self) -> String {
        if self.use_tabs {
            "\t".to_string()
        } else {
            " ".repeat(self.tab_size())
        }
    }

    pub fn indent(&self, level: usize) -> String {
        self.indent_unit().repeat(level)
    }

    /// Trim a line according to the configured policy.
    pub fn trim_line<'a>(&self, line: &'a str) -> &'a str {
        if self.trim_trailing_whitespace {
            line.trim_end()
        } else {
            line
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indent_unit_honours_tabs_and_spaces() {
        let mut options = FormatOptions::default();
        assert_eq!(options.indent_unit(), "    ");
        assert_eq!(options.indent(2), "        ");
        options.use_tabs = true;
        assert_eq!(options.indent_unit(), "\t");
        assert_eq!(options.indent(2), "\t\t");
    }

    #[test]
    fn tab_size_is_never_zero() {
        let options = FormatOptions {
            tab_size: 0,
            ..FormatOptions::default()
        };
        assert_eq!(options.tab_size(), 1);
        assert_eq!(options.indent_unit(), " ");
    }
}
