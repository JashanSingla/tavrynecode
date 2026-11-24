//! The shipped theme files must stay loadable and round-trip cleanly.

use std::fs;
use std::path::PathBuf;

use tavryne_theme::Theme;

#[test]
fn every_shipped_theme_parses_and_round_trips() {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let mut count = 0;

    for entry in fs::read_dir(&directory).expect("themes directory") {
        let path = entry.expect("theme entry").path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("toml") {
            continue;
        }

        let text = fs::read_to_string(&path).expect("read theme");
        let theme =
            Theme::from_toml(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let serialized = theme.to_toml().expect("serialize theme");
        let reparsed = Theme::from_toml(&serialized).expect("reparse theme");
        assert_eq!(theme, reparsed, "{} did not round-trip", path.display());
        assert!(
            !theme.meta.note.is_empty(),
            "{} has no one-line note",
            path.display()
        );
        count += 1;
    }

    assert_eq!(count, 4, "expected midnight, obsidian, light and ocean");
}

#[test]
fn shipped_themes_have_distinct_names() {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let mut names = Vec::new();
    for entry in fs::read_dir(&directory).expect("themes directory") {
        let path = entry.expect("theme entry").path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("toml") {
            continue;
        }
        let text = fs::read_to_string(&path).expect("read theme");
        let theme = Theme::from_toml(&text).expect("parse theme");
        names.push(theme.meta.name.clone());
    }
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 4);
}
