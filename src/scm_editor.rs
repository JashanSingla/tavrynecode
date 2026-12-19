use crate::diff::{EditRange, PreviewKind, PreviewRow};
use crate::i18n::tr;
use crate::theme::{self, c};
#[path = "scm_editor_watch.rs"]
mod watch;
use futures::StreamExt;
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants},
        Sizable,
    },
    div,
    prelude::FluentBuilder as _,
    px, AppContext as _, Focusable as _, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;
use std::time::UNIX_EPOCH;

pub(crate) const MAX_INPUT: usize = 2 * 1024 * 1024;
const MAX_FULL_DIFF: usize = 2 * 1024 * 1024;
const MAX_RETAINED: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct Version {
    pub worktree: PathBuf,
    pub path: PathBuf,
    pub head: String,
    pub head_ref: String,
    pub index_entry: String,
    pub disk_len: u64,
    pub disk_mtime: u128,
    pub doc_gen: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct Snapshot {
    pub version: Version,
    pub ranges: Vec<EditRange>,
    pub previews: Vec<Vec<PreviewRow>>,
    pub full_diff: Option<Arc<str>>,
    pub git_dirs: Vec<PathBuf>,
}

#[derive(Default)]
pub(crate) struct ScmEditorState {
    pending: Option<Request>,
    running: bool,
    epoch: u64,
    task: Option<gpui_kit::Task<()>>,
    watcher: Option<watch::Watch>,
    watch_rx: Option<futures::channel::mpsc::Receiver<()>>,
    watch_degraded: bool,
    git_dirs: Vec<PathBuf>,
    active_cancel: Option<Arc<AtomicBool>>,
    disk_stamps: HashMap<PathBuf, (u64, u128)>,
}

impl ScmEditorState {
    pub(crate) fn clear_git_dirs(&mut self) {
        self.git_dirs.clear();
    }

    pub(crate) fn record_disk_stamp(&mut self, path: &Path) {
        if let Some(stamp) = disk_stamp(path) {
            self.disk_stamps.insert(path.to_path_buf(), stamp);
        }
    }

    pub(crate) fn remove_disk_stamp(&mut self, path: &Path) {
        self.disk_stamps.remove(path);
    }
}

fn disk_stamp(path: &Path) -> Option<(u64, u128)> {
    let metadata = std::fs::metadata(path).ok()?;
    let disk_len = metadata.len();
    let disk_mtime = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    Some((disk_len, disk_mtime))
}

struct Request {
    editor: gpui_kit::Entity<gpui_kit::component::input::EditorState>,
    rope: gpui_kit::component::input::Rope,
    path: PathBuf,
    root: PathBuf,
    doc_gen: u64,
    workspace_gen: u64,
    epoch: u64,
    cancel: Arc<AtomicBool>,
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = crate::proc::command("git");
    command
        .arg("-C")
        .arg(root)
        .args(args)
        .env("LC_ALL", "C")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("NO_COLOR", "1");
    command
}

fn run_git(mut cmd: Command, cancel: Option<&AtomicBool>) -> Result<std::process::Output, String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    crate::scm_git::preview_output_timeout(&mut child, Duration::from_secs(3), cancel)
}

