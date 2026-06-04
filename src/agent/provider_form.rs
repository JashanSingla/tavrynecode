use crate::{i18n::tr, theme, workbench::Workbench};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    input::InputState,
    v_flex, Disableable, Selectable, Sizable,
};
use gpui_kit::{prelude::FluentBuilder, *};
use serde_json::Value;
use std::{
    io::{Read, Write},
    ops::Range,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const MAX_BYTES: usize = 1 << 20;
const INVALID: &str = "Config is not valid JSON or JSONC.";
const CHANGED: &str = "Config changed outside this form. Close and reopen it before saving.";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Object,
    Array,
    Text,
    Number,
    Boolean,
    Null,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Object => "Object",
            Self::Array => "List",
            Self::Text => "Text",
            Self::Number => "Number",
            Self::Boolean => "Boolean",
            Self::Null => "Null",
        }
    }

    fn initial(self) -> &'static str {
        match self {
            Self::Object => "{}",
            Self::Array => "[]",
            Self::Text => "\"\"",
            Self::Number => "0",
            Self::Boolean => "false",
            Self::Null => "null",
        }
    }

    fn is_group(self) -> bool {
        matches!(self, Self::Object | Self::Array)
    }
}

struct Node {
    key: Option<String>,
    start: usize,
    value: Range<usize>,
    comma: Option<usize>,
    kind: Kind,
    children: Vec<Node>,
}

// Keep source ranges so editing one field does not reformat the file or strip comments.
struct Parser<'a> {
    text: &'a str,
    offset: usize,
    comments: bool,
}

