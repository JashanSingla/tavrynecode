//! Interface translations for Tavryne Code.
//!
//! English is the source language. French and Malay dictionaries are looked
//! up at runtime so the active language can change without a restart.
//!
//! ```
//! use tavryne_i18n::{set_language, tr};
//!
//! assert!(set_language("en"));
//! assert_eq!(tr!("Save"), "Save");
//!
//! assert!(set_language("fr"));
//! assert_eq!(tr!("Save"), "Enregistrer");
//! ```
//!
//! The active language is process-wide. [`set_language`] accepts `en`, `fr`,
//! `ms` and the Malay alias `id`, in any case and with an optional region
//! (`fr-FR`, `ms_MY`, `id-ID`). Anything else falls back to English.
//!
//! Use [`tr`] for complete static labels and [`trf`] (or the [`trf!`] macro)
//! for templates with `{name}` placeholders. Lookups that have no entry return
//! the English source string, so a missing translation never leaves a blank
//! label.

#![forbid(unsafe_code)]

mod dictionary;

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

/// A language offered by the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    /// The canonical tag stored in configuration, such as `"fr"`.
    pub tag: &'static str,
    /// The language name written in that language.
    pub name: &'static str,
    /// The language name written in English.
    pub english_name: &'static str,
}

static LANGUAGES: [Language; 3] = [
    Language {
        tag: "en",
        name: "English",
        english_name: "English",
    },
    Language {
        tag: "fr",
        name: "Français",
        english_name: "French",
    },
    Language {
        tag: "ms",
        name: "Bahasa Melayu",
        english_name: "Malay",
    },
];

const ENGLISH: usize = 0;
const FRENCH: usize = 1;
const MALAY: usize = 2;

/// The active language index. The `OnceLock` keeps initialization infallible
/// while the `RwLock` lets the UI read the language on every frame and still
/// allows settings to change it atomically.
static ACTIVE: OnceLock<RwLock<usize>> = OnceLock::new();

fn active_cell() -> &'static RwLock<usize> {
    ACTIVE.get_or_init(|| RwLock::new(ENGLISH))
}

fn active_index() -> usize {
    let guard = active_cell()
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard
}

fn store_language(index: usize) {
    let mut guard = active_cell()
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = index;
}

/// The languages the interface ships with.
///
/// The Malay dictionary also serves the `id` alias; it is not listed twice.
pub fn languages() -> &'static [Language] {
    &LANGUAGES
}

/// The tag of the active language (`"en"`, `"fr"` or `"ms"`).
pub fn language() -> &'static str {
    LANGUAGES[active_index()].tag
}

/// Select the active language from a tag or locale.
///
/// Tags are matched case-insensitively and may include a region or encoding
/// (`fr-FR`, `ms_MY.UTF-8`). `id` is accepted as an alias for Malay. Unknown
/// or empty input falls back to English.
///
/// Returns `true` when the tag mapped to a shipped language and `false` when
/// the caller's value was rejected and English was selected instead.
pub fn set_language(tag: &str) -> bool {
    match index_from_tag(tag) {
        Some(index) => {
            store_language(index);
            true
        }
        None => {
            store_language(ENGLISH);
            false
        }
    }
}

/// Apply a language value read from configuration.
///
/// This is the same operation as [`set_language`], named for the configuration
/// call site. A stored value that is no longer supported falls back to English.
pub fn from_config_value(value: &str) -> bool {
    set_language(value)
}

/// The value to store in configuration for the active language.
pub fn to_config_value() -> &'static str {
    language()
}

/// Detect a supported language from the process environment.
///
/// `LC_ALL`, `LANG` and `LC_MESSAGES` are checked in that order. Locale values
/// may include a region and encoding (`fr_FR.UTF-8`). When a supported locale
/// is found it becomes active and its canonical tag is returned. When nothing
/// matches, the active language is left untouched and `None` is returned.
pub fn detect_from_env() -> Option<&'static str> {
    for key in ["LC_ALL", "LANG", "LC_MESSAGES"] {
        let Ok(value) = std::env::var(key) else {
            continue;
        };
        if let Some(index) = index_from_tag(&value) {
            store_language(index);
            return Some(LANGUAGES[index].tag);
        }
    }
    None
}

