//! Archive listings for zip, tar, tar.gz and gzip files.

use std::io::{Cursor, Read};
use std::path::Path;

use flate2::read::GzDecoder;
use zip::ZipArchive;

use crate::{View, human_size, is_tar};

const MAX_ENTRIES: usize = 5_000;
const MAX_INFLATE: u64 = 256 * 1024 * 1024;

/// List the contents of a supported archive.
pub fn archive_listing(path: &Path, bytes: &[u8]) -> Option<View> {
    let size = human_size(bytes.len() as u64);
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return zip_listing(bytes, &size);
    }
    if bytes.starts_with(b"\x1f\x8b") {
        return gzip_listing(path, bytes, &size);
    }
    if is_tar(bytes) {
        return tar_listing(Cursor::new(bytes.to_vec()), &size, "TAR archive");
    }
    None
}

fn zip_listing(bytes: &[u8], size: &str) -> Option<View> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).ok()?;
    let total = archive.len();
    let mut text = String::from("      SIZE  SAVED  MODIFIED     NAME\n");
    let mut files = 0usize;
    for index in 0..total.min(MAX_ENTRIES) {
        let Ok(file) = archive.by_index(index) else {
            continue;
        };
        if file.is_dir() {
            continue;
        }
        let uncompressed = file.size();
        let compressed = file.compressed_size();
        let saved = if uncompressed > 0 {
            100u64
                .saturating_sub(compressed.saturating_mul(100) / uncompressed)
                .min(100)
        } else {
            0
        };
        let date = file
            .last_modified()
            .filter(|date| date.year() >= 1980)
            .map(|date| format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day()))
            .unwrap_or_else(|| "—".to_string());
        text.push_str(&format!(
            "{:>10}  {:>4}%  {:<11}  {}\n",
            human_size(uncompressed),
            saved,
            date,
            file.name()
        ));
        files += 1;
    }
    if total > MAX_ENTRIES {
        text.push_str(&format!("… {} more entries\n", total - MAX_ENTRIES));
    }
    Some(View {
        text,
        lang: "text",
        label: "Archive",
        banner: format!("ZIP archive · {size} · {files} files · listing, read only"),
    })
}

fn tar_listing<R: Read>(reader: R, size: &str, label: &str) -> Option<View> {
    let mut archive = tar::Archive::new(reader);
    let entries = archive.entries().ok()?;
    let mut text = String::from("      SIZE  MODIFIED     NAME\n");
    let mut files = 0usize;
    for entry in entries.flatten() {
        if files >= MAX_ENTRIES {
            text.push_str("… listing cut at 5000 entries\n");
            break;
        }
        let is_file = entry.header().entry_type().is_file();
        let is_link = entry.header().entry_type().is_symlink();
        if !is_file && !is_link {
            continue;
        }
        let path = entry
            .path()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "(unreadable name)".to_string());
        let bytes = entry.header().size().unwrap_or(0);
        let modified = entry.header().mtime().ok().map(format_timestamp);
        text.push_str(&format!(
            "{:>10}  {:<11}  {}\n",
            human_size(bytes),
            modified.as_deref().unwrap_or("—"),
            path
        ));
        files += 1;
    }
    Some(View {
        text,
        lang: "text",
        label: "Archive",
        banner: format!("{label} · {size} · {files} files · listing, read only"),
    })
}

fn gzip_listing(path: &Path, bytes: &[u8], size: &str) -> Option<View> {
    let mut decoder = GzDecoder::new(bytes);
    let mut head = [0u8; 512];
    let mut filled = 0usize;
    while filled < head.len() {
        match decoder.read(&mut head[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(_) => return None,
        }
    }
    let prefix = head[..filled].to_vec();
    let looks_tar = prefix.len() > 262 && &prefix[257..262] == b"ustar";
    if looks_tar {
        let reader = Cursor::new(prefix).chain(decoder);
        let listing = tar_listing(reader, size, "tar.gz archive")?;
        return Some(View {
            banner: listing.banner.replace("tar.gz archive", "Gzip archive"),
            ..listing
        });
    }

    // Single compressed file: count the uncompressed size without keeping it.
    let mut total = prefix.len() as u64;
    let mut buffer = [0u8; 64 * 1024];
    let mut capped = false;
    while total < MAX_INFLATE {
        match decoder.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => total += read as u64,
            Err(_) => break,
        }
    }
    if total >= MAX_INFLATE {
        capped = true;
    }
    let name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "payload".to_string());
    let mut text = String::from("      SIZE  MODIFIED     NAME\n");
    text.push_str(&format!(
        "{:>10}  {:<11}  {}\n",
        human_size(total),
        "—",
        name
    ));
    if capped {
        text.push_str("(size capped at 256 MB; stream continues)\n");
    }
    Some(View {
        text,
        lang: "text",
        label: "Archive",
        banner: format!("Gzip file · {size} · one compressed file, read only"),
    })
}

/// Format a Unix timestamp as `YYYY-MM-DD` without a date library.
fn format_timestamp(seconds: u64) -> String {
    // Days since the Unix epoch, civil-from-days (Howard Hinnant).
    let days = (seconds / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02}")
}
