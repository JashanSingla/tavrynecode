//! Flux documents: the `.flux` rich-document format.
//!
//! A Flux document is Markdown plus layout directives: boxed notes, columns,
//! galleries, flow diagrams, tables with styles, release blocks and
//! per-language sections. This crate parses the source into a block model and
//! renders it to GitHub Markdown or converts GitHub Markdown back to Flux.
//!
//! Parsing is byte-oriented: every [`Span`] points into the original source, so
//! callers keep the text and never copy it per block.

#![forbid(unsafe_code)]

pub mod flow;
pub mod gfm;
pub mod md;

/// A byte range into the document source.
pub type Span = (u32, u32);

/// The callout family used by [`Block::Boxed`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Note,
    Tip,
    Warn,
    Danger,
    Details,
    Columns,
    Gallery,
}

/// One parsed document block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Block {
    Title(Span),
    Heading(u8, Span),
    Para(Span),
    Item {
        num: u32,
        depth: u8,
        /// `0` none, `1` open checkbox, `2` checked.
        check: u8,
        text: Span,
    },
    Quote(Span),
    Code(u32),
    Rule,
    Row {
        table: u32,
        line: Span,
    },
    Image(Span),
    Video(Span),
    Flow(u32),
    Boxed {
        kind: Kind,
        title: Span,
        inner: u32,
    },
    ColBreak,
    Toc,
    Release(Span),
    Unknown(Span),
}

/// Horizontal alignment of a table column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Table metadata. Rows themselves live in [`Doc::blocks`].
#[derive(Clone, Debug, Default)]
pub struct Table {
    pub cols: usize,
    pub align: Vec<Align>,
    pub widths: Vec<f32>,
    pub pipes: bool,
    pub rows: u32,
    /// Index of the first row block.
    pub first: u32,
    pub header: bool,
}

impl Table {
    /// Row ordinal and whether the row is the header, for a block index.
    pub fn row(&self, pos: usize) -> (u32, bool) {
        let n = (pos as u32).saturating_sub(self.first);
        (n, self.header && n == 0)
    }
}

/// Document-wide styling from `@style`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub accent: Option<u32>,
    pub width: Option<f32>,
    pub size: Option<f32>,
    pub font: Option<String>,
}

/// A parsed Flux document.
#[derive(Default)]
pub struct Doc {
    pub blocks: Vec<Block>,
    /// Language tag per top-level block: `0` all, `1` English, `2` Indonesian.
    pub lang: Vec<u8>,
    pub tables: Vec<Table>,
    pub flows: Vec<flow::Flow>,
    /// Nested block lists for boxed sections.
    pub inner: Vec<Vec<Block>>,
    /// `(language, body)` spans for code blocks.
    pub codes: Vec<(Span, Span)>,
    pub style: Style,
    /// Block indices of headings.
    pub headings: Vec<u32>,
}

impl Doc {
    /// Top-level block indices visible for `lang` (`en` or `id`).
    pub fn visible(&self, lang: &str) -> Vec<u32> {
        let want = if lang == "id" { 2 } else { 1 };
        (0..self.blocks.len() as u32)
            .filter(|&i| {
                let tag = self.lang.get(i as usize).copied().unwrap_or(0);
                tag == 0 || tag == want
            })
            .collect()
    }
}

/// Source text for `span`.
pub fn text(src: &str, span: Span) -> &str {
    src.get(span.0 as usize..span.1 as usize).unwrap_or("")
}

/// A line cursor that strips a trailing carriage return from each line.
struct Lines<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Lines<'a> {
    fn next(&mut self) -> Option<(usize, usize)> {
        if self.pos >= self.src.len() {
            return None;
        }
        let start = self.pos;
        let end = match self.src.as_bytes()[start..]
            .iter()
            .position(|&b| b == b'\n')
        {
            Some(offset) => {
                self.pos = start + offset + 1;
                start + offset
            }
            None => {
                self.pos = self.src.len();
                self.src.len()
            }
        };
        let end = if end > start && self.src.as_bytes()[end - 1] == b'\r' {
            end - 1
        } else {
            end
        };
        Some((start, end))
    }

    fn peek(&self) -> Option<(usize, usize)> {
        Lines {
            src: self.src,
            pos: self.pos,
        }
        .next()
    }
}

