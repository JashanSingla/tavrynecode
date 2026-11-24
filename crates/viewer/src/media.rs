//! Image, PDF and media inspection.

use std::io::{Cursor, Read};
use std::path::Path;

use crate::{View, hex_view, human_size};

const MAX_PDF_STREAM: u64 = 8 * 1024 * 1024;
const MAX_PDF_TEXT: usize = 400_000;

// Images -----------------------------------------------------------------

/// Metadata for an image file: format, dimensions and size.
pub fn image_info(path: &Path, bytes: &[u8]) -> Option<View> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let format = image_format(bytes, &extension)?;
    let dimensions = image_dimensions_with_crate(bytes).or_else(|| image_dimensions(bytes));
    let size = human_size(bytes.len() as u64);
    let mut text = format!("{format} image\n");
    if let Some((width, height)) = dimensions {
        text.push_str(&format!("{width} × {height} pixels\n"));
    }
    text.push_str(&format!("{size}\n"));
    let dims = dimensions
        .map(|(width, height)| format!(" · {width} × {height} px"))
        .unwrap_or_default();
    Some(View {
        text,
        lang: "text",
        label: "Image",
        banner: format!("{format} image · {size}{dims}, read only"),
    })
}

fn image_format(bytes: &[u8], extension: &str) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("PNG");
    }
    if bytes.starts_with(b"\xff\xd8\xff") {
        return Some("JPEG");
    }
    if bytes.starts_with(b"GIF8") {
        return Some("GIF");
    }
    if bytes.starts_with(b"RIFF")
        && bytes
            .get(8..12)
            .is_some_and(|kind| kind == b"WEBP".as_slice())
    {
        return Some("WebP");
    }
    if bytes.starts_with(b"BM") {
        return Some("BMP");
    }
    if bytes.starts_with(b"\0\0\x01\0") {
        return Some("ICO");
    }
    if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        return Some("TIFF");
    }
    match extension {
        "png" => Some("PNG"),
        "jpg" | "jpeg" => Some("JPEG"),
        "gif" => Some("GIF"),
        "webp" => Some("WebP"),
        "bmp" => Some("BMP"),
        "ico" => Some("ICO"),
        "tif" | "tiff" => Some("TIFF"),
        "avif" => Some("AVIF"),
        _ => None,
    }
}

fn image_dimensions_with_crate(bytes: &[u8]) -> Option<(u32, u32)> {
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    reader.into_dimensions().ok()
}

fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let width = be_u32(bytes, 16)?;
        let height = be_u32(bytes, 20)?;
        return Some((width, height));
    }
    if bytes.starts_with(b"GIF8") {
        return Some((le_u16(bytes, 6)? as u32, le_u16(bytes, 8)? as u32));
    }
    if bytes.starts_with(b"BM") {
        let width = le_u32(bytes, 18)? as i32;
        let height = le_u32(bytes, 22)? as i32;
        return Some((width.unsigned_abs(), height.unsigned_abs()));
    }
    if bytes.starts_with(b"\xff\xd8\xff") {
        return jpeg_dimensions(bytes);
    }
    if bytes.starts_with(b"RIFF")
        && bytes
            .get(8..12)
            .is_some_and(|kind| kind == b"WEBP".as_slice())
    {
        return webp_dimensions(bytes);
    }
    if bytes.starts_with(b"\0\0\x01\0") {
        let width = *bytes.get(6)? as u32;
        let height = *bytes.get(7)? as u32;
        return Some((
            if width == 0 { 256 } else { width },
            if height == 0 { 256 } else { height },
        ));
    }
    None
}

fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut index = 2;
    while index + 9 < bytes.len() {
        if bytes[index] != 0xff {
            index += 1;
            continue;
        }
        let marker = bytes[index + 1];
        if matches!(marker, 0xd8 | 0xd9) {
            index += 2;
            continue;
        }
        let length = be_u16(bytes, index + 2)? as usize;
        if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            let height = be_u16(bytes, index + 5)?;
            let width = be_u16(bytes, index + 7)?;
            return Some((width as u32, height as u32));
        }
        index += 2 + length.max(2);
    }
    None
}

