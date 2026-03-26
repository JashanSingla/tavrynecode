use super::Workbench;
use crate::settings::DirtyDocDraft;
use gpui_kit::App;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex, OnceLock};

// Same cap as the update-restart drafts.
const MAX_BACKUP_BYTES: usize = 4 * 1024 * 1024;

fn backups_dir() -> PathBuf {
    crate::settings::config_dir().join("backups")
}

enum Op {
    Write(DirtyDocDraft),
    Remove(PathBuf),
    Flush(mpsc::Sender<()>),
}

// One writer thread keeps writes and removes in order, so a late write can't bring back a saved file's backup.
fn send(op: Op) {
    static TX: OnceLock<Mutex<mpsc::Sender<Op>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Op>();
        let _ = std::thread::Builder::new()
            .name("tavrynecode-backups".into())
            .spawn(move || {
                let dir = backups_dir();
                for op in rx {
                    match op {
                        Op::Write(draft) => write_in(&dir, &draft),
                        Op::Remove(path) => {
                            let _ = fs::remove_file(dir.join(file_name(&path)));
                        }
                        Op::Flush(done) => {
                            let _ = done.send(());
                        }
                    }
                }
            });
        Mutex::new(tx)
    });
    if let Ok(tx) = tx.lock() {
        let _ = tx.send(op);
    }
}

/// Waits until every queued backup write and remove has reached the disk (used on quit).
pub(crate) fn flush() {
    let (done, wait) = mpsc::channel();
    send(Op::Flush(done));
    let _ = wait.recv_timeout(std::time::Duration::from_secs(5));
}

fn file_name(path: &Path) -> String {
    let hash = Sha256::digest(path.to_string_lossy().as_bytes());
    format!("{}.json", hex::encode(&hash[..16]))
}

fn write_in(dir: &Path, draft: &DirtyDocDraft) {
    let _ = fs::create_dir_all(dir);
    if let Ok(json) = serde_json::to_vec(draft) {
        let _ = crate::core::write_bytes(&dir.join(file_name(&draft.path)), &json);
    }
}

fn load_in(dir: &Path) -> Vec<DirtyDocDraft> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut drafts: Vec<DirtyDocDraft> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| serde_json::from_slice(&fs::read(p).ok()?).ok())
        .filter(|d: &DirtyDocDraft| !d.path.as_os_str().is_empty())
        .collect();
    drafts.sort_by(|a, b| a.path.cmp(&b.path));
    drafts
}

pub(crate) fn remove(path: &Path) {
    send(Op::Remove(path.to_path_buf()));
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Restore {
    /// The disk already holds the backup text, so the backup is stale.
    Saved,
    /// Put the backup text over the disk copy and keep the tab dirty.
    OverDisk,
    /// The file is gone; reopen the text as a dirty tab that Save recreates.
    Missing,
}

pub(super) fn restore_kind(disk_text: Option<&str>, backup: &str) -> Restore {
    match disk_text {
        None => Restore::Missing,
        Some(text) if text == backup => Restore::Saved,
        Some(_) => Restore::OverDisk,
    }
}

impl Workbench {
    pub(super) fn queue_backups(&mut self) {
        for draft in load_in(&backups_dir()) {
            if !self.pending_dirty_docs.iter().any(|d| d.path == draft.path) {
                self.pending_dirty_docs.push(draft);
            }
        }
    }

    pub(super) fn backup_doc(&self, ix: usize, cx: &App) {
        let Some(d) = self.docs.get(ix) else { return };
        if !d.dirty || d.read_only || d.flux_lazy {
            return;
        }
        let Some(ed) = &d.editor else { return };
        let state = ed.read(cx);
        let text = state.value();
        if text.len() > MAX_BACKUP_BYTES {
            return;
        }
        let pos = state.cursor_position();
        send(Op::Write(DirtyDocDraft {
            path: d.path.clone(),
            text: text.to_string(),
            line: pos.line,
            col: pos.character,
        }));
    }

    pub(super) fn backup_dirty_docs(&self, cx: &App) {
        for ix in 0..self.docs.len() {
            self.backup_doc(ix, cx);
        }
        flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_names_are_stable_and_per_path() {
        let a = file_name(Path::new("/p/src/main.rs"));
        assert_eq!(a, file_name(Path::new("/p/src/main.rs")));
        assert_ne!(a, file_name(Path::new("/p/src/lib.rs")));
        assert_eq!(a.len(), 32 + ".json".len());
        assert!(a.ends_with(".json"));
    }

    #[test]
    fn backups_round_trip_and_skip_junk() {
        let dir = std::env::temp_dir().join(format!("fx-backups-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(load_in(&dir).is_empty());
        let draft = |p: &str, text: &str| DirtyDocDraft {
            path: PathBuf::from(p),
            text: text.into(),
            line: 2,
            col: 4,
        };
        write_in(&dir, &draft("/p/b.rs", "fn b() {}\n"));
        write_in(&dir, &draft("/p/a.rs", "first"));
        write_in(&dir, &draft("/p/a.rs", "second, ünïcode\r\n"));
        fs::write(dir.join("broken.json"), "{not json").unwrap();
        fs::write(dir.join(".x.json.tavrynecode-tmp"), "{}").unwrap();
        let loaded = load_in(&dir);
        assert_eq!(
            loaded,
            vec![
                draft("/p/a.rs", "second, ünïcode\r\n"),
                draft("/p/b.rs", "fn b() {}\n")
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_keeps_backup_text_unless_disk_matches() {
        assert_eq!(restore_kind(Some("same"), "same"), Restore::Saved);
        assert_eq!(
            restore_kind(Some("changed on disk"), "mine"),
            Restore::OverDisk
        );
        assert_eq!(restore_kind(None, "mine"), Restore::Missing);
        assert_eq!(restore_kind(None, ""), Restore::Missing);
    }
}
