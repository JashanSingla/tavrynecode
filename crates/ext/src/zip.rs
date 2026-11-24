//! ZIP reading and writing for VSIX packages.
//!
//! The `zip` crate does the format work; this module adds the two things a
//! marketplace client needs beyond that: an entry listing that is cheap to keep
//! in memory, and extraction that can never write outside its destination.
//!
//! Limits are always enforced on the number of bytes actually produced, not
//! only on the sizes an archive claims, so a malicious package cannot inflate
//! past them.

use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use ::zip::write::SimpleFileOptions;
use ::zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{Error, Result};

/// One entry in an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Path inside the archive, using `/` separators as stored.
    pub name: String,
    /// Uncompressed size in bytes, as declared by the archive.
    pub size: u64,
    /// Directory entries end in `/` and carry no data.
    pub is_dir: bool,
}

/// Safety limits for [`extract_to`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Maximum total number of bytes written for one archive.
    pub max_total: u64,
    /// Maximum number of bytes written for a single entry.
    pub max_entry: u64,
}

impl Limits {
    /// One gibibyte.
    pub const GIB: u64 = 1 << 30;

    /// Limits with explicit caps.
    pub const fn new(max_total: u64, max_entry: u64) -> Self {
        Self {
            max_total,
            max_entry,
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_total: Self::GIB,
            max_entry: Self::GIB,
        }
    }
}

fn archive(bytes: &[u8]) -> Option<ZipArchive<Cursor<&[u8]>>> {
    ZipArchive::new(Cursor::new(bytes)).ok()
}

/// List every entry in an archive.
///
/// A file that is not a readable ZIP archive yields an empty list rather than an
/// error; callers that need to tell the two apart can use [`read`] or
/// [`extract_to`], which both report a malformed archive.
pub fn list(bytes: &[u8]) -> Vec<Entry> {
    let Some(mut archive) = archive(bytes) else {
        return Vec::new();
    };
    let mut entries = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let Ok(file) = archive.by_index(index) else {
            continue;
        };
        entries.push(Entry {
            name: file.name().to_string(),
            size: file.size(),
            is_dir: file.is_dir(),
        });
    }
    entries
}

/// Read one entry by its exact archive name.
///
/// Returns `None` when the archive is malformed, the entry is missing, or the
/// entry declares more than the default one gibibyte cap.
pub fn read(bytes: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut archive = archive(bytes)?;
    let file = archive.by_name(name).ok()?;
    read_entry(file, Limits::default().max_entry).ok()
}

fn read_entry<R: Read>(mut file: ::zip::read::ZipFile<'_, R>, limit: u64) -> Result<Vec<u8>> {
    let name = file.name().to_string();
    let size = file.size();
    if size > limit {
        return Err(Error::TooLarge {
            entry: name,
            size,
            limit,
        });
    }
    let mut out = Vec::with_capacity(size.min(1 << 20) as usize);
    file.take(limit.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|e| Error::InvalidArchive(e.to_string()))?;
    if out.len() as u64 > limit {
        return Err(Error::TooLarge {
            entry: name,
            size: out.len() as u64,
            limit,
        });
    }
    Ok(out)
}

/// Turn an archive name into a path relative to the extraction directory.
///
/// Returns `None` for absolute paths, drive letters, `..` traversal, NUL bytes
/// and control characters, which is what protects [`extract_to`] from
/// zip-slip. An empty path or a bare `.` also yields `None`.
pub fn relative_path(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('\0') {
        return None;
    }
    let unified = name.replace('\\', "/");
    if unified.starts_with('/') {
        return None;
    }
    let mut path = PathBuf::new();
    for segment in unified.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." || segment.contains(':') || segment.chars().any(char::is_control) {
            return None;
        }
        path.push(segment);
    }
    (!path.as_os_str().is_empty()).then_some(path)
}

/// Extract an archive below `dir`, skipping unsafe entry names.
///
/// Safe entries are written in order. Unsafe names (absolute paths, `..`
/// traversal, drive letters) are skipped instead of failing the whole package,
/// which matches how real VSIX files occasionally carry metadata entries.
/// Exceeding a limit aborts with an error and leaves whatever was written
/// before it, so callers should extract into a partial directory and rename it.
pub fn extract_to(bytes: &[u8], dir: &Path, limits: Limits) -> Result<Vec<Entry>> {
    let mut archive =
        archive(bytes).ok_or_else(|| Error::InvalidArchive("not a ZIP archive".to_string()))?;
    fs::create_dir_all(dir).map_err(|e| Error::write(dir, e))?;

    let mut written = Vec::new();
    let mut total = 0u64;
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|e| Error::InvalidArchive(e.to_string()))?;
        let name = file.name().to_string();
        let Some(relative) = relative_path(&name) else {
            continue;
        };
        let destination = dir.join(&relative);
        if file.is_dir() {
            fs::create_dir_all(&destination).map_err(|e| Error::write(&destination, e))?;
            written.push(Entry {
                name,
                size: 0,
                is_dir: true,
            });
            continue;
        }

        let declared = file.size();
        if declared > limits.max_entry {
            return Err(Error::TooLarge {
                entry: name,
                size: declared,
                limit: limits.max_entry,
            });
        }
        if total.saturating_add(declared) > limits.max_total {
            return Err(Error::TooLarge {
                entry: name,
                size: total.saturating_add(declared),
                limit: limits.max_total,
            });
        }

        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::write(parent, e))?;
        }
        let mut output =
            fs::File::create(&destination).map_err(|e| Error::write(&destination, e))?;
        let entry_limit = limits.max_entry.min(limits.max_total.saturating_sub(total));
        let copied = std::io::copy(
            &mut file.by_ref().take(entry_limit.saturating_add(1)),
            &mut output,
        )
        .map_err(|e| Error::write(&destination, e))?;
        drop(output);
        if copied > entry_limit {
            let _ = fs::remove_file(&destination);
            return Err(Error::TooLarge {
                entry: name,
                size: copied,
                limit: entry_limit,
            });
        }
        total = total.saturating_add(copied);
        written.push(Entry {
            name,
            size: copied,
            is_dir: false,
        });
    }
    Ok(written)
}