fn webp_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let chunk = bytes.get(12..16)?;
    match chunk {
        b"VP8 " => {
            let width = le_u16(bytes, 26)? & 0x3fff;
            let height = le_u16(bytes, 28)? & 0x3fff;
            Some((width as u32, height as u32))
        }
        b"VP8L" => {
            let bits = le_u32(bytes, 21)?;
            let width = (bits & 0x3fff) + 1;
            let height = ((bits >> 14) & 0x3fff) + 1;
            Some((width, height))
        }
        b"VP8X" => {
            let width = 1
                + (bytes.get(24).copied()? as u32)
                + ((bytes.get(25).copied()? as u32) << 8)
                + ((bytes.get(26).copied()? as u32) << 16);
            let height = 1
                + (bytes.get(27).copied()? as u32)
                + ((bytes.get(28).copied()? as u32) << 8)
                + ((bytes.get(29).copied()? as u32) << 16);
            Some((width, height))
        }
        _ => None,
    }
}

// PDF --------------------------------------------------------------------

/// Number of pages declared by `/Type /Page` objects.
pub fn pdf_page_count(bytes: &[u8]) -> usize {
    let pages = count_bytes(bytes, b"/Type /Page") + count_bytes(bytes, b"/Type/Page");
    let trees = count_bytes(bytes, b"/Type /Pages") + count_bytes(bytes, b"/Type/Pages");
    pages.saturating_sub(trees)
}

/// Extract text from uncompressed or Flate-compressed content streams.
pub fn pdf_text(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut at = 0;
    let mut streams = 0;
    while let Some(index) = find_bytes(bytes, b"stream", at) {
        if streams >= 256 || out.len() > MAX_PDF_TEXT {
            break;
        }
        streams += 1;
        let mut start = index + 6;
        if bytes.get(start) == Some(&b'\r') {
            start += 1;
        }
        if bytes.get(start) == Some(&b'\n') {
            start += 1;
        }
        let Some(end) = find_bytes(bytes, b"endstream", start) else {
            break;
        };
        let dict_start = index.saturating_sub(400);
        let dict = &bytes[dict_start..index];
        let raw = &bytes[start..end];
        let data = if find_bytes(dict, b"FlateDecode", 0).is_some() {
            inflate(raw)
        } else if find_bytes(dict, b"/Filter", 0).is_none() {
            Some(raw.to_vec())
        } else {
            None
        };
        if let Some(data) = data {
            if find_bytes(&data, b"BT", 0).is_some() {
                content_text(&data, &mut out);
            }
        }
        at = end + 9;
    }
    out
}

fn inflate(raw: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = flate2::read::ZlibDecoder::new(raw);
    let mut out = Vec::new();
    decoder
        .by_ref()
        .take(MAX_PDF_STREAM)
        .read_to_end(&mut out)
        .ok()?;
    Some(out)
}