fn span_of(start: usize, end: usize) -> Span {
    (start as u32, end as u32)
}

fn heading_level(trimmed: &str) -> Option<u8> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    if trimmed.len() == hashes || trimmed.as_bytes()[hashes] == b' ' {
        Some(hashes as u8)
    } else {
        None
    }
}

fn is_rule(trimmed: &str) -> bool {
    let t = trimmed.trim_end();
    t.len() >= 3
        && (t.bytes().all(|b| b == b'-')
            || t.bytes().all(|b| b == b'*')
            || t.bytes().all(|b| b == b'_'))
}

/// `(depth, number, content offset, checkbox)`.
fn list_marker(line: &str) -> Option<(u8, u32, usize, u8)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let t = &line[indent..];
    let depth = (indent / 2).min(8) as u8;
    let (num, after) = if let Some(rest) = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .or_else(|| t.strip_prefix("+ "))
    {
        (0, rest)
    } else {
        let digits = t.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 || digits > 9 {
            return None;
        }
        let rest = t[digits..]
            .strip_prefix(". ")
            .or_else(|| t[digits..].strip_prefix(") "))?;
        (t[..digits].parse().ok()?, rest)
    };
    let (check, after) = if let Some(rest) = after.strip_prefix("[ ] ") {
        (1, rest)
    } else if let Some(rest) = after
        .strip_prefix("[x] ")
        .or_else(|| after.strip_prefix("[X] "))
    {
        (2, rest)
    } else {
        (0, after)
    };
    Some((depth, num, line.len() - after.len(), check))
}

fn starts_block(line: &str) -> bool {
    let t = line.trim_start();
    (t.starts_with('#') && heading_level(t).is_some())
        || t.starts_with('@')
        || t.starts_with("```")
        || t.starts_with('>')
        || t.starts_with('|')
        || is_rule(t)
        || list_marker(line).is_some()
}

/// Parse directive arguments into `(key, value span)` pairs.
///
/// A bare word has an empty key; `key=value` and `key="two words"` carry the
/// lowercased key.
pub fn args(src: &str, span: Span) -> Vec<(String, Span)> {
    let line = text(src, span);
    let base = span.0 as usize;
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i] == b' ' {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b' ' && bytes[i] != b'=' && bytes[i] != b'"' {
            i += 1;
        }
        let key;
        let value_start;
        let value_end;
        if i < bytes.len() && bytes[i] == b'=' {
            key = line[key_start..i].to_ascii_lowercase();
            i += 1;
            if i < bytes.len() && bytes[i] == b'"' {
                i += 1;
                value_start = i;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += 1;
                }
                value_end = i;
                i += 1;
            } else {
                value_start = i;
                while i < bytes.len() && bytes[i] != b' ' {
                    i += 1;
                }
                value_end = i;
            }
        } else if i < bytes.len() && bytes[i] == b'"' {
            key = String::new();
            i += 1;
            value_start = i;
            while i < bytes.len() && bytes[i] != b'"' {
                i += 1;
            }
            value_end = i;
            i += 1;
        } else {
            key = String::new();
            value_start = key_start;
            value_end = i;
        }
        let end = value_end.min(bytes.len());
        out.push((key, span_of(base + value_start, base + end)));
    }
    out
}

/// First value with `key` in a parsed argument list.
pub fn arg<'a>(src: &'a str, args: &[(String, Span)], key: &str) -> Option<&'a str> {
    args.iter()
        .find(|(candidate, _)| candidate == key)
        .map(|(_, span)| text(src, *span))
}

