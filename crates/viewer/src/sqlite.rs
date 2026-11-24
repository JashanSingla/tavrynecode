//! SQLite header and schema inspection.
//!
//! The viewer never writes to the database and never loads the whole file into
//! memory: it only reads the 100-byte header and walks the `sqlite_schema`
//! b-tree on page 1, with hard budgets for pages and entries.

use crate::View;

const MAX_PAGES: usize = 1_000;
const MAX_ENTRIES: usize = 2_000;
const MAX_TEXT: usize = 400_000;

/// Build a database summary plus the schema SQL.
pub fn sqlite_view(bytes: &[u8], size_label: &str) -> View {
    if bytes.len() < 100 {
        return View {
            text: "This SQLite file is shorter than its 100-byte header.\n".to_string(),
            lang: "sql",
            label: "SQLite",
            banner: format!("SQLite database · {size_label} · header truncated"),
        };
    }
    let page_size = match u16::from_be_bytes([bytes[16], bytes[17]]) {
        1 => 65_536,
        value => value as usize,
    };
    let page_size = if page_size < 512 || !page_size.is_power_of_two() {
        4_096
    } else {
        page_size
    };
    let header_pages = u32::from_be_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]) as usize;
    let page_count = if header_pages > 0 {
        header_pages
    } else {
        bytes.len().div_ceil(page_size)
    };
    let encoding = u32::from_be_bytes([bytes[56], bytes[57], bytes[58], bytes[59]]);
    let encoding_name = match encoding {
        1 => "UTF-8",
        2 => "UTF-16 little-endian",
        3 => "UTF-16 big-endian",
        _ => "unknown",
    };
    let schema_cookie = u32::from_be_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
    let user_version = u32::from_be_bytes([bytes[60], bytes[61], bytes[62], bytes[63]]);
    let journal = match bytes[18] {
        2 => "WAL",
        _ => "rollback",
    };

    let mut text = format!(
        "SQLite database · {size_label}\n\npage size: {page_size} bytes\npage count: {page_count}\nencoding: {encoding_name}\nschema cookie: {schema_cookie}\nuser version: {user_version}\njournal mode: {journal}\n\n"
    );

    let entries = schema_entries(bytes, page_size, encoding);
    let tables = entries.iter().filter(|entry| entry.kind == "table").count();
    if entries.is_empty() {
        text.push_str("-- No schema entries readable from page 1.\n");
    }
    for entry in &entries {
        text.push_str(&format!("-- {} {}\n", entry.kind, entry.name));
        if !entry.sql.trim().is_empty() {
            text.push_str(entry.sql.trim_end());
            if !entry.sql.trim_end().ends_with(';') {
                text.push(';');
            }
            text.push_str("\n\n");
        } else {
            text.push('\n');
        }
        if text.len() > MAX_TEXT {
            text.push_str("… (schema listing truncated)\n");
            break;
        }
    }

    View {
        text,
        lang: "sql",
        label: "SQLite",
        banner: format!(
            "SQLite database · {size_label} · {tables} tables · header and schema, read only"
        ),
    }
}

struct SchemaEntry {
    kind: String,
    name: String,
    sql: String,
}

fn schema_entries(bytes: &[u8], page_size: usize, encoding: u32) -> Vec<SchemaEntry> {
    let mut entries = Vec::new();
    let mut budget = MAX_PAGES;
    walk_page(bytes, page_size, 1, encoding, &mut entries, &mut budget, 0);
    entries
}