impl Parser<'_> {
    fn byte(&self) -> Option<u8> {
        self.text.as_bytes().get(self.offset).copied()
    }

    fn trivia(&mut self) -> Option<()> {
        loop {
            while self.byte().is_some_and(|b| b.is_ascii_whitespace()) {
                self.offset += 1;
            }
            let rest = self.text.as_bytes().get(self.offset..)?;
            if self.comments && rest.starts_with(b"//") {
                self.offset += rest
                    .iter()
                    .position(|&b| matches!(b, b'\r' | b'\n'))
                    .unwrap_or(rest.len());
            } else if self.comments && rest.starts_with(b"/*") {
                self.offset += 4 + rest[2..].windows(2).position(|pair| pair == b"*/")?;
            } else {
                return Some(());
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        let start = self.offset;
        if self.byte()? != b'"' {
            return None;
        }
        self.offset += 1;
        loop {
            let b = self.byte()?;
            self.offset += 1;
            match b {
                b'\\' => self.offset += 1,
                b'"' => return serde_json::from_str(self.text.get(start..self.offset)?).ok(),
                _ => {}
            }
        }
    }

    fn value(&mut self, depth: u8) -> Option<Node> {
        if depth >= 96 {
            return None;
        }
        let start = self.offset;
        let mut children = Vec::new();
        let kind = match self.byte()? {
            b'{' | b'[' => {
                let object = self.byte() == Some(b'{');
                let close = if object { b'}' } else { b']' };
                let mut keys = std::collections::HashSet::new();
                self.offset += 1;
                self.trivia()?;
                while self.byte()? != close {
                    let entry = self.offset;
                    let key = if object {
                        let key = self.string()?;
                        if !keys.insert(key.clone()) {
                            return None;
                        }
                        self.trivia()?;
                        if self.byte()? != b':' {
                            return None;
                        }
                        self.offset += 1;
                        self.trivia()?;
                        Some(key)
                    } else {
                        None
                    };
                    let mut child = self.value(depth + 1)?;
                    child.key = key;
                    child.start = entry;
                    self.trivia()?;
                    if self.byte()? == b',' {
                        child.comma = Some(self.offset);
                        self.offset += 1;
                        self.trivia()?;
                        if !self.comments && self.byte()? == close {
                            return None;
                        }
                    } else if self.byte()? != close {
                        return None;
                    }
                    children.push(child);
                }
                self.offset += 1;
                if object {
                    Kind::Object
                } else {
                    Kind::Array
                }
            }
            b'"' => {
                self.string()?;
                Kind::Text
            }
            _ => {
                while self.byte().is_some_and(|b| {
                    !b.is_ascii_whitespace() && !matches!(b, b',' | b'}' | b']' | b'/')
                }) {
                    self.offset += 1;
                }
                match serde_json::from_str::<Value>(self.text.get(start..self.offset)?).ok()? {
                    Value::Bool(_) => Kind::Boolean,
                    Value::Number(_) => Kind::Number,
                    Value::Null => Kind::Null,
                    _ => return None,
                }
            }
        };
        Some(Node {
            key: None,
            start,
            value: start..self.offset,
            comma: None,
            kind,
            children,
        })
    }
}

fn parse(text: &str, comments: bool) -> Option<Node> {
    let mut parser = Parser {
        text,
        offset: if text.starts_with('\u{feff}') { 3 } else { 0 },
        comments,
    };
    parser.trivia()?;
    let node = parser.value(0)?;
    parser.trivia()?;
    (node.kind == Kind::Object && parser.offset == text.len()).then_some(node)
}

fn read_config(path: &Path) -> std::io::Result<String> {
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_string(&mut text)?;
    if text.len() > MAX_BYTES {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(text)
}

fn save_config(path: &Path, before: &str, text: &str) -> Result<(), &'static str> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_file_name(format!(
        ".tavrynecode-config-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&tmp)
        .map_err(|_| "Could not prepare the config file for saving.")?;
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let result = if written.is_err() {
        Err("Could not write the config file.")
    } else if read_config(path).ok().as_deref() != Some(before) {
        Err(CHANGED)
    } else {
        std::fs::rename(&tmp, path).map_err(|_| "Could not replace the config file.")
    };
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

pub(super) struct Form {
    path: PathBuf,
    disk_path: PathBuf,
    original: String,
    draft: String,
    root: Node,
    at: Vec<usize>,
    edit: Option<usize>,
    input: Entity<InputState>,
    adding: bool,
    status: Option<(&'static str, bool)>,
}

impl Form {
    fn dirty(&self) -> bool {
        self.original != self.draft || self.edit.is_some() || self.adding
    }

    fn load(
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) -> Result<Self, &'static str> {
        if !matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("json" | "jsonc")
        ) {
            return Err(
                "This file format does not have a visual editor. Session settings are under Model.",
            );
        }
        let disk_path = path
            .canonicalize()
            .map_err(|_| "Could not read the config file.")?;
        let text = read_config(&disk_path).map_err(|_| "Could not read the config file.")?;
        let root = parse(&text, Self::comments(&path)).ok_or(INVALID)?;
        Ok(Self {
            path,
            disk_path,
            original: text.clone(),
            draft: text,
            root,
            at: Vec::new(),
            edit: None,
            input: cx.new(|cx| InputState::new(window, cx)),
            adding: false,
            status: None,
        })
    }

    fn comments(path: &Path) -> bool {
        // OpenCode accepts JSONC in both its config filenames.
        matches!(
            path.file_name().and_then(|name| name.to_str()),
            Some("opencode.json" | "opencode.jsonc")
        ) || path.extension().is_some_and(|ext| ext == "jsonc")
    }

    fn group(&self) -> &Node {
        self.at
            .iter()
            .fold(&self.root, |node, &i| &node.children[i])
    }

    fn private(&self, node: &Node) -> bool {
        fn secret(node: &Node) -> bool {
            let name = node.key.as_deref().unwrap_or_default().to_ascii_lowercase();
            matches!(
                name.as_str(),
                "env" | "headers" | "authorization" | "privatekey"
            ) || [
                "apikey",
                "api_key",
                "token",
                "password",
                "secret",
                "credential",
            ]
            .iter()
            .any(|p| name.contains(p))
        }
        let mut parent = &self.root;
        for &i in &self.at {
            parent = &parent.children[i];
            if secret(parent) {
                return true;
            }
        }
        secret(node)
    }

    fn update(&mut self, next: String) -> bool {
        let Some(root) = (next.len() <= MAX_BYTES)
            .then(|| parse(&next, Self::comments(&self.path)))
            .flatten()
        else {
            self.status = Some((INVALID, true));
            return false;
        };
        self.root = root;
        self.draft = next;
        self.status = None;
        true
    }

    fn replace(&mut self, index: usize, replacement: &str) -> bool {
        let mut next = self.draft.clone();
        next.replace_range(self.group().children[index].value.clone(), replacement);
        self.update(next)
    }

    fn remove(&mut self, index: usize) {
        let group = self.group();
        let node = &group.children[index];
        let comma = node
            .comma
            .or_else(|| index.checked_sub(1).and_then(|i| group.children[i].comma));
        let mut next = self.draft.clone();
        if let Some(comma) = comma.filter(|c| *c >= node.value.end) {
            next.remove(comma);
        }
        next.replace_range(node.start..node.value.end, "");
        if let Some(comma) = comma.filter(|c| *c < node.start) {
            next.remove(comma);
        }
        self.update(next);
    }

    fn add(&mut self, key: &str, kind: Kind) -> bool {
        let group = self.group();
        let mut entry = kind.initial().to_owned();
        if group.kind == Kind::Object {
            if key.trim().is_empty() || group.children.iter().any(|n| n.key.as_deref() == Some(key))
            {
                self.status = Some(("Enter a new, unique setting name.", true));
                return false;
            }
            entry = format!("{}: {entry}", Value::String(key.into()));
        }
        let indent = "  ".repeat(self.at.len() + 1);
        let newline = if self.draft.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut next = self.draft.clone();
        next.insert_str(
            group.value.end - 1,
            &format!(
                "{newline}{indent}{entry}{newline}{}",
                "  ".repeat(self.at.len())
            ),
        );
        if let Some(last) = group.children.last().filter(|n| n.comma.is_none()) {
            next.insert(last.value.end, ',');
        }
        self.update(next)
    }
}

impl Workbench {
    pub(super) fn request_close_provider_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Ok(form)) = &mut self.agent.provider_form {
            if form.dirty() {
                self.agent.settings_tab = super::settings_modal::Tab::Config;
                form.status = Some(("Save or discard config changes before closing.", true));
                cx.notify();
                return;
            }
        }
        self.agent_close_options(window, cx);
    }

    pub(super) fn open_provider_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.agent.provider_form.is_none() {
            if let Some((_, path)) = self.provider_config_paths().into_iter().next() {
                self.load_provider_form(path, window, cx);
            }
        }
    }

    fn load_provider_form(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.agent.provider_form = Some(Form::load(path, window, cx));
        cx.notify();
    }

    fn save_provider_form(&mut self, cx: &mut Context<Self>) {
        let Some(Ok(form)) = &mut self.agent.provider_form else {
            return;
        };
        let same_target = form.path.canonicalize().ok().as_ref() == Some(&form.disk_path);
        let dirty = self.docs.iter().any(|doc| {
            doc.dirty
                && (doc.path == form.path
                    || doc.path.canonicalize().ok().as_ref() == Some(&form.disk_path))
        });
        let result = if dirty || !same_target {
            Err(CHANGED)
        } else {
            save_config(&form.disk_path, &form.original, &form.draft)
        };
        form.status = Some(match result {
            Ok(()) => {
                form.original.clone_from(&form.draft);
                ("Saved. Restart the agent to load the changes.", false)
            }
            Err(e) => (e, true),
        });
        cx.notify();
    }

    pub(super) fn render_provider_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let paths = self.provider_config_paths();
        let dirty = matches!(&self.agent.provider_form, Some(Ok(f)) if f.dirty());
        let mut body = v_flex().gap_2().min_w_0();
        let mut files = h_flex().gap_2().flex_wrap();
        let fallback = paths.first().map(|(_, path)| path.clone());
        for (scope, path) in paths {
            let active = matches!(&self.agent.provider_form, Some(Ok(f)) if f.path == path);
            files = files.child(
                Button::new(SharedString::from(format!("provider-scope-{scope}")))
                    .label(tr(scope))
                    .small()
                    .selected(active)
                    .disabled(dirty)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.load_provider_form(path.clone(), w, cx)
                    })),
            );
        }
        body = body.child(files);
        let form = match &self.agent.provider_form {
            Some(Ok(form)) => form,
            state => {
                let msg = state
                    .as_ref()
                    .and_then(|r| r.as_ref().err().copied())
                    .unwrap_or("No saved config file found. Session settings are under Model.");
                return body
                    .child(div().text_sm().child(tr(msg)))
                    .when_some(fallback, |body, path| {
                        body.child(
                            Button::new("provider-source")
                                .label(tr("Open config source"))
                                .small()
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    this.agent_close_options(w, cx);
                                    this.open_file(path.clone(), w, cx);
                                })),
                        )
                    })
                    .into_any_element();
            }
        };
        let group = form.group();
        let mut title = form
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut node = &form.root;
        for &i in &form.at {
            node = &node.children[i];
            title.push_str(" / ");
            title.push_str(&entry_name(node, i));
        }
        body = body
            .child(
                div()
                    .text_sm()
                    .text_color(theme::c(theme::FG_STRONG))
                    .child(title),
            )
            .when(!form.at.is_empty(), |body| {
                body.child(
                    Button::new("provider-back")
                        .label(tr("Back"))
                        .small()
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(Ok(form)) = &mut this.agent.provider_form {
                                form.at.pop();
                                form.adding = false;
                                form.edit = None;
                            }
                            cx.notify();
                        })),
                )
            })
            .when(group.children.is_empty(), |body| {
                body.child(div().text_sm().child(tr("No settings in this group.")))
            });
        for (index, entry) in group.children.iter().enumerate() {
            let label: SharedString = entry_name(entry, index).into();
            let editing = form.edit == Some(index);
            let is_private = form.private(entry);
            let raw = &form.draft[entry.value.clone()];
            let preview = if entry.kind.is_group() || is_private {
                tr(entry.kind.label()).to_string()
            } else {
                let text = if entry.kind == Kind::Text {
                    serde_json::from_str(raw).unwrap_or_default()
                } else {
                    raw.to_owned()
                };
                super::truncate_chars(&text, 80)
            };
            let id = |suffix| SharedString::from(format!("provider-{index}-{suffix}"));
            let mut controls = h_flex().gap_2().flex_wrap();
            if entry.kind.is_group() || matches!(entry.kind, Kind::Text | Kind::Number) {
                let kind = entry.kind;
                controls = controls.child(
                    Button::new(id("edit"))
                        .label(tr(if kind.is_group() {
                            "Open group"
                        } else {
                            "Edit"
                        }))
                        .accessibility_label(label.clone())
                        .small()
                        .disabled(editing)
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if let Some(Ok(form)) = &mut this.agent.provider_form {
                                form.adding = false;
                                form.edit = None;
                                if kind.is_group() {
                                    form.at.push(index);
                                } else {
                                    let entry = &form.group().children[index];
                                    let raw = &form.draft[entry.value.clone()];
                                    let value = if kind == Kind::Text {
                                        serde_json::from_str(raw).unwrap_or_default()
                                    } else {
                                        raw.to_owned()
                                    };
                                    form.edit = Some(index);
                                    form.input.update(cx, |s, cx| {
                                        s.set_masked(is_private, w, cx);
                                        s.set_value(value, w, cx);
                                        s.focus_handle(cx).focus(w, cx);
                                    });
                                }
                            }
                            cx.notify();
                        })),
                );
            } else if entry.kind == Kind::Boolean {
                let weak = cx.entity().downgrade();
                controls = controls.child(
                    crate::ui::McToggle::new(id("toggle"))
                        .checked(raw == "true")
                        .accessibility_label(label.clone())
                        .on_click(move |on, _, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                if let Some(Ok(form)) = &mut this.agent.provider_form {
                                    form.replace(index, if *on { "true" } else { "false" });
                                }
                                cx.notify();
                            });
                        }),
                );
            }
            controls = controls.child(
                Button::new(id("remove"))
                    .label(tr("Remove"))
                    .small()
                    .disabled(form.edit.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(Ok(form)) = &mut this.agent.provider_form {
                            form.remove(index);
                        }
                        cx.notify();
                    })),
            );
            let mut line = v_flex()
                .gap_1()
                .py_2()
                .border_b_1()
                .border_color(theme::c(theme::BORDER))
                .child(div().text_sm().child(label))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::c(theme::FG_MUTED))
                        .child(preview),
                )
                .child(controls);
            if editing {
                line = line
                    .child(crate::ui::McInput::new(&form.input).small())
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                Button::new(id("apply"))
                                    .label(tr("Apply field"))
                                    .small()
                                    .primary()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(Ok(form)) = &mut this.agent.provider_form {
                                            let value = form.input.read(cx).value().to_string();
                                            let replacement = if form.group().children[index].kind
                                                == Kind::Text
                                            {
                                                Value::String(value).to_string()
                                            } else if let Ok(Value::Number(n)) =
                                                serde_json::from_str(&value)
                                            {
                                                n.to_string()
                                            } else {
                                                form.status = Some(("Enter a valid number.", true));
                                                cx.notify();
                                                return;
                                            };
                                            if form.replace(index, &replacement) {
                                                form.edit = None;
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(id("cancel"))
                                    .label(tr("Cancel"))
                                    .small()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(Ok(form)) = &mut this.agent.provider_form {
                                            form.edit = None;
                                            form.status = None;
                                        }
                                        cx.notify();
                                    })),
                            ),
                    );
            }
            body = body.child(line);
        }
        if form.adding {
            let mut types = h_flex().gap_2().flex_wrap();
            for kind in [
                Kind::Text,
                Kind::Number,
                Kind::Boolean,
                Kind::Object,
                Kind::Array,
                Kind::Null,
            ] {
                types = types.child(
                    Button::new(SharedString::from(format!("provider-add-{}", kind.label())))
                        .label(tr(kind.label()))
                        .small()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(Ok(form)) = &mut this.agent.provider_form {
                                let key = form.input.read(cx).value().to_string();
                                if form.add(&key, kind) {
                                    form.adding = false;
                                }
                            }
                            cx.notify();
                        })),
                );
            }
            body = body.child(div().text_sm().child(tr("Choose a value type")));
            if group.kind == Kind::Object {
                body = body
                    .child(div().text_sm().child(tr("Setting name")))
                    .child(crate::ui::McInput::new(&form.input).small());
            }
            body = body.child(types).child(
                Button::new("provider-cancel-add")
                    .label(tr("Cancel"))
                    .small()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(Ok(form)) = &mut this.agent.provider_form {
                            form.adding = false;
                            form.status = None;
                        }
                        cx.notify();
                    })),
            );
        } else {
            body = body.child(
                Button::new("provider-add")
                    .label(tr("Add setting"))
                    .small()
                    .disabled(form.edit.is_some())
                    .on_click(cx.listener(|this, _, w, cx| {
                        if let Some(Ok(form)) = &mut this.agent.provider_form {
                            form.adding = true;
                            form.input.update(cx, |s, cx| {
                                s.set_masked(false, w, cx);
                                s.set_value("", w, cx);
                            });
                        }
                        cx.notify();
                    })),
            );
        }
        body = body
            .when(form.dirty(), |body| {
                body.child(div().text_sm().child(tr("Unsaved config changes")))
                    .child(
                        Button::new("provider-discard")
                            .label(tr("Discard changes"))
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(Ok(form)) = &mut this.agent.provider_form {
                                    form.at.clear();
                                    form.edit = None;
                                    form.adding = false;
                                    form.update(form.original.clone());
                                }
                                cx.notify();
                            })),
                    )
            })
            .when_some(form.status, |body, (msg, error)| {
                body.child(
                    div()
                        .text_sm()
                        .text_color(theme::c(if error { theme::DANGER } else { theme::FG }))
                        .child(tr(msg)),
                )
            })
            .child(
                Button::new("provider-save")
                    .label(tr("Save config"))
                    .small()
                    .primary()
                    .disabled(form.original == form.draft || form.edit.is_some())
                    .on_click(cx.listener(|this, _, _, cx| this.save_provider_form(cx))),
            );
        body.into_any_element()
    }
}