/// Caption for language `want`, preferring `caption-id` for Indonesian.
pub fn caption<'a>(src: &'a str, args: &[(String, Span)], want: u8) -> Option<&'a str> {
    if want == 2 {
        if let Some(value) = arg(src, args, "caption-id") {
            return Some(value);
        }
    }
    arg(src, args, "caption")
}

fn hex(value: &str) -> Option<u32> {
    let value = value.trim().trim_start_matches('#');
    match value.len() {
        6 => u32::from_str_radix(value, 16).ok(),
        3 => {
            let short = u32::from_str_radix(value, 16).ok()?;
            let (r, g, b) = ((short >> 8) & 0xf, (short >> 4) & 0xf, short & 0xf);
            Some((r * 17) << 16 | (g * 17) << 8 | (b * 17))
        }
        _ => None,
    }
}

enum Stop {
    Eof,
    End,
    Lang(u8),
    Release(Span),
    TitleFor(u8, Span),
}

/// Parse a Flux document.
pub fn parse(src: &str) -> Doc {
    let mut doc = Doc::default();
    let mut lines = Lines { src, pos: 0 };
    let mut lang = 0u8;
    let mut blocks = Vec::new();
    let mut tags: Vec<u8> = Vec::new();
    loop {
        let stop = parse_into(src, &mut lines, &mut doc, &mut blocks, true);
        tags.resize(blocks.len(), lang);
        match stop {
            Stop::Eof => break,
            Stop::End => {}
            Stop::Lang(next) => lang = next,
            Stop::Release(span) => {
                lang = 0;
                blocks.push(Block::Release(span));
                tags.push(0);
            }
            Stop::TitleFor(tag, span) => {
                blocks.push(Block::Title(span));
                tags.push(tag);
            }
        }
    }
    doc.lang = tags;
    for (index, block) in blocks.iter().enumerate() {
        if matches!(block, Block::Heading(..)) {
            doc.headings.push(index as u32);
        }
    }
    doc.blocks = blocks;
    doc
}

