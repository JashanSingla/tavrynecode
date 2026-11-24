//! Text extraction for Office documents (docx, xlsx, pptx and ODF).

use std::io::{Cursor, Read};
use std::path::Path;

use zip::ZipArchive;

use crate::error::ViewerError;

const MAX_PART: u64 = 40 * 1024 * 1024;
const MAX_TEXT: usize = 400_000;
const MAX_ROWS: usize = 2_000;

/// Extract readable text from an Office document.
pub fn office_text(path: &Path) -> Result<String, ViewerError> {
    let bytes = std::fs::read(path)?;
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| ViewerError::Format(error.to_string()))?;
    let mut out = String::new();
    match extension.as_str() {
        "docx" => {
            let xml = read_part(&mut archive, "word/document.xml")?;
            out = docx_text(&xml);
        }
        "xlsx" => {
            let shared = read_part(&mut archive, "xl/sharedStrings.xml")
                .map(|xml| shared_strings(&xml))
                .unwrap_or_default();
            let mut sheets: Vec<String> = archive
                .file_names()
                .filter(|name| name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml"))
                .map(str::to_string)
                .collect();
            sheets.sort_by_key(|name| sheet_number(name, "xl/worksheets/sheet"));
            for (index, sheet) in sheets.iter().enumerate() {
                match read_part(&mut archive, sheet) {
                    Ok(xml) => {
                        out.push_str(&format!("## Sheet {}\n", index + 1));
                        out.push_str(&xlsx_sheet(&xml, &shared, MAX_ROWS));
                    }
                    Err(error) => {
                        out.push_str(&format!("## Sheet {}\n({error})\n", index + 1));
                    }
                }
                if out.len() > MAX_TEXT {
                    break;
                }
            }
        }
        "pptx" => {
            let mut slides: Vec<String> = archive
                .file_names()
                .filter(|name| name.starts_with("ppt/slides/slide") && name.ends_with(".xml"))
                .map(str::to_string)
                .collect();
            slides.sort_by_key(|name| sheet_number(name, "ppt/slides/slide"));
            for (index, slide) in slides.iter().enumerate() {
                match read_part(&mut archive, slide) {
                    Ok(xml) => {
                        out.push_str(&format!("## Slide {}\n", index + 1));
                        for paragraph in xml.split("</a:p>") {
                            let line: String = tag_texts(paragraph, "a:t")
                                .into_iter()
                                .map(decode_entities)
                                .collect();
                            if !line.trim().is_empty() {
                                out.push_str(line.trim_end());
                                out.push('\n');
                            }
                        }
                    }
                    Err(error) => {
                        out.push_str(&format!("## Slide {}\n({error})\n", index + 1));
                    }
                }
                if out.len() > MAX_TEXT {
                    break;
                }
            }
        }
        "odt" | "ods" | "odp" => {
            let xml = read_part(&mut archive, "content.xml")?;
            out = odf_text(&xml);
        }
        _ => {
            return Err(ViewerError::Format("not an Office document".to_string()));
        }
    }
    if out.trim().is_empty() {
        out.push_str("(no readable text)\n");
    }
    if out.len() > MAX_TEXT {
        let mut cut = MAX_TEXT;
        while cut > 0 && !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
        out.push_str("\n… (cut at 400 KB)\n");
    }
    Ok(out)
}

