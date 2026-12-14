use crate::i18n::tr;
use crate::theme::{self, c};
use crate::workbench::{AddFolderToWorkspace, TrustFolder, UntrustFolder, Workbench};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex, v_flex, Icon, IconName, Sizable,
};
use gpui_kit::{prelude::FluentBuilder, *};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

#[derive(Default)]
pub(crate) struct Workspace {
    pub extra: Vec<PathBuf>,
    pub ask: Option<Vec<PathBuf>>,
    pub ask_closing: Option<(Vec<PathBuf>, u64)>,
    pub ask_seq: u64,
}

const TRUST_FILE: &str = "trusted-folders.json";
static TRUSTED: Mutex<Option<Vec<PathBuf>>> = Mutex::new(None);
// Open roots that are not trusted; Git, venv, task and agent launchers check this before running.
static RESTRICTED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn trust_parts(path: &Path, windows: bool) -> Vec<String> {
    let raw = path.to_string_lossy();
    let raw = if windows {
        match raw.strip_prefix(r"\\?\UNC\") {
            Some(unc) => format!(r"\\{unc}"),
            None => raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string(),
        }
    } else {
        raw.into_owned()
    };
    // The drive or UNC marker stays first so `..` cannot climb out of it.
    let mut parts = Vec::new();
    if windows && (raw.starts_with(r"\\") || raw.starts_with("//")) {
        parts.push(r"\\".to_string());
    }
    let floor = parts.len() + usize::from(windows);
    for part in raw.split(|c| c == '/' || (windows && c == '\\')) {
        match part {
            "" | "." => {}
            ".." => {
                if parts.len() > floor {
                    parts.pop();
                }
            }
            p if windows => parts.push(p.to_lowercase()),
            p => parts.push(p.to_string()),
        }
    }
    parts
}

fn covers_in(parent: &Path, path: &Path, windows: bool) -> bool {
    let parent = trust_parts(parent, windows);
    !parent.is_empty() && trust_parts(path, windows).starts_with(&parent)
}

fn covers(parent: &Path, path: &Path) -> bool {
    covers_in(parent, path, cfg!(windows))
}

fn trust_in(list: &mut Vec<PathBuf>, path: &Path, windows: bool) {
    if !list.iter().any(|t| covers_in(t, path, windows)) {
        list.retain(|t| !covers_in(path, t, windows));
        list.push(path.to_path_buf());
    }
}

/// Drops `path` and everything under it; returns a trusted parent that still covers it.
fn untrust_in(list: &mut Vec<PathBuf>, path: &Path, windows: bool) -> Option<PathBuf> {
    list.retain(|t| !covers_in(path, t, windows));
    list.iter().find(|t| covers_in(t, path, windows)).cloned()
}

fn with_trusted<R>(f: impl FnOnce(&mut Vec<PathBuf>) -> R) -> R {
    let mut slot = TRUSTED.lock().unwrap_or_else(PoisonError::into_inner);
    f(slot.get_or_insert_with(load_trusted))
}

fn load_trusted() -> Vec<PathBuf> {
    if crate::settings::config_dir().join(TRUST_FILE).is_file() {
        return crate::settings::load_json(TRUST_FILE);
    }
    // First start with Restricted Mode: folders already in Open Recent or the last session stay trusted.
    let session = crate::settings::Session::load();
    let list: Vec<PathBuf> = crate::menubar::RecentStore::load()
        .folders
        .into_iter()
        .chain(session.root)
        .chain(session.extra)
        .collect();
    crate::settings::save_json(TRUST_FILE, &list);
    list
}

pub(crate) fn restricted(path: &Path) -> bool {
    RESTRICTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|r| covers(r, path))
}

