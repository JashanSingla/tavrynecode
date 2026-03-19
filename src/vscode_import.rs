use crate::i18n::tr;
use crate::settings::Settings;
use crate::workbench::{ImportVsCodeSettings, Workbench};
use gpui_kit::*;
use serde_json::Value;
use std::path::PathBuf;

const SOURCES: [(&str, &str); 3] = [
    ("VS Code", "Code"),
    ("Cursor", "Cursor"),
    ("VSCodium", "VSCodium"),
];

fn user_dir(folder: &str) -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?
    };
    Some(base.join(folder).join("User"))
}

/// With several editors installed, the settings.json saved last is the one the user actually uses.
fn newest_source() -> Option<(&'static str, PathBuf)> {
    SOURCES
        .iter()
        .filter_map(|&(name, folder)| {
            let file = user_dir(folder)?.join("settings.json");
            let time = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?;
            Some((time, name, file))
        })
        .max_by_key(|s| s.0)
        .map(|(_, name, file)| (name, file))
}

fn put<T>(slot: &mut T, val: Option<T>, n: &mut usize) {
    if let Some(v) = val {
        *slot = v;
        *n += 1;
    }
}

/// Copies only the keys Tavryne Code has a setting for and returns how many were taken.
fn apply(s: &mut Settings, v: &Value) -> usize {
    let num = |k: &str| v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
    let flag = |k: &str| v.get(k).and_then(Value::as_bool);
    let text = |k: &str| v.get(k).and_then(Value::as_str);
    let mut n = 0;
    put(
        &mut s.font_size,
        num("editor.fontSize").map(|x| (x as f32).clamp(8., 32.)),
        &mut n,
    );
    let family = text("editor.fontFamily").and_then(|f| {
        f.split(',')
            .map(|p| p.trim().trim_matches(['\'', '"']))
            .find(|p| !p.is_empty())
    });
    put(
        &mut s.font_family,
        family.map(|f| f.to_string().into()),
        &mut n,
    );
    let height = num("editor.lineHeight").filter(|x| *x > 0.).map(|x| {
        // VS Code reads a value under 8 as a multiplier and anything larger as pixels.
        let font = num("editor.fontSize").filter(|f| *f > 0.).unwrap_or(14.);
        let mult = if x < 8. { x } else { x / font } as f32;
        (mult.clamp(1., 2.5) * 10.).round() / 10.
    });
    put(&mut s.editor_line_height, height, &mut n);
    put(
        &mut s.tab_size,
        num("editor.tabSize").map(|x| x.clamp(1., 8.) as usize),
        &mut n,
    );
    put(
        &mut s.word_wrap,
        text("editor.wordWrap").map(|w| w != "off"),
        &mut n,
    );
    put(
        &mut s.show_whitespace,
        text("editor.renderWhitespace").map(|w| w == "all"),
        &mut n,
    );
    put(
        &mut s.auto_save,
        text("files.autoSave").map(|a| a != "off"),
        &mut n,
    );
    put(
        &mut s.line_numbers,
        text("editor.lineNumbers").map(|l| l != "off"),
        &mut n,
    );
    put(&mut s.folding, flag("editor.folding"), &mut n);
    put(
        &mut s.auto_close,
        text("editor.autoClosingBrackets").map(|a| a != "never"),
        &mut n,
    );
    put(
        &mut s.smart_indent,
        text("editor.autoIndent").map(|a| a != "none"),
        &mut n,
    );
    put(
        &mut s.cursor_padding,
        num("editor.cursorSurroundingLines").map(|x| x.clamp(0., 12.) as u32),
        &mut n,
    );
    put(
        &mut s.scroll_past_end,
        flag("editor.scrollBeyondLastLine"),
        &mut n,
    );
    put(
        &mut s.scroll_sensitivity,
        num("editor.mouseWheelScrollSensitivity").map(|x| (x as f32).clamp(0.5, 3.)),
        &mut n,
    );
    put(
        &mut s.sidebar_right,
        text("workbench.sideBar.location").map(|l| l == "right"),
        &mut n,
    );
    put(
        &mut s.show_status_bar,
        flag("workbench.statusBar.visible"),
        &mut n,
    );
    put(&mut s.show_breadcrumbs, flag("breadcrumbs.enabled"), &mut n);
    let activity = flag("workbench.activityBar.visible")
        .or_else(|| text("workbench.activityBar.location").map(|l| l != "hidden"));
    put(&mut s.show_activity_bar, activity, &mut n);
    let close = flag("workbench.editor.tabActionCloseVisibility")
        .or_else(|| text("workbench.editor.tabCloseButton").map(|b| b != "off"));
    put(&mut s.show_tab_close_button, close, &mut n);
    // An extension theme is stored as vsx:<extension>/<theme id or label>, and VS Code saves that id or label.
    let theme = text("workbench.colorTheme").and_then(|t| {
        crate::theme::all()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(t) || p.id.ends_with(&format!("/{t}")))
            .map(|p| p.id.to_string())
    });
    put(&mut s.theme, theme, &mut n);
    let icons = text("workbench.iconTheme").and_then(|t| {
        crate::ext::vsx_icons::list()
            .into_iter()
            .find(|m| m.label.eq_ignore_ascii_case(t) || m.id.rsplit(':').next() == Some(t))
            .map(|m| m.id)
    });
    put(&mut s.icon_theme, icons, &mut n);
    n
}

