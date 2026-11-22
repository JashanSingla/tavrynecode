//! Small rendering and platform helpers shared by the UI modules.

use std::path::Path;
use std::process::Command;

use tavryne_theme::Color;

/// Whether the egui keyboard focus belongs to a text-edit widget.
///
/// `Context::wants_keyboard_input()` is true for every focused widget, including
/// buttons, tabs and Welcome rows. Terminal and editor input must only yield to
/// actual text surfaces, so this checks the focused widget for a persisted
/// [`egui::widgets::text_edit::TextEditState`].
pub fn text_edit_focused(ctx: &egui::Context) -> bool {
    let focused = ctx.memory(|memory| memory.focused());
    focused.is_some_and(|id| egui::widgets::text_edit::TextEditState::load(ctx, id).is_some())
}

/// Convert a theme colour to an egui colour.
pub fn color32(color: Color) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

/// A translucent version of a theme colour.
pub fn color32_alpha(color: Color, alpha: u8) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, alpha)
}

/// Lighten or darken a colour by a factor.
pub fn shade(color: egui::Color32, factor: f32) -> egui::Color32 {
    let scale = |value: u8| -> u8 { (f32::from(value) * factor).clamp(0.0, 255.0) as u8 };
    egui::Color32::from_rgba_unmultiplied(
        scale(color.r()),
        scale(color.g()),
        scale(color.b()),
        color.a(),
    )
}

/// Format a path relative to a root, falling back to the file name.
pub fn relative_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// Truncate text from the middle so both ends remain visible.
pub fn truncate_middle(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_string();
    }
    if max_chars < 5 {
        return truncate_end(text, max_chars);
    }
    let keep = max_chars - 1;
    let head = keep / 2;
    let tail = keep - head;
    let mut out = String::with_capacity(max_chars);
    out.extend(&chars[..head]);
    out.push('\u{2026}');
    out.extend(&chars[chars.len() - tail..]);
    out
}

/// Truncate text at the end with an ellipsis.
///
/// Missing characters are replaced by a single `…`, which keeps a narrow
/// sidebar from wrapping labels or cutting a word in half.
pub fn truncate_end(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars || max_chars == 0 {
        return text.to_string();
    }
    if max_chars == 1 {
        return "\u{2026}".to_string();
    }
    let mut out: String = chars[..max_chars - 1].iter().collect();
    out.push('\u{2026}');
    out
}

/// Split a command-line argument string, honouring single and double quotes
/// and backslash escapes.
///
/// CodeRun forwards arguments unchanged, so the UI only needs to decide where
/// one argument ends and the next begins.
pub fn split_arguments(input: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut started = false;

    for ch in input.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            started = true;
            continue;
        }
        match quote {
            Some(active) if ch == active => {
                quote = None;
                started = true;
            }
            Some(_) if ch == '\\' => escaped = true,
            Some(_) => current.push(ch),
            None if ch == '\\' => escaped = true,
            None if ch == '\'' || ch == '"' => {
                quote = Some(ch);
                started = true;
            }
            None if ch.is_whitespace() => {
                if started {
                    arguments.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            None => {
                current.push(ch);
                started = true;
            }
        }
    }

    if escaped {
        current.push('\\');
    }
    if started {
        arguments.push(current);
    }
    arguments
}

/// Open a URL or file with the platform's default handler.
pub fn open_external(target: &str) {
    #[cfg(target_os = "windows")]
    let result = Command::new("cmd")
        .args(["/C", "start", "", target])
        .spawn();

    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(target).spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let result = Command::new("xdg-open").arg(target).spawn();

    if let Err(error) = result {
        log::warn!("could not open {target}: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_arguments() {
        assert_eq!(
            split_arguments(r#"one "two three" 'four five'"#),
            vec!["one", "two three", "four five"]
        );
        assert_eq!(split_arguments(r#"a\ b c"#), vec!["a b", "c"]);
        assert!(split_arguments("   ").is_empty());
    }

    #[test]
    fn truncates_in_the_middle() {
        assert_eq!(truncate_middle("short", 10), "short");
        assert_eq!(truncate_middle("abcdefghijklmnop", 9), "abcd\u{2026}mnop");
    }

    #[test]
    fn truncates_at_the_end() {
        assert_eq!(truncate_end("short", 10), "short");
        assert_eq!(truncate_end("abcdefghij", 5), "abcd\u{2026}");
        assert_eq!(truncate_end("abc", 0), "abc");
    }

    #[test]
    fn truncates_in_the_middle_at_small_widths() {
        assert_eq!(truncate_middle("abcdef", 4), "abc\u{2026}");
        assert_eq!(truncate_middle("abcdef", 1), "\u{2026}");
    }
}