pub(crate) fn note_roots(roots: &[PathBuf]) {
    for root in roots {
        if !with_trusted(|list| list.iter().any(|t| covers(t, root))) {
            let mut restricted = RESTRICTED.lock().unwrap_or_else(PoisonError::into_inner);
            if !restricted.contains(root) {
                restricted.push(root.clone());
            }
        }
    }
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

pub(crate) fn rel_display_for(full: &str, roots: &[PathBuf], multi: bool) -> String {
    for r in roots {
        let rs = r.to_string_lossy();
        if let Some(rest) = full.strip_prefix(rs.as_ref()) {
            if rest.is_empty() || rest.starts_with(['\\', '/']) {
                let rest = rest.trim_start_matches(['\\', '/']);
                return if multi { format!("{}\\{rest}", name_of(r)) } else { rest.to_string() };
            }
        }
    }
    full.to_string()
}

impl Workbench {
    pub(crate) fn roots(&self) -> Vec<PathBuf> {
        self.root.iter().cloned().chain(self.workspace.extra.iter().cloned()).collect()
    }

    pub(crate) fn rel_display(&self, full: &str) -> String {
        rel_display_for(full, &self.roots(), !self.workspace.extra.is_empty())
    }

    pub(crate) fn restricted_roots(&self) -> Vec<PathBuf> {
        self.roots().into_iter().filter(|r| restricted(r)).collect()
    }

    pub(crate) fn set_workspace_trust(&mut self, trust: bool, cx: &mut Context<Self>) {
        let roots = self.roots();
        if roots.is_empty() {
            self.status = tr("Open a folder first.").into();
            cx.notify();
            return;
        }
        let mut kept = None;
        for root in &roots {
            let parent = with_trusted(|list| {
                let parent = if trust {
                    trust_in(list, root, cfg!(windows));
                    None
                } else {
                    untrust_in(list, root, cfg!(windows))
                };
                crate::settings::save_json(TRUST_FILE, list);
                parent
            });
            kept = kept.or(parent);
        }
        let name = self.root.as_deref().map(name_of).unwrap_or_default();
        if trust {
            RESTRICTED
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|r| !roots.iter().any(|t| covers(t, r)));
            self.status = crate::trf!("Trusted {name}. Git, project tasks, the project's Python and the agent can run here."; name => name).into();
        } else {
            note_roots(&roots);
            self.status = match kept {
                Some(parent) => crate::trf!("{name} is still trusted because {parent} is trusted."; name => name, parent => parent.display()),
                None => crate::trf!("{name} is in Restricted Mode now. Processes already running keep running."; name => name),
            }
            .into();
            self.scm_reset_workspace();
            self.reset_scm_editor_workspace(cx);
        }
        self.detect_python(cx);
        self.scm_refresh(cx);
        cx.notify();
    }

    pub(crate) fn on_trust_folder(
        &mut self,
        _: &TrustFolder,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_workspace_trust(true, cx);
    }

    pub(crate) fn on_untrust_folder(
        &mut self,
        _: &UntrustFolder,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_workspace_trust(false, cx);
    }

    pub(crate) fn render_trust_banner(&self, cx: &mut Context<Self>) -> AnyElement {
        v_flex()
            .id("trust-banner")
            .m_2()
            .p_2()
            .gap_1p5()
            .rounded(px(6.))
            .border_1()
            .border_color(c(theme::BORDER_STRONG))
            .bg(c(theme::BG_ELEVATED))
            .text_xs()
            .child(
                div()
                    .text_color(c(theme::WARN))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Restricted Mode")),
            )
            .child(
                div()
                    .text_color(c(theme::FG_MUTED))
                    .child(tr("Git, project tasks, the project's Python and the agent stay off here until you trust this folder.")),
            )
            .child(h_flex().child(self.action_button(
                "trust-folder",
                tr("Trust folder"),
                crate::ui::Kind::Primary,
                cx,
                |this, _, cx| this.set_workspace_trust(true, cx),
            )))
            .into_any_element()
    }

    pub(crate) fn on_add_folder_to_workspace(&mut self, _: &AddFolderToWorkspace, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Add Folder to Workspace".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let dirs = paths.await.ok()?.ok()??;
            if dirs.is_empty() {
                return None;
            }
            this.update(cx, |this, cx| {
                if this.root.is_none() {
                    let mut it = dirs.into_iter();
                    if let Some(first) = it.next() {
                        this.open_folder(first, cx);
                    }
                    this.add_folders(it.collect(), cx);
                } else {
                    this.add_folders(dirs, cx);
                }
            })
            .ok()
        })
        .detach();
    }

    pub(crate) fn on_drop_paths(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        let (dirs, files): (Vec<PathBuf>, Vec<PathBuf>) = paths.paths().iter().cloned().partition(|p| p.is_dir());
        for f in files.into_iter().filter(|f| f.is_file()) {
            self.open_file(f, window, cx);
        }
        if dirs.is_empty() {
            return;
        }
        if self.root.is_none() {
            let mut it = dirs.into_iter();
            if let Some(first) = it.next() {
                self.open_folder(first, cx);
            }
            self.add_folders(it.collect(), cx);
        } else {
            self.workspace.ask_closing = None;
            self.workspace.ask_seq = self.workspace.ask_seq.wrapping_add(1);
            self.workspace.ask = Some(dirs);
            self.drop_focus.focus(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn add_folders(&mut self, dirs: Vec<PathBuf>, cx: &mut Context<Self>) {
        note_roots(&dirs);
        let was_single = self.workspace.extra.is_empty();
        let mut added_ids = Vec::new();
        for d in dirs {
            if self.root.as_ref() != Some(&d) && !self.workspace.extra.contains(&d) {
                let id = d.to_string_lossy().into_owned();
                self.expanded.insert(id.clone());
                added_ids.push(id);
                self.workspace.extra.push(d);
            }
        }
        let added = added_ids.len();
        if added > 0 {
            if was_single {
                if let Some(r) = &self.root {
                    self.expanded.insert(r.to_string_lossy().into_owned());
                }
            }
            self.sidebar_open = true;
            self.view = crate::workbench::SideView::Explorer;
            self.explorer.bump_workspace_anim(added_ids);
            self.status = crate::trf!(
                "Added {n} to the workspace";
                n => if added == 1 { tr("1 folder").to_string() } else { crate::trf!("{n} folders"; n => added) }
            )
            .into();
            self.refresh_tree(cx);
            self.sync_local_server_policy();
            self.save_session(cx);
        }
        cx.notify();
    }

    fn switch_to(&mut self, dirs: Vec<PathBuf>, cx: &mut Context<Self>) {
        let mut it = dirs.into_iter();
        let Some(first) = it.next() else { return };
        self.workspace.extra.clear();
        let extras: Vec<PathBuf> = it.collect();
        self.workspace.extra.extend(extras.clone());
        self.open_folder(first.clone(), cx);
        if !extras.is_empty() {
            self.expanded.insert(first.to_string_lossy().into_owned());
            for d in &extras {
                self.expanded.insert(d.to_string_lossy().into_owned());
            }
        }
    }

    pub(crate) fn remove_folder(&mut self, path: &Path, cx: &mut Context<Self>) {
        let before = self.workspace.extra.len();
        self.workspace.extra.retain(|p| p != path);
        if self.workspace.extra.len() != before {
            let prefix = path.to_string_lossy().into_owned();
            self.expanded.retain(|e| e != &prefix && !e.starts_with(&format!("{prefix}\\")) && !e.starts_with(&format!("{prefix}/")));
            self.explorer.bump_workspace_anim(Vec::new());
            self.status = crate::trf!("Removed {name} from the workspace"; name => name_of(path)).into();
            self.refresh_tree(cx);
            self.sync_local_server_policy();
            self.save_session(cx);
            cx.notify();
        }
    }

    fn answer_drop(&mut self, add: Option<bool>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dirs) = self.workspace.ask.take() else { return };
        if !cx.reduce_motion() {
            self.workspace.ask_seq = self.workspace.ask_seq.wrapping_add(1);
            let seq = self.workspace.ask_seq;
            self.workspace.ask_closing = Some((dirs.clone(), seq));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(145)).await;
                _ = this.update(cx, |this, cx| {
                    if this.workspace.ask_closing.as_ref().is_some_and(|(_, s)| *s == seq) {
                        this.workspace.ask_closing = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        match add {
            Some(true) => self.add_folders(dirs, cx),
            Some(false) => self.switch_to(dirs, cx),
            None => {}
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn render_drop_hint(&self) -> impl IntoElement {
        div()
            .id("drop-hint")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .opacity(0.)
            .flex()
            .items_center()
            .justify_center()
            .border_2()
            .border_color(c(theme::ACCENT))
            .bg(c(theme::BG_EDITOR).opacity(0.85))
            .drag_over::<ExternalPaths>(|s, _, _, _| s.opacity(1.))
            .child(
                v_flex()
                    .items_center()
                    .gap_2()
                    .text_color(c(theme::FG_STRONG))
                    .child(Icon::new(IconName::FolderOpen).size(theme::u(28.)).text_color(c(theme::ACCENT)))
                    .child(div().text_sm().child(tr("Drop folders to open them, or files to edit them"))),
            )
    }

    pub(crate) fn render_drop_ask(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (dirs, closing, seq) = match (&self.workspace.ask, &self.workspace.ask_closing) {
            (Some(d), _) => (d, false, self.workspace.ask_seq),
            (None, Some((d, s))) => (d, true, *s),
            (None, None) => return None,
        };
        let what = match dirs.as_slice() {
            [one] => name_of(one),
            many => crate::trf!("{n} folders"; n => many.len()),
        };
        let current = self.root.as_deref().map(name_of).unwrap_or_default();
        let motion = !cx.reduce_motion();
        let dur = Duration::from_millis(if closing { 140 } else { 180 });
        let body = if dirs.len() == 1 {
            crate::trf!(
                "Keep {current} open and add {what} next to it, or close {current} and work in {what}.";
                current => current,
                what => what
            )
        } else {
            crate::trf!(
                "Keep {current} open and add them next to it, or close {current} and work in them.";
                current => current
            )
        };
        let scrim = div()
            .id("drop-scrim")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .bg(gpui_kit::black().opacity(0.38))
            .when(!closing, |d| {
                d.on_mouse_down(MouseButton::Left, cx.listener(|this, _, w, cx| this.answer_drop(None, w, cx)))
            });
        let scrim_el = if motion {
            scrim
                .with_animation(
                    SharedString::from(format!("drop-scrim-{closing}-{seq}")),
                    Animation::new(dur).with_easing(ease_out_quint()),
                    move |d, t| d.opacity(if closing { 1. - t } else { t }),
                )
                .into_any_element()
        } else {
            scrim.into_any_element()
        };

        let card = v_flex()
            .id("drop-ask")
            .occlude()
            .track_focus(&self.drop_focus)
            .w(theme::u(440.))
            .max_w(relative(0.92))
            .p_4()
            .gap_3()
            .rounded(px(8.))
            .border_1()
            .border_color(c(theme::BORDER_STRONG))
            .bg(gpui_kit::Hsla::from(rgb(theme::palette().swatches()[1])))
            .shadow_lg()
            .when(!closing, |d| {
                d.on_key_down(cx.listener(|this, ev: &KeyDownEvent, w, cx| match ev.keystroke.key.as_str() {
                    "escape" => this.answer_drop(None, w, cx),
                    "enter" => this.answer_drop(Some(true), w, cx),
                    _ => {}
                }))
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(IconName::FolderOpen).size(theme::u(16.)).text_color(c(theme::ACCENT)))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(c(theme::FG_STRONG))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(crate::trf!("Open {what}"; what => what)),
                    ),
            )
            .child(div().text_sm().text_color(c(theme::FG_MUTED)).child(body))
            .child(
                h_flex()
                    .gap_2()
                    .pt_1()
                    .child(
                        Button::new("drop-add")
                            .label(tr("Add to workspace"))
                            .small()
                            .primary()
                            .on_click(cx.listener(|this, _, w, cx| this.answer_drop(Some(true), w, cx))),
                    )
                    .child(
                        Button::new("drop-switch")
                            .label(tr("Switch to it"))
                            .small()
                            .on_click(cx.listener(|this, _, w, cx| this.answer_drop(Some(false), w, cx))),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("drop-cancel")
                            .label(tr("Cancel"))
                            .small()
                            .ghost()
                            .on_click(cx.listener(|this, _, w, cx| this.answer_drop(None, w, cx))),
                    ),
            );

        let card_el = if motion {
            card.with_animation(
                SharedString::from(format!("drop-ask-{closing}-{seq}")),
                Animation::new(dur).with_easing(ease_out_quint()),
                move |d, t| {
                    let a = if closing { 1. - t } else { t };
                    let y = if closing { t * 8. } else { (1. - t) * 10. };
                    d.opacity(a).mt(px(y))
                },
            )
            .into_any_element()
        } else {
            card.into_any_element()
        };

        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(scrim_el)
                .child(div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(card_el))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{covers_in, trust_in, untrust_in};
    use std::path::{Path, PathBuf};

    fn unix(parent: &str, path: &str) -> bool {
        covers_in(Path::new(parent), Path::new(path), false)
    }

    fn win(parent: &str, path: &str) -> bool {
        covers_in(Path::new(parent), Path::new(path), true)
    }

    #[test]
    fn trusting_a_folder_covers_itself_and_children_only() {
        assert!(unix("/home/me/proj", "/home/me/proj"));
        assert!(unix("/home/me/proj", "/home/me/proj/src/deep"));
        assert!(!unix("/home/me/proj", "/home/me/project"));
        assert!(!unix("/home/me/proj/src", "/home/me/proj"));
        assert!(!unix("", "/home/me/proj"));
    }

    #[test]
    fn paths_are_normalized_before_comparing() {
        assert!(unix("/home/me/proj/", "/home/me/./proj/src/"));
        assert!(!unix("/home/me/proj", "/home/me/proj/../evil"));
        assert!(unix("/home/me", "/home/me/proj/../evil"));
        assert!(unix("/home/me", "/home/me/a/../proj"));
        assert!(!unix("/home/me/b", r"/home/me/b\..\c"));
        assert!(unix("/home/me", r"/home/me/b\c"));
        assert!(win(r"\\?\C:\Work\Proj", r"C:\Work\Proj\src"));
        assert!(win(
            r"\\?\UNC\wsl.localhost\Ubuntu\home",
            r"\\wsl.localhost\Ubuntu\home\p"
        ));
        assert!(!win(r"C:\Work", r"\\server\Work"));
        assert!(!win(r"C:\Work", r"C:\..\D\Work"));
    }

    #[test]
    fn case_folds_only_on_windows() {
        assert!(win(r"C:\Users\Me\Proj", "c:/users/me/proj/src"));
        assert!(win(r"C:\Users\ÄNNE", r"c:\users\änne\x"));
        assert!(!unix("/home/Me/proj", "/home/me/proj"));
    }

    #[test]
    fn trust_list_merges_children_and_untrust_reports_parent() {
        let mut list: Vec<PathBuf> = vec!["/w/a/one".into(), "/w/b".into()];
        trust_in(&mut list, Path::new("/w/a"), false);
        assert_eq!(list, [PathBuf::from("/w/b"), PathBuf::from("/w/a")]);
        trust_in(&mut list, Path::new("/w/a/two"), false);
        assert_eq!(list.len(), 2);
        assert_eq!(
            untrust_in(&mut list, Path::new("/w/a/two"), false),
            Some(PathBuf::from("/w/a"))
        );
        assert_eq!(untrust_in(&mut list, Path::new("/w/a"), false), None);
        assert_eq!(list, [PathBuf::from("/w/b")]);
    }
}
