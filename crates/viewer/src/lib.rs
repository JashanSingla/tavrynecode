//! Read-only file viewers.
//!
//! Binary, archive, image, Office and database files open in a read-only view
//! instead of the text editor. The viewer returns a text projection (hex dump,
//! archive listing, extracted Office text) that the egui shell renders with the
//! normal syntax highlighter.
//!
//! ```no_run
//! use std::path::Path;
//! if let Some(view) = tavryne_viewer::view(Path::new("data.bin"), &[0, 1, 2]) {
//!     println!("{}", view.banner);
//!     print!("{}", view.text);
//! }
//! ```

#![forbid(unsafe_code)]

mod archive;
mod media;
mod office;
mod sqlite;

pub mod error;

pub use archive::archive_listing;
pub use error::ViewerError;
pub use media::{image_info, media_info, pdf_info, pdf_page_count, pdf_text};
pub use office::office_text;
pub use sqlite::sqlite_view;

use std::path::Path;

/// Bytes of a binary file shown in the hex view.
const HEX_BYTES: usize = 64 * 1024;

/// A text projection of a non-editable file.
#[derive(Clone, Debug)]
pub struct View {
    pub text: String,
    pub lang: &'static str,
    pub label: &'static str,
    pub banner: String,
}

/// What [`detect`] thinks a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detected {
    Text,
    Image,
    Archive,
    Office,
    Sqlite,
    Pdf,
    Media,
    Binary,
}

/// Human-readable file size.
pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let size = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if size < MB {
        format!("{:.1} KB", size / KB)
    } else if size < GB {
        format!("{:.1} MB", size / MB)
    } else {
        format!("{:.1} GB", size / GB)
    }
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn image_extension(extension: &str) -> bool {
    matches!(
        extension,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tif" | "tiff" | "avif"
    )
}

fn office_extension(extension: &str) -> bool {
    matches!(extension, "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp")
}

fn archive_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"PK\x05\x06")
        || bytes.starts_with(b"\x1f\x8b")
        || bytes.starts_with(b"7z\xbc\xaf\x27\x1c")
        || bytes.starts_with(b"Rar!")
        || is_tar(bytes)
        || bytes.starts_with(b"BZh")
        || bytes.starts_with(b"\xfd7zXZ\0")
}

fn is_tar(bytes: &[u8]) -> bool {
    bytes.len() > 262 && &bytes[257..262] == b"ustar"
}

fn is_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF")
}

fn is_sqlite(bytes: &[u8]) -> bool {
    bytes.starts_with(b"SQLite format 3\0")
}

/// True when the bytes look like ordinary text rather than a binary format.
pub fn looks_text(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(8192)];
    if head.contains(&0) {
        return head.starts_with(&[0xff, 0xfe]) || head.starts_with(&[0xfe, 0xff]);
    }
    true
}