fn content_text(data: &[u8], out: &mut String) {
    let mut index = 0;
    let mut line = String::new();
    while index < data.len() {
        match data[index] {
            b'(' => {
                let (text, next) = pdf_literal(data, index + 1);
                line.push_str(&text);
                index = next;
            }
            b'<' if data.get(index + 1) != Some(&b'<') => {
                if let Some(end) = data[index + 1..].iter().position(|&byte| byte == b'>') {
                    let body = &data[index + 1..index + 1 + end];
                    line.push_str(&decode_hex(body));
                    index += end + 2;
                } else {
                    index += 1;
                }
            }
            b'-' if data
                .get(index + 1)
                .is_some_and(|byte| byte.is_ascii_digit()) =>
            {
                let mut end = index + 1;
                while end < data.len() && (data[end].is_ascii_digit() || data[end] == b'.') {
                    end += 1;
                }
                let wide = std::str::from_utf8(&data[index + 1..end])
                    .ok()
                    .and_then(|value| value.parse::<f32>().ok())
                    .is_some_and(|value| value > 180.0);
                if wide && !line.ends_with(' ') {
                    line.push(' ');
                }
                index = end;
            }
            b'T' if matches!(data.get(index + 1), Some(b'*' | b'd' | b'D')) => {
                flush_line(&mut line, out);
                index += 2;
            }
            b'E' if data.get(index + 1) == Some(&b'T') => {
                flush_line(&mut line, out);
                index += 2;
            }
            b'\'' | b'"' => {
                flush_line(&mut line, out);
                index += 1;
            }
            _ => index += 1,
        }
    }
    flush_line(&mut line, out);
}

fn flush_line(line: &mut String, out: &mut String) {
    let trimmed = line.trim_end();
    if !trimmed.is_empty() && out.len() < MAX_PDF_TEXT {
        out.push_str(trimmed);
        out.push('\n');
    }
    line.clear();
}

fn pdf_literal(data: &[u8], mut index: usize) -> (String, usize) {
    let mut bytes = Vec::new();
    let mut depth = 0usize;
    while index < data.len() {
        match data[index] {
            b'\\' if index + 1 < data.len() => {
                index += 1;
                match data[index] {
                    b'n' => bytes.push(b'\n'),
                    b'r' => {}
                    b't' => bytes.push(b'\t'),
                    b'0'..=b'7' => {
                        let mut value = 0u32;
                        let mut taken = 0;
                        while taken < 3
                            && index < data.len()
                            && (b'0'..=b'7').contains(&data[index])
                        {
                            value = value * 8 + (data[index] - b'0') as u32;
                            index += 1;
                            taken += 1;
                        }
                        bytes.push(value as u8);
                        continue;
                    }
                    other => bytes.push(other),
                }
            }
            b'(' => {
                depth += 1;
                bytes.push(b'(');
            }
            b')' if depth == 0 => {
                return (latin1(&bytes), index + 1);
            }
            b')' => {
                depth -= 1;
                bytes.push(b')');
            }
            other => bytes.push(other),
        }
        index += 1;
    }
    (latin1(&bytes), index)
}

fn latin1(bytes: &[u8]) -> String {
    bytes
        .iter()
        .filter(|&&byte| byte >= 0x20 || byte == b'\t')
        .map(|&byte| byte as char)
        .collect()
}

fn decode_hex(bytes: &[u8]) -> String {
    let digits: Vec<u8> = bytes
        .iter()
        .filter_map(|byte| (*byte as char).to_digit(16).map(|digit| digit as u8))
        .collect();
    let raw: Vec<u8> = digits
        .chunks_exact(2)
        .map(|pair| (pair[0] << 4) | pair[1])
        .collect();
    latin1(&raw)
}

/// PDF version, page count, title and extracted text.
pub fn pdf_info(bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    let pages = pdf_page_count(bytes);
    let version = pdf_version(bytes).unwrap_or_else(|| "?".to_string());
    let title = pdf_title(bytes);
    let text = pdf_text(bytes);
    let letters = text.chars().filter(|ch| ch.is_alphanumeric()).count();
    let visible = text.chars().filter(|ch| !ch.is_whitespace()).count();
    let readable = letters >= 20 && letters * 2 >= visible;

    let mut projection = format!("PDF version {version}\n");
    projection.push_str(&format!(
        "Pages: {}\n",
        if pages == 0 {
            "unknown".to_string()
        } else {
            pages.to_string()
        }
    ));
    if let Some(title) = title {
        projection.push_str(&format!("Title: {title}\n"));
    }
    projection.push('\n');
    if readable {
        projection.push_str(&text);
    } else {
        projection.push_str(
            "This PDF has no extractable text (scanned pages or custom font encodings).\n",
        );
    }
    let page_label = match pages {
        0 => String::new(),
        1 => "1 page · ".to_string(),
        count => format!("{count} pages · "),
    };
    let banner = if readable {
        format!("PDF · {page_label}{size} · showing its text, read only")
    } else {
        format!("PDF · {page_label}{size} · no readable text, showing the bytes")
    };
    if !readable {
        let mut hex = hex_view(
            bytes,
            &format!("PDF · {page_label}{size} · no readable text, showing the bytes"),
        );
        hex.label = "PDF";
        hex.text = format!("{projection}\n{}", hex.text);
        hex.banner = banner;
        return hex;
    }
    View {
        text: projection,
        lang: "text",
        label: "PDF",
        banner,
    }
}

