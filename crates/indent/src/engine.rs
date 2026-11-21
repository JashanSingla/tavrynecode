use crate::options::{IndentOptions, IndentStyle};
use crate::profile::LanguageProfile;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewLinePlan {
    /// Whitespace to place before the cursor on the new line.
    pub indent: String,
    /// When pressing Enter between a pair of brackets, the closing bracket
    /// should be placed on its own line at this indentation.
    pub closing_indent: Option<String>,
}

impl NewLinePlan {
    fn single(indent: String) -> Self {
        Self {
            indent,
            closing_indent: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct IndentEngine {
    options: IndentOptions,
    profile: LanguageProfile,
}

impl IndentEngine {
    pub fn new(options: IndentOptions, profile: LanguageProfile) -> Self {
        Self { options, profile }
    }

    pub fn with_profile(mut self, profile: LanguageProfile) -> Self {
        self.profile = profile;
        self
    }

    pub fn options(&self) -> &IndentOptions {
        &self.options
    }

    pub fn options_mut(&mut self) -> &mut IndentOptions {
        &mut self.options
    }

    pub fn set_options(&mut self, options: IndentOptions) {
        self.options = options;
    }

    pub fn profile(&self) -> LanguageProfile {
        self.profile
    }

    pub fn indent_unit(&self) -> String {
        self.options.indent_unit()
    }

    pub fn style(&self) -> IndentStyle {
        self.options.style()
    }

    pub fn tab_size(&self) -> usize {
        self.options.tab_size()
    }

    pub fn leading_whitespace(line: &str) -> &str {
        let end = line
            .char_indices()
            .find(|(_, ch)| !matches!(ch, ' ' | '\t'))
            .map(|(index, _)| index)
            .unwrap_or(line.len());
        &line[..end]
    }

    pub fn indentation_of(&self, line: &str) -> String {
        Self::leading_whitespace(line).to_string()
    }

    pub fn indent_levels(&self, line: &str) -> usize {
        self.options.levels(Self::leading_whitespace(line))
    }

    pub fn line_comment(&self) -> &'static str {
        self.profile.line_comment
    }

    /// Compute indentation for a line inserted at the cursor.
    ///
    /// `prefix` is the text on the current line before the cursor and `suffix`
    /// is the text after the cursor on the same line.
    pub fn new_line_plan(&self, prefix: &str, suffix: &str) -> NewLinePlan {
        let base = Self::leading_whitespace(prefix).to_string();
        if !self.options.auto_indent || !self.profile.auto_indent {
            return NewLinePlan::single(base);
        }

        let trimmed = prefix.trim_end();
        if trimmed.is_empty() {
            let next = suffix.trim_start().chars().next();
            if next
                .map(|next| self.profile.is_closer(next))
                .unwrap_or(false)
            {
                return NewLinePlan::single(self.dedent(base));
            }
            return NewLinePlan::single(base);
        }

        if is_in_string_or_comment(prefix, self.profile) {
            return NewLinePlan::single(base);
        }

        let last = trimmed.chars().next_back().unwrap_or(' ');
        let suffix_trimmed = suffix.trim_start();
        let next = suffix_trimmed.chars().next();

        let mut indent = base.clone();

        let extra_level = (self.profile.brace_based && self.profile.is_opener(last))
            || (self.profile.colon_based && last == ':');
        if extra_level {
            indent.push_str(&self.indent_unit());
        }

        let closing_matches = next
            .map(|next| {
                self.profile.is_closer(next)
                    || (self.profile.brace_based
                        && self.profile.matching_closer(last) == Some(next))
            })
            .unwrap_or(false);

        if extra_level && closing_matches {
            return NewLinePlan {
                indent,
                closing_indent: Some(base),
            };
        }

        if next
            .map(|next| self.profile.is_closer(next))
            .unwrap_or(false)
            && !extra_level
        {
            indent = self.dedent(base);
        }

        NewLinePlan::single(indent)
    }

    /// Indentation for a line that starts with a closing bracket.
    pub fn indent_for_closing(&self, prefix: &str) -> String {
        let base = Self::leading_whitespace(prefix).to_string();
        if !self.options.auto_indent || !self.profile.dedent_on_closing {
            return base;
        }
        let trimmed = prefix.trim_end();
        if trimmed.is_empty() {
            return base;
        }
        if self
            .profile
            .is_closer(trimmed.chars().next_back().unwrap_or(' '))
        {
            self.dedent(base)
        } else {
            base
        }
    }

    pub fn dedent(&self, indent: String) -> String {
        match self.options.style() {
            IndentStyle::Spaces => {
                let size = self.options.tab_size();
                let mut remaining = size;
                let mut out = indent;
                while remaining > 0 && out.ends_with(' ') {
                    out.pop();
                    remaining -= 1;
                }
                if out.ends_with('\t') {
                    out.pop();
                }
                out
            }
            IndentStyle::Tabs => {
                let mut out = indent;
                if out.ends_with('\t') {
                    out.pop();
                } else {
                    let size = self.options.tab_size();
                    let mut remaining = size;
                    while remaining > 0 && out.ends_with(' ') {
                        out.pop();
                        remaining -= 1;
                    }
                }
                out
            }
        }
    }

    pub fn indent_line(&self, line: &str) -> String {
        format!("{}{}", self.indent_unit(), line)
    }

    pub fn outdent_line(&self, line: &str) -> String {
        let indent = Self::leading_whitespace(line);
        if indent.is_empty() {
            return line.to_string();
        }
        let dedented = self.dedent(indent.to_string());
        format!("{dedented}{}", &line[indent.len()..])
    }

    pub fn reindent_line(&self, line: &str, levels: usize) -> String {
        let content = line.trim_start_matches([' ', '\t']);
        let mut indent = String::new();
        match self.options.style() {
            IndentStyle::Spaces => indent.push_str(&" ".repeat(levels * self.options.tab_size())),
            IndentStyle::Tabs => indent.push_str(&"\t".repeat(levels)),
        }
        format!("{indent}{content}")
    }

    /// Add the current line's indentation to every line of a pasted block.
    ///
    /// Relative indentation inside the pasted block is preserved. Empty lines
    /// stay empty so that trailing whitespace is not introduced.
    pub fn indent_pasted_text(&self, text: &str, base_indent: &str) -> String {
        if !self.options.auto_indent_pasted_blocks || base_indent.is_empty() {
            return text.to_string();
        }
        let mut out = String::with_capacity(text.len() + base_indent.len() * 4);
        for (index, raw) in text.split('\n').enumerate() {
            if index > 0 {
                out.push('\n');
            }
            let (content, carriage_return) = match raw.strip_suffix('\r') {
                Some(content) => (content, true),
                None => (raw, false),
            };
            if content.is_empty() {
                out.push_str(raw);
                continue;
            }
            out.push_str(base_indent);
            out.push_str(content);
            if carriage_return {
                out.push('\r');
            }
        }
        out
    }

    /// Indent every line of a selection by one level.
    pub fn indent_block(&self, text: &str) -> String {
        let unit = self.indent_unit();
        let mut out = String::with_capacity(text.len() + unit.len() * 4);
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                out.push('\n');
            }
            if line.is_empty() {
                continue;
            }
            out.push_str(&unit);
            out.push_str(line);
        }
        out
    }

