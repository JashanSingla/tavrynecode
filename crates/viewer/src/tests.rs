use super::*;
use std::io::{Cursor, Write};
use std::path::Path;

fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default();
        for (name, data) in files {
            writer.start_file(*name, options).expect("start file");
            writer.write_all(data).expect("write entry");
        }
        writer.finish().expect("finish zip");
    }
    buffer.into_inner()
}

#[test]
fn hex_formatting_is_canonical() {
    let dump = hex_dump(b"KIWDB\x00\x01\x02abcdefghijklmnop");
    let first = dump.lines().next().unwrap();
    assert!(
        first.starts_with("00000000  4b 49 57 44 42 00 01 02  61"),
        "{first}"
    );
    assert!(first.ends_with("|KIWDB...abcdefgh|"), "{first}");
    assert_eq!(dump.lines().count(), 2);
    assert_eq!(human_size(2048), "2.0 KB");
    assert_eq!(human_size(0), "0 B");
}

#[test]
fn text_detection_and_utf16() {
    assert!(looks_text(b"hello\nworld"));
    assert!(looks_text(b""));
    assert!(!looks_text(b"ab\0cd"));
    assert!(view(Path::new("a.txt"), b"plain").is_none());
    let hex = view(Path::new("seg-1.klog"), b"\x00\x01KLOG").unwrap();
    assert_eq!(hex.label, "Hex");
    assert!(
        hex.banner.starts_with(".klog binary file"),
        "{}",
        hex.banner
    );

    let mut utf16 = vec![0xff, 0xfe];
    for unit in "hello".encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    assert_eq!(decode_utf16(&utf16).as_deref(), Some("hello"));
    let decoded = view(Path::new("notes.txt"), &utf16).unwrap();
    assert_eq!(decoded.text, "hello");
    assert!(decoded.banner.contains("UTF-16"));
}

#[test]
fn pdf_page_count_and_text() {
    let content = b"BT /F1 12 Tf 72 712 Td (Hello world) Tj T* [(Second) -250 (line)] TJ ET";
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(content).unwrap();
    let compressed = encoder.finish().unwrap();
    let mut pdf = b"%PDF-1.4\n1 0 obj << /Length 10 /Filter /FlateDecode >>\nstream\n".to_vec();
    pdf.extend_from_slice(&compressed);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");
    pdf.extend_from_slice(b"2 0 obj << /Type /Page >> endobj\n");
    pdf.extend_from_slice(b"3 0 obj << /Type /Page >> endobj\n");
    pdf.extend_from_slice(b"4 0 obj << /Type /Pages /Count 2 >> endobj\n");
    assert_eq!(pdf_page_count(&pdf), 2);
    assert_eq!(pdf_text(&pdf), "Hello world\nSecond line\n");
    let info = pdf_info(&pdf);
    assert_eq!(info.label, "PDF");
    assert!(info.text.contains("PDF version 1.4"), "{}", info.text);
    assert!(info.text.contains("Pages: 2"), "{}", info.text);
    assert!(info.text.contains("Hello world"), "{}", info.text);
}

#[test]
fn sqlite_header_is_understood() {
    let mut header = vec![0u8; 100];
    header[..16].copy_from_slice(b"SQLite format 3\0");
    header[16..18].copy_from_slice(&4096u16.to_be_bytes());
    header[18] = 1;
    header[19] = 1;
    header[28..32].copy_from_slice(&1u32.to_be_bytes());
    header[40..44].copy_from_slice(&7u32.to_be_bytes());
    header[56..60].copy_from_slice(&1u32.to_be_bytes());
    header[60..64].copy_from_slice(&3u32.to_be_bytes());
    let view = sqlite_view(&header, "1.0 KB");
    assert!(view.text.contains("page size: 4096 bytes"), "{}", view.text);
    assert!(view.text.contains("encoding: UTF-8"), "{}", view.text);
    assert!(view.text.contains("schema cookie: 7"), "{}", view.text);
    assert!(view.text.contains("user version: 3"), "{}", view.text);
    assert_eq!(view.lang, "sql");
    assert!(view.banner.contains("SQLite database"));
}