fn pdf_version(bytes: &[u8]) -> Option<String> {
    let start = bytes.windows(5).position(|window| window == b"%PDF-")? + 5;
    let end = bytes[start..]
        .iter()
        .position(|byte| !byte.is_ascii_digit() && *byte != b'.')
        .map(|offset| start + offset)
        .unwrap_or(bytes.len());
    let version = std::str::from_utf8(&bytes[start..end]).ok()?.to_string();
    (!version.is_empty()).then_some(version)
}

fn pdf_title(bytes: &[u8]) -> Option<String> {
    let start = bytes.len().saturating_sub(16 * 1024);
    let tail = &bytes[start..];
    let index = find_bytes(tail, b"/Title", 0)?;
    let mut at = index + 6;
    while tail.get(at).is_some_and(|byte| byte.is_ascii_whitespace()) {
        at += 1;
    }
    match tail.get(at).copied() {
        Some(b'(') => {
            let (title, _) = pdf_literal(tail, at + 1);
            let title = title.trim();
            (!title.is_empty()).then(|| title.to_string())
        }
        Some(b'<') => {
            let end = tail[at + 1..].iter().position(|&byte| byte == b'>')?;
            let title = decode_hex(&tail[at + 1..at + 1 + end]);
            let title = title.trim();
            (!title.is_empty()).then(|| title.to_string())
        }
        _ => None,
    }
}

fn count_bytes(haystack: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() {
        return 0;
    }
    haystack
        .windows(needle.len())
        .filter(|window| *window == needle)
        .count()
}

fn find_bytes(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from >= haystack.len() || needle.is_empty() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|position| position + from)
}

// Media ------------------------------------------------------------------

/// Describe audio, video, font, executable and WebAssembly files.
pub fn media_info(path: &Path, bytes: &[u8]) -> Option<View> {
    if bytes.starts_with(b"ID3") || looks_like_mpeg_audio(bytes) {
        return Some(mp3_info(bytes));
    }
    if bytes.starts_with(b"OggS") {
        return Some(ogg_info(bytes));
    }
    if bytes.starts_with(b"fLaC") {
        return Some(flac_info(bytes));
    }
    if bytes.starts_with(b"RIFF") {
        return Some(riff_info(bytes));
    }
    if bytes.starts_with(b"wOFF") || bytes.starts_with(b"wOF2") {
        return Some(woff_info(bytes));
    }
    if bytes.starts_with(b"\0\x01\0\0") || bytes.starts_with(b"OTTO") || bytes.starts_with(b"true")
    {
        return Some(font_info(bytes));
    }
    if bytes.starts_with(b"\x7fELF") {
        return Some(elf_info(bytes));
    }
    if bytes.starts_with(b"MZ") {
        return Some(pe_info(bytes));
    }
    if let Some(view) = macho_info(bytes) {
        return Some(view);
    }
    if bytes.starts_with(b"\0asm") {
        return Some(wasm_info(bytes));
    }
    if bytes.starts_with(b"\xca\xfe\xba\xbe") {
        return Some(class_info(bytes));
    }
    if bytes.len() > 8 && &bytes[4..8] == b"ftyp" {
        return Some(mp4_info(bytes));
    }

    // Extension fallback for files whose header is unusual but recognizable.
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let format = match extension.as_str() {
        "mp3" => "MP3 audio",
        "ogg" | "oga" | "opus" => "Ogg media",
        "flac" => "FLAC audio",
        "wav" => "WAV audio",
        "avi" => "AVI video",
        "mp4" | "m4a" | "m4v" => "MP4 media",
        "woff" => "Web font",
        "woff2" => "Web font",
        "ttf" => "TrueType font",
        "otf" => "OpenType font",
        _ => return None,
    };
    Some(simple_media(format, bytes))
}