/// Decode UTF-16 text with a byte-order mark.
pub fn decode_utf16(bytes: &[u8]) -> Option<String> {
    let little = bytes.starts_with(&[0xff, 0xfe]);
    let big = bytes.starts_with(&[0xfe, 0xff]);
    if !little && !big {
        return None;
    }
    let units: Vec<u16> = bytes[2..]
        .chunks_exact(2)
        .map(|pair| {
            if little {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    Some(String::from_utf16_lossy(&units))
}

/// Classify a file from its path and leading bytes.
pub fn detect(path: &Path, bytes: &[u8]) -> Detected {
    let extension = extension(path);
    if office_extension(&extension) {
        return Detected::Office;
    }
    if is_pdf(bytes) {
        return Detected::Pdf;
    }
    if is_sqlite(bytes) {
        return Detected::Sqlite;
    }
    if image_extension(&extension)
        || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"GIF8")
        || bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"BM")
        || (bytes.starts_with(b"RIFF")
            && bytes
                .get(8..12)
                .is_some_and(|kind| kind == b"WEBP".as_slice()))
    {
        return Detected::Image;
    }
    if archive_magic(bytes) || matches!(extension.as_str(), "zip" | "tar" | "gz" | "tgz") {
        return Detected::Archive;
    }
    if decode_utf16(bytes).is_some() {
        return Detected::Text;
    }
    if looks_text(bytes) {
        return Detected::Text;
    }
    if media::media_info(path, bytes).is_some() {
        return Detected::Media;
    }
    Detected::Binary
}

/// Build a read-only view for `path`, or `None` when the text editor should
/// open it normally.
pub fn view(path: &Path, bytes: &[u8]) -> Option<View> {
    let extension = extension(path);
    let size = human_size(bytes.len() as u64);

    if office_extension(&extension) {
        let (label, description) = match extension.as_str() {
            "docx" | "odt" => ("Word document", "the document text"),
            "xlsx" | "ods" => ("Spreadsheet", "every sheet as tab-separated rows"),
            _ => ("Slides", "the text on each slide"),
        };
        return Some(match office_text(path) {
            Ok(text) => View {
                lang: if extension == "xlsx" || extension == "ods" {
                    "tsv"
                } else {
                    "markdown"
                },
                text,
                label,
                banner: format!("{label} · {size} · showing {description}, read only"),
            },
            Err(error) => hex_view(
                bytes,
                &format!("{label} · {size} · could not read it ({error}), showing the bytes"),
            ),
        });
    }

    if let Some(text) = decode_utf16(bytes) {
        return Some(View {
            text,
            lang: "text",
            label: "Text",
            banner: format!("UTF-16 text · {size} · read only"),
        });
    }

    if is_pdf(bytes) {
        return Some(pdf_info(bytes));
    }
    if is_sqlite(bytes) {
        return Some(sqlite_view(bytes, &size));
    }
    if let Some(image) = image_info(path, bytes) {
        return Some(image);
    }
    if let Some(archive) = archive_listing(path, bytes) {
        return Some(archive);
    }
    if looks_text(bytes) {
        return None;
    }
    if let Some(media) = media_info(path, bytes) {
        return Some(media);
    }

    let what = kind_name(&extension, bytes);
    let more = if bytes.len() > HEX_BYTES {
        format!(", first {} shown", human_size(HEX_BYTES as u64))
    } else {
        String::new()
    };
    Some(hex_view(
        bytes,
        &format!("{what} · {size}{more} · hex view, read only"),
    ))
}

/// A friendly name for an unrecognized binary format.
pub fn kind_name(extension: &str, bytes: &[u8]) -> String {
    let magic: &[(&[u8], &str)] = &[
        (b"MZ", "Windows program"),
        (b"\x7fELF", "Linux program"),
        (b"\xca\xfe\xba\xbe", "Java class"),
        (b"\0asm", "WebAssembly module"),
        (b"\x1f\x8b", "Gzip archive"),
        (b"7z\xbc\xaf\x27\x1c", "7-Zip archive"),
        (b"Rar!", "RAR archive"),
        (b"ID3", "MP3 audio"),
        (b"OggS", "Ogg media"),
        (b"fLaC", "FLAC audio"),
        (b"RIFF", "RIFF media (WAV/AVI)"),
        (b"wOFF", "Web font"),
        (b"wOF2", "Web font"),
        (b"\0\x01\0\0", "TrueType font"),
        (b"OTTO", "OpenType font"),
    ];
    if let Some((_, name)) = magic.iter().find(|(magic, _)| bytes.starts_with(magic)) {
        return (*name).to_string();
    }
    if bytes.len() > 8 && &bytes[4..8] == b"ftyp" {
        return "MP4 media".to_string();
    }
    match extension {
        "pyc" => "Python bytecode".to_string(),
        "dll" | "exe" | "so" | "dylib" => "Program library".to_string(),
        "db" | "sqlite" | "sqlite3" => "Database".to_string(),
        "" => "Binary file".to_string(),
        other => format!(".{other} binary file"),
    }
}

/// Canonical hex dump: offset, sixteen bytes, ASCII gutter.
pub fn hex_dump(bytes: &[u8]) -> String {
    let shown = &bytes[..bytes.len().min(HEX_BYTES)];
    let mut out = String::with_capacity(shown.len() / 16 * 78 + 16);
    for (row, chunk) in shown.chunks(16).enumerate() {
        out.push_str(&format!("{:08x}  ", row * 16));
        for column in 0..16 {
            match chunk.get(column) {
                Some(byte) => out.push_str(&format!("{byte:02x} ")),
                None => out.push_str("   "),
            }
            if column == 7 {
                out.push(' ');
            }
        }
        out.push_str(" |");
        out.extend(chunk.iter().map(|&byte| {
            if (0x20..0x7f).contains(&byte) {
                byte as char
            } else {
                '.'
            }
        }));
        out.push_str("|\n");
    }
    out
}

/// Hex view with a custom banner.
pub fn hex_view(bytes: &[u8], banner: &str) -> View {
    View {
        text: hex_dump(bytes),
        lang: "text",
        label: "Hex",
        banner: banner.to_string(),
    }
}

#[cfg(test)]
mod tests;
