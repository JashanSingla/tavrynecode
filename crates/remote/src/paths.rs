//! Small, dependency-free path helpers for remote sessions.
//!
//! Remote paths arrive from several places — a Linux helper, a Windows client,
//! a WSL share — so they are handled as strings with `/` as the canonical
//! separator. Nothing here touches the filesystem except [`home_dir`], which
//! only reads environment variables.

use std::path::PathBuf;

/// Rewrite a path with `/` separators, collapsing repeated separators and a
/// trailing separator. A leading `//` (the UNC form) is preserved.
///
/// Dot segments are left alone: this is a cosmetic normalization, not a
/// lexical resolution.
pub fn normalize(path: &str) -> String {
    let forward: String = path
        .chars()
        .map(|c| if c == '\\' { '/' } else { c })
        .collect();
    let unc = forward.starts_with("//");
    let mut out = String::with_capacity(forward.len());
    let mut after_separator = false;
    for ch in forward.chars() {
        if ch == '/' {
            if !after_separator {
                out.push('/');
            }
            after_separator = true;
        } else {
            out.push(ch);
            after_separator = false;
        }
    }
    while out.len() > 1 && out.ends_with('/') {
        out.pop();
    }
    if out.is_empty() {
        return if forward.is_empty() {
            String::new()
        } else {
            "/".to_string()
        };
    }
    if unc && !out.starts_with("//") {
        out.insert(0, '/');
    }
    out
}

/// Whether a normalized path starts at a root: `/`, a Windows drive or a UNC
/// share.
pub fn is_absolute(path: &str) -> bool {
    let path = path.trim_start();
    path.starts_with('/') || path.starts_with('\\') || has_drive(path)
}

/// Append `child` to `base`, replacing `base` when `child` is absolute.
pub fn join(base: &str, child: &str) -> String {
    let child = normalize(child);
    if is_absolute(&child) {
        return child;
    }
    let base = normalize(base);
    if base.is_empty() || base == "." {
        return child;
    }
    if child.is_empty() {
        return base;
    }
    if base.ends_with('/') {
        format!("{base}{child}")
    } else {
        format!("{base}/{child}")
    }
}

/// The parent of a path, or `None` at a root or for a bare file name.
pub fn parent(path: &str) -> Option<String> {
    let path = normalize(path);
    if path.is_empty() || path == "/" || path == "." || path == ".." {
        return None;
    }
    if path.len() == 2 && has_drive(&path) {
        return None;
    }
    match path.rfind('/') {
        Some(0) => Some("/".to_string()),
        Some(index) => {
            let head = &path[..index];
            if head.len() == 2 && has_drive(head) {
                Some(format!("{head}/"))
            } else {
                Some(head.to_string())
            }
        }
        None => None,
    }
}

/// The current user's home directory.
///
/// `HOME` wins on Unix, `USERPROFILE` on Windows, and `HOMEDRIVE` plus
/// `HOMEPATH` is a last resort.
pub fn home_dir() -> Option<PathBuf> {
    for key in ["HOME", "USERPROFILE"] {
        if let Some(value) = std::env::var_os(key).filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(value));
        }
    }
    match (
        std::env::var_os("HOMEDRIVE").filter(|v| !v.is_empty()),
        std::env::var_os("HOMEPATH").filter(|v| !v.is_empty()),
    ) {
        (Some(drive), Some(rest)) => {
            let mut home = PathBuf::from(drive);
            home.push(rest);
            Some(home)
        }
        _ => None,
    }
}

/// Expand a leading `~` or `~/` to the local home directory.
pub fn expand_home(path: &str) -> String {
    let home = home_dir().map(|home| home.to_string_lossy().into_owned());
    match home {
        Some(home) => expand_with_home(path, &home),
        None => normalize(path),
    }
}

/// Replace the home prefix in `path` with `~` for display.
pub fn shorten(path: &str) -> String {
    let home = home_dir().map(|home| home.to_string_lossy().into_owned());
    match home {
        Some(home) => shorten_with_home(path, &home),
        None => normalize(path),
    }
}

/// Display `path` relative to `root`, or as-is when it lives outside it.
pub fn display_relative(root: &str, path: &str) -> String {
    let root = normalize(root);
    let path = normalize(path);
    if path == root {
        return ".".to_string();
    }
    if root == "/" {
        let tail = path.trim_start_matches('/');
        if tail.is_empty() {
            return ".".to_string();
        }
        return tail.to_string();
    }
    match path
        .strip_prefix(&root)
        .and_then(|rest| rest.strip_prefix('/'))
    {
        Some(rest) => rest.to_string(),
        None => path,
    }
}