    /// Remove one level of indentation from every non-empty line.
    pub fn outdent_block(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                out.push('\n');
            }
            if line.is_empty() {
                continue;
            }
            out.push_str(&self.outdent_line(line));
        }
        out
    }
}

fn is_in_string_or_comment(prefix: &str, profile: LanguageProfile) -> bool {
    if !profile.line_comment.is_empty() && prefix.contains(profile.line_comment) {
        // Only treat the line comment as active if it appears outside a string.
        let comment_at = prefix.find(profile.line_comment).unwrap_or(usize::MAX);
        if !is_inside_string(&prefix[..comment_at]) {
            return true;
        }
    }

    is_inside_string(prefix)
}

fn is_inside_string(text: &str) -> bool {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in text.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match quote {
            Some(active) => {
                if ch == '\\' {
                    escaped = true;
                } else if ch == active {
                    quote = None;
                }
            }
            None => {
                if matches!(ch, '"' | '\'' | '`') {
                    quote = Some(ch);
                }
            }
        }
    }
    quote.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::language_profile;

    fn engine(id: &str) -> IndentEngine {
        IndentEngine::new(IndentOptions::default(), language_profile(id))
    }

    #[test]
    fn indents_after_opening_brace() {
        let engine = engine("rust");
        let plan = engine.new_line_plan("fn main() {", "");
        assert_eq!(plan.indent, "    ");
        assert_eq!(plan.closing_indent, None);
    }

    #[test]
    fn splits_between_braces() {
        let engine = engine("rust");
        let plan = engine.new_line_plan("    if x {", "}");
        assert_eq!(plan.indent, "        ");
        assert_eq!(plan.closing_indent.as_deref(), Some("    "));
    }

    #[test]
    fn dedents_closing_brace() {
        let engine = engine("rust");
        let plan = engine.new_line_plan("    ", "}");
        assert_eq!(plan.indent, "");
    }

    #[test]
    fn python_indents_after_colon() {
        let engine = engine("python");
        let plan = engine.new_line_plan("def run():", "");
        assert_eq!(plan.indent, "    ");
    }

    #[test]
    fn strings_do_not_trigger_indentation() {
        let engine = engine("rust");
        let plan = engine.new_line_plan("let s = \"{\";", "");
        assert_eq!(plan.indent, "");
    }

    #[test]
    fn pasted_blocks_keep_relative_indentation() {
        let engine = engine("rust");
        let text = "if x {\n    y();\n}";
        let result = engine.indent_pasted_text(text, "    ");
        assert_eq!(result, "    if x {\n        y();\n    }");
    }

    #[test]
    fn tabs_are_supported() {
        let options = IndentOptions {
            insert_spaces: false,
            ..Default::default()
        };
        let engine = IndentEngine::new(options, language_profile("rust"));
        let plan = engine.new_line_plan("fn main() {", "");
        assert_eq!(plan.indent, "\t");
        assert_eq!(engine.outdent_line("\tcode"), "code");
    }

    #[test]
    fn outdent_removes_one_level_of_spaces() {
        let engine = engine("rust");
        assert_eq!(engine.outdent_line("        code"), "    code");
        assert_eq!(engine.outdent_line("    code"), "code");
        assert_eq!(engine.outdent_line("  code"), "code");
    }
}