fn parse_into(
    src: &str,
    lines: &mut Lines,
    doc: &mut Doc,
    out: &mut Vec<Block>,
    top: bool,
) -> Stop {
    while let Some((start, end)) = lines.next() {
        let line = &src[start..end];
        let trimmed = line.trim_start();
        let trimmed_start = start + (line.len() - trimmed.len());
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }

        // Fenced code -----------------------------------------------------
        if let Some(info) = trimmed.strip_prefix("```") {
            let lang_span = span_of(trimmed_start + 3, trimmed_start + 3 + info.trim_end().len());
            let body_start = lines.pos;
            let mut body_end = body_start;
            while let Some((code_start, code_end)) = lines.next() {
                if src[code_start..code_end].trim_start().starts_with("```") {
                    break;
                }
                body_end = code_end;
            }
            doc.codes
                .push((lang_span, span_of(body_start, body_end.max(body_start))));
            out.push(Block::Code(doc.codes.len() as u32 - 1));
            continue;
        }

        // Directives ------------------------------------------------------
        if let Some(rest) = trimmed.strip_prefix('@') {
            let name_len = rest
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
                .count();
            let name = rest[..name_len].to_ascii_lowercase();
            let rest_start = (trimmed_start + 1 + name_len).min(end);
            let tail = &src[rest_start..end];
            let leading = tail.len() - tail.trim_start().len();
            let arg_span = span_of(rest_start + leading, end);
            match name.as_str() {
                "end" => return Stop::End,
                "en" if top => return Stop::Lang(1),
                "id" if top => return Stop::Lang(2),
                "all" if top => return Stop::Lang(0),
                "release" if top => return Stop::Release(arg_span),
                "title" => {
                    let raw = text(src, arg_span);
                    let (tag, body) = match raw.split_once(':') {
                        Some((prefix, rest)) if matches!(prefix.trim(), "en" | "id") => {
                            let tag = if prefix.trim() == "en" { 1 } else { 2 };
                            (tag, rest)
                        }
                        _ => (0, raw),
                    };
                    let leading = body.len() - body.trim_start().len();
                    let title = span_of(
                        arg_span.1 as usize - body.trim_start().len(),
                        arg_span.1 as usize,
                    );
                    let _ = leading;
                    if tag != 0 && top {
                        return Stop::TitleFor(tag, title);
                    }
                    out.push(Block::Title(title));
                }
                "toc" => out.push(Block::Toc),
                "style" => {
                    let parsed = args(src, arg_span);
                    if let Some(value) = arg(src, &parsed, "accent").and_then(hex) {
                        doc.style.accent = Some(value);
                    }
                    if let Some(value) = arg(src, &parsed, "width").and_then(|v| v.parse().ok()) {
                        doc.style.width = Some(value);
                    }
                    if let Some(value) = arg(src, &parsed, "size").and_then(|v| v.parse().ok()) {
                        doc.style.size = Some(value);
                    }
                    if let Some(value) = arg(src, &parsed, "font") {
                        doc.style.font = Some(value.to_string());
                    }
                }
                "image" => out.push(Block::Image(arg_span)),
                "video" => out.push(Block::Video(arg_span)),
                "code" => {
                    let body_start = lines.pos;
                    let mut body_end = body_start;
                    while let Some((code_start, code_end)) = lines.next() {
                        if src[code_start..code_end].trim() == "@end" {
                            break;
                        }
                        body_end = code_end;
                    }
                    doc.codes
                        .push((arg_span, span_of(body_start, body_end.max(body_start))));
                    out.push(Block::Code(doc.codes.len() as u32 - 1));
                }
                "table" => parse_table(src, lines, doc, out, arg_span),
                "flow" => {
                    let body_start = lines.pos;
                    let mut body_end = body_start;
                    while let Some((flow_start, flow_end)) = lines.next() {
                        if src[flow_start..flow_end].trim() == "@end" {
                            break;
                        }
                        body_end = flow_end;
                    }
                    doc.flows.push(flow::parse(
                        src,
                        arg_span,
                        span_of(body_start, body_end.max(body_start)),
                    ));
                    out.push(Block::Flow(doc.flows.len() as u32 - 1));
                }
                "note" | "tip" | "warn" | "warning" | "danger" | "details" | "columns"
                | "gallery" => {
                    let kind = match name.as_str() {
                        "note" => Kind::Note,
                        "tip" => Kind::Tip,
                        "warn" | "warning" => Kind::Warn,
                        "danger" => Kind::Danger,
                        "details" => Kind::Details,
                        "gallery" => Kind::Gallery,
                        _ => Kind::Columns,
                    };
                    let mut inner = Vec::new();
                    parse_into(src, lines, doc, &mut inner, false);
                    doc.inner.push(inner);
                    out.push(Block::Boxed {
                        kind,
                        title: arg_span,
                        inner: doc.inner.len() as u32 - 1,
                    });
                }
                "col" if !top => out.push(Block::ColBreak),
                _ => out.push(Block::Unknown(span_of(trimmed_start, end))),
            }
            continue;
        }

        // Headings, rules, quotes -----------------------------------------
        if let Some(level) = heading_level(trimmed) {
            let body = trimmed[level as usize..].trim_start();
            let start = end - body.len();
            out.push(Block::Heading(
                level,
                span_of(start, start + body.trim_end().len()),
            ));
            continue;
        }
        if is_rule(trimmed) {
            out.push(Block::Rule);
            continue;
        }
        if trimmed.starts_with('>') {
            let mut quote_end = end;
            while let Some((next_start, next_end)) = lines.peek() {
                if !src[next_start..next_end].trim_start().starts_with('>') {
                    break;
                }
                lines.next();
                quote_end = next_end;
            }
            out.push(Block::Quote(span_of(trimmed_start, quote_end)));
            continue;
        }

        // Tables ----------------------------------------------------------
        if trimmed.starts_with('|') {
            parse_pipe_table(src, lines, doc, out, (start, end));
            continue;
        }

        // Lists -----------------------------------------------------------
        if let Some((depth, num, offset, check)) = list_marker(line) {
            let mut item_end = end;
            while let Some((next_start, next_end)) = lines.peek() {
                let next = &src[next_start..next_end];
                if next.trim().is_empty()
                    || !next.starts_with(' ')
                    || list_marker(next).is_some()
                    || starts_block(next.trim_start())
                {
                    break;
                }
                lines.next();
                item_end = next_end;
            }
            out.push(Block::Item {
                num,
                depth,
                check,
                text: span_of(start + offset, item_end),
            });
            continue;
        }

        // Paragraphs ------------------------------------------------------
        let mut para_end = end;
        while let Some((next_start, next_end)) = lines.peek() {
            let next = &src[next_start..next_end];
            if next.trim().is_empty() || starts_block(next) {
                break;
            }
            lines.next();
            para_end = next_end;
        }
        out.push(Block::Para(span_of(trimmed_start, para_end)));
    }
    Stop::Eof
}

