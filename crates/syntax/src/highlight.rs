use std::collections::HashMap;
use std::sync::OnceLock;

use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};
use tavryne_theme::{Color, Theme};

use crate::language::Language;

const CHECKPOINT_INTERVAL: usize = 128;

/// Semantic token classes. Themes map these to colours; the highlighter never
/// bakes theme colours into its output, so switching themes is instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TokenKind {
    Keyword,
    String,
    Function,
    Number,
    Comment,
    Type,
    Constant,
    Variable,
    Operator,
    Punctuation,
    Attribute,
    Tag,
    Macro,
    Lifetime,
    Plain,
}

impl TokenKind {
    pub const ALL: [Self; 15] = [
        Self::Keyword,
        Self::String,
        Self::Function,
        Self::Number,
        Self::Comment,
        Self::Type,
        Self::Constant,
        Self::Variable,
        Self::Operator,
        Self::Punctuation,
        Self::Attribute,
        Self::Tag,
        Self::Macro,
        Self::Lifetime,
        Self::Plain,
    ];

    pub fn color(self, theme: &Theme) -> Color {
        match self {
            Self::Keyword => theme.syntax.keyword,
            Self::String => theme.syntax.string,
            Self::Function => theme.syntax.function,
            Self::Number => theme.syntax.number,
            Self::Comment => theme.syntax.comment,
            Self::Type => theme.syntax.type_,
            Self::Constant => theme.syntax.constant,
            Self::Variable => theme.syntax.variable,
            Self::Operator => theme.syntax.operator,
            Self::Punctuation => theme.syntax.punctuation,
            Self::Attribute => theme.syntax.attribute,
            Self::Tag => theme.syntax.tag,
            Self::Macro => theme.syntax.macro_,
            Self::Lifetime => theme.syntax.lifetime,
            Self::Plain => theme.syntax.plain,
        }
    }

    pub fn is_plain(self) -> bool {
        self == Self::Plain
    }
}

/// A styled byte range within one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenSpan {
    pub start: usize,
    pub end: usize,
    pub kind: TokenKind,
}

impl TokenSpan {
    pub fn new(start: usize, end: usize, kind: TokenKind) -> Self {
        Self { start, end, kind }
    }

    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(&self) -> bool {
        self.start >= self.end
    }

    pub fn contains(&self, byte: usize) -> bool {
        byte >= self.start && byte < self.end
    }
}

#[derive(Debug, Clone)]
struct Checkpoint {
    line: usize,
    parse_state: ParseState,
    scope_stack: ScopeStack,
}

/// Incremental syntect highlighter.
///
/// The highlighter stores a parse checkpoint every 128 lines. Editing line `N`
/// resumes from the nearest checkpoint at or before `N` and re-parses only the
/// affected suffix, which keeps typing responsive even in large files.
pub struct SyntaxHighlighter {
    language: Language,
    syntax: SyntaxReference,
    syntax_set: &'static SyntaxSet,
    parse_state: ParseState,
    scope_stack: ScopeStack,
    checkpoints: Vec<Checkpoint>,
    spans: Vec<Vec<TokenSpan>>,
    line_count: usize,
    cache: HashMap<Scope, TokenKind>,
}

impl std::fmt::Debug for SyntaxHighlighter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyntaxHighlighter")
            .field("language", &self.language)
            .field("syntax", &self.syntax.name)
            .field("line_count", &self.line_count)
            .field("checkpoints", &self.checkpoints.len())
            .finish()
    }
}