fn simple_media(format: &str, bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    View {
        text: format!("{format}\n{size}\n"),
        lang: "text",
        label: "Media",
        banner: format!("{format} · {size} · read only"),
    }
}

fn looks_like_mpeg_audio(bytes: &[u8]) -> bool {
    bytes.len() > 2 && bytes[0] == 0xff && (bytes[1] & 0xe0) == 0xe0
}

fn mp3_info(bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    let mut text = String::from("MP3 audio\n");
    let mut frames_at = 0usize;
    if bytes.starts_with(b"ID3") && bytes.len() >= 10 {
        let major = bytes[3];
        let minor = bytes[4];
        let tag_size = ((bytes[6] as usize & 0x7f) << 21)
            | ((bytes[7] as usize & 0x7f) << 14)
            | ((bytes[8] as usize & 0x7f) << 7)
            | (bytes[9] as usize & 0x7f);
        text.push_str(&format!("ID3v2.{major}.{minor} tag\n"));
        text.push_str(&format!("Tag size: {} bytes\n", tag_size + 10));
        frames_at = 10 + tag_size;
    }
    if let Some(header) = bytes.get(frames_at..frames_at.saturating_add(4)) {
        if header.len() == 4 && header[0] == 0xff && (header[1] & 0xe0) == 0xe0 {
            let version = match (header[1] >> 3) & 0x03 {
                0 => "MPEG 2.5",
                2 => "MPEG 2",
                3 => "MPEG 1",
                _ => "MPEG",
            };
            let layer = match (header[1] >> 1) & 0x03 {
                1 => "Layer III",
                2 => "Layer II",
                3 => "Layer I",
                _ => "Layer",
            };
            match (header[2] >> 6) & 0x03 {
                3 => text.push_str("Channels: mono\n"),
                0 => text.push_str("Channels: stereo\n"),
                mode => text.push_str(&format!("Channels: joint stereo ({mode})\n")),
            }
            text.push_str(&format!("Codec: {version} {layer}\n"));
        }
    }
    text.push_str(&format!("Size: {size}\n"));
    View {
        text,
        lang: "text",
        label: "Audio",
        banner: format!("MP3 audio · {size} · read only"),
    }
}

fn ogg_info(bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    let mut text = String::from("Ogg media\n");
    if let Some(index) = find_bytes(bytes, b"OpusHead", 0) {
        text.push_str("Codec: Opus\n");
        if let Some(channels) = bytes.get(index + 9) {
            text.push_str(&format!("Channels: {channels}\n"));
        }
        if let Some(rate) = le_u32(bytes, index + 12) {
            text.push_str(&format!("Sample rate: {rate} Hz\n"));
        }
    } else if let Some(index) = find_bytes(bytes, b"vorbis", 0) {
        text.push_str("Codec: Vorbis\n");
        if let Some(channels) = bytes.get(index + 10) {
            text.push_str(&format!("Channels: {channels}\n"));
        }
        if let Some(rate) = le_u32(bytes, index + 11) {
            text.push_str(&format!("Sample rate: {rate} Hz\n"));
        }
    } else {
        text.push_str("Codec: unknown\n");
    }
    text.push_str(&format!("Size: {size}\n"));
    View {
        text,
        lang: "text",
        label: "Audio",
        banner: format!("Ogg media · {size} · read only"),
    }
}