/// Split a table row into trimmed cell spans.
pub fn cells(src: &str, line: Span, pipes: bool) -> Vec<Span> {
    let raw = text(src, line);
    let base = line.0 as usize;
    let mut body = raw.trim();
    let mut offset = base + (raw.len() - raw.trim_start().len());
    if pipes {
        if let Some(rest) = body.strip_prefix('|') {
            body = rest;
            offset += 1;
        }
        body = body.strip_suffix('|').unwrap_or(body);
    }
    let mut out = Vec::new();
    let bytes = body.as_bytes();
    let mut cell_start = 0;
    let mut i = 0;
    while i <= bytes.len() {
        let at_end = i == bytes.len();
        if at_end || (bytes[i] == b'|' && (i == 0 || bytes[i - 1] != b'\\')) {
            let cell = &body[cell_start..i];
            let leading = cell.len() - cell.trim_start().len();
            out.push(span_of(
                offset + cell_start + leading,
                offset + cell_start + cell.trim_end().len().max(leading),
            ));
            cell_start = i + 1;
        }
        i += 1;
    }
    out
}

fn measure_cells(src: &str, table: &mut Table, line: Span) {
    for (index, cell) in cells(src, line, table.pipes)
        .iter()
        .enumerate()
        .take(table.cols)
    {
        let width = (cell.1 - cell.0) as f32;
        if table.widths.len() <= index {
            table.widths.resize(index + 1, 1.0);
        }
        if width.min(60.0) > table.widths[index] {
            table.widths[index] = width.min(60.0);
        }
    }
}

fn parse_table(src: &str, lines: &mut Lines, doc: &mut Doc, out: &mut Vec<Block>, rest: Span) {
    let parsed = args(src, rest);
    let index = doc.tables.len() as u32;
    let mut table = Table {
        pipes: false,
        ..Table::default()
    };
    let fixed: Option<Vec<f32>> = arg(src, &parsed, "widths").map(|widths| {
        widths
            .split(',')
            .filter_map(|value| value.trim().parse().ok())
            .collect()
    });
    let align: Vec<Align> = arg(src, &parsed, "align")
        .map(|value| {
            value
                .split(',')
                .map(|item| match item.trim() {
                    "c" | "center" => Align::Center,
                    "r" | "right" => Align::Right,
                    _ => Align::Left,
                })
                .collect()
        })
        .unwrap_or_default();
    let header = arg(src, &parsed, "header") != Some("none");
    let mut count = 0u32;
    while let Some((start, end)) = lines.next() {
        let line = &src[start..end];
        if line.trim() == "@end" {
            break;
        }
        if line.trim().is_empty() {
            continue;
        }
        if count == 0 {
            table.pipes = line.trim_start().starts_with('|');
            table.cols = cells(src, span_of(start, end), table.pipes).len();
            table.first = out.len() as u32;
            table.header = header;
        }
        if count < 200 {
            measure_cells(src, &mut table, span_of(start, end));
        }
        out.push(Block::Row {
            table: index,
            line: span_of(start, end),
        });
        count += 1;
    }
    table.rows = count;
    table.align = (0..table.cols)
        .map(|i| align.get(i).copied().unwrap_or(Align::Left))
        .collect();
    if let Some(fixed) = fixed.filter(|widths| !widths.is_empty()) {
        table.widths = (0..table.cols)
            .map(|i| fixed.get(i).copied().unwrap_or(1.0))
            .collect();
    }
    table.widths.resize(table.cols, 1.0);
    doc.tables.push(table);
}