fn git(root: &Path, args: &[&str], cancel: Option<&AtomicBool>) -> Result<String, String> {
    let out = run_git(command(root, args), cancel)?;
    if !out.status.success() {
        return Err(
            String::from_utf8_lossy(&out.stderr[..out.stderr.len().min(8 * 1024)])
                .trim()
                .to_string(),
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(unix)]
fn path_bytes(path: &std::ffi::OsStr) -> &[u8] {
    use std::os::unix::ffi::OsStrExt;
    path.as_bytes()
}

fn git_path_bytes(path: &Path) -> Vec<u8> {
    #[cfg(windows)]
    {
        path.to_string_lossy().replace('\\', "/").into_bytes()
    }
    #[cfg(not(windows))]
    {
        path_bytes(path.as_os_str()).to_vec()
    }
}

fn head_state(worktree: &Path, cancel: Option<&AtomicBool>) -> (String, String) {
    let head = git(worktree, &["rev-parse", "--verify", "HEAD"], cancel)
        .unwrap_or_else(|_| "(unborn)".into());
    let head_ref = git(worktree, &["symbolic-ref", "-q", "HEAD"], cancel)
        .unwrap_or_else(|_| "(detached)".into());
    (head, head_ref)
}

fn index_entry(
    root: &Path,
    relative: &Path,
    cancel: Option<&AtomicBool>,
) -> Result<Option<(String, String)>, String> {
    let prefixes: Vec<&Path> = relative
        .ancestors()
        .filter(|path| !path.as_os_str().is_empty())
        .collect();
    let mut cmd = command(
        root,
        &["--literal-pathspecs", "ls-files", "--stage", "-z", "--"],
    );
    for prefix in &prefixes {
        cmd.arg(prefix.as_os_str());
    }
    let output = run_git(cmd, cancel)?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let expected = git_path_bytes(relative);
    let ancestor_bytes: Vec<Vec<u8>> = prefixes[1..]
        .iter()
        .map(|path| git_path_bytes(path))
        .collect();
    let mut stages = Vec::new();
    let mut stage_zero = None;
    for record in output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
    {
        let Some(tab) = record.iter().position(|byte| *byte == b'\t') else {
            continue;
        };
        let (metadata, record_path) = (&record[..tab], &record[tab + 1..]);
        let is_target = record_path == expected.as_slice();
        let is_ancestor = !is_target && ancestor_bytes.iter().any(|p| p.as_slice() == record_path);
        if !is_target && !is_ancestor {
            continue;
        }
        let fields: Vec<_> = metadata.split(|byte| byte.is_ascii_whitespace()).collect();
        if fields.len() >= 3 {
            if fields[0] == b"120000" {
                return Err("Symlinks do not have a gutter diff".into());
            }
            if fields[0] == b"160000" {
                return Err("Submodules do not have a gutter diff".into());
            }
            if is_ancestor {
                continue;
            }
            let stage = String::from_utf8_lossy(fields[2]).into_owned();
            stages.push(stage.clone());
            if stage == "0" {
                stage_zero = Some((
                    String::from_utf8_lossy(fields[1]).into_owned(),
                    String::from_utf8_lossy(metadata).into_owned(),
                ));
            }
        }
    }
    if stage_zero.is_some() {
        return Ok(stage_zero);
    }
    if !stages.is_empty() {
        return Err("File has unmerged index stages".into());
    }
    let mut cmd = command(root, &["check-ignore", "-q", "--"]);
    cmd.arg(relative.as_os_str());
    let output = run_git(cmd, cancel)?;
    match output.status.code() {
        Some(0) => return Err("Ignored files do not have an index gutter diff".into()),
        Some(1) => {}
        _ => return Err("Git could not check whether the file is ignored".into()),
    }
    Ok(None)
}

fn blob(root: &Path, oid: &str, cancel: Option<&AtomicBool>) -> Result<Vec<u8>, String> {
    let output = run_git(command(root, &["cat-file", "blob", oid]), cancel)?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(output.stdout)
}

#[cfg(test)]
pub(crate) fn snapshot(
    worktree: &Path,
    path: &Path,
    live: &str,
    doc_gen: u64,
) -> Result<Snapshot, String> {
    snapshot_inner(worktree, path, live, doc_gen, None)
}

fn snapshot_inner(
    worktree: &Path,
    path: &Path,
    live: &str,
    doc_gen: u64,
    cancel: Option<&AtomicBool>,
) -> Result<Snapshot, String> {
    if live.len() > MAX_INPUT {
        return Err("Git diff input exceeds 2 MiB".into());
    }
    let relative = watch::relative_path(path, worktree)
        .ok_or_else(|| "File is outside the Git worktree".to_string())?;
    if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err("Symlinks do not have a gutter diff".into());
    }
    let (head, head_ref) = head_state(worktree, cancel);
    let initial_entry = index_entry(worktree, &relative, cancel)?;
    let (disk_len, disk_mtime) = disk_stamp(path).unwrap_or((0, 0));
    let old = if let Some((oid, _)) = &initial_entry {
        let bytes = blob(worktree, oid, cancel)?;
        if bytes.len() > MAX_INPUT {
            return Err("Git diff input exceeds 2 MiB".into());
        }
        String::from_utf8(bytes)
            .map_err(|_| "Binary files do not have a line gutter diff".to_string())?
    } else {
        String::new()
    };
    if old.as_bytes().contains(&0) || live.as_bytes().contains(&0) {
        return Err("Binary files do not have a line gutter diff".into());
    }
    let mut git_dirs: Vec<PathBuf> = git(
        worktree,
        &["rev-parse", "--absolute-git-dir", "--git-common-dir"],
        cancel,
    )
    .map(|output| {
        output
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|raw| {
                let dir = PathBuf::from(raw);
                if dir.is_absolute() {
                    watch::normalize_path(&dir)
                } else {
                    watch::normalize_path(&worktree.join(dir))
                }
            })
            .collect()
    })
    .unwrap_or_default();
    git_dirs.sort();
    git_dirs.dedup();
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let view = crate::diff::gutter_view(&name, &old, live, MAX_FULL_DIFF, MAX_RETAINED)
        .ok_or("File changes exceed the gutter diff budget")?;
    let (current_head, current_head_ref) = head_state(worktree, cancel);
    let current_entry = index_entry(worktree, &relative, cancel)?;
    let current_disk = disk_stamp(path).unwrap_or((0, 0));
    let current_identity = current_entry
        .as_ref()
        .map_or_else(|| "untracked".to_string(), |(_, identity)| identity.clone());
    let initial_identity = initial_entry
        .as_ref()
        .map_or_else(|| "untracked".to_string(), |(_, identity)| identity.clone());
    if current_identity != initial_identity
        || current_head != head
        || current_head_ref != head_ref
        || current_disk != (disk_len, disk_mtime)
    {
        return Err("Git state changed while reading the gutter diff".into());
    }
    let full_diff = view.full_diff.map(Arc::<str>::from);
    Ok(Snapshot {
        version: Version {
            worktree: worktree.to_path_buf(),
            path: path.to_path_buf(),
            head,
            head_ref,
            index_entry: current_identity,
            disk_len,
            disk_mtime,
            doc_gen,
        },
        ranges: view.ranges,
        previews: view.previews,
        full_diff,
        git_dirs,
    })
}

