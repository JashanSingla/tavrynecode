//! Filesystem behaviour used by the explorer, workspace search and saves.

use std::fs;

use tavryne_filesystem::{SearchOptions, replace_in_file, search_workspace, write_atomic};

fn project() -> tempfile::TempDir {
    let directory = tempfile::TempDir::new().expect("temp directory");
    fs::create_dir_all(directory.path().join("target")).expect("target dir");
    fs::write(directory.path().join(".gitignore"), "target/\n").expect("gitignore");
    fs::write(
        directory.path().join("main.rs"),
        "fn main() { let needle = 1; }\n",
    )
    .expect("main");
    fs::write(
        directory.path().join("target").join("generated.rs"),
        "let needle = 2;\n",
    )
    .expect("generated");
    directory
}

#[test]
fn gitignore_is_honoured_outside_a_git_repository() {
    let directory = project();
    let options = SearchOptions {
        query: "needle".to_string(),
        ..SearchOptions::default()
    };

    let results = search_workspace(directory.path(), &options).expect("search");
    assert!(
        results
            .matches
            .iter()
            .any(|found| found.path.ends_with("main.rs")),
        "the tracked file should match"
    );
    assert!(
        results
            .matches
            .iter()
            .all(|found| !found.path.ends_with("generated.rs")),
        "an ignored file must not be searched"
    );
}

#[test]
fn replacement_uses_byte_offsets_and_preserves_the_rest() {
    let directory = project();
    let file = directory.path().join("main.rs");
    fs::write(&file, "alpha needle beta\nneedle gamma\n").expect("write");

    let options = SearchOptions {
        query: "needle".to_string(),
        respect_gitignore: false,
        ..SearchOptions::default()
    };
    let results = search_workspace(directory.path(), &options).expect("search");
    let replaced = replace_in_file(&file, &results.matches, "NEEDLE", false).expect("replace");

    assert_eq!(replaced, 2);
    assert_eq!(
        fs::read_to_string(&file).expect("read"),
        "alpha NEEDLE beta\nNEEDLE gamma\n"
    );
}

#[test]
fn atomic_writes_replace_contents_without_leaving_temporary_files() {
    let directory = tempfile::TempDir::new().expect("temp directory");
    let path = directory.path().join("notes.txt");

    write_atomic(&path, "first").expect("first write");
    write_atomic(&path, "second").expect("second write");

    assert_eq!(fs::read_to_string(&path).expect("read"), "second");
    let entries = fs::read_dir(directory.path()).expect("read dir").count();
    assert_eq!(entries, 1, "a temporary file was left behind");
}

#[test]
fn case_insensitive_search_is_the_default() {
    let directory = project();
    let options = SearchOptions {
        query: "NEEDLE".to_string(),
        ..SearchOptions::default()
    };
    let results = search_workspace(directory.path(), &options).expect("search");
    assert!(!results.matches.is_empty());
}