impl SyntaxHighlighter {
    pub fn new(language: Language) -> Self {
        let syntax_set = syntax_set();
        let syntax = language.syntax(syntax_set);
        let parse_state = ParseState::new(&syntax);
        let scope_stack = ScopeStack::new();
        let checkpoints = vec![Checkpoint {
            line: 0,
            parse_state: parse_state.clone(),
            scope_stack: scope_stack.clone(),
        }];

        Self {
            language,
            syntax,
            syntax_set,
            parse_state,
            scope_stack,
            checkpoints,
            spans: Vec::new(),
            line_count: 0,
            cache: HashMap::new(),
        }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn syntax_name(&self) -> &str {
        &self.syntax.name
    }

    pub fn set_language(&mut self, language: Language) {
        if language == self.language {
            return;
        }
        let syntax = language.syntax(self.syntax_set);
        self.language = language;
        self.syntax = syntax;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.parse_state = ParseState::new(&self.syntax);
        self.scope_stack = ScopeStack::new();
        self.checkpoints.clear();
        self.checkpoints.push(Checkpoint {
            line: 0,
            parse_state: self.parse_state.clone(),
            scope_stack: self.scope_stack.clone(),
        });
        self.spans.clear();
        self.line_count = 0;
    }

    /// Re-highlight the document starting at `dirty_from_line`.
    ///
    /// Passing `0` performs a full parse. The line text must use `\n`
    /// separators; trailing `\r` is stripped before highlighting so byte
    /// offsets always refer to the visible line content.
    pub fn update(&mut self, text: &str, dirty_from_line: usize) {
        let lines: Vec<&str> = text
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .collect();
        let total = lines.len();
        let target = dirty_from_line.min(self.line_count).min(total);

        let checkpoint_index = self
            .checkpoints
            .partition_point(|checkpoint| checkpoint.line <= target)
            .saturating_sub(1);
        let checkpoint = self.checkpoints[checkpoint_index].clone();
        self.checkpoints.truncate(checkpoint_index + 1);
        self.spans.truncate(checkpoint.line);
        self.parse_state = checkpoint.parse_state;
        self.scope_stack = checkpoint.scope_stack;

        for (index, line) in lines.iter().enumerate().skip(checkpoint.line) {
            let spans = self.highlight_line(line);
            if index < self.spans.len() {
                self.spans[index] = spans;
            } else {
                self.spans.push(spans);
            }

            if (index + 1) % CHECKPOINT_INTERVAL == 0 {
                self.checkpoints.push(Checkpoint {
                    line: index + 1,
                    parse_state: self.parse_state.clone(),
                    scope_stack: self.scope_stack.clone(),
                });
            }
        }

        self.spans.truncate(total);
        self.line_count = total;
    }

    pub fn spans(&self, line: usize) -> &[TokenSpan] {
        self.spans.get(line).map(Vec::as_slice).unwrap_or_default()
    }

    pub fn line_count(&self) -> usize {
        self.line_count
    }

    pub fn is_empty(&self) -> bool {
        self.line_count == 0
    }

    fn highlight_line(&mut self, line: &str) -> Vec<TokenSpan> {
        let mut input = String::with_capacity(line.len() + 1);
        input.push_str(line);
        input.push('\n');

        let ops = match self.parse_state.parse_line(&input, self.syntax_set) {
            Ok(ops) => ops,
            Err(_) => return Vec::new(),
        };

        let mut stack = self.scope_stack.clone();
        let mut spans = Vec::new();
        let mut previous = 0usize;

        for (position, op) in ops {
            let position = position.min(line.len());
            if position > previous {
                let kind = classify_stack(&stack, &mut self.cache);
                push_span(&mut spans, previous, position, kind);
            }
            let _ = stack.apply(&op);
            previous = previous.max(position);
        }

        if previous < line.len() {
            let kind = classify_stack(&stack, &mut self.cache);
            push_span(&mut spans, previous, line.len(), kind);
        }

        self.scope_stack = stack;
        spans
    }
}

/// Highlight a complete document once.
pub fn highlight_text(text: &str, language: Language) -> Vec<Vec<TokenSpan>> {
    let mut highlighter = SyntaxHighlighter::new(language);
    highlighter.update(text, 0);
    (0..highlighter.line_count())
        .map(|line| highlighter.spans(line).to_vec())
        .collect()
}

fn syntax_set() -> &'static SyntaxSet {
    static SYNTAX_SET: OnceLock<SyntaxSet> = OnceLock::new();
    SYNTAX_SET.get_or_init(two_face::syntax::extra_newlines)
}

fn push_span(spans: &mut Vec<TokenSpan>, start: usize, end: usize, kind: TokenKind) {
    if start >= end || kind.is_plain() {
        return;
    }
    if let Some(last) = spans.last_mut() {
        if last.end == start && last.kind == kind {
            last.end = end;
            return;
        }
    }
    spans.push(TokenSpan::new(start, end, kind));
}

fn classify_stack(stack: &ScopeStack, cache: &mut HashMap<Scope, TokenKind>) -> TokenKind {
    for scope in stack.as_slice().iter().rev() {
        let kind = if let Some(kind) = cache.get(scope) {
            *kind
        } else {
            let kind = classify_scope(&scope.build_string());
            cache.insert(*scope, kind);
            kind
        };
        if !kind.is_plain() {
            return kind;
        }
    }
    TokenKind::Plain
}