impl crate::workbench::Workbench {
    fn scm_move_hunk(
        &mut self,
        next: bool,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) -> Option<usize> {
        use gpui_kit::component::input::RopeExt as _;
        let ix = self.active?;
        let doc = self.docs.get(ix)?;
        let editor = doc.editor.clone()?;
        let ranges = &doc.scm_diff.as_ref()?.ranges;
        if ranges.is_empty() {
            return None;
        }
        let rope = editor.read(cx).text().clone();
        let offset = rope.position_to_offset(&editor.read(cx).cursor_position());
        let target = if next {
            ranges
                .iter()
                .position(|range| range.bytes.start > offset)
                .unwrap_or(0)
        } else {
            ranges
                .iter()
                .rposition(|range| range.bytes.start < offset)
                .unwrap_or(ranges.len() - 1)
        };
        let position = rope.offset_to_position(ranges[target].bytes.start.min(rope.len()));
        editor.update(cx, |state, cx| {
            state.unfold_at(position, cx);
            state.set_cursor_position(position, window, cx);
        });
        editor.focus_handle(cx).focus(window, cx);
        if self.docs[ix].scm_preview.is_some() {
            self.docs[ix].scm_preview = Some(target);
            cx.notify();
        }
        Some(target)
    }

    pub(crate) fn on_prev_scm_hunk(
        &mut self,
        _: &crate::workbench::PrevScmHunk,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        if self.scm_move_hunk(false, window, cx).is_none() {
            self.report_no_scm_hunk(cx);
        }
    }

    pub(crate) fn on_next_scm_hunk(
        &mut self,
        _: &crate::workbench::NextScmHunk,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        if self.scm_move_hunk(true, window, cx).is_none() {
            self.report_no_scm_hunk(cx);
        }
    }

    pub(crate) fn on_toggle_scm_hunk_preview(
        &mut self,
        _: &crate::workbench::ToggleScmHunkPreview,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let Some(ix) = self.active else { return };
        if self.docs[ix].scm_preview.is_some() {
            self.docs[ix].scm_preview = None;
        } else {
            let current = self.scm_hunk_at_cursor(cx);
            let target = current.or_else(|| self.scm_move_hunk(true, window, cx));
            if let Some(target) = target {
                for doc in &mut self.docs {
                    doc.scm_preview = None;
                }
                self.docs[ix].scm_preview = Some(target);
            } else {
                self.report_no_scm_hunk(cx);
                return;
            }
        }
        cx.notify();
    }

