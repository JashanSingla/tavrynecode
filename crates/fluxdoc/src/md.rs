//! Rendering a parsed Flux document back to GitHub Markdown.

use super::{Align, Block, Doc, Kind, Span, arg, args, cells, flow, text};

/// Comment placed at the top of generated Markdown files.
pub fn banner(input: &str, output: &str) -> String {
    format!(
        "<!-- Made from {input} by Tavryne Code (tavryne --flux-to-md {input} {output}). Edit {input}, not this file. -->"
    )
}

/// Render `doc` as Markdown in `lang` (`en` or `id`).
pub fn to_markdown(doc: &Doc, src: &str, lang: &str, banner: Option<&str>) -> String {
    let mut out = String::new();
    if let Some(banner) = banner {
        out.push_str(banner);
        out.push_str("\n\n");
    }
    let blocks: Vec<Block> = doc
        .visible(lang)
        .into_iter()
        .map(|index| doc.blocks[index as usize])
        .collect();
    let want = if lang == "id" { 2 } else { 1 };
    emit(doc, src, &blocks, &mut out, "", want);
    while out.ends_with("\n\n") {
        out.pop();
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Lowercase anchor slug for a heading.
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    for ch in super::inline(title)
        .text
        .chars()
        .flat_map(char::to_lowercase)
    {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else if ch == ' ' {
            out.push('-');
        }
    }
    out
}

/// Rewrite Flux-only inline syntax for GitHub Markdown.
pub fn inline_md(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(index) = rest.find(['{', '=', '`']) {
        out.push_str(&rest[..index]);
        let tail = &rest[index..];
        if tail.starts_with('`') {
            let count = tail.bytes().take_while(|&b| b == b'`').count();
            let fence = &tail[..count];
            match tail[count..].find(fence) {
                Some(end) => {
                    out.push_str(&tail[..count + end + count]);
                    rest = &tail[count + end + count..];
                }
                None => {
                    out.push_str(tail);
                    rest = "";
                }
            }
            continue;
        }
        if let Some(body) = tail.strip_prefix("==") {
            if let Some(end) = body.find("==") {
                out.push_str(&format!("**{}**", &body[..end]));
                rest = &body[end + 2..];
                continue;
            }
        }
        if tail.starts_with('{') {
            if let Some(end) = tail.find('}') {
                let inner = &tail[1..end];
                let (kind, value) = inner.split_once(' ').unwrap_or((inner, ""));
                let replacement = match kind {
                    "kbd" => Some(format!("<kbd>{value}</kbd>")),
                    "badge" => Some(format!("`{value}`")),
                    key if key.starts_with("color=") => Some(value.to_string()),
                    _ => None,
                };
                if let Some(replacement) = replacement {
                    out.push_str(&replacement);
                    rest = &tail[end + 1..];
                    continue;
                }
            }
        }
        if let Some(ch) = tail.chars().next() {
            out.push(ch);
            rest = &tail[ch.len_utf8()..];
        } else {
            break;
        }
    }
    out.push_str(rest);
    out
}

fn line(out: &mut String, prefix: &str, value: &str) {
    for row in value.lines() {
        out.push_str(prefix);
        out.push_str(row);
        out.push('\n');
    }
    if value.is_empty() {
        out.push_str(prefix.trim_end());
        out.push('\n');
    }
}

fn emit(doc: &Doc, src: &str, blocks: &[Block], out: &mut String, prefix: &str, want: u8) {
    let mut row_number = 0u32;
    for (index, block) in blocks.iter().enumerate() {
        let runs_on = match (
            index.checked_sub(1).map(|previous| &blocks[previous]),
            block,
        ) {
            (Some(Block::Item { .. }), Block::Item { .. }) => true,
            (Some(Block::Row { table: a, .. }), Block::Row { table: b, .. }) => a == b,
            _ => false,
        };
        if index > 0 && !runs_on {
            line(out, prefix, "");
        }
        match *block {
            Block::Title(span) => {
                line(out, prefix, &format!("# {}", inline_md(text(src, span))));
            }
            Block::Heading(level, span) => {
                line(
                    out,
                    prefix,
                    &format!(
                        "{} {}",
                        "#".repeat(level as usize),
                        inline_md(text(src, span))
                    ),
                );
            }
            Block::Para(span) => line(out, prefix, &inline_md(text(src, span))),
            Block::Quote(span) => line(out, prefix, &inline_md(text(src, span))),
            Block::Item {
                num,
                depth,
                check,
                text: span,
            } => {
                let marker = if num > 0 {
                    format!("{num}.")
                } else {
                    "-".to_string()
                };
                let checkbox = match check {
                    1 => "[ ] ",
                    2 => "[x] ",
                    _ => "",
                };
                line(
                    out,
                    prefix,
                    &format!(
                        "{}{marker} {checkbox}{}",
                        "  ".repeat(depth as usize),
                        inline_md(text(src, span))
                    ),
                );
            }
            Block::Code(index) => {
                let (language, body) = doc.codes[index as usize];
                line(out, prefix, &format!("```{}", text(src, language).trim()));
                line(out, prefix, text(src, body));
                line(out, prefix, "```");
            }
            Block::Rule => line(out, prefix, "---"),
            Block::Row {
                table: table_index,
                line: span,
            } => {
                let table = &doc.tables[table_index as usize];
                let continues = matches!(
                    index.checked_sub(1).map(|previous| &blocks[previous]),
                    Some(Block::Row { table: previous_table, .. }) if *previous_table == table_index
                );
                row_number = if continues { row_number + 1 } else { 0 };
                let header = table.header && row_number == 0;
                let cells: Vec<String> = cells(src, span, table.pipes)
                    .iter()
                    .map(|cell| inline_md(text(src, *cell)))
                    .collect();
                if row_number == 0 && !header {
                    line(out, prefix, &format!("|{}", " |".repeat(table.cols)));
                    line(out, prefix, &separator(table));
                }
                let row = cells
                    .iter()
                    .map(|cell| {
                        if cell.is_empty() {
                            " ".to_string()
                        } else {
                            format!(" {cell} ")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("|");
                line(out, prefix, &format!("|{row}|"));
                if header {
                    line(out, prefix, &separator(table));
                }
            }
            Block::Image(span) => {
                line(out, prefix, &image_md(src, span));
                let parsed = args(src, span);
                if let Some(caption) = super::caption(src, &parsed, want) {
                    line(out, prefix, "");
                    line(out, prefix, &format!("*{}*", inline_md(caption)));
                }
            }
            Block::Video(span) => {
                let parsed = args(src, span);
                let path = arg(src, &parsed, "").unwrap_or("");
                let alt = arg(src, &parsed, "alt").unwrap_or("Video");
                match arg(src, &parsed, "poster") {
                    Some(poster) => line(out, prefix, &format!("[![{alt}]({poster})]({path})")),
                    None => line(out, prefix, &format!("[▶ {alt}]({path})")),
                }
            }
            Block::Flow(index) => {
                line(out, prefix, "```mermaid");
                line(
                    out,
                    prefix,
                    flow::to_mermaid(&doc.flows[index as usize]).trim_end(),
                );
                line(out, prefix, "```");
            }
            Block::Boxed { kind, title, inner } => {
                let inner = &doc.inner[inner as usize];
                let title = text(src, title).trim();
                match kind {
                    Kind::Details => {
                        line(
                            out,
                            prefix,
                            &format!(
                                "<details><summary>{}</summary>",
                                if title.is_empty() { "Details" } else { title }
                            ),
                        );
                        line(out, prefix, "");
                        emit(doc, src, inner, out, prefix, want);
                        line(out, prefix, "");
                        line(out, prefix, "</details>");
                    }
                    Kind::Columns => emit(doc, src, inner, out, prefix, want),
                    Kind::Gallery => {
                        let images: Vec<Span> = inner
                            .iter()
                            .filter_map(|block| {
                                if let Block::Image(span) = block {
                                    Some(*span)
                                } else {
                                    None
                                }
                            })
                            .collect();
                        let share = 100 / images.len().max(1);
                        line(out, prefix, "<table>");
                        line(out, prefix, "  <tr>");
                        for span in images {
                            line(
                                out,
                                prefix,
                                &format!("    <td width=\"{share}%\" valign=\"top\">"),
                            );
                            line(
                                out,
                                prefix,
                                &format!("      {}", image_md_width(src, span, Some("100%"))),
                            );
                            let parsed = args(src, span);
                            if let Some(caption) = super::caption(src, &parsed, want) {
                                line(
                                    out,
                                    prefix,
                                    &format!("      <br><sub><b>{}</b></sub>", inline_md(caption)),
                                );
                            }
                            line(out, prefix, "    </td>");
                        }
                        line(out, prefix, "  </tr>");
                        line(out, prefix, "</table>");
                    }
                    _ => {
                        let tag = match kind {
                            Kind::Tip => "TIP",
                            Kind::Warn => "WARNING",
                            Kind::Danger => "CAUTION",
                            _ => "NOTE",
                        };
                        let quote = format!("{prefix}> ");
                        line(out, &quote, &format!("[!{tag}]"));
                        if !title.is_empty() {
                            line(out, &quote, &format!("**{}**", inline_md(title)));
                        }
                        let mut body = String::new();
                        emit(doc, src, inner, &mut body, "", want);
                        line(out, &quote, body.trim_end());
                    }
                }
            }
            Block::ColBreak => {}
            Block::Toc => {
                for &heading in &doc.headings {
                    let tag = doc.lang.get(heading as usize).copied().unwrap_or(0);
                    if tag != 0 && tag != want {
                        continue;
                    }
                    if let Block::Heading(level, span) = doc.blocks[heading as usize] {
                        if level <= 3 {
                            let title = text(src, span);
                            line(
                                out,
                                prefix,
                                &format!(
                                    "{}- [{}](#{})",
                                    "  ".repeat(level.saturating_sub(2) as usize),
                                    super::inline(title).text,
                                    slug(title)
                                ),
                            );
                        }
                    }
                }
            }
            Block::Release(span) => {
                line(out, prefix, &format!("## {}", text(src, span)));
            }
            Block::Unknown(span) => {
                line(
                    out,
                    prefix,
                    &format!("<!-- {} -->", text(src, span).replace("--", "- -")),
                );
            }
        }
    }
}

/// Render one `@image` directive as Markdown or HTML.
fn image_md(src: &str, span: Span) -> String {
    image_md_width(src, span, None)
}

fn image_md_width(src: &str, span: Span, width: Option<&str>) -> String {
    let parsed = args(src, span);
    let path = arg(src, &parsed, "").unwrap_or("");
    let alt = arg(src, &parsed, "alt")
        .unwrap_or("")
        .replace('"', "&quot;");
    let width = width.or_else(|| arg(src, &parsed, "width"));
    let align = arg(src, &parsed, "align");
    let link = arg(src, &parsed, "link");
    let dark = arg(src, &parsed, "dark");
    if width.is_none() && align.is_none() && link.is_none() && dark.is_none() {
        return format!("![{alt}]({path})");
    }
    let mut image = format!("<img src=\"{path}\"");
    if let Some(width) = width {
        image.push_str(&format!(" width=\"{width}\""));
    }
    if let Some(align) = align {
        image.push_str(&format!(" align=\"{align}\""));
    }
    image.push_str(&format!(" alt=\"{alt}\">"));
    if let Some(dark) = dark {
        image = format!(
            "<picture>\n  <source media=\"(prefers-color-scheme: dark)\" srcset=\"{dark}\">\n  {image}\n</picture>"
        );
    }
    match link {
        Some(link) => format!("<a href=\"{link}\">{image}</a>"),
        None => image,
    }
}

fn separator(table: &super::Table) -> String {
    let columns: Vec<&str> = (0..table.cols)
        .map(|index| match table.align.get(index) {
            Some(Align::Center) => ":---:",
            Some(Align::Right) => "---:",
            _ => "---",
        })
        .collect();
    format!("| {} |", columns.join(" | "))
}