fn parse_pipe_table(
    src: &str,
    lines: &mut Lines,
    doc: &mut Doc,
    out: &mut Vec<Block>,
    first: (usize, usize),
) {
    let index = doc.tables.len() as u32;
    let mut table = Table {
        pipes: true,
        ..Table::default()
    };
    table.cols = cells(src, span_of(first.0, first.1), true).len();
    let mut header = false;
    if let Some((start, end)) = lines.peek() {
        let separator = cells(src, span_of(start, end), true);
        let is_separator = !separator.is_empty()
            && separator.iter().all(|cell| {
                let value = text(src, *cell);
                !value.is_empty() && value.bytes().all(|b| matches!(b, b'-' | b':' | b' '))
            });
        if is_separator {
            lines.next();
            header = true;
            table.align = separator
                .iter()
                .map(|cell| {
                    let value = text(src, *cell).trim();
                    match (value.starts_with(':'), value.ends_with(':')) {
                        (true, true) => Align::Center,
                        (false, true) => Align::Right,
                        _ => Align::Left,
                    }
                })
                .collect();
        }
    }
    measure_cells(src, &mut table, span_of(first.0, first.1));
    table.first = out.len() as u32;
    table.header = header;
    out.push(Block::Row {
        table: index,
        line: span_of(first.0, first.1),
    });
    let mut count = 1u32;
    while let Some((start, end)) = lines.peek() {
        if !src[start..end].trim_start().starts_with('|') {
            break;
        }
        lines.next();
        if count < 200 {
            measure_cells(src, &mut table, span_of(start, end));
        }
        out.push(Block::Row {
            table: index,
            line: span_of(start, end),
        });
        count += 1;
    }
    table.rows = count;
    table.align.resize(table.cols, Align::Left);
    table.widths.resize(table.cols, 1.0);
    doc.tables.push(table);
}

/// Inline styling for one run of text.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub mark: bool,
    pub kbd: bool,
    pub badge: bool,
    pub color: Option<u32>,
}

/// Inline text plus style runs and links.
#[derive(Debug, Default, PartialEq)]
pub struct Inline {
    pub text: String,
    pub runs: Vec<(std::ops::Range<usize>, Marks)>,
    pub links: Vec<(std::ops::Range<usize>, String)>,
}

fn push_run(out: &mut Inline, start: usize, marks: Marks) {
    if out.text.len() > start {
        out.runs.push((start..out.text.len(), marks));
    }
}