fn read_part(archive: &mut ZipArchive<Cursor<Vec<u8>>>, name: &str) -> Result<String, ViewerError> {
    let mut file = archive.by_name(name).map_err(|error| match error {
        zip::result::ZipError::FileNotFound => ViewerError::Missing(name.to_string()),
        other => ViewerError::Format(other.to_string()),
    })?;
    if file.size() > MAX_PART {
        return Err(ViewerError::TooLarge {
            part: name.to_string(),
            limit: MAX_PART,
        });
    }
    let mut bytes = Vec::new();
    file.by_ref().take(MAX_PART + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PART {
        return Err(ViewerError::TooLarge {
            part: name.to_string(),
            limit: MAX_PART,
        });
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn sheet_number(name: &str, prefix: &str) -> usize {
    name.trim_start_matches(prefix)
        .trim_end_matches(".xml")
        .parse()
        .unwrap_or(0)
}

fn tag_texts<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(index) = rest.find(&open) {
        let after = &rest[index + open.len()..];
        if !after.starts_with('>') && !after.starts_with(' ') {
            rest = after;
            continue;
        }
        let Some(gt) = after.find('>') else { break };
        if after[..gt].ends_with('/') {
            rest = &after[gt + 1..];
            continue;
        }
        let body = &after[gt + 1..];
        let Some(end) = body.find(&close) else { break };
        out.push(&body[..end]);
        rest = &body[end + close.len()..];
    }
    out
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let tail = &rest[index..];
        let Some(end) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "amp" => Some('&'),
            "nbsp" => Some(' '),
            _ if entity.starts_with("#x") => u32::from_str_radix(&entity[2..], 16)
                .ok()
                .and_then(char::from_u32),
            _ if entity.starts_with('#') => entity[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(ch) => out.push(ch),
            None => {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

fn docx_text(xml: &str) -> String {
    let mut out = String::new();
    for paragraph in xml.split("</w:p>") {
        let mut line = String::new();
        // Walk the paragraph so tabs and line breaks survive.
        let mut rest = paragraph;
        while let Some(index) = rest.find('<') {
            let text = &rest[..index];
            if !text.is_empty() {
                line.push_str(&decode_entities(text));
            }
            let tail = &rest[index..];
            let Some(end) = tail.find('>') else { break };
            let tag = &tail[1..end];
            let name = tag
                .trim_start_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches('/');
            match name {
                "w:tab" => line.push('\t'),
                "w:br" | "w:cr" => line.push('\n'),
                _ => {}
            }
            rest = &tail[end + 1..];
        }
        if !rest.is_empty() {
            line.push_str(&decode_entities(rest));
        }
        if !line.trim().is_empty() {
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    out
}

fn shared_strings(xml: &str) -> Vec<String> {
    xml.split("</si>")
        .filter(|item| item.contains("<si"))
        .map(|item| {
            tag_texts(item, "t")
                .into_iter()
                .map(decode_entities)
                .collect()
        })
        .collect()
}

fn column_index(reference: &str) -> usize {
    reference
        .chars()
        .take_while(|ch| ch.is_ascii_alphabetic())
        .fold(0, |value, ch| {
            value * 26 + (ch.to_ascii_uppercase() as usize - 'A' as usize + 1)
        })
}

fn attribute<'a>(head: &'a str, key: &str) -> Option<&'a str> {
    head.split(&format!("{key}=\""))
        .nth(1)
        .and_then(|value| value.split('"').next())
}

fn xlsx_sheet(xml: &str, shared: &[String], max_rows: usize) -> String {
    let mut out = String::new();
    for (row_number, row) in xml.split("</row>").enumerate() {
        if row_number >= max_rows {
            out.push_str("…\n");
            break;
        }
        let mut cells: Vec<(usize, String)> = Vec::new();
        for cell in row.split("<c").skip(1) {
            let cell = cell.strip_prefix(' ').unwrap_or(cell);
            let head = cell.split('>').next().unwrap_or("");
            let column = attribute(head, "r")
                .map(column_index)
                .unwrap_or(cells.len() + 1);
            let kind = attribute(head, "t").unwrap_or("");
            let raw = tag_texts(cell, "v").first().copied().unwrap_or_default();
            let text = match kind {
                "s" => raw
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|index| shared.get(index).cloned())
                    .unwrap_or_default(),
                "inlineStr" => tag_texts(cell, "t")
                    .into_iter()
                    .map(decode_entities)
                    .collect(),
                _ => decode_entities(raw),
            };
            cells.push((column, text));
        }
        if cells.iter().all(|(_, text)| text.trim().is_empty()) {
            continue;
        }
        let width = cells.iter().map(|(column, _)| *column).max().unwrap_or(0);
        let mut line = vec![String::new(); width];
        for (column, text) in cells {
            if column >= 1 && column <= width {
                line[column - 1] = text
                    .chars()
                    .map(|ch| if ch == '\t' || ch == '\n' { ' ' } else { ch })
                    .collect();
            }
        }
        out.push_str(&line.join("\t"));
        out.push('\n');
    }
    out
}

fn odf_text(xml: &str) -> String {
    let mut out = String::new();
    let mut line = String::new();
    let mut rest = xml;
    while let Some(index) = rest.find('<') {
        let text = &rest[..index];
        if !text.is_empty() {
            line.push_str(&decode_entities(text));
        }
        let tail = &rest[index..];
        let Some(end) = tail.find('>') else { break };
        let tag = &tail[1..end];
        let name = tag
            .trim_start_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('/');
        match name {
            "text:p" | "text:h" if tag.starts_with('/') => {
                if !line.trim().is_empty() {
                    out.push_str(line.trim_end());
                    out.push('\n');
                }
                line.clear();
            }
            "text:tab" | "table:table-cell" => line.push('\t'),
            "text:line-break" | "table:table-row" => {
                if !line.trim().is_empty() {
                    out.push_str(line.trim_end());
                    out.push('\n');
                }
                line.clear();
            }
            "text:s" => line.push(' '),
            _ => {}
        }
        rest = &tail[end + 1..];
    }
    if !line.trim().is_empty() {
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}
