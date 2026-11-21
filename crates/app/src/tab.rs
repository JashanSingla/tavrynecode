use std::path::{Path, PathBuf};

use tavryne_buffer::{Document, EditKind, diff_text};
use tavryne_config::{LineEndingSetting, Settings};
use tavryne_editor::Editor;
use tavryne_indent::{LanguageProfile, language_profile, profile_for_path};
use tavryne_syntax::{Language, SyntaxHighlighter, TokenSpan};

use crate::state::TabId;

/// Documents larger than this are rendered without syntax highlighting.
///
/// Syntect walks the whole document, so highlighting a multi-megabyte file
/// can block the UI thread for seconds. Plain text is a better trade-off than
/// a window the desktop marks as "not responding".
const MAX_HIGHLIGHT_CHARS: usize = 1_500_000;

/// One open document plus its syntax state.
///
/// The tab owns the only [`Editor`] for the document. The UI renders snapshots
/// from this type and routes every edit back through it.
pub struct Tab {
    id: TabId,
    editor: Editor,
    highlighter: SyntaxHighlighter,
    language: Language,
    highlighted_revision: u64,
    untitled_number: Option<u32>,
}

impl Tab {
    pub fn open(
        id: TabId,
        path: impl AsRef<Path>,
        settings: &Settings,
    ) -> Result<Self, tavryne_buffer::DocumentError> {
        let path = path.as_ref();
        let document = Document::open(path)?;
        Ok(Self::from_document(
            id,
            document,
            Language::from_path(path),
            profile_for_path(path),
            None,
            settings,
        ))
    }

    pub fn untitled(id: TabId, number: u32, settings: &Settings) -> Self {
        let mut document = Document::new("");
        match settings.editor.line_ending {
            LineEndingSetting::Auto => {}
            LineEndingSetting::Lf => document.set_line_ending(tavryne_buffer::LineEnding::Lf),
            LineEndingSetting::Crlf => document.set_line_ending(tavryne_buffer::LineEnding::CrLf),
        }
        Self::from_document(
            id,
            document,
            Language::PlainText,
            LanguageProfile::PLAIN,
            Some(number),
            settings,
        )
    }

    fn from_document(
        id: TabId,
        document: Document,
        language: Language,
        profile: LanguageProfile,
        untitled_number: Option<u32>,
        settings: &Settings,
    ) -> Self {
        let mut editor = Editor::with_options(document, profile, settings.editor.indent_options());
        editor.set_settings(settings.editor.engine_settings());
        let mut tab = Self {
            id,
            editor,
            highlighter: SyntaxHighlighter::new(language),
            language,
            highlighted_revision: u64::MAX,
            untitled_number,
        };
        tab.refresh_highlighting();
        tab
    }