/// Parse inline Markdown: emphasis, code, links, badges and colors.
pub fn inline(source: &str) -> Inline {
    let mut out = Inline::default();
    let mut marks = Marks::default();
    let bytes = source.as_bytes();
    let mut i = 0;
    let mut run_start = 0;
    while i < bytes.len() {
        let rest = &source[i..];
        let byte = bytes[i];

        if byte == b'\\' && i + 1 < bytes.len() {
            if let Some(ch) = rest[1..].chars().next() {
                out.text.push(ch);
                i += 1 + ch.len_utf8();
                continue;
            }
        }

        if byte == b'`' {
            if let Some(close) = rest[1..].find('`') {
                push_run(&mut out, run_start, marks);
                let start = out.text.len();
                out.text.push_str(&rest[1..1 + close]);
                out.runs.push((
                    start..out.text.len(),
                    Marks {
                        code: true,
                        ..marks
                    },
                ));
                run_start = out.text.len();
                i += close + 2;
                continue;
            }
        }

        let two = rest.get(..2).unwrap_or("");
        if matches!(two, "**" | "~~" | "==") {
            let closes = match two {
                "**" => marks.bold,
                "~~" => marks.strike,
                _ => marks.mark,
            };
            if rest[2..].contains(two) || closes {
                push_run(&mut out, run_start, marks);
                match two {
                    "**" => marks.bold = !marks.bold,
                    "~~" => marks.strike = !marks.strike,
                    _ => marks.mark = !marks.mark,
                }
                run_start = out.text.len();
                i += 2;
                continue;
            }
        }

        if byte == b'*' || (byte == b'_' && word_edge(source, i)) {
            let opening = !marks.italic
                && rest.len() > 1
                && !rest[1..].starts_with(' ')
                && rest[1..].contains(byte as char);
            let closing = marks.italic && i > 0 && !bytes[i - 1].is_ascii_whitespace();
            if opening || closing {
                push_run(&mut out, run_start, marks);
                marks.italic = !marks.italic;
                run_start = out.text.len();
                i += 1;
                continue;
            }
        }

        if byte == b'[' {
            if let Some(label_close) = rest.find("](") {
                if let Some(paren) = rest[label_close + 2..].find(')') {
                    let label = &rest[1..label_close];
                    let url = &rest[label_close + 2..label_close + 2 + paren];
                    push_run(&mut out, run_start, marks);
                    let start = out.text.len();
                    let inner = inline(label);
                    out.text.push_str(&inner.text);
                    out.runs.push((start..out.text.len(), marks));
                    out.links.push((start..out.text.len(), url.to_string()));
                    run_start = out.text.len();
                    i += label_close + 3 + paren;
                    continue;
                }
            }
        }

        if byte == b'{' {
            if let Some(close) = rest.find('}') {
                let body = &rest[1..close];
                let (kind, value) = body.split_once(' ').unwrap_or((body, ""));
                let mark = match kind {
                    "kbd" => Some(Marks { kbd: true, ..marks }),
                    "badge" => Some(Marks {
                        badge: true,
                        ..marks
                    }),
                    key if key.starts_with("color=") => hex(&key[6..]).map(|color| Marks {
                        color: Some(color),
                        ..marks
                    }),
                    _ => None,
                };
                if let Some(mark) = mark {
                    push_run(&mut out, run_start, marks);
                    let start = out.text.len();
                    let inner = inline(value);
                    out.text.push_str(&inner.text);
                    out.runs.push((start..out.text.len(), mark));
                    run_start = out.text.len();
                    i += close + 1;
                    continue;
                }
            }
        }

        if (rest.starts_with("https://") || rest.starts_with("http://"))
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
        {
            let len = rest
                .find(|ch: char| ch.is_whitespace() || ch == ')' || ch == '>')
                .unwrap_or(rest.len());
            let url = rest[..len].trim_end_matches(['.', ',', ';', ':']);
            push_run(&mut out, run_start, marks);
            let start = out.text.len();
            out.text.push_str(url);
            out.runs.push((start..out.text.len(), marks));
            out.links.push((start..out.text.len(), url.to_string()));
            run_start = out.text.len();
            i += url.len();
            continue;
        }

        if let Some(ch) = rest.chars().next() {
            out.text.push(if ch == '\n' { ' ' } else { ch });
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    push_run(&mut out, run_start, marks);
    out
}

fn word_edge(source: &str, index: usize) -> bool {
    let bytes = source.as_bytes();
    let before = index == 0 || !bytes[index - 1].is_ascii_alphanumeric();
    let after = index + 1 >= bytes.len() || !bytes[index + 1].is_ascii_alphanumeric();
    before || after
}

/// Join paragraph lines with spaces, optionally stripping quote markers.
pub fn join_lines(source: &str, quote: bool) -> String {
    let mut out = String::new();
    for line in source.lines() {
        let line = if quote {
            line.trim_start().trim_start_matches('>').trim_start()
        } else {
            line.trim()
        };
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(line);
    }
    out
}

#[cfg(test)]
mod tests;