fn walk_page(
    bytes: &[u8],
    page_size: usize,
    page_number: usize,
    encoding: u32,
    entries: &mut Vec<SchemaEntry>,
    budget: &mut usize,
    depth: usize,
) {
    if *budget == 0 || depth > 32 || entries.len() >= MAX_ENTRIES || page_number == 0 {
        return;
    }
    *budget -= 1;
    let start = match (page_number - 1).checked_mul(page_size) {
        Some(start) => start,
        None => return,
    };
    let end = match start.checked_add(page_size) {
        Some(end) => end.min(bytes.len()),
        None => return,
    };
    let Some(page) = bytes.get(start..end) else {
        return;
    };
    let header = if page_number == 1 { 100 } else { 0 };
    let Some(kind) = page.get(header).copied() else {
        return;
    };
    let Some(count_bytes) = page.get(header + 3..header + 5) else {
        return;
    };
    let cells = u16::from_be_bytes([count_bytes[0], count_bytes[1]]) as usize;
    match kind {
        0x0d => {
            for index in 0..cells {
                let pointer_at = header + 8 + index * 2;
                let Some(offset) = read_u16(page, pointer_at) else {
                    return;
                };
                let offset = offset as usize;
                let Some(record) = table_leaf_record(page, offset, encoding) else {
                    continue;
                };
                push_entry(entries, &record);
                if entries.len() >= MAX_ENTRIES {
                    return;
                }
            }
        }
        0x05 => {
            for index in 0..cells {
                let pointer_at = header + 12 + index * 2;
                let Some(child) = read_u32(page, pointer_at) else {
                    return;
                };
                walk_page(
                    bytes,
                    page_size,
                    child as usize,
                    encoding,
                    entries,
                    budget,
                    depth + 1,
                );
                if *budget == 0 {
                    return;
                }
            }
            if let Some(child) = read_u32(page, header + 8) {
                walk_page(
                    bytes,
                    page_size,
                    child as usize,
                    encoding,
                    entries,
                    budget,
                    depth + 1,
                );
            }
        }
        _ => {}
    }
}

fn table_leaf_record(page: &[u8], offset: usize, encoding: u32) -> Option<Vec<Option<String>>> {
    let (payload_len, a) = varint(page, offset)?;
    let (_rowid, b) = varint(page, offset + a)?;
    let start = offset + a + b;
    let available = page.len().saturating_sub(start);
    let length = (payload_len as usize).min(available);
    let record = page.get(start..start + length)?;
    Some(parse_record(record, encoding))
}

fn push_entry(entries: &mut Vec<SchemaEntry>, values: &[Option<String>]) {
    let get = |index: usize| values.get(index).cloned().flatten().unwrap_or_default();
    let kind = get(0);
    let name = get(1);
    if !matches!(kind.as_str(), "table" | "index" | "view" | "trigger") || name.is_empty() {
        return;
    }
    entries.push(SchemaEntry {
        kind,
        name,
        sql: get(4),
    });
}

fn parse_record(record: &[u8], encoding: u32) -> Vec<Option<String>> {
    let Some((header_len, mut at)) = varint(record, 0) else {
        return Vec::new();
    };
    let header_end = (header_len as usize).min(record.len());
    let mut types = Vec::new();
    while at < header_end {
        let Some((serial, length)) = varint(record, at) else {
            break;
        };
        types.push(serial);
        at += length.max(1);
    }
    let mut position = header_len as usize;
    let mut values = Vec::with_capacity(types.len());
    for serial in types {
        let (value, length) = match serial {
            0 => (None, 0),
            1..=6 => {
                let length = [0usize, 1, 2, 3, 4, 6, 8][serial as usize];
                let mut number = 0i64;
                for index in 0..length {
                    let byte = record.get(position + index).copied().unwrap_or(0);
                    number = (number << 8) | byte as i64;
                }
                let shift = 64 - 8 * length as u32;
                (Some(((number << shift) >> shift).to_string()), length)
            }
            7 => (None, 8),
            8 => (Some("0".to_string()), 0),
            9 => (Some("1".to_string()), 0),
            10 | 11 => (None, 0),
            serial if serial >= 13 && serial % 2 == 1 => {
                let length = ((serial - 13) / 2) as usize;
                let end = (position + length).min(record.len());
                let bytes = record.get(position..end).unwrap_or(&[]);
                let text = match encoding {
                    2 => decode_utf16(bytes, true),
                    3 => decode_utf16(bytes, false),
                    _ => String::from_utf8_lossy(bytes).into_owned(),
                };
                (Some(text), length)
            }
            serial if serial >= 12 => {
                let length = ((serial - 12) / 2) as usize;
                (None, length)
            }
            _ => (None, 0),
        };
        values.push(value);
        position += length;
    }
    values
}

fn decode_utf16(bytes: &[u8], little: bool) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| {
            if little {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

fn varint(bytes: &[u8], at: usize) -> Option<(u64, usize)> {
    let mut value = 0u64;
    for index in 0..9 {
        let byte = *bytes.get(at + index)?;
        if index == 8 {
            return Some(((value << 8) | byte as u64, 9));
        }
        value = (value << 7) | (byte & 0x7f) as u64;
        if byte & 0x80 == 0 {
            return Some((value, index + 1));
        }
    }
    Some((value, 9))
}

fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *bytes.get(at)?,
        *bytes.get(at + 1)?,
        *bytes.get(at + 2)?,
        *bytes.get(at + 3)?,
    ]))
}
