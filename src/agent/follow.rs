use crate::core;
use crate::workbench::Workbench;
use gpui_kit::component::input::Position;
use gpui_kit::*;
use std::path::PathBuf;
use std::time::Duration;

const HANDS_OFF: Duration = Duration::from_secs(4);

impl Workbench {
    pub(crate) fn agent_follow_edit(&mut self, p: PathBuf) {
        if !self.settings.agent_follow_edits || self.agent.bg {
            return;
        }
        self.agent.follow_q.retain(|x| *x != p);
        self.agent.follow_q.push(p);
    }

    pub(crate) fn apply_agent_follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.agent.follow_q.pop() else {
            return;
        };
        self.agent.follow_q.clear();
        if self
            .active
            .is_some_and(|a| self.docs[a].dirty && self.docs[a].path != p)
            || self.agent.user_nav.is_some_and(|t| t.elapsed() < HANDS_OFF)
        {
            return;
        }
        let Ok(f) = core::read_text(&p) else { return };
        let open = self.docs.iter().position(|d| d.path == p);
        let before = match open {
            Some(ix) if self.docs[ix].dirty || self.docs[ix].image.is_some() => return,
            Some(ix) => self.docs[ix].text(cx),
            None if self.agent_full => return,
            None => match self.agent.changes.iter().find(|ch| ch.path == p) {
                Some(ch) => ch.before.clone().unwrap_or_default(),
                None => return,
            },
        };
        if !self.agent_full {
            let had = window.focused(cx);
            match open {
                Some(ix) => self.activate(ix, window, cx),
                None => self.open_file_now(p.clone(), window, cx),
            }
            if let Some(h) = had.filter(|h| {
                !self
                    .docs
                    .iter()
                    .any(|d| d.editor.as_ref().is_some_and(|e| e.focus_handle(cx) == *h))
            }) {
                h.focus(window, cx);
            }
        }
        let Some(ix) = self.docs.iter().position(|d| d.path == p) else {
            return;
        };
        let Some(ed) = self.ensure_doc_editor(ix, window, cx) else {
            return;
        };
        self.agent.reloads.retain(|x| *x != p);
        self.docs[ix].crlf = f.crlf;
        if before == f.text {
            return;
        }
        let line = crate::diff::first_changed_line(&before, &f.text)
            .unwrap_or_else(|| ed.read(cx).cursor_position().line);
        ed.update(cx, |s, cx| {
            s.set_value(f.text, window, cx);
            s.set_cursor_position(Position::new(line, 0), window, cx);
        });
        cx.notify();
    }
}