fn flac_info(bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    let mut text = String::from("FLAC audio\n");
    if bytes.len() >= 26 && (bytes[4] & 0x7f) == 0 {
        let sample_rate =
            ((bytes[18] as u32) << 12) | ((bytes[19] as u32) << 4) | ((bytes[20] as u32) >> 4);
        let channels = ((bytes[20] >> 1) & 0x07) + 1;
        let bits = (((bytes[20] as u32 & 0x01) << 4) | ((bytes[21] as u32) >> 4)) + 1;
        let total = (((bytes[21] & 0x0f) as u64) << 32)
            | ((bytes[22] as u64) << 24)
            | ((bytes[23] as u64) << 16)
            | ((bytes[24] as u64) << 8)
            | bytes[25] as u64;
        text.push_str(&format!("Sample rate: {sample_rate} Hz\n"));
        text.push_str(&format!("Channels: {channels}\n"));
        text.push_str(&format!("Bits per sample: {bits}\n"));
        if sample_rate > 0 && total > 0 {
            text.push_str(&format!(
                "Duration: {}\n",
                format_duration(total / sample_rate as u64)
            ));
        }
    }
    text.push_str(&format!("Size: {size}\n"));
    View {
        text,
        lang: "text",
        label: "Audio",
        banner: format!("FLAC audio · {size} · read only"),
    }
}

fn riff_info(bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    let kind = String::from_utf8_lossy(bytes.get(8..12).unwrap_or(&[])).into_owned();
    let mut text = format!("RIFF {kind} media\n");
    if kind == "WAVE" {
        let fmt = find_bytes(bytes, b"fmt ", 12);
        let data = find_bytes(bytes, b"data", 12);
        if let Some(index) = fmt {
            let format = le_u16(bytes, index + 8).unwrap_or(0);
            let channels = le_u16(bytes, index + 10).unwrap_or(0);
            let rate = le_u32(bytes, index + 12).unwrap_or(0);
            let byte_rate = le_u32(bytes, index + 16).unwrap_or(0);
            let bits = le_u16(bytes, index + 22).unwrap_or(0);
            text.push_str(&format!("Format: {}\n", pcm_format(format)));
            text.push_str(&format!("Channels: {channels}\n"));
            text.push_str(&format!("Sample rate: {rate} Hz\n"));
            text.push_str(&format!("Bits per sample: {bits}\n"));
            if let Some(index) = data {
                let data_size = le_u32(bytes, index + 4).unwrap_or(0);
                if byte_rate > 0 {
                    text.push_str(&format!(
                        "Duration: {}\n",
                        format_duration(data_size as u64 / byte_rate as u64)
                    ));
                }
            }
        }
    }
    text.push_str(&format!("Size: {size}\n"));
    View {
        text,
        lang: "text",
        label: "Media",
        banner: format!("RIFF {kind} media · {size} · read only"),
    }
}

fn pcm_format(format: u16) -> &'static str {
    match format {
        1 => "PCM",
        3 => "IEEE float",
        6 => "A-law",
        7 => "µ-law",
        0x55 => "MP3",
        0xff => "AAC",
        _ => "unknown",
    }
}

fn format_duration(seconds: u64) -> String {
    let minutes = seconds / 60;
    let seconds = seconds % 60;
    format!("{minutes}:{seconds:02}")
}

fn woff_info(bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    let flavor = bytes
        .get(4..8)
        .map(|tag| String::from_utf8_lossy(tag).into_owned())
        .unwrap_or_default();
    let tables = be_u16(bytes, 12).unwrap_or(0);
    let format = if bytes.starts_with(b"wOF2") {
        "WOFF2"
    } else {
        "WOFF"
    };
    View {
        text: format!("{format} web font\nFlavor: {flavor}\nTables: {tables}\nSize: {size}\n"),
        lang: "text",
        label: "Font",
        banner: format!("{format} web font · {size} · read only"),
    }
}

