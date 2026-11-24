//! The public translation API and exported macros, exercised from outside the
//! crate as a UI or application crate would use them.

use std::sync::{Mutex, MutexGuard};

use tavryne_i18n::{Language, dictionary_coverage, language, languages, set_language, tr, trf};

static LANGUAGE_LOCK: Mutex<()> = Mutex::new(());

fn guard() -> MutexGuard<'static, ()> {
    LANGUAGE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn metadata_is_available_without_touching_language_state() {
    assert!(dictionary_coverage() >= 220);

    let languages: &[Language] = languages();
    assert_eq!(languages.len(), 3);
    assert!(languages.iter().any(|entry| entry.tag == "en"));
    assert!(languages.iter().any(|entry| entry.tag == "fr"));
    assert!(languages.iter().any(|entry| entry.tag == "ms"));
}

#[test]
fn exported_macros_translate_and_fill() {
    let _lock = guard();

    assert!(set_language("en"));
    assert_eq!(tr!("Save"), "Save");
    let count = 4;
    assert_eq!(
        trf!("Edited {count} files"; count => count),
        "Edited 4 files"
    );

    assert!(set_language("fr"));
    assert_eq!(tr!("Save"), "Enregistrer");
    assert_eq!(trf("Save", &[]), "Enregistrer");
    assert_eq!(
        trf!("Edited {count} files"; count => count),
        "4 fichiers modifiés"
    );

    assert!(set_language("id"));
    assert_eq!(language(), "ms");
    assert_eq!(tr!("Today"), "Hari ini");

    set_language("en");
}