fn entry_name(node: &Node, index: usize) -> String {
    node.key
        .clone()
        .unwrap_or_else(|| format!("#{}", index + 1))
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn locates_nested_jsonc_values_without_counting_comments_or_escaped_quotes() {
        let input = "\u{feff}{/*setup*/\"providers\":{\"id\":{\"url\":\"https://host/\\\"x\",},},// model\r\n\"ok\":true}";
        let root = parse(input, true).unwrap();
        let url = &root.children[0].children[0].children[0];
        assert_eq!(&input[url.value.clone()], r#""https://host/\"x""#);
        let mut changed = input.to_string();
        changed.replace_range(url.value.clone(), "\"https://other/\"");
        assert!(changed.contains("/*setup*/") && changed.contains("// model\r\n"));
        assert!(parse(&changed, true).is_some());
        assert!(parse(input, false).is_none());
    }

    #[test]
    fn rejects_invalid_objects_instead_of_guessing() {
        for bad in [
            r#"{"a":1,"a":2}"#,
            r#"{"a":}"#,
            r#"{"a":1} trailing"#,
            r#"{"a":1,}"#,
        ] {
            assert!(parse(bad, false).is_none());
        }
    }

    #[test]
    fn saving_replaces_only_the_expected_version() {
        let dir = std::env::temp_dir().join(format!("tavrynecode-form-save-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("opencode.jsonc");
        let original = "{\r\n  // keep this\r\n  \"model\": \"old\"\r\n}\r\n";
        let edited = original.replace("\"old\"", "\"new\"");
        std::fs::write(&path, original).unwrap();
        assert_eq!(super::save_config(&path, original, &edited), Ok(()));
        assert_eq!(
            super::save_config(&path, original, "{}"),
            Err(super::CHANGED)
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