    fn report_no_scm_hunk(&mut self, cx: &mut gpui_kit::Context<Self>) {
        if let Some(ix) = self.active {
            if let Some(reason) = &self.docs[ix].scm_error {
                self.status = reason.clone();
            } else {
                self.status = tr("No unstaged changes in this file.").into();
            }
            cx.notify();
        }
    }

    fn scm_hunk_at_cursor(&self, cx: &gpui_kit::App) -> Option<usize> {
        use gpui_kit::component::input::RopeExt as _;
        let doc = self.docs.get(self.active?)?;
        let editor = doc.editor.as_ref()?;
        let snapshot = doc.scm_diff.as_ref()?;
        let state = editor.read(cx);
        let rope = state.text();
        let offset = rope.position_to_offset(&state.cursor_position());
        let cursor_line = rope.offset_to_position(offset).line;
        snapshot.ranges.iter().position(|range| {
            if range.bytes.is_empty() {
                rope.offset_to_position(range.bytes.start).line == cursor_line
            } else {
                range.bytes.contains(&offset) || (offset == range.bytes.end && offset == rope.len())
            }
        })
    }

    pub(crate) fn on_close_scm_hunk_preview(
        &mut self,
        _: &crate::workbench::CloseScmHunkPreview,
        _: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        if let Some(ix) = self.active {
            self.docs[ix].scm_preview = None;
            cx.notify();
        }
    }

    pub(crate) fn open_scm_full_diff(
        &mut self,
        patch: String,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let Some(ix) = self.active else { return };
        let Some(doc) = self.docs.get(ix) else { return };
        let Some(repo) = self.scm.repo.clone().or_else(|| self.root.clone()) else {
            return;
        };
        let Some(relative) = watch::relative_path(&doc.path, &repo) else {
            return;
        };
        let rel = relative.to_string_lossy().replace('\\', "/");
        let file_name = doc.path.file_name().unwrap_or_default().to_string_lossy();
        let key = PathBuf::from(format!("flux-diff://buffer/{}/{}", repo.display(), rel));
        self.open_scm_diff_tab(
            crate::diff_view::ScmDiffSpec {
                virtual_key: key,
                tab_title: format!("{file_name} ({})", tr("Index → Buffer")),
                display_name: rel,
                badge: tr("Index → Buffer").to_string(),
                patch,
                conflict_text: None,
                target: Some(doc.path.clone()),
                scm_stage: None,
                multi_file: false,
            },
            window,
            cx,
        );
    }

