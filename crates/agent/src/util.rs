//! Small shared helpers: clocks, home directories and crash-safe writes.

use std::fs;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Milliseconds since the Unix epoch, saturating at 0 for clocks before it.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Milliseconds since the Unix epoch, in seconds.
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Start of the current local day in milliseconds.
pub fn today_start_ms() -> u64 {
    use chrono::{Local, TimeZone};

    let now = Local::now();
    now.date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|naive| Local.from_local_datetime(&naive).earliest())
        .map(|dt| dt.timestamp_millis().max(0) as u64)
        .unwrap_or_else(|| now.timestamp_millis().max(0) as u64)
}

/// `HOME`, falling back to the Windows profile variable.
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()))
        .map(PathBuf::from)
}

/// Write `bytes` to `path` through a temporary file in the same directory.
///
/// The rename gives readers either the old file or the complete new one, never
/// a half-written document. On Windows, where `rename` refuses to replace an
/// existing file, the destination is removed first.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;

    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".{name}.{}.{}.tmp", std::process::id(), seq));

    let result = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.flush()?;
        drop(file);
        match fs::rename(&temp, path) {
            Ok(()) => Ok(()),
            Err(error) => {
                #[cfg(windows)]
                if path.exists() {
                    fs::remove_file(path)?;
                    return fs::rename(&temp, path);
                }
                Err(error)
            }
        }
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Serialize `value` as pretty JSON and write it atomically.
pub fn write_json<T: Serialize + ?Sized>(path: &Path, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    atomic_write(path, &bytes)
}

/// Read and parse JSON, returning `None` for a missing or empty file.
///
/// The file is streamed into the deserializer instead of being read into a
/// `String` first. A large chat history otherwise keeps both the raw text and
/// the parsed chats in memory at the same time.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut reader = BufReader::new(file);
    // A UTF-8 BOM is legal at the start of a JSON file but `serde_json` does
    // not skip it. Read only the first three bytes so the rest can still be
    // streamed.
    let mut prefix = [0_u8; 3];
    let mut filled = 0;
    while filled < prefix.len() {
        match reader.read(&mut prefix[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    let skip = if filled == prefix.len() && prefix == [0xEF, 0xBB, 0xBF] {
        prefix.len()
    } else {
        0
    };
    let mut source = TrackingReader {
        inner: io::Cursor::new(prefix[skip..filled].to_vec()).chain(reader),
        content: false,
    };
    match serde_json::from_reader(&mut source) {
        Ok(value) => Ok(Some(value)),
        // Whitespace-only files used to be treated as absent.
        Err(error) if !source.content && error.is_eof() => Ok(None),
        Err(error) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: {error}", path.display()),
        )),
    }
}

/// Wraps a reader and records whether the parser ever saw a non-whitespace
/// byte, so a blank file can be distinguished from a truncated one.
struct TrackingReader<R> {
    inner: R,
    content: bool,
}

impl<R: Read> Read for TrackingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buf)?;
        if !self.content && buf[..read].iter().any(|byte| !byte.is_ascii_whitespace()) {
            self.content = true;
        }
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::{atomic_write, read_json, write_json};

    #[test]
    fn atomic_write_replaces_without_leaving_temps() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("data.json");
        atomic_write(&path, b"one").unwrap();
        atomic_write(&path, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
        let names: Vec<String> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["data.json"]);
    }

    #[test]
    fn json_helpers_ignore_empty_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.json");
        std::fs::write(&path, "").unwrap();
        assert_eq!(read_json::<Vec<u8>>(&path).unwrap(), None);
        std::fs::write(&path, " \n\t ").unwrap();
        assert_eq!(read_json::<Vec<u8>>(&path).unwrap(), None);
        std::fs::write(&path, "\u{feff}[1, 2]").unwrap();
        assert_eq!(read_json::<Vec<u8>>(&path).unwrap(), Some(vec![1, 2]));
        write_json(&path, &vec![1u8, 2, 3]).unwrap();
        assert_eq!(read_json::<Vec<u8>>(&path).unwrap(), Some(vec![1, 2, 3]));
    }

    #[test]
    fn json_helpers_reject_truncated_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.json");
        std::fs::write(&path, "[1, 2").unwrap();
        assert!(read_json::<Vec<u8>>(&path).is_err());
    }
}