    pub fn id(&self) -> TabId {
        self.id
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn editor_mut(&mut self) -> &mut Editor {
        &mut self.editor
    }

    pub fn highlighter(&self) -> &SyntaxHighlighter {
        &self.highlighter
    }

    pub fn spans(&self, line: usize) -> &[TokenSpan] {
        self.highlighter.spans(line)
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn path(&self) -> Option<&Path> {
        self.editor.path()
    }

    pub fn untitled_number(&self) -> Option<u32> {
        self.untitled_number
    }

    pub fn title(&self) -> String {
        match self.path().and_then(Path::file_name) {
            Some(name) => name.to_string_lossy().into_owned(),
            None => match self.untitled_number {
                Some(number) => format!("Untitled-{number}"),
                None => "Untitled".to_string(),
            },
        }
    }

    /// Full path for tooltips and window titles.
    pub fn display_path(&self) -> String {
        self.path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| self.title())
    }

    pub fn is_dirty(&self) -> bool {
        self.editor.is_dirty()
    }

    pub fn revision(&self) -> u64 {
        self.editor.revision()
    }

    pub fn line_count(&self) -> usize {
        self.editor.line_count()
    }

    pub fn line_text(&self, line: usize) -> String {
        self.editor.line_text(line)
    }

    pub fn cursor_status(&self) -> (usize, usize, usize, usize) {
        let cursor = self.editor.primary_cursor();
        let (line, column) = self.editor.document().line_col(cursor.position());
        (
            line + 1,
            column + 1,
            self.editor.selection().len(),
            self.editor.cursor_count(),
        )
    }

    pub fn set_cursor_line_col(&mut self, line: usize, column: usize) {
        let line = line.min(self.editor.line_count().saturating_sub(1));
        let start = self.editor.document().line_start(line);
        let width = self.editor.document().line_len_chars(line);
        self.editor.set_cursor(start + column.min(width));
        self.editor.scroll_to_cursor();
    }

    /// Re-highlight from the first line changed since the last refresh.
    ///
    /// Returns `true` when the highlighter actually ran. The call is cheap when
    /// the document revision is unchanged, so the UI can call it every frame.
    pub fn refresh_highlighting(&mut self) -> bool {
        let revision = self.editor.revision();
        if revision == self.highlighted_revision {
            return false;
        }
        if self.editor.document().len_chars() > MAX_HIGHLIGHT_CHARS {
            self.highlighted_revision = revision;
            return false;
        }
        let dirty_from = self.editor.document_mut().take_dirty_from().unwrap_or(0);
        let text = self.editor.text();
        self.highlighter.update(&text, dirty_from);
        self.highlighted_revision = revision;
        true
    }

    pub fn apply_settings(&mut self, settings: &Settings) {
        self.editor.set_settings(settings.editor.engine_settings());
        self.editor
            .set_indent_options(settings.editor.indent_options());
    }

    /// Apply save-time policies (line endings, trailing whitespace, final
    /// newline) before writing. The resulting change stays in the undo history.
    pub fn prepare_for_save(
        &mut self,
        settings: &Settings,
    ) -> Result<bool, tavryne_buffer::DocumentError> {
        match settings.editor.line_ending {
            LineEndingSetting::Auto => {}
            LineEndingSetting::Lf => {
                self.editor
                    .document_mut()
                    .set_line_ending(tavryne_buffer::LineEnding::Lf);
            }
            LineEndingSetting::Crlf => {
                self.editor
                    .document_mut()
                    .set_line_ending(tavryne_buffer::LineEnding::CrLf);
            }
        }

        let old = self.editor.document().text();
        let new = tidy_text(
            &old,
            settings.editor.trim_trailing_whitespace,
            settings.editor.insert_final_newline,
            self.editor.document().line_ending().as_str(),
        );
        if old == new {
            return Ok(false);
        }
        let Some(edit) = diff_text(&old, &new) else {
            return Ok(false);
        };
        self.editor
            .document_mut()
            .apply_edits([edit], EditKind::Other)?;
        self.refresh_highlighting();
        Ok(true)
    }

    pub fn save(&mut self, settings: &Settings) -> Result<PathBuf, tavryne_buffer::DocumentError> {
        self.prepare_for_save(settings)?;
        self.editor.save()
    }

    pub fn save_as(
        &mut self,
        path: impl AsRef<Path>,
        settings: &Settings,
    ) -> Result<(), tavryne_buffer::DocumentError> {
        let path = path.as_ref();
        self.prepare_for_save(settings)?;
        self.editor.save_as(path)?;
        self.retarget(path);
        Ok(())
    }

    fn retarget(&mut self, path: &Path) {
        self.language = Language::from_path(path);
        self.highlighter = SyntaxHighlighter::new(self.language);
        self.highlighted_revision = u64::MAX;
        self.untitled_number = None;
        self.editor.set_language_profile(profile_for_path(path));
        self.refresh_highlighting();
    }

    pub fn close_snapshot(&self) -> ClosedTab {
        ClosedTab {
            path: self.path().map(Path::to_path_buf),
            untitled_number: self.untitled_number,
            text: self.editor.text(),
            cursor: self.editor.primary_cursor().position(),
            language: self.language,
        }
    }
}

/// The state needed to restore a tab after it is closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedTab {
    pub path: Option<PathBuf>,
    pub untitled_number: Option<u32>,
    pub text: String,
    pub cursor: usize,
    pub language: Language,
}

impl ClosedTab {
    pub fn title(&self) -> String {
        match self.path.as_deref().and_then(Path::file_name) {
            Some(name) => name.to_string_lossy().into_owned(),
            None => match self.untitled_number {
                Some(number) => format!("Untitled-{number}"),
                None => "Untitled".to_string(),
            },
        }
    }

    pub fn reopen(
        self,
        id: TabId,
        settings: &Settings,
    ) -> Result<Tab, tavryne_buffer::DocumentError> {
        let mut document = Document::new(&self.text);
        let (language, profile) = match &self.path {
            Some(path) => {
                document.set_path(path.clone());
                (Language::from_path(path), profile_for_path(path))
            }
            None => (
                self.language,
                language_profile(self.language.indent_profile_id()),
            ),
        };
        let mut tab = Tab::from_document(
            id,
            document,
            language,
            profile,
            self.untitled_number,
            settings,
        );
        tab.editor.set_cursor(self.cursor);
        Ok(tab)
    }
}