    pub(crate) fn render_scm_hunk_preview(
        &self,
        ix: usize,
        _window: &gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        use gpui_kit::component::input::RopeExt as _;
        let doc = self.docs.get(ix)?;
        let hunk = doc.scm_preview?;
        let snapshot = doc.scm_diff.as_ref()?;
        let range = snapshot.ranges.get(hunk)?;
        let rows = snapshot.previews.get(hunk)?;
        let editor = doc.editor.as_ref()?;
        let anchor_range = {
            let rope = editor.read(cx).text();
            let mut r = range.bytes.clone();
            if r.end > r.start {
                let start_pos = rope.offset_to_position(r.start.min(rope.len()));
                let end_pos = rope.offset_to_position(r.end.min(rope.len()));
                if end_pos.line > start_pos.line && end_pos.character == 0 {
                    r.end = rope
                        .line_end_offset((end_pos.line - 1) as usize)
                        .max(r.start);
                }
            }
            r
        };
        let anchor = editor.read(cx).range_to_bounds(&anchor_range).or_else(|| {
            editor
                .read(cx)
                .range_to_bounds(&(anchor_range.start..anchor_range.start))
        })?;
        let editor_bounds = editor.read(cx).input_bounds();
        let anchor_top = f32::from(anchor.origin.y - editor_bounds.origin.y);
        let anchor_bottom = anchor_top + f32::from(anchor.size.height);
        let pane_height = f32::from(editor_bounds.size.height);
        let top = if pane_height - anchor_bottom >= 220. {
            anchor_bottom
        } else {
            (anchor_top - 220.).max(0.)
        }
        .min((pane_height - 220.).max(0.));
        let width = (f32::from(editor_bounds.size.width) - 28.).clamp(1., 460.);
        let rows = rows.iter().map(|row| {
            let (prefix, color) = match row.kind {
                PreviewKind::Context => (" ", theme::FG),
                PreviewKind::Added => ("+", theme::GREEN),
                PreviewKind::Deleted => ("−", theme::DANGER),
            };
            div()
                .overflow_x_hidden()
                .text_color(c(color))
                .child(format!("{prefix} {}", row.text))
        });
        Some(
            div()
                .key_context("ScmHunkPreview")
                .absolute()
                .id("scm-hunk-preview")
                .left(px(14.))
                .top(px(top))
                .w(px(width))
                .max_h(px(220.))
                .overflow_y_scroll()
                .overflow_x_hidden()
                .rounded(px(4.))
                .border_1()
                .border_color(c(theme::BORDER))
                .bg(c(theme::BG_ELEVATED))
                .text_sm()
                .text_color(c(theme::FG))
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .text_color(c(theme::FG_MUTED))
                        .child(tr("Hunk preview")),
                )
                .child(
                    div()
                        .px_2()
                        .pb_2()
                        .overflow_x_hidden()
                        .font_family(theme::resolve_mono_font(&self.settings.font_family, cx))
                        .children(rows),
                )
                .when(snapshot.full_diff.is_some(), |preview| {
                    preview.child(
                        Button::new("scm-full-diff")
                            .label(tr("Open full diff"))
                            .xsmall()
                            .ghost()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let patch = (this.active == Some(ix))
                                    .then(|| this.docs.get(ix))
                                    .flatten()
                                    .and_then(|doc| doc.scm_diff.as_ref())
                                    .and_then(|snapshot| snapshot.full_diff.as_deref())
                                    .map(str::to_owned);
                                if let Some(patch) = patch {
                                    this.open_scm_full_diff(patch, window, cx)
                                }
                            })),
                    )
                })
                .when(snapshot.full_diff.is_none(), |preview| {
                    preview.child(
                        div()
                            .px_2()
                            .pb_1()
                            .text_xs()
                            .text_color(c(theme::FG_MUTED))
                            .child(tr("Full diff is too large or complex to display.")),
                    )
                })
                .into_any_element(),
        )
    }

    pub(crate) fn scm_editor_is_watch_degraded(&self) -> bool {
        self.scm_editor.watch_degraded
    }

    pub(crate) fn cancel_scm_editor_diff(&mut self) {
        self.scm_editor.epoch = self.scm_editor.epoch.wrapping_add(1);
        self.scm_editor.pending = None;
        if let Some(cancel) = &self.scm_editor.active_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn reset_scm_editor_workspace(&mut self, cx: &mut gpui_kit::Context<Self>) {
        self.cancel_scm_editor_diff();
        self.scm_editor.git_dirs.clear();
        self.scm_editor.disk_stamps.clear();
        self.scm_editor.watch_degraded = false;
        for doc in &mut self.docs {
            doc.scm_diff = None;
            doc.scm_preview = None;
            doc.scm_error = None;
            if let Some(gutter) = &doc.scm_gutter {
                gutter.clear(cx);
            }
        }
        self.sync_scm_editor_watches(cx);
    }

    pub(crate) fn sync_scm_editor_watches(&mut self, cx: &mut gpui_kit::Context<Self>) {
        if self.scm_editor.watcher.is_none() {
            if let Ok((watcher, rx)) = watch::Watch::new() {
                self.scm_editor.watcher = Some(watcher);
                self.scm_editor.watch_rx = Some(rx);
            } else {
                self.scm_editor.watch_degraded = true;
            }
            if let Some(mut rx) = self.scm_editor.watch_rx.take() {
                cx.spawn(async move |this, cx| {
                    while rx.next().await.is_some() {
                        cx.background_executor()
                            .timer(Duration::from_millis(120))
                            .await;
                        while rx.try_recv().is_ok() {}
                        if this
                            .update(cx, |this, cx| {
                                if this.root.is_some()
                                    && !this.scm.refreshing
                                    && !this.scm.is_busy()
                                {
                                    this.scm_refresh(cx);
                                } else {
                                    this.invalidate_scm_editor_diffs(cx);
                                }
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                })
                .detach();
            }
        }
        let Some(watcher) = self.scm_editor.watcher.as_mut() else {
            return;
        };
        let files = self
            .active
            .and_then(|ix| self.docs.get(ix))
            .filter(|doc| !doc.read_only)
            .map(|doc| vec![doc.path.clone()])
            .unwrap_or_default();
        self.scm_editor.watch_degraded = watcher.set_paths(&files, &self.scm_editor.git_dirs);
    }

    pub(crate) fn invalidate_scm_editor_diffs(&mut self, cx: &mut gpui_kit::Context<Self>) {
        self.cancel_scm_editor_diff();
        for doc in &mut self.docs {
            doc.scm_diff = None;
            doc.scm_preview = None;
            doc.scm_error = None;
            if let Some(gutter) = &doc.scm_gutter {
                gutter.clear(cx);
            }
        }
        if let Some(ix) = self.active {
            self.schedule_scm_editor_diff(ix, cx);
        }
    }

    pub(crate) fn schedule_scm_editor_diff(&mut self, ix: usize, cx: &mut gpui_kit::Context<Self>) {
        let Some(doc) = self.docs.get(ix) else { return };
        let (Some(editor), Some(root)) = (
            doc.editor.clone(),
            self.scm.repo.clone().or_else(|| self.root.clone()),
        ) else {
            return;
        };
        if doc.read_only
            || self.wsl.is_some()
            || crate::workspace::restricted(&root)
            || watch::relative_path(&doc.path, &root).is_none()
        {
            return;
        }
        let path = doc.path.clone();
        let doc_gen = doc.gen;
        let workspace_gen = self.scm.workspace_generation;
        let rope = editor.read(cx).text().clone();
        if rope.len() > MAX_INPUT {
            if let Some(gutter) = doc.scm_gutter.clone() {
                gutter.clear(cx);
            }
            self.docs[ix].scm_diff = None;
            self.docs[ix].scm_preview = None;
            self.docs[ix].scm_error =
                Some(tr("File is too large for gutter diff (over 2 MiB).").into());
            return;
        }
        let gutter = doc.scm_gutter.clone();
        if let Some(gutter) = gutter {
            gutter.clear(cx);
        }
        self.docs[ix].scm_diff = None;
        self.docs[ix].scm_error = None;
        self.scm_editor.epoch = self.scm_editor.epoch.wrapping_add(1);
        if let Some(cancel) = &self.scm_editor.active_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.scm_editor.pending = Some(Request {
            editor,
            rope,
            path,
            root,
            doc_gen,
            workspace_gen,
            epoch: self.scm_editor.epoch,
            cancel,
        });
        if !self.scm_editor.running {
            self.run_scm_editor_worker(cx);
        }
    }

    fn run_scm_editor_worker(&mut self, cx: &mut gpui_kit::Context<Self>) {
        self.scm_editor.running = true;
        self.scm_editor.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            let request = this
                .update(cx, |this, cx| {
                    let request = this.scm_editor.pending.take();
                    this.scm_editor.active_cancel =
                        request.as_ref().map(|request| Arc::clone(&request.cancel));
                    if request.is_some() {
                        this.sync_scm_editor_watches(cx);
                    }
                    request
                })
                .ok()
                .flatten();
            let Some(request) = request else {
                _ = this.update(cx, |this, _| {
                    this.scm_editor.running = false;
                    this.scm_editor.task = None;
                    this.scm_editor.active_cancel = None;
                });
                return;
            };
            let cancel = Arc::clone(&request.cancel);
            let snapshot_cancel = Arc::clone(&cancel);
            let result = cx
                .background_spawn(async move {
                    let live = request.rope.to_string();
                    let out = snapshot_inner(
                        &request.root,
                        &request.path,
                        &live,
                        request.doc_gen,
                        Some(&snapshot_cancel),
                    );
                    (request, out)
                })
                .await;
            _ = this.update(cx, |this, cx| {
                let (request, outcome) = result;
                let ix = this.docs.iter().position(|doc| {
                    doc.path == request.path && doc.editor.as_ref() == Some(&request.editor)
                });
                let still_current = this.scm_editor.epoch == request.epoch
                    && this.scm.workspace_generation == request.workspace_gen
                    && this.active == ix
                    && ix.is_some_and(|i| this.docs[i].gen == request.doc_gen);
                if still_current {
                    if let Some(ix) = ix {
                        match outcome {
                            Ok(snapshot)
                                if snapshot.version.path == request.path
                                    && snapshot.version.worktree == request.root
                                    && snapshot.version.doc_gen == request.doc_gen =>
                            {
                                let stamp =
                                    (snapshot.version.disk_len, snapshot.version.disk_mtime);
                                if disk_stamp(&request.path).unwrap_or((0, 0)) != stamp {
                                    this.schedule_scm_editor_diff(ix, cx);
                                } else {
                                    if this.docs[ix].dirty
                                        && this
                                            .scm_editor
                                            .disk_stamps
                                            .get(&request.path)
                                            .is_some_and(|previous| *previous != stamp)
                                    {
                                        this.status = tr(
                                            "File changed on disk. Your unsaved edits are preserved.",
                                        )
                                        .into();
                                    }
                                    this.scm_editor
                                        .disk_stamps
                                        .insert(request.path.clone(), stamp);
                                    let gutter = this.docs[ix].scm_gutter.clone();
                                    this.scm_editor.git_dirs = snapshot.git_dirs.clone();
                                    this.docs[ix].scm_preview = this.docs[ix]
                                        .scm_preview
                                        .filter(|index| *index < snapshot.ranges.len());
                                    this.docs[ix].scm_error = None;
                                    this.docs[ix].scm_diff = Some(snapshot.clone());
                                    if let Some(gutter) = gutter {
                                        use gpui_kit::component::input::GutterDecoration;
                                        let marks = snapshot
                                            .ranges
                                            .iter()
                                            .map(|range| {
                                                let color = match range.kind {
                                                    crate::diff::EditKind::Added => {
                                                        crate::theme::c(crate::theme::GREEN)
                                                    }
                                                    crate::diff::EditKind::Changed => {
                                                        crate::theme::c(crate::theme::ACCENT)
                                                    }
                                                    crate::diff::EditKind::Deleted => {
                                                        crate::theme::c(crate::theme::DANGER)
                                                    }
                                                };
                                                GutterDecoration::new(range.bytes.clone())
                                                    .with_color(color)
                                            })
                                            .collect();
                                        gutter.set(marks, cx);
                                    }
                                    this.sync_scm_editor_watches(cx);
                                    cx.notify();
                                }
                            }
                            Ok(_) => {}
                            Err(ref err)
                                if !cancel.load(Ordering::Relaxed)
                                    && err == "Git state changed while reading the gutter diff" =>
                            {
                                this.schedule_scm_editor_diff(ix, cx);
                            }
                            Err(err) if !cancel.load(Ordering::Relaxed) => {
                                this.docs[ix].scm_diff = None;
                                this.docs[ix].scm_preview = None;
                                this.docs[ix].scm_error = user_gutter_error(&err).map(Into::into);
                                if let Some(gutter) = &this.docs[ix].scm_gutter {
                                    gutter.clear(cx);
                                }
                                cx.notify();
                            }
                            Err(_) => {}
                        }
                    }
                }
                if this.scm_editor.pending.is_some() {
                    this.scm_editor.active_cancel = None;
                    this.run_scm_editor_worker(cx);
                } else {
                    this.scm_editor.running = false;
                    this.scm_editor.task = None;
                    this.scm_editor.active_cancel = None;
                }
            });
        }));
    }
}

