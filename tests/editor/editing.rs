//! Cross-crate editor behaviour.
//!
//! These tests exercise the editor engine against a real rope-backed document
//! and cover the guarantees the UI relies on: multi-cursor transactions undo as
//! one step, auto-indent and auto-close cooperate, external edits keep carets
//! valid, and line endings survive editing.

use tavryne_buffer::{Document, EditKind, LineEnding, TextEdit};
use tavryne_editor::{Editor, Motion, matching_bracket};
use tavryne_indent::LanguageProfile;

fn editor(text: &str) -> Editor {
    Editor::new(Document::new(text))
}

#[test]
fn multi_cursor_typing_is_one_undo_step() {
    let mut editor = editor("one\ntwo\nthree\n");
    assert!(editor.add_cursor_below());
    assert!(editor.add_cursor_below());
    assert_eq!(editor.cursors().len(), 3);

    assert!(editor.insert_text("> "));
    assert_eq!(editor.text(), "> one\n> two\n> three\n");

    assert!(editor.undo());
    assert_eq!(editor.text(), "one\ntwo\nthree\n");

    assert!(editor.redo());
    assert_eq!(editor.text(), "> one\n> two\n> three\n");
}

#[test]
fn auto_indent_and_auto_close_work_together() {
    let mut editor = Editor::with_profile(Document::new(""), LanguageProfile::PLAIN);

    assert!(editor.type_char('{'));
    assert_eq!(editor.text(), "{}");

    // The caret sits between the pair, so a newline expands to two indented
    // lines with the closing brace already in place.
    assert!(editor.type_char('\n'));
    assert_eq!(editor.text(), "{\n    \n}");

    assert!(editor.insert_text("let value = 1;"));
    assert_eq!(editor.text(), "{\n    let value = 1;\n}");
}

#[test]
fn typing_a_closer_skips_over_the_existing_one() {
    let mut editor = editor("{}");
    editor.move_cursor(Motion::Right);
    assert_eq!(editor.primary_cursor().position(), 1);

    assert!(editor.type_char('}'));
    assert_eq!(editor.text(), "{}");
    assert_eq!(editor.primary_cursor().position(), 2);
}

#[test]
fn bracket_matching_crosses_nested_pairs() {
    let document = Document::new("fn main() { let values = [1, (2 + 3)]; }");
    let open = document.text().find('[').expect("open bracket");
    let close = document.text().find(']').expect("close bracket");
    let open = document.text()[..open].chars().count();
    let close = document.text()[..close].chars().count();

    let forward = matching_bracket(&document, open).expect("forward match");
    assert_eq!(forward.open, open);
    assert_eq!(forward.close, close);
    let backward = matching_bracket(&document, close).expect("backward match");
    assert_eq!(backward.open, open);
    assert_eq!(backward.close, close);
}

#[test]
fn external_edits_move_carets_and_stay_undoable() {
    let mut editor = editor("alpha beta gamma");
    editor.move_cursor(Motion::LineEnd);
    assert_eq!(editor.primary_cursor().position(), 16);

    // Replace "alpha" (5 characters) with "A" (1 character). The caret must
    // follow the text and land 4 characters earlier.
    assert!(editor.apply_text_edit(TextEdit::replace(0, 5, "A"), EditKind::Other));
    assert_eq!(editor.text(), "A beta gamma");
    assert_eq!(editor.primary_cursor().position(), 12);

    assert!(editor.undo());
    assert_eq!(editor.text(), "alpha beta gamma");
    // Undo clamps carets to the restored document rather than rewinding them
    // to their pre-edit position; the caret stays on the same logical spot.
    assert_eq!(editor.primary_cursor().position(), 12);
}

#[test]
fn crlf_documents_keep_their_line_ending_through_edits() {
    let mut editor = Editor::new(Document::new("first\r\nsecond\r\n"));
    assert_eq!(editor.document().line_ending(), LineEnding::CrLf);

    editor.move_cursor(Motion::DocumentEnd);
    assert!(editor.insert_newline());
    assert!(editor.insert_text("third"));

    assert_eq!(editor.document().line_ending(), LineEnding::CrLf);
    assert_eq!(
        editor.document().text_for_save(),
        "first\r\nsecond\r\n\r\nthird"
    );
}