fn index_from_tag(tag: &str) -> Option<usize> {
    let locale = tag.trim();
    let base = locale
        .split(['.', '@'])
        .next()
        .unwrap_or("")
        .split(['_', '-'])
        .next()
        .unwrap_or("");

    if base.eq_ignore_ascii_case("en") {
        Some(ENGLISH)
    } else if base.eq_ignore_ascii_case("fr") {
        Some(FRENCH)
    } else if base.eq_ignore_ascii_case("ms") || base.eq_ignore_ascii_case("id") {
        Some(MALAY)
    } else {
        None
    }
}

fn french() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| {
        dictionary::DICTIONARY
            .iter()
            .map(|(english, french, _)| (*english, *french))
            .collect()
    })
}

fn malay() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| {
        dictionary::DICTIONARY
            .iter()
            .map(|(english, _, malay)| (*english, *malay))
            .collect()
    })
}

/// Translate an English source string into the active language.
///
/// The input must be `'static` because dictionary keys are static strings.
/// When the active language is English, or when the dictionary has no entry,
/// the source string is returned unchanged.
pub fn tr(text: &'static str) -> &'static str {
    let translation = match active_index() {
        FRENCH => french().get(text).copied(),
        MALAY => malay().get(text).copied(),
        _ => None,
    };

    translation.unwrap_or(text)
}

/// Translate a template and replace `{name}` placeholders.
///
/// Placeholders whose name is absent from `args` are left in the output so a
/// missing argument is visible instead of silently disappearing. Doubled
/// braces (`{{` and `}}`) produce literal braces. The same rules apply to the
/// [`trf!`] macro.
pub fn trf(template: &'static str, args: &[(&str, &str)]) -> String {
    fill(tr(template), args)
}

fn fill(template: &str, args: &[(&str, &str)]) -> String {
    let mut output = String::with_capacity(template.len() + 16);
    let bytes = template.as_bytes();
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] == b'{' {
            if bytes.get(index + 1) == Some(&b'{') {
                output.push('{');
                index += 2;
                continue;
            }

            if let Some(offset) = template[index + 1..].find('}') {
                let close = index + 1 + offset;
                let name = &template[index + 1..close];

                if !name.is_empty() && !name.contains('{') {
                    match args.iter().find(|(key, _)| *key == name) {
                        Some((_, value)) => output.push_str(value),
                        None => output.push_str(&template[index..=close]),
                    }
                    index = close + 1;
                    continue;
                }
            }

            output.push('{');
            index += 1;
        } else if bytes[index] == b'}' {
            if bytes.get(index + 1) == Some(&b'}') {
                output.push('}');
                index += 2;
            } else {
                output.push('}');
                index += 1;
            }
        } else {
            let start = index;
            while index < bytes.len() && bytes[index] != b'{' && bytes[index] != b'}' {
                index += 1;
            }
            output.push_str(&template[start..index]);
        }
    }

    output
}

/// The number of entries in the shipped dictionary.
///
/// Every entry has non-empty English, French and Malay text. The count is a
/// quick way for the settings UI to report translation coverage.
pub fn dictionary_coverage() -> usize {
    dictionary::DICTIONARY.len()
}

/// Translate a complete static string.
///
/// ```
/// use tavryne_i18n::{set_language, tr};
///
/// assert!(set_language("en"));
/// assert_eq!(tr!("Settings"), "Settings");
/// ```
#[macro_export]
macro_rules! tr {
    ($text:literal) => {
        $crate::tr($text)
    };
}