fn font_info(bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    let format = if bytes.starts_with(b"OTTO") {
        "OpenType"
    } else {
        "TrueType"
    };
    let tables = be_u16(bytes, 4).unwrap_or(0);
    let mut text = format!("{format} font\nTables: {tables}\n");
    if let Some(family) = font_family(bytes) {
        text.push_str(&format!("Family: {family}\n"));
    }
    text.push_str(&format!("Size: {size}\n"));
    View {
        text,
        lang: "text",
        label: "Font",
        banner: format!("{format} font · {size} · read only"),
    }
}

fn font_family(bytes: &[u8]) -> Option<String> {
    let tables = be_u16(bytes, 4)? as usize;
    let mut name_table = None;
    for index in 0..tables.min(64) {
        let record = 12 + index * 16;
        let tag = bytes.get(record..record + 4)?;
        if tag == b"name".as_slice() {
            name_table = Some((
                be_u32(bytes, record + 8)? as usize,
                be_u32(bytes, record + 12)? as usize,
            ));
            break;
        }
    }
    let (offset, length) = name_table?;
    let table = bytes.get(offset..offset + length)?;
    let count = be_u16(table, 2)? as usize;
    let string_offset = be_u16(table, 4)? as usize;
    let mut fallback: Option<String> = None;
    for index in 0..count.min(128) {
        let record = 6 + index * 12;
        let platform = be_u16(table, record)?;
        let name_id = be_u16(table, record + 6)?;
        if !matches!(name_id, 1 | 4) {
            continue;
        }
        let length = be_u16(table, record + 8)? as usize;
        let start = be_u16(table, record + 10)? as usize;
        let data = table.get(string_offset + start..string_offset + start + length)?;
        let text = if platform == 3 {
            let units: Vec<u16> = data
                .chunks_exact(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        } else {
            data.iter().map(|&byte| byte as char).collect()
        };
        let text = text.trim().to_string();
        if text.is_empty() {
            continue;
        }
        if name_id == 1 {
            return Some(text);
        }
        fallback.get_or_insert(text);
    }
    fallback
}

fn elf_info(bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    let class = match bytes.get(4) {
        Some(1) => "32-bit",
        Some(2) => "64-bit",
        _ => "unknown class",
    };
    let endian = match bytes.get(5) {
        Some(1) => "little-endian",
        Some(2) => "big-endian",
        _ => "unknown endianness",
    };
    let mut text = format!("ELF executable\nClass: {class} {endian}\n");
    if endian.starts_with("little") {
        if let Some(kind) = le_u16(bytes, 16) {
            text.push_str(&format!("Type: {}\n", elf_type(kind)));
        }
        if let Some(machine) = le_u16(bytes, 18) {
            text.push_str(&format!("Machine: {}\n", elf_machine(machine)));
        }
    } else if endian.starts_with("big") {
        if let Some(kind) = be_u16(bytes, 16) {
            text.push_str(&format!("Type: {}\n", elf_type(kind)));
        }
        if let Some(machine) = be_u16(bytes, 18) {
            text.push_str(&format!("Machine: {}\n", elf_machine(machine)));
        }
    }
    text.push_str(&format!("Size: {size}\n"));
    View {
        text,
        lang: "text",
        label: "Program",
        banner: format!("ELF executable · {size} · read only"),
    }
}

fn elf_type(value: u16) -> &'static str {
    match value {
        1 => "relocatable",
        2 => "executable",
        3 => "shared object",
        4 => "core dump",
        _ => "unknown",
    }
}

fn elf_machine(value: u16) -> &'static str {
    match value {
        3 => "x86",
        8 => "MIPS",
        20 => "PowerPC",
        40 => "ARM",
        62 => "x86-64",
        183 => "AArch64",
        243 => "RISC-V",
        _ => "unknown",
    }
}

