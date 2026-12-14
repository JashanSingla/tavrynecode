use super::{prepare_file, read_head, remote_read, Doc, PreparedFile, Workbench};
use crate::remote::WslTarget;
use gpui_kit::{App, AppContext, Context, Task, Window};
use std::borrow::Cow;
use std::hash::{DefaultHasher, Hasher};
use std::path::Path;
use std::time::SystemTime;

type Stamp = (SystemTime, u64);

#[derive(Clone, Copy, Debug)]
pub(crate) struct DiskVersion {
    stamp: Option<Stamp>,
    hash: u64,
}

fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(bytes);
    hasher.finish()
}

pub(crate) struct DiskFile {
    version: DiskVersion,
    check: Option<Task<()>>,
}

impl DiskFile {
    pub(crate) fn new(version: DiskVersion) -> Self {
        Self {
            version,
            check: None,
        }
    }

    pub(super) fn version(&self) -> DiskVersion {
        self.version
    }
}

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = path.metadata().ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn read_version(
    wsl: Option<&WslTarget>,
    path: &Path,
    stamp: Option<Stamp>,
) -> Result<(DiskVersion, Vec<u8>), String> {
    let bytes = wsl
        .and_then(|target| remote_read(target, path, crate::core::MAX_FILE_BYTES))
        .map(Ok)
        .unwrap_or_else(|| read_head(path))?;
    Ok((
        DiskVersion {
            stamp,
            hash: fingerprint(&bytes),
        },
        bytes,
    ))
}

pub(super) fn prepare_unsaved(path: &Path, text: &str) -> PreparedFile {
    let bytes = text.as_bytes().to_vec();
    let version = DiskVersion {
        stamp: None,
        hash: fingerprint(&bytes),
    };
    prepare_file(path, bytes, version)
}

pub(super) fn read_prepared(wsl: Option<&WslTarget>, path: &Path) -> Result<PreparedFile, String> {
    let (version, bytes) = read_version(wsl, path, stamp(path))?;
    Ok(prepare_file(path, bytes, version))
}

fn read_change(
    wsl: Option<&WslTarget>,
    path: &Path,
    previous: DiskVersion,
    verify_contents: bool,
) -> Option<(DiskVersion, Option<PreparedFile>)> {
    let before = stamp(path);
    if !verify_contents && before.is_some() && before == previous.stamp {
        return None;
    }
    let (version, bytes) = read_version(wsl, path, before).ok()?;
    if before != stamp(path) {
        return None;
    }
    let changed = (version.hash != previous.hash).then(|| prepare_file(path, bytes, version));
    Some((version, changed))
}

pub(super) fn write_doc(
    wsl: Option<&WslTarget>,
    path: &Path,
    text: &str,
    crlf: bool,
    nbt: Option<crate::nbt::NbtFormat>,
    expected: Option<DiskVersion>,
) -> Result<DiskVersion, String> {
    let bytes: Cow<'_, [u8]> = match nbt {
        Some(fmt) => crate::nbt::encode_file(text, fmt)?.into(),
        None => match crate::core::encode_text(text, crlf) {
            Cow::Borrowed(text) => text.as_bytes().into(),
            Cow::Owned(text) => text.into_bytes().into(),
        },
    };
    if let Some(base) = expected {
        let (current, _) = read_version(wsl, path, stamp(path))?;
        if current.hash != base.hash {
            return Err(
                crate::trf!("Auto save paused for {name}: the file changed on disk. Use Save to keep your edits or Revert File to load the disk copy."; name => path.display()),
            );
        }
    }
    if wsl
        .and_then(|t| super::remote_write(t, path, &bytes, false))
        .is_none()
    {
        crate::history::snapshot(path, &bytes);
        crate::core::write_bytes(path, &bytes)?;
    }
    Ok(DiskVersion {
        stamp: None,
        hash: fingerprint(&bytes),
    })
}

impl Workbench {
    pub(crate) fn revert_from_disk(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let d = &self.docs[ix];
        if d.disk.is_none() {
            return;
        }
        match read_prepared(self.wsl.as_ref(), &d.path) {
            Ok(prep) => {
                self.docs[ix].dirty = false;
                self.docs[ix].gen += 1;
                super::backup::remove(&self.docs[ix].path);
                self.install_doc_editor(ix, prep, window, cx);
                self.status = crate::i18n::tr("Reverted from disk").into();
            }
            Err(e) => self.report_open_error(&d.path.clone(), e, cx),
        }
        cx.notify();
    }

    pub(super) fn check_open_files(
        &mut self,
        verify_contents: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for ix in 0..self.docs.len() {
            self.check_external_file(ix, verify_contents, window, cx);
        }
    }

    pub(crate) fn check_external_file(
        &mut self,
        ix: usize,
        verify_contents: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let doc = &self.docs[ix];
        if doc.dirty {
            return;
        }
        let (Some(editor), Some(disk)) = (&doc.editor, &doc.disk) else {
            return;
        };
        if disk.check.is_some() && !verify_contents {
            return;
        }
        let (editor_id, gen, version) = (editor.entity_id(), doc.gen, disk.version);
        let path = doc.path.clone();
        let wsl = self.wsl.clone();
        let check = cx.spawn_in(window, async move |this, cx| {
            let p = path.clone();
            let change = cx
                .background_spawn(
                    async move { read_change(wsl.as_ref(), &p, version, verify_contents) },
                )
                .await;
            _ = this.update_in(cx, |this, window, cx| {
                let Some(ix) = this.docs.iter().position(|d| {
                    d.path == path
                        && d.editor
                            .as_ref()
                            .is_some_and(|ed| ed.entity_id() == editor_id)
                }) else {
                    return;
                };
                let d = &mut this.docs[ix];
                let Some(disk) = d.disk.as_mut() else { return };
                disk.check = None;
                if d.dirty || d.gen != gen {
                    return;
                }
                let Some((version, prep)) = change else {
                    return;
                };
                disk.version = version;
                let Some(prep) = prep else { return };
                // Our own save changes the disk hash too. Keep the editor and its undo history.
                if !d.flux_lazy
                    && !prep.flux_lazy
                    && d.lang == prep.lang
                    && d.nbt_format == prep.nbt_format
                    && d.read_only == prep.read_only
                    && d.banner.as_deref() == prep.banner.as_deref()
                    && d.editor
                        .as_ref()
                        .is_some_and(|ed| ed.read(cx).value().as_str() == prep.text)
                {
                    d.crlf = prep.crlf;
                    return;
                }
                d.gen += 1;
                this.install_doc_editor(ix, prep, window, cx);
            });
        });
        if let Some(disk) = self.docs[ix].disk.as_mut() {
            disk.check = Some(check);
        }
    }
}

impl Doc {
    pub(crate) fn save_before_run(&mut self, cx: &App) {
        if let Some(ed) = &self.editor {
            let text = ed.read(cx).value();
            if let Ok(version) =
                write_doc(None, &self.path, &text, self.crlf, self.nbt_format, None)
            {
                self.disk = Some(DiskFile::new(version));
                self.dirty = false;
                super::backup::remove(&self.path);
            }
        }
    }
}