/// Build a ZIP archive from named byte slices.
///
/// Names that end in `/` become directory entries. Duplicate and empty names
/// are skipped so a bad input cannot make the writer fail halfway and lose
/// everything after it.
pub fn build(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut seen: Vec<&str> = Vec::with_capacity(files.len());
    for (name, data) in files {
        if name.is_empty() || seen.contains(name) {
            continue;
        }
        seen.push(name);
        if name.ends_with('/') {
            if writer.add_directory(*name, options).is_err() {
                continue;
            }
        } else {
            if writer.start_file(*name, options).is_err() {
                continue;
            }
            if writer.write_all(data).is_err() {
                continue;
            }
        }
    }
    match writer.finish() {
        Ok(cursor) => cursor.into_inner(),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_entries() {
        let bytes = build(&[
            ("extension/package.json", br#"{"name":"n"}"#),
            ("extension/readme.md", b"# hi"),
            ("extension/", b""),
        ]);
        let entries = list(&bytes);
        assert_eq!(entries.len(), 3);
        assert!(entries[2].is_dir);
        assert_eq!(
            read(&bytes, "extension/package.json").as_deref(),
            Some(&br#"{"name":"n"}"#[..])
        );
        assert_eq!(read(&bytes, "missing"), None);
    }

    #[test]
    fn a_malformed_archive_is_empty_and_unreadable() {
        assert!(list(b"not a zip").is_empty());
        assert_eq!(read(b"not a zip", "a"), None);
    }

    #[test]
    fn path_traversal_is_rejected() {
        assert_eq!(
            relative_path("extension/out/a.js"),
            Some(PathBuf::from("extension/out/a.js"))
        );
        assert_eq!(relative_path("a//b/./c"), Some(PathBuf::from("a/b/c")));
        assert_eq!(relative_path("../evil"), None);
        assert_eq!(relative_path("extension/../../evil"), None);
        assert_eq!(relative_path("/etc/passwd"), None);
        assert_eq!(relative_path("C:/evil"), None);
        assert_eq!(relative_path("C:\\evil"), None);
        assert_eq!(relative_path("a/\0b"), None);
        assert_eq!(relative_path(""), None);
        assert_eq!(relative_path("./"), None);
        assert_eq!(
            relative_path("a\\b\\c"),
            Some(PathBuf::from("a").join("b").join("c"))
        );
    }

    #[test]
    fn extracts_safe_entries_only() {
        let bytes = build(&[
            ("extension/package.json", br#"{"name":"n"}"#),
            ("extension/themes/dark.json", b"{}"),
            ("../escape.txt", b"no"),
            ("/absolute.txt", b"no"),
        ]);
        let root = tempfile::tempdir().unwrap();
        let entries = extract_to(&bytes, root.path(), Limits::default()).unwrap();
        assert_eq!(
            entries.iter().filter(|e| !e.is_dir).count(),
            2,
            "{entries:?}"
        );
        assert!(root.path().join("extension/package.json").is_file());
        assert!(root.path().join("extension/themes/dark.json").is_file());
        assert!(!root.path().join("escape.txt").exists());
        assert!(!root.path().parent().unwrap().join("escape.txt").exists());
        assert!(!root.path().join("absolute.txt").exists());
    }

    #[test]
    fn extraction_limits_are_enforced() {
        let bytes = build(&[("big.txt", &[b'x'; 100])]);
        let root = tempfile::tempdir().unwrap();
        let per_entry = Limits::new(1 << 20, 10);
        assert!(matches!(
            extract_to(&bytes, root.path(), per_entry),
            Err(Error::TooLarge { .. })
        ));
        let total = Limits::new(10, 1 << 20);
        assert!(matches!(
            extract_to(&bytes, root.path(), total),
            Err(Error::TooLarge { .. })
        ));
        assert!(extract_to(&bytes, root.path(), Limits::default()).is_ok());
        assert!(extract_to(b"junk", root.path(), Limits::default()).is_err());
    }

    #[test]
    fn builds_without_duplicates() {
        let bytes = build(&[("a.txt", b"one"), ("a.txt", b"two"), ("", b"three")]);
        let entries = list(&bytes);
        assert_eq!(entries.len(), 1);
        assert_eq!(read(&bytes, "a.txt").as_deref(), Some(&b"one"[..]));
    }
}
