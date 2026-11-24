//! End-to-end tests against the real helper binary over stdio.
//!
//! These mirror a desktop session with a remote machine: the helper is a child
//! process, and everything else goes through [`RemoteClient`].

use std::process::{Command, Stdio};

use tavryne_remote::{DirEntry, PROTOCOL_VERSION, RemoteClient, SearchWire, Stat};

fn start_helper() -> RemoteClient {
    let binary = env!("CARGO_BIN_EXE_tavryne-remote-helper");
    let child = Command::new(binary)
        .arg("--remote-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the helper binary should start");
    RemoteClient::over_stdio(child).expect("the helper should complete the hello handshake")
}

fn root(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

#[test]
fn a_helper_answers_over_stdio() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("a.txt"), b"needle in a haystack\n").unwrap();
    std::fs::write(dir.path().join("sub").join("deep.txt"), b"nested\n").unwrap();
    let base = root(dir.path());

    let mut helper = start_helper();

    let hello = helper.hello().unwrap();
    assert_eq!(hello.protocol, PROTOCOL_VERSION);
    assert!(!helper.build.is_empty());
    assert!(!helper.platform.is_empty());

    let entries: Vec<DirEntry> = helper.list(&base).unwrap();
    assert!(entries[0].is_dir, "folders come first: {entries:?}");
    assert!(entries.iter().any(|entry| entry.name == "a.txt"));

    let search: SearchWire = helper.search(&base, "needle", false, false).unwrap();
    assert_eq!(search.total, 1);
    assert_eq!(search.files[0].hits[0].line, 1);

    let files = helper.scan(&base, 100).unwrap();
    assert!(
        files
            .iter()
            .any(|p| std::path::Path::new(p).ends_with("a.txt")),
        "{files:?}"
    );
    assert!(
        files
            .iter()
            .any(|p| std::path::Path::new(p).ends_with("sub/deep.txt")),
        "{files:?}"
    );

    assert_eq!(
        helper.read(&format!("{base}/a.txt"), 64).unwrap(),
        b"needle in a haystack\n"
    );

    let stat: Stat = helper.stat(&format!("{base}/sub")).unwrap();
    assert!(stat.exists && stat.is_dir && !stat.is_file);

    helper
        .write(&format!("{base}/b.txt"), b"written by the editor\n", false)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.path().join("b.txt")).unwrap(),
        "written by the editor\n"
    );

    let bad = helper.list("/nope/not/here").unwrap_err();
    assert!(bad.to_string().contains("refused"), "{bad}");

    helper.ping().unwrap();
}

#[test]
fn a_commit_message_reaches_git_through_the_helper() {
    let available = Command::new("git")
        .arg("--version")
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false);
    if !available {
        eprintln!("git is not on PATH; skipping");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let base = root(dir.path());
    let mut helper = start_helper();

    for args in [
        vec!["init"],
        vec!["config", "user.email", "test@example.com"],
        vec!["config", "user.name", "Test"],
    ] {
        let out = helper.git(&base, &args, None).unwrap();
        assert!(out.success, "{args:?}: {out:?}");
    }

    std::fs::write(dir.path().join("a.txt"), b"one\n").unwrap();
    let out = helper.git(&base, &["add", "-A"], None).unwrap();
    assert!(out.success, "{out:?}");

    let out = helper
        .git(
            &base,
            &[
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "--file",
                "-",
            ],
            Some("msg via stdin\n"),
        )
        .unwrap();
    assert!(out.success, "{out:?}");

    let out = helper
        .git(&base, &["log", "-1", "--format=%s"], None)
        .unwrap();
    assert!(out.success, "{out:?}");
    assert_eq!(out.stdout.trim(), "msg via stdin");
}