fn expand_with_home(path: &str, home: &str) -> String {
    let path = path.trim();
    let home = normalize(home);
    if path == "~" || path == "~/" || path == "~\\" {
        return home;
    }
    if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        return join(&home, rest);
    }
    normalize(path)
}

fn shorten_with_home(path: &str, home: &str) -> String {
    let path = normalize(path);
    let home = normalize(home);
    if home.is_empty() || home == "/" {
        return path;
    }
    if path == home {
        return "~".to_string();
    }
    match path
        .strip_prefix(&home)
        .and_then(|rest| rest.strip_prefix('/'))
    {
        Some(rest) => format!("~/{rest}"),
        None => path,
    }
}

fn has_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separators_become_forward_slashes() {
        assert_eq!(normalize(r"a\b\c"), "a/b/c");
        assert_eq!(normalize(r"a//b\\c/"), "a/b/c");
        assert_eq!(normalize(r"C:\Users\me\proj"), "C:/Users/me/proj");
        assert_eq!(normalize("/"), "/");
        assert_eq!(normalize(""), "");
        assert_eq!(normalize(r"a\\b"), "a/b");
    }

    #[test]
    fn unc_prefixes_keep_their_double_slash() {
        assert_eq!(
            normalize(r"\\wsl.localhost\Ubuntu\home"),
            "//wsl.localhost/Ubuntu/home"
        );
        assert_eq!(normalize(r"\\server\share\a"), "//server/share/a");
    }

    #[test]
    fn joining_a_child_keeps_one_separator() {
        assert_eq!(join("/work", "src/main.rs"), "/work/src/main.rs");
        assert_eq!(join("/work/", "src/main.rs"), "/work/src/main.rs");
        assert_eq!(join("/work", "/etc/passwd"), "/etc/passwd");
        assert_eq!(join("/work", r"src\lib.rs"), "/work/src/lib.rs");
        assert_eq!(join("", "a"), "a");
        assert_eq!(join("/", "a"), "/a");
        assert_eq!(join("/work", ""), "/work");
    }

    #[test]
    fn parents_stop_at_roots() {
        assert_eq!(parent("/a/b/c").as_deref(), Some("/a/b"));
        assert_eq!(parent("/a").as_deref(), Some("/"));
        assert_eq!(parent("/"), None);
        assert_eq!(parent("a/b").as_deref(), Some("a"));
        assert_eq!(parent("a"), None);
        assert_eq!(parent(r"C:\a\b").as_deref(), Some("C:/a"));
        assert_eq!(parent("C:/a").as_deref(), Some("C:/"));
        assert_eq!(parent("C:/"), None);
    }

    #[test]
    fn home_expansion_handles_bare_and_nested_tilde() {
        assert_eq!(expand_with_home("~", "/home/me"), "/home/me");
        assert_eq!(expand_with_home("~/a/b", "/home/me"), "/home/me/a/b");
        assert_eq!(
            expand_with_home(r"~\a\b", r"C:\Users\me"),
            "C:/Users/me/a/b"
        );
        assert_eq!(expand_with_home("~other/a", "/home/me"), "~other/a");
        assert_eq!(expand_with_home("/tmp/a", "/home/me"), "/tmp/a");
    }

    #[test]
    fn shortening_only_touches_a_real_home_prefix() {
        assert_eq!(shorten_with_home("/home/me", "/home/me"), "~");
        assert_eq!(shorten_with_home("/home/me/a/b.rs", "/home/me"), "~/a/b.rs");
        assert_eq!(
            shorten_with_home("/home/meadow/a", "/home/me"),
            "/home/meadow/a"
        );
        assert_eq!(shorten_with_home("/tmp/a", "/home/me"), "/tmp/a");
    }

    #[test]
    fn display_relative_makes_workspace_paths_short() {
        assert_eq!(
            display_relative("/work", "/work/src/main.rs"),
            "src/main.rs"
        );
        assert_eq!(display_relative("/work", "/work"), ".");
        assert_eq!(display_relative("/work", "/etc/passwd"), "/etc/passwd");
        assert_eq!(display_relative("/", "/etc/passwd"), "etc/passwd");
        assert_eq!(display_relative("/", "/"), ".");
    }

    #[test]
    fn a_local_home_directory_is_findable_on_this_platform() {
        #[cfg(unix)]
        assert!(home_dir().is_some());
        if let Some(home) = home_dir() {
            let expanded = expand_home("~/x");
            assert!(expanded.ends_with("/x"), "{expanded}");
            assert!(!expanded.starts_with('~'), "{home:?} {expanded}");
        }
    }
}