impl Workbench {
    pub(crate) fn on_import_vscode_settings(
        &mut self,
        _: &ImportVsCodeSettings,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((name, file)) = newest_source() else {
            self.status =
                tr("No VS Code, Cursor or VSCodium settings found on this computer.").into();
            cx.notify();
            return;
        };
        let Some(v) = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| crate::ext::vsx_theme::parse_jsonc(&t))
        else {
            self.status = crate::trf!("Could not read {path}."; path => file.display()).into();
            cx.notify();
            return;
        };
        let n = apply(&mut self.settings, &v);
        self.apply_settings(w, cx);
        self.apply_appearance(w, cx);
        self.status = if n == 0 {
            crate::trf!("{name} has no settings that Tavryne Code can use."; name => name)
        } else {
            crate::trf!("Settings imported from {name}: {n}."; name => name, n => n)
        }
        .into();
    }
}

#[cfg(test)]
mod tests {
    use super::{apply, Settings};

    #[test]
    fn maps_known_keys_and_skips_the_rest() {
        let text = r#"{
            // comments and trailing commas are allowed in VS Code's settings.json
            "editor.fontSize": 13,
            "editor.fontFamily": "'JetBrains Mono', Consolas, monospace",
            "editor.lineHeight": 26,
            "editor.tabSize": 2,
            "editor.wordWrap": "on",
            "files.autoSave": "off",
            "editor.lineNumbers": "relative",
            "editor.minimap.enabled": false,
            "telemetry.telemetryLevel": "off",
            "workbench.sideBar.location": "right",
            "workbench.colorTheme": "TavryneSky",
            "workbench.iconTheme": "material-icon-theme",
            "[python]": { "editor.tabSize": 4 },
            /* block comment */
            "editor.cursorSurroundingLines": 40,
        }"#;
        let v = crate::ext::vsx_theme::parse_jsonc(text).unwrap();
        let mut s = Settings::default();
        assert_eq!(apply(&mut s, &v), 11);
        assert_eq!(s.font_size, 13.);
        assert_eq!(s.font_family.as_ref(), "JetBrains Mono");
        assert_eq!(s.editor_line_height, 2.0);
        assert_eq!(s.tab_size, 2);
        assert!(s.word_wrap && !s.auto_save && s.line_numbers && s.sidebar_right);
        assert_eq!(s.theme, "tavryne-sky");
        assert_eq!(s.icon_theme, crate::ext::vsx_icons::MATERIAL_ID);
        assert_eq!(s.cursor_padding, 12);
    }

    #[test]
    fn unknown_theme_and_bad_values_change_nothing() {
        let v = crate::ext::vsx_theme::parse_jsonc(
            r#"{ "workbench.colorTheme": "Not Installed", "editor.fontSize": "big", "editor.lineHeight": 0 }"#,
        )
        .unwrap();
        let mut s = Settings::default();
        assert_eq!(apply(&mut s, &v), 0);
        assert_eq!(s.theme, Settings::default().theme);
        assert_eq!(s.font_size, Settings::default().font_size);
    }
}
