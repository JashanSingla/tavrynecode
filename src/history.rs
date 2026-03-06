use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const KEEP: usize = 30;
const MAX_BYTES: u64 = 1024 * 1024;

fn root() -> PathBuf {
    // Tests save files through write_doc too; keep their copies out of the real config dir.
    if cfg!(test) {
        std::env::temp_dir().join(format!("tavrynecode-history-{}", std::process::id()))
    } else {
        crate::settings::config_dir().join("history")
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn dir_for(root: &Path, file: &Path) -> PathBuf {
    let abs = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    let hash = hex::encode(Sha256::digest(abs.to_string_lossy().as_bytes()));
    root.join(&hash[..16])
}

/// Keeps the current disk copy of `file` before it is replaced by `new`.
/// Best effort: a failure here must never block the save itself.
pub(crate) fn snapshot(file: &Path, new: &[u8]) {
    snapshot_in(&root(), file, new, now_ms());
}

fn snapshot_in(root: &Path, file: &Path, new: &[u8], ms: u64) -> Option<()> {
    let meta = std::fs::metadata(file).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let old = std::fs::read(file).ok()?;
    if old == new {
        return None;
    }
    let dir = dir_for(root, file);
    std::fs::create_dir_all(&dir).ok()?;
    // Zero padded so name order is time order.
    std::fs::write(dir.join(format!("{ms:013}")), &old).ok()?;
    for (_, stale) in list(&dir).into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(stale);
    }
    Some(())
}

fn list(dir: &Path) -> Vec<(u64, PathBuf)> {
    let mut out: Vec<(u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.file_name().to_str()?.parse().ok()?, e.path())))
        .collect();
    out.sort_by_key(|v| std::cmp::Reverse(v.0));
    out
}

/// Stored versions of `file`, newest first, as (unix ms, copy path).
pub(crate) fn versions(file: &Path) -> Vec<(u64, PathBuf)> {
    list(&dir_for(&root(), file))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tavrynecode-hist-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn one_folder_per_file_with_time_ordered_names() {
        let dir = scratch("naming");
        let root = dir.join("history");
        let (a, b) = (dir.join("a.rs"), dir.join("b.rs"));
        std::fs::write(&a, "one").unwrap();
        std::fs::write(&b, "one").unwrap();
        assert_eq!(dir_for(&root, &a), dir_for(&root, &a));
        assert_ne!(dir_for(&root, &a), dir_for(&root, &b));
        snapshot_in(&root, &a, b"two", 42).unwrap();
        let copy = dir_for(&root, &a).join("0000000000042");
        assert_eq!(std::fs::read(&copy).unwrap(), b"one");
        assert_eq!(list(&dir_for(&root, &a)), vec![(42, copy)]);
    }

    #[test]
    fn keeps_only_the_newest_versions() {
        let dir = scratch("cap");
        let root = dir.join("history");
        let f = dir.join("f.txt");
        for i in 0..KEEP as u64 + 5 {
            std::fs::write(&f, format!("v{i}")).unwrap();
            snapshot_in(&root, &f, b"next", 1000 + i).unwrap();
        }
        let kept = list(&dir_for(&root, &f));
        assert_eq!(kept.len(), KEEP);
        assert_eq!(kept[0].0, 1000 + KEEP as u64 + 4);
        assert_eq!(kept[KEEP - 1].0, 1005);
        assert_eq!(
            std::fs::read(&kept[0].1).unwrap(),
            format!("v{}", KEEP + 4).as_bytes()
        );
    }

    #[test]
    fn skips_unchanged_missing_and_large_files() {
        let dir = scratch("skip");
        let root = dir.join("history");
        let f = dir.join("same.txt");
        std::fs::write(&f, "same").unwrap();
        assert!(snapshot_in(&root, &f, b"same", 1).is_none());
        assert!(snapshot_in(&root, &dir.join("new.txt"), b"x", 1).is_none());
        let big = dir.join("big.bin");
        std::fs::write(&big, vec![b'a'; MAX_BYTES as usize + 1]).unwrap();
        assert!(snapshot_in(&root, &big, b"x", 1).is_none());
        assert!(!root.exists());
    }
}