fn user_gutter_error(raw: &str) -> Option<&'static str> {
    if raw == tr("The diff is too large to preview.") {
        return Some(tr("The diff is too large to preview."));
    }
    match raw {
        "Git diff input exceeds 2 MiB" => {
            Some(tr("File is too large for gutter diff (over 2 MiB)."))
        }
        "File changes exceed the gutter diff budget" => {
            Some(tr("File changes exceed the gutter diff budget."))
        }
        "Binary files do not have a line gutter diff" => {
            Some(tr("Binary files do not have a gutter diff."))
        }
        "Symlinks do not have a gutter diff" => Some(tr("Symlinks do not have a gutter diff.")),
        "Submodules do not have a gutter diff" => Some(tr("Submodules do not have a gutter diff.")),
        "File has unmerged index stages" => {
            Some(tr("Resolve file conflicts to show the gutter diff."))
        }
        "Ignored files do not have an index gutter diff" => {
            Some(tr("Ignored files do not have a gutter diff."))
        }
        "Git gutter read timed out" => Some(tr("Git diff timed out.")),
        "File is outside the Git worktree" | "Git gutter read cancelled" => None,
        _ => Some(tr("Git diff could not be loaded.")),
    }
}

#[cfg(test)]
mod tests {
    use super::{snapshot, MAX_INPUT};
    use std::path::Path;
    use std::process::Command;

