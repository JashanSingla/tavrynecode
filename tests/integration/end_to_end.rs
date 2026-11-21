//! End-to-end application workflows.
//!
//! These tests drive [`Application`] exactly as the UI does, without a window:
//! open a workspace, edit, save, rename, search and close. They are the
//! regression net for the "UI never touches files" architecture rule.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use tavryne_app::{Application, CloseResult};
use tavryne_config::{Config, ConfigPaths};

fn application(root: &Path) -> Application {
    let paths = ConfigPaths::portable(root.join("config"));
    paths.ensure_dirs().expect("config directories");
    let mut config = Config::with_paths(paths).expect("config");
    // Keep tests hermetic and fast: no CodeRun probe, no session restore.
    config.settings.tools.coderun.enabled = false;
    config.settings.session.restore_workspace = false;
    config.settings.session.restore_open_files = false;
    Application::new(config)
}

fn project(root: &Path) -> std::path::PathBuf {
    let project = root.join("project");
    fs::create_dir_all(&project).expect("project");
    fs::write(project.join("main.rs"), "fn main() {}\n").expect("main.rs");
    fs::write(project.join("lib.rs"), "pub fn needle() -> i32 { 1 }\n").expect("lib.rs");
    project
}

#[test]
fn open_edit_save_and_rename_round_trip() {
    let directory = tempfile::TempDir::new().expect("temp directory");
    let project = project(directory.path());
    let file = project.join("main.rs");

    let mut app = application(directory.path());
    app.open_workspace(&project).expect("open workspace");
    let id = app.open_file(&file).expect("open file");

    assert!(app.select_all());
    assert!(app.insert_text("fn main() {\n    println!(\"hello\");\n}\n"));
    assert!(app.active_tab().expect("tab").is_dirty());
    app.save_tab(id).expect("save");

    assert_eq!(
        fs::read_to_string(&file).expect("read"),
        "fn main() {\n    println!(\"hello\");\n}\n"
    );
    assert!(!app.tab(id).expect("tab").is_dirty());

    let renamed = project.join("renamed.rs");
    app.workspace()
        .expect("workspace")
        .rename(&file, &renamed)
        .expect("rename");
    app.update_tab_path(&file, &renamed);

    let expected = fs::canonicalize(&renamed).expect("canonical renamed");
    assert_eq!(
        app.tab(id).expect("tab").path().map(Path::to_path_buf),
        Some(expected)
    );
}

#[test]
fn undo_after_save_restores_the_previous_text() {
    let directory = tempfile::TempDir::new().expect("temp directory");
    let project = project(directory.path());
    let file = project.join("main.rs");

    let mut app = application(directory.path());
    app.open_workspace(&project).expect("open workspace");
    let id = app.open_file(&file).expect("open file");

    assert!(app.select_all());
    assert!(app.insert_text("changed\n"));
    app.save_tab(id).expect("save");
    assert!(app.undo());

    assert_eq!(app.tab(id).expect("tab").editor().text(), "fn main() {}\n");
    assert!(app.tab(id).expect("tab").is_dirty());
}

#[test]
fn workspace_search_runs_on_a_background_worker() {
    let directory = tempfile::TempDir::new().expect("temp directory");
    let project = project(directory.path());

    let mut app = application(directory.path());
    app.open_workspace(&project).expect("open workspace");
    app.search_state_mut().query = "needle".to_string();
    app.start_search().expect("start search");

    // A worker reports its result just before it exits, so wait for the app
    // to become idle as well as for the search to finish. Opening the
    // workspace also queues a git-status worker.
    let deadline = Instant::now() + Duration::from_secs(5);
    while (app.search_state().is_running() || app.is_busy()) && Instant::now() < deadline {
        app.tick();
        std::thread::sleep(Duration::from_millis(5));
    }

    let results = app.search_state().results.as_ref().expect("search results");
    assert!(
        results
            .matches
            .iter()
            .any(|found| found.path.ends_with("lib.rs"))
    );
    assert!(!app.is_busy());
}

#[test]
fn closing_a_clean_tab_does_not_prompt() {
    let directory = tempfile::TempDir::new().expect("temp directory");
    let project = project(directory.path());
    let file = project.join("main.rs");

    let mut app = application(directory.path());
    app.open_workspace(&project).expect("open workspace");
    let id = app.open_file(&file).expect("open file");

    assert_eq!(app.close_tab(id), CloseResult::Closed);
    assert!(app.tab(id).is_none());
    assert!(app.take_requests().is_empty());
}