#[test]
fn image_dimensions_are_read_from_the_header() {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(&13u32.to_be_bytes());
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&800u32.to_be_bytes());
    png.extend_from_slice(&600u32.to_be_bytes());
    png.extend_from_slice(&[8, 6, 0, 0, 0]);
    let info = image_info(Path::new("shot.png"), &png).unwrap();
    assert!(info.text.contains("800 × 600"), "{}", info.text);
    assert!(info.banner.contains("PNG image"), "{}", info.banner);
    assert_eq!(detect(Path::new("shot.png"), &png), Detected::Image);
}

#[test]
fn zip_archives_are_listed() {
    let bytes = zip_bytes(&[
        ("src/main.rs", b"fn main() {}\n"),
        ("README.md", b"hello\n"),
    ]);
    let view = archive_listing(Path::new("project.zip"), &bytes).unwrap();
    assert!(view.banner.starts_with("ZIP archive"), "{}", view.banner);
    assert!(view.text.contains("src/main.rs"), "{}", view.text);
    assert!(view.text.contains("README.md"), "{}", view.text);
    assert_eq!(detect(Path::new("project.zip"), &bytes), Detected::Archive);
}

#[test]
fn docx_text_is_extracted() {
    let xml = br#"<w:document><w:body><w:p><w:r><w:t>Halo</w:t></w:r><w:r><w:t xml:space="preserve"> dunia &amp; kopi</w:t></w:r></w:p><w:p><w:r><w:tab/><w:t>Baris 2</w:t></w:r></w:p></w:body></w:document>"#;
    let bytes = zip_bytes(&[("word/document.xml", xml)]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("laporan.docx");
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(
        office_text(&path).unwrap(),
        "Halo dunia & kopi\n\tBaris 2\n"
    );
    assert_eq!(detect(&path, &bytes), Detected::Office);
    let doc = view(&path, &bytes).unwrap();
    assert_eq!(doc.label, "Word document");
    assert!(doc.text.contains("Halo dunia & kopi"));
}

#[test]
fn xlsx_text_is_extracted() {
    let shared = br#"<sst><si><t>Menu</t></si><si><t>Harga</t></si><si><t>Kopi</t></si></sst>"#;
    let sheet = br#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row r="2"><c r="A2" t="s"><v>2</v></c><c r="C2"><v>15000</v></c></row></sheetData></worksheet>"#;
    let bytes = zip_bytes(&[
        ("xl/sharedStrings.xml", shared),
        ("xl/worksheets/sheet1.xml", sheet),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("menu.xlsx");
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(
        office_text(&path).unwrap(),
        "## Sheet 1\nMenu\tHarga\nKopi\t\t15000\n"
    );
}

#[test]
fn executables_and_fonts_report_formats() {
    let mut elf = vec![0u8; 64];
    elf[..4].copy_from_slice(b"\x7fELF");
    elf[4] = 2;
    elf[5] = 1;
    elf[16..18].copy_from_slice(&3u16.to_le_bytes());
    elf[18..20].copy_from_slice(&62u16.to_le_bytes());
    let info = media_info(Path::new("app"), &elf).unwrap();
    assert!(info.text.contains("ELF executable"), "{}", info.text);
    assert!(info.text.contains("x86-64"), "{}", info.text);
    assert_eq!(detect(Path::new("app"), &elf), Detected::Media);
}

#[test]
fn ordinary_text_is_not_a_view() {
    assert_eq!(detect(Path::new("a.rs"), b"fn main() {}\n"), Detected::Text);
    assert_eq!(detect(Path::new("a.pdf"), b"%PDF-1.7\n"), Detected::Pdf);
    assert_eq!(detect(Path::new("a.bin"), b"\0\0\0\0"), Detected::Binary);
}