fn pe_info(bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    let mut text = String::from("Windows executable\n");
    if let Some(offset) = le_u32(bytes, 0x3c).map(|value| value as usize) {
        if bytes.get(offset..offset + 4) == Some(&b"PE\0\0"[..]) {
            if let Some(machine) = le_u16(bytes, offset + 4) {
                text.push_str(&format!("Machine: {}\n", pe_machine(machine)));
            }
            if let Some(magic) = le_u16(bytes, offset + 24) {
                text.push_str(&format!(
                    "Format: {}\n",
                    match magic {
                        0x10b => "PE32",
                        0x20b => "PE32+",
                        0x107 => "ROM image",
                        _ => "unknown",
                    }
                ));
            }
        }
    }
    text.push_str(&format!("Size: {size}\n"));
    View {
        text,
        lang: "text",
        label: "Program",
        banner: format!("Windows executable · {size} · read only"),
    }
}

fn pe_machine(value: u16) -> &'static str {
    match value {
        0x14c => "x86",
        0x8664 => "x86-64",
        0xaa64 => "ARM64",
        0x1c4 => "ARM",
        _ => "unknown",
    }
}

fn macho_info(bytes: &[u8]) -> Option<View> {
    let magic = be_u32(bytes, 0)?;
    let (bits, little) = match magic {
        0xfeedface => (32, false),
        0xcefaedfe => (32, true),
        0xfeedfacf => (64, false),
        0xcffaedfe => (64, true),
        _ => return None,
    };
    let size = human_size(bytes.len() as u64);
    let cpu = if little {
        le_u32(bytes, 4)
    } else {
        be_u32(bytes, 4)
    };
    let cpu = cpu.map(macho_cpu).unwrap_or("unknown");
    Some(View {
        text: format!("Mach-O executable\nBits: {bits}-bit\nCPU: {cpu}\nSize: {size}\n"),
        lang: "text",
        label: "Program",
        banner: format!("Mach-O executable · {size} · read only"),
    })
}

fn macho_cpu(value: u32) -> &'static str {
    match value {
        7 => "x86",
        0x0100_0007 => "x86-64",
        12 => "ARM",
        0x0100_000c => "ARM64",
        18 => "PowerPC",
        _ => "unknown",
    }
}

fn wasm_info(bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    let version = le_u32(bytes, 4).unwrap_or(0);
    View {
        text: format!("WebAssembly module\nVersion: {version}\nSize: {size}\n"),
        lang: "text",
        label: "Program",
        banner: format!("WebAssembly module · {size} · read only"),
    }
}

fn class_info(bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    let major = be_u16(bytes, 6).unwrap_or(0);
    let minor = be_u16(bytes, 4).unwrap_or(0);
    View {
        text: format!("Java class\nClass version: {major}.{minor}\nSize: {size}\n"),
        lang: "text",
        label: "Program",
        banner: format!("Java class · {size} · read only"),
    }
}

fn mp4_info(bytes: &[u8]) -> View {
    let size = human_size(bytes.len() as u64);
    let brand = bytes
        .get(8..12)
        .map(|tag| String::from_utf8_lossy(tag).into_owned())
        .unwrap_or_default();
    View {
        text: format!("MP4 media\nBrand: {brand}\nSize: {size}\n"),
        lang: "text",
        label: "Media",
        banner: format!("MP4 media · {size} · read only"),
    }
}

// Byte helpers -----------------------------------------------------------

fn be_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
}

fn be_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *bytes.get(at)?,
        *bytes.get(at + 1)?,
        *bytes.get(at + 2)?,
        *bytes.get(at + 3)?,
    ]))
}

fn le_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *bytes.get(at)?,
        *bytes.get(at + 1)?,
        *bytes.get(at + 2)?,
        *bytes.get(at + 3)?,
    ]))
}