    #[test]
    fn staged_content_is_the_baseline_and_untracked_starts_empty() {
        let dir = std::env::temp_dir().join(format!(
            "tavrynecode-scm-editor-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let run = |args: &[&str]| {
            let output = Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(args)
                .env_remove("GIT_CONFIG_COUNT")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        };
        run(&["init", "-q"]);
        run(&["config", "user.email", "test@example.com"]);
        run(&["config", "user.name", "Test"]);
        std::fs::create_dir_all(dir.join("nested")).unwrap();
        let tracked = dir.join("nested").join("tracked.txt");
        std::fs::write(&tracked, "staged\n").unwrap();
        run(&["add", "nested/tracked.txt"]);
        let changed = snapshot(Path::new(&dir), &tracked, "live\n", 2).unwrap();
        assert_eq!(changed.ranges.len(), 1);
        assert_eq!(changed.previews.len(), 1);
        assert!(changed.previews[0]
            .iter()
            .any(|row| row.kind == crate::diff::PreviewKind::Deleted && row.text == "staged"));
        assert!(changed.previews[0]
            .iter()
            .any(|row| row.kind == crate::diff::PreviewKind::Added && row.text == "live"));
        std::fs::write(&tracked, "live\n").unwrap();
        let same = snapshot(Path::new(&dir), &tracked, "staged\n", 3).unwrap();
        assert!(same.ranges.is_empty());
        let untracked = dir.join("new.txt");
        std::fs::write(&untracked, "new\n").unwrap();
        let added = snapshot(Path::new(&dir), &untracked, "new\n", 0).unwrap();
        assert_eq!(added.ranges.len(), 1);
        let ignored = dir.join("ignored.txt");
        std::fs::write(dir.join(".gitignore"), "ignored.txt\n").unwrap();
        std::fs::write(&ignored, "ignored\n").unwrap();
        assert!(snapshot(Path::new(&dir), &ignored, "ignored\n", 0).is_err());
        assert!(snapshot(Path::new(&dir), &tracked, &"x".repeat(MAX_INPUT + 1), 4).is_err());
        run(&[
            "update-index",
            "--add",
            "--cacheinfo",
            "160000",
            "0123456789abcdef0123456789abcdef01234567",
            "submod",
        ]);
        assert!(snapshot(Path::new(&dir), &dir.join("submod"), "", 0).is_err());
        std::fs::create_dir_all(dir.join("submod")).unwrap();
        let nested_in_submod = dir.join("submod").join("inside.txt");
        std::fs::write(&nested_in_submod, "hello\n").unwrap();
        assert!(snapshot(Path::new(&dir), &nested_in_submod, "hello\n", 0).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn symlink_entries_are_rejected_for_gutter_diff() {
        let dir = std::env::temp_dir().join(format!(
            "tavrynecode-scm-symlink-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let run = |args: &[&str]| {
            let output = Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(args)
                .env_remove("GIT_CONFIG_COUNT")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        };
        run(&["init", "-q"]);
        let hash_out = Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["hash-object", "-w", "--stdin"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(b"target.txt");
                }
                child.wait_with_output()
            })
            .unwrap();
        assert!(hash_out.status.success());
        let oid = String::from_utf8_lossy(&hash_out.stdout).trim().to_string();
        run(&[
            "update-index",
            "--add",
            "--cacheinfo",
            "120000",
            &oid,
            "link.txt",
        ]);
        assert!(snapshot(Path::new(&dir), &dir.join("link.txt"), "target.txt", 0).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
