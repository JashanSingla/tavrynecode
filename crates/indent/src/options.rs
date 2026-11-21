use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IndentStyle {
    #[default]
    Spaces,
    Tabs,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndentOptions {
    pub tab_size: usize,
    pub insert_spaces: bool,
    pub auto_indent: bool,
    pub auto_indent_pasted_blocks: bool,
}

impl Default for IndentOptions {
    fn default() -> Self {
        Self {
            tab_size: 4,
            insert_spaces: true,
            auto_indent: true,
            auto_indent_pasted_blocks: true,
        }
    }
}

impl IndentOptions {
    pub fn style(&self) -> IndentStyle {
        if self.insert_spaces {
            IndentStyle::Spaces
        } else {
            IndentStyle::Tabs
        }
    }

    pub fn tab_size(&self) -> usize {
        self.tab_size.max(1)
    }

    pub fn indent_unit(&self) -> String {
        match self.style() {
            IndentStyle::Spaces => " ".repeat(self.tab_size()),
            IndentStyle::Tabs => "\t".to_string(),
        }
    }

    /// Visual width of a piece of leading whitespace.
    pub fn columns(&self, whitespace: &str) -> usize {
        let mut column = 0;
        for ch in whitespace.chars() {
            match ch {
                '\t' => {
                    let tab = self.tab_size();
                    column += tab - (column % tab);
                }
                ' ' => column += 1,
                _ => break,
            }
        }
        column
    }

    /// Number of indentation levels represented by a piece of leading whitespace.
    pub fn levels(&self, whitespace: &str) -> usize {
        self.columns(whitespace) / self.tab_size()
    }
}