/// Translate a template with named values, returning an owned [`String`].
///
/// ```
/// use tavryne_i18n::{set_language, trf};
///
/// assert!(set_language("en"));
/// let count = 3;
/// assert_eq!(trf!("{count} files"; count => count), "3 files");
/// ```
///
/// Keys are stringified, so `count => count` fills `{count}`. A template with
/// no values is also accepted.
#[macro_export]
macro_rules! trf {
    ($template:literal $(;)?) => {
        $crate::trf($template, &[])
    };
    ($template:literal; $($key:ident => $value:expr),+ $(,)?) => {
        $crate::trf(
            $template,
            &[$( (stringify!($key), &::std::format!("{}", $value)[..]) ),+],
        )
    };
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::{Mutex, MutexGuard};

    use super::*;
    use crate::dictionary::DICTIONARY;

    /// The language is process-wide, so tests that change it take this lock.
    static LANGUAGE_LOCK: Mutex<()> = Mutex::new(());

    fn guard() -> MutexGuard<'static, ()> {
        LANGUAGE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn placeholders(text: &str) -> Vec<&str> {
        let mut names = Vec::new();
        let bytes = text.as_bytes();
        let mut index = 0;

        while index < bytes.len() {
            if bytes[index] == b'{' {
                if bytes.get(index + 1) == Some(&b'{') {
                    index += 2;
                    continue;
                }

                if let Some(offset) = text[index + 1..].find('}') {
                    let close = index + 1 + offset;
                    let name = &text[index + 1..close];
                    if !name.is_empty() && !name.contains('{') {
                        names.push(name);
                        index = close + 1;
                        continue;
                    }
                }
            }
            index += 1;
        }

        names.sort_unstable();
        names.dedup();
        names
    }

    #[test]
    fn dictionary_entries_are_complete() {
        assert!(
            dictionary_coverage() >= 220,
            "only {} entries",
            dictionary_coverage()
        );

        for (index, (english, french, malay)) in DICTIONARY.iter().enumerate() {
            assert!(
                !english.trim().is_empty(),
                "entry {index} has empty English text"
            );
            assert!(
                !french.trim().is_empty(),
                "entry {index} ({english}) has empty French text"
            );
            assert!(
                !malay.trim().is_empty(),
                "entry {index} ({english}) has empty Malay text"
            );
        }

        assert_eq!(dictionary_coverage(), DICTIONARY.len());
    }

    #[test]
    fn dictionary_has_no_duplicate_english_keys() {
        let mut seen = HashSet::new();

        for (english, _, _) in DICTIONARY {
            assert!(
                seen.insert(*english),
                "duplicate English dictionary key: {english}"
            );
        }
    }

    #[test]
    fn placeholders_survive_translation() {
        for (english, french, malay) in DICTIONARY {
            let expected = placeholders(english);
            assert_eq!(
                placeholders(french),
                expected,
                "French placeholders differ for {english}"
            );
            assert_eq!(
                placeholders(malay),
                expected,
                "Malay placeholders differ for {english}"
            );
        }
    }

    #[test]
    fn translations_are_genuine() {
        let translated = DICTIONARY
            .iter()
            .filter(|(english, french, malay)| *english != *french && *english != *malay)
            .count();

        assert!(
            translated >= 250,
            "only {translated} entries are translated in both languages"
        );

        for key in [
            "Save",
            "Settings",
            "File",
            "Search",
            "Copy",
            "New File",
            "Problems",
            "Today",
            "Yesterday",
            "New Chat",
            "Install",
            "Disconnect",
        ] {
            let entry = DICTIONARY
                .iter()
                .find(|(english, _, _)| *english == key)
                .expect("key exists in the dictionary");
            assert_ne!(entry.1, key, "French copy of {key} is untranslated");
            assert_ne!(entry.2, key, "Malay copy of {key} is untranslated");
        }
    }

    #[test]
    fn languages_are_described() {
        let languages = languages();
        assert_eq!(languages.len(), 3);
        assert_eq!(languages[0].tag, "en");
        assert_eq!(languages[0].english_name, "English");
        assert_eq!(languages[1].tag, "fr");
        assert_eq!(languages[1].name, "Français");
        assert_eq!(languages[1].english_name, "French");
        assert_eq!(languages[2].tag, "ms");
        assert_eq!(languages[2].name, "Bahasa Melayu");
        assert_eq!(languages[2].english_name, "Malay");
    }

    #[test]
    fn switching_languages_changes_lookups() {
        let _lock = guard();

        assert!(set_language("en"));
        assert_eq!(language(), "en");
        assert_eq!(tr("Save"), "Save");

        assert!(set_language("FR"));
        assert_eq!(language(), "fr");
        assert_eq!(tr("Save"), "Enregistrer");
        assert_eq!(tr("Problems"), "Problèmes");

        assert!(set_language("id"));
        assert_eq!(language(), "ms");
        assert_eq!(tr("Save"), "Simpan");

        assert!(set_language("ms_MY.UTF-8"));
        assert_eq!(language(), "ms");

        assert!(!set_language("de"));
        assert_eq!(language(), "en");
        assert_eq!(tr("Save"), "Save");

        assert_eq!(
            tr("A string that is not in the dictionary"),
            "A string that is not in the dictionary"
        );
        set_language("en");
    }

    #[test]
    fn config_values_round_trip() {
        let _lock = guard();

        assert!(from_config_value("fr"));
        assert_eq!(to_config_value(), "fr");
        assert_eq!(language(), "fr");

        assert!(from_config_value("ms"));
        assert_eq!(to_config_value(), "ms");

        assert!(!from_config_value("klingon"));
        assert_eq!(to_config_value(), "en");
    }

    #[test]
    fn locale_tags_are_parsed() {
        assert_eq!(index_from_tag("fr_FR.UTF-8"), Some(FRENCH));
        assert_eq!(index_from_tag("fr-CA"), Some(FRENCH));
        assert_eq!(index_from_tag("FR"), Some(FRENCH));
        assert_eq!(index_from_tag("ms-MY"), Some(MALAY));
        assert_eq!(index_from_tag("id_ID"), Some(MALAY));
        assert_eq!(index_from_tag("en_US"), Some(ENGLISH));
        assert_eq!(index_from_tag(" C.UTF-8 "), None);
        assert_eq!(index_from_tag(""), None);
        assert_eq!(index_from_tag("de_DE"), None);
    }

    #[test]
    fn templates_fill_known_placeholders_only() {
        let _lock = guard();
        set_language("en");

        assert_eq!(trf("Saved {name}", &[("name", "main.rs")]), "Saved main.rs");
        assert_eq!(
            trf("Hello {name}, {missing}", &[("name", "Ada")]),
            "Hello Ada, {missing}"
        );
        assert_eq!(trf("{{literal}} {name}", &[("name", "x")]), "{literal} x");
        assert_eq!(trf("no placeholders", &[]), "no placeholders");
    }

    #[test]
    fn macros_render_in_every_language() {
        let _lock = guard();

        assert!(set_language("en"));
        assert_eq!(tr!("Save"), "Save");
        let count = 3;
        assert_eq!(
            trf!("Edited {count} files"; count => count),
            "Edited 3 files"
        );
        assert_eq!(trf!("Save"), "Save");

        assert!(set_language("fr"));
        assert_eq!(tr!("Save"), "Enregistrer");
        assert_eq!(
            trf!("Edited {count} files"; count => count),
            "3 fichiers modifiés"
        );
        assert_eq!(
            trf!("Line {line}, Column {column}"; line => 7, column => 21),
            "Ligne 7, colonne 21"
        );

        assert!(set_language("id"));
        let name = "main.rs";
        assert_eq!(trf!("Saved {name}"; name => name,), "main.rs disimpan");
        assert_eq!(tr!("Today"), "Hari ini");

        set_language("en");
    }

    #[test]
    fn env_detection_matches_current_language() {
        let _lock = guard();
        let before = language();

        match detect_from_env() {
            Some(tag) => {
                assert_eq!(tag, language());
                assert!(LANGUAGES.iter().any(|language| language.tag == tag));
            }
            None => assert_eq!(language(), before),
        }

        set_language("en");
    }
}