/// Map a syntect scope name to a semantic token.
///
/// Scopes are checked from most specific to least specific by
/// [`classify_stack`]. This function only sees one scope at a time.
pub fn classify_scope(name: &str) -> TokenKind {
    if name.starts_with("comment.") || name.starts_with("punctuation.definition.comment") {
        return TokenKind::Comment;
    }
    if name.starts_with("string.") || name.starts_with("punctuation.definition.string") {
        return TokenKind::String;
    }
    if name.starts_with("entity.name.lifetime")
        || name.starts_with("storage.modifier.lifetime")
        || name.starts_with("punctuation.definition.lifetime")
    {
        return TokenKind::Lifetime;
    }
    if name.starts_with("entity.name.function.macro")
        || name.starts_with("support.function.macro")
        || name.starts_with("entity.name.macro")
        || name.starts_with("meta.macro")
    {
        return TokenKind::Macro;
    }
    if name.starts_with("entity.other.attribute-name")
        || name.starts_with("meta.attribute")
        || name.starts_with("meta.object-literal.key")
        || name.starts_with("entity.name.section")
        || name.starts_with("entity.name.table")
        || name.starts_with("entity.name.tag.toml")
        || name.starts_with("support.type.property-name")
    {
        return TokenKind::Attribute;
    }
    if name.starts_with("entity.name.tag") {
        return TokenKind::Tag;
    }
    if name.starts_with("entity.name.function")
        || name.starts_with("support.function")
        || name.starts_with("variable.function")
    {
        return TokenKind::Function;
    }
    // Declaration keywords are often emitted as `storage.type.*` by the
    // embedded grammars. Classify those as keywords before generic storage
    // types so `fn`, `let`, `const`, `class` and `interface` read correctly.
    if name.starts_with("storage.type.function.")
        || name.starts_with("storage.type.class.")
        || name.starts_with("storage.type.struct.")
        || name.starts_with("storage.type.enum.")
        || name.starts_with("storage.type.trait.")
        || name.starts_with("storage.type.interface.")
        || name.starts_with("storage.type.impl.")
        || name.starts_with("storage.type.module.")
        || name.starts_with("storage.type.namespace.")
    {
        return TokenKind::Keyword;
    }
    if matches!(
        name,
        "storage.type.rust"
            | "storage.type.ts"
            | "storage.type.tsx"
            | "storage.type.js"
            | "storage.type.jsx"
            | "storage.type.python"
    ) {
        return TokenKind::Keyword;
    }
    if name.starts_with("entity.name.type")
        || name.starts_with("entity.name.class")
        || name.starts_with("entity.name.struct")
        || name.starts_with("entity.name.enum")
        || name.starts_with("entity.name.trait")
        || name.starts_with("entity.name.interface")
        || name.starts_with("entity.name.namespace")
        || name.starts_with("entity.name.union")
        || name.starts_with("support.type")
        || name.starts_with("support.class")
        || name.starts_with("storage.type")
    {
        return TokenKind::Type;
    }
    if name.starts_with("keyword.operator") || name.starts_with("punctuation.operator") {
        return TokenKind::Operator;
    }
    if name.starts_with("keyword.")
        || name.starts_with("storage.modifier")
        || name.starts_with("storage.control")
    {
        return TokenKind::Keyword;
    }
    if name.starts_with("constant.numeric") {
        return TokenKind::Number;
    }
    if name.starts_with("constant.") || name.starts_with("support.constant") {
        return TokenKind::Constant;
    }
    if name.starts_with("variable.language") {
        return TokenKind::Keyword;
    }
    if name.starts_with("variable.other.constant") {
        return TokenKind::Constant;
    }
    if name.starts_with("variable.") || name.starts_with("support.variable") {
        return TokenKind::Variable;
    }
    if name.starts_with("punctuation.") {
        return TokenKind::Punctuation;
    }
    if name.starts_with("markup.raw") || name.starts_with("markup.inline.raw") {
        return TokenKind::String;
    }
    if name.starts_with("markup.quote") {
        return TokenKind::Comment;
    }
    if name.starts_with("markup.heading") {
        return TokenKind::Type;
    }
    if name.starts_with("markup.link") || name.starts_with("markup.underline.link") {
        return TokenKind::Function;
    }
    if name.starts_with("markup.list") {
        return TokenKind::Punctuation;
    }
    if name.starts_with("storage.") {
        return TokenKind::Keyword;
    }
    TokenKind::Plain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_at(spans: &[TokenSpan], byte: usize) -> Option<TokenKind> {
        spans
            .iter()
            .find(|span| span.contains(byte))
            .map(|span| span.kind)
    }

    fn kind_of(spans: &[TokenSpan], text: &str, needle: &str) -> Option<TokenKind> {
        let byte = text.find(needle)?;
        kind_at(spans, byte)
    }

    #[test]
    fn every_supported_language_resolves_to_a_real_syntax() {
        let set = syntax_set();
        for language in crate::SUPPORTED_LANGUAGES {
            let syntax = language.syntax(set);
            assert_ne!(
                syntax.name,
                "Plain Text",
                "{} did not resolve to a syntax",
                language.label()
            );
        }
    }

    #[test]
    fn highlights_rust_keywords_numbers_and_comments() {
        let line0 = "fn main() {";
        let line1 = "    let x = 42; // comment";
        let text = format!("{line0}\n{line1}\n}}\n");
        let lines = highlight_text(&text, Language::Rust);
        assert_eq!(kind_of(&lines[0], line0, "fn"), Some(TokenKind::Keyword));
        assert_eq!(kind_of(&lines[1], line1, "let"), Some(TokenKind::Keyword));
        assert_eq!(kind_of(&lines[1], line1, "42"), Some(TokenKind::Number));
        assert_eq!(
            kind_of(&lines[1], line1, "// comment"),
            Some(TokenKind::Comment)
        );
    }

    #[test]
    fn carries_multiline_comment_state_between_lines() {
        let text = "/* hello\nworld */\nlet x = 1;\n";
        let lines = highlight_text(text, Language::Rust);
        assert_eq!(
            kind_of(&lines[0], "/* hello", "hello"),
            Some(TokenKind::Comment)
        );
        assert_eq!(
            kind_of(&lines[1], "world */", "world"),
            Some(TokenKind::Comment)
        );
        assert_eq!(
            kind_of(&lines[2], "let x = 1;", "let"),
            Some(TokenKind::Keyword)
        );
    }

    #[test]
    fn incremental_update_matches_a_fresh_parse() {
        let mut text = String::new();
        for index in 0..300 {
            text.push_str(&format!("let value_{index} = {index}; // line {index}\n"));
        }
        let mut incremental = SyntaxHighlighter::new(Language::Rust);
        incremental.update(&text, 0);

        let edited = text.replacen("let value_10 = 10;", "let renamed = 10;", 1);
        incremental.update(&edited, 10);

        let fresh = highlight_text(&edited, Language::Rust);
        assert_eq!(incremental.line_count(), fresh.len());
        for (line, spans) in fresh.iter().enumerate() {
            assert_eq!(incremental.spans(line), spans.as_slice(), "line {line}");
        }
    }

    #[test]
    fn handles_crlf_without_offset_drift() {
        let text = "fn main() {\r\n    let x = 1;\r\n}\r\n";
        let lines = highlight_text(text, Language::Rust);
        assert_eq!(
            kind_of(&lines[0], "fn main() {", "fn"),
            Some(TokenKind::Keyword)
        );
        assert_eq!(
            kind_of(&lines[1], "    let x = 1;", "let"),
            Some(TokenKind::Keyword)
        );
        for line in &lines {
            for span in line {
                assert!(span.end <= "    let x = 1;".len().max("fn main() {".len()));
            }
        }
    }

    #[test]
    fn typescript_and_toml_have_embedded_syntaxes() {
        let ts = "const answer: number = 42;\n";
        let lines = highlight_text(ts, Language::TypeScript);
        assert_eq!(kind_of(&lines[0], ts, "const"), Some(TokenKind::Keyword));
        assert_eq!(kind_of(&lines[0], ts, "42"), Some(TokenKind::Number));

        let toml = "[package]\nname = \"tavryne\"\n";
        let lines = highlight_text(toml, Language::Toml);
        assert!(!lines[0].is_empty());
        assert!(!lines[1].is_empty());
    }

    #[test]
    fn plain_text_has_no_spans() {
        let lines = highlight_text("fn main() {}\n", Language::PlainText);
        assert!(lines.iter().all(Vec::is_empty));
    }

    #[test]
    fn classification_is_semantic() {
        assert_eq!(classify_scope("keyword.control.rust"), TokenKind::Keyword);
        assert_eq!(
            classify_scope("keyword.operator.arithmetic.rust"),
            TokenKind::Operator
        );
        assert_eq!(
            classify_scope("constant.numeric.integer.rust"),
            TokenKind::Number
        );
        assert_eq!(
            classify_scope("entity.name.function.rust"),
            TokenKind::Function
        );
        assert_eq!(classify_scope("support.type.rust"), TokenKind::Type);
        assert_eq!(
            classify_scope("variable.other.constant.rust"),
            TokenKind::Constant
        );
        assert_eq!(
            classify_scope("punctuation.definition.comment.rust"),
            TokenKind::Comment
        );
        assert_eq!(classify_scope("source.rust"), TokenKind::Plain);
    }
}