fn tidy_text(text: &str, trim: bool, final_newline: bool, ending: &str) -> String {
    if !trim && !final_newline {
        return text.to_string();
    }

    let mut output = String::with_capacity(text.len() + ending.len());
    for (index, segment) in text.split('\n').enumerate() {
        if index > 0 {
            output.push('\n');
        }
        let (body, carriage_return) = match segment.strip_suffix('\r') {
            Some(body) => (body, true),
            None => (segment, false),
        };
        if trim {
            output.push_str(body.trim_end_matches([' ', '\t']));
        } else {
            output.push_str(body);
        }
        if carriage_return {
            output.push('\r');
        }
    }

    if final_newline && !output.is_empty() && !output.ends_with('\n') && !output.ends_with('\r') {
        output.push_str(ending);
    }
    output
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn settings() -> Settings {
        Settings::default()
    }

    #[test]
    fn untitled_tabs_have_stable_titles() {
        let tab = Tab::untitled(TabId::new(1), 3, &settings());
        assert_eq!(tab.title(), "Untitled-3");
        assert!(tab.path().is_none());
        assert!(!tab.is_dirty());
        assert_eq!(tab.language(), Language::PlainText);
    }

    #[test]
    fn opening_a_file_selects_language_and_profile() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("main.rs");
        fs::write(&path, "fn main() {}\n").unwrap();

        let tab = Tab::open(TabId::new(1), &path, &settings()).unwrap();
        assert_eq!(tab.title(), "main.rs");
        assert_eq!(tab.language(), Language::Rust);
        assert_eq!(tab.editor().language_profile().id, "rust");
        assert!(!tab.is_dirty());
    }

    #[test]
    fn editing_marks_the_tab_dirty_and_updates_highlighting() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("main.rs");
        fs::write(&path, "fn main() {}\n").unwrap();
        let mut tab = Tab::open(TabId::new(1), &path, &settings()).unwrap();
        tab.editor_mut().set_cursor(0);
        tab.editor_mut().insert_text("// note\n");
        assert!(tab.is_dirty());
        assert!(tab.refresh_highlighting());
        assert!(!tab.spans(0).is_empty());
    }

    #[test]
    fn save_writes_and_clears_dirty_state() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("notes.txt");
        let mut tab = Tab::untitled(TabId::new(1), 1, &settings());
        tab.editor_mut().insert_text("hello");
        tab.save_as(&path, &settings()).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "hello\n");
        assert!(!tab.is_dirty());
        assert_eq!(tab.title(), "notes.txt");
    }

    #[test]
    fn trailing_whitespace_and_final_newline_are_configurable() {
        let mut settings = settings();
        settings.editor.trim_trailing_whitespace = true;
        settings.editor.insert_final_newline = true;

        let mut tab = Tab::untitled(TabId::new(1), 1, &settings);
        tab.editor_mut().insert_text("alpha   \nbeta\t");
        assert!(tab.prepare_for_save(&settings).unwrap());
        assert_eq!(tab.editor().text(), "alpha\nbeta\n");
    }

    #[test]
    fn save_as_retargets_language_and_highlighter() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("main.py");
        let mut tab = Tab::untitled(TabId::new(1), 1, &settings());
        tab.editor_mut().insert_text("print('hi')\n");
        tab.save_as(&path, &settings()).unwrap();
        assert_eq!(tab.language(), Language::Python);
        assert_eq!(tab.editor().language_profile().id, "python");
        assert_eq!(tab.highlighter().language(), Language::Python);
    }

    #[test]
    fn closed_tabs_restore_text_and_cursor() {
        let mut tab = Tab::untitled(TabId::new(1), 4, &settings());
        tab.editor_mut().insert_text("first\nsecond");
        tab.editor_mut().set_cursor(8);
        let snapshot = tab.close_snapshot();
        assert_eq!(snapshot.title(), "Untitled-4");

        let reopened = snapshot.reopen(TabId::new(2), &settings()).unwrap();
        assert_eq!(reopened.title(), "Untitled-4");
        assert_eq!(reopened.editor().text(), "first\nsecond");
        assert_eq!(reopened.editor().primary_cursor().position(), 8);
    }

    #[test]
    fn cursor_status_is_one_based() {
        let mut tab = Tab::untitled(TabId::new(1), 1, &settings());
        tab.editor_mut().insert_text("one\ntwo");
        tab.editor_mut().set_cursor(5);
        assert_eq!(tab.cursor_status(), (2, 2, 0, 1));
    }

    #[test]
    fn save_time_tidying_handles_crlf() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("crlf.txt");
        fs::write(&path, "alpha  \r\nbeta").unwrap();

        let mut settings = settings();
        settings.editor.trim_trailing_whitespace = true;
        settings.editor.insert_final_newline = true;
        settings.editor.line_ending = LineEndingSetting::Crlf;

        let mut tab = Tab::open(TabId::new(1), &path, &settings).unwrap();
        tab.prepare_for_save(&settings).unwrap();
        assert_eq!(tab.editor().text(), "alpha\r\nbeta\r\n");
    }
}
