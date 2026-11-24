//! Which paths may leave the host's machine.
//!
//! A shared folder is not a licence to read everything reachable from it:
//! traversal, absolute paths, skipped build directories, environment files and
//! credential material are refused before any file is opened.

use crate::error::{CollabError, Result};

/// Directories that never belong in a share: build output, caches and vendor
/// trees. Compared case-insensitively, because Windows and macOS filesystems
/// fold case.
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "__pycache__",
    ".venv",
    "venv",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".tox",
    "dist",
    ".next",
    ".idea",
];

/// Directories that hold private keys or cloud credentials.
const DENIED_DIRS: &[&str] = &[".aws", ".ssh"];

/// The invite type lives with the crypto primitives; it is re-exported here so
/// callers that start at the sharing module find it without reaching across.
pub use crate::crypto::Invite;

fn is_sep(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

/// Split a relative path into components, refusing anything that could escape
/// the shared root.
pub fn safe_components(rel: &str) -> Option<Vec<String>> {
    if rel.is_empty() {
        return None;
    }
    let bytes = rel.as_bytes();
    if rel.starts_with('/') || (cfg!(windows) && bytes.first() == Some(&b'\\')) || rel.contains(':')
    {
        return None;
    }
    let mut out = Vec::new();
    for raw in rel.split(is_sep) {
        if raw.is_empty() || raw == "." || raw == ".." {
            return None;
        }
        if cfg!(windows) && raw.trim_end_matches([' ', '.']) != raw {
            return None;
        }
        out.push(raw.to_string());
    }
    if out.is_empty() { None } else { Some(out) }
}

fn folds_to(name: &str, denied: &str) -> bool {
    name.eq_ignore_ascii_case(denied)
        || name.to_uppercase() == denied.to_uppercase()
        || name.to_lowercase() == denied.to_lowercase()
}

fn denied_dir(comp: &str) -> bool {
    SKIP_DIRS.iter().any(|dir| folds_to(comp, dir))
        || DENIED_DIRS.iter().any(|dir| folds_to(comp, dir))
}

fn denied_name(name: &str) -> bool {
    let starts = |prefix: &str| {
        name.get(..prefix.len())
            .is_some_and(|start| folds_to(start, prefix))
    };
    let ends = |suffix: &str| {
        name.len()
            .checked_sub(suffix.len())
            .and_then(|index| name.get(index..))
            .is_some_and(|end| folds_to(end, suffix))
    };
    if folds_to(name, ".env") || starts(".env.") || folds_to(name, ".envrc") || starts(".envrc.") {
        return true;
    }
    if [".pem", ".key", ".p12", ".pfx", ".jks", ".kdbx"]
        .iter()
        .any(|extension| ends(extension))
    {
        return true;
    }
    if ["id_rsa", "id_ed25519", "id_ecdsa", "id_dsa", "credentials"]
        .iter()
        .any(|prefix| starts(prefix))
    {
        return true;
    }
    [".netrc", ".npmrc", ".pypirc", ".git-credentials"]
        .iter()
        .any(|name_to_deny| folds_to(name, name_to_deny))
}

/// True when a relative path may be shared with a guest.
pub fn is_shareable(rel: &str) -> bool {
    let Some(parts) = safe_components(rel) else {
        return false;
    };
    let Some((last, dirs)) = parts.split_last() else {
        return false;
    };
    if dirs.iter().any(|dir| denied_dir(dir)) {
        return false;
    }
    !denied_name(last)
}

/// Refuse a path with an error that names only the file, never the folder.
pub fn ensure_shareable(rel: &str) -> Result<()> {
    if is_shareable(rel) {
        return Ok(());
    }
    let file = rel.rsplit(is_sep).next().unwrap_or(rel);
    Err(CollabError::share(format!("\"{file}\" can't be shared.")))
}

#[cfg(test)]
mod tests {
    use super::{ensure_shareable, is_shareable, safe_components};

    #[test]
    fn allows_normal_source() {
        assert!(is_shareable("src/main.rs"));
        assert!(is_shareable("README.md"));
        assert!(is_shareable(".gitignore"));
        assert!(is_shareable("docs/notes.md"));
    }

    #[test]
    fn refuses_skipped_dirs() {
        assert!(!is_shareable("node_modules/x/index.js"));
        assert!(!is_shareable(".git/config"));
        assert!(!is_shareable("target/a"));
        assert!(!is_shareable("dist/bundle.js"));
        assert!(!is_shareable(".venv/lib/py.py"));
    }

    #[test]
    fn refuses_env_and_key_files() {
        assert!(!is_shareable(".env"));
        assert!(!is_shareable(".env.local"));
        assert!(!is_shareable(".env.production"));
        assert!(!is_shareable("server.pem"));
        assert!(!is_shareable("certs/ca.key"));
        assert!(!is_shareable("id_rsa"));
        assert!(!is_shareable("keys/id_ed25519"));
        assert!(!is_shareable(".ssh/id_ed25519"));
        assert!(!is_shareable(".aws/credentials"));
        assert!(!is_shareable(".git-credentials"));
        assert!(!is_shareable(".npmrc"));
        assert!(!is_shareable("vault/db.kdbx"));
    }

    #[test]
    fn refuses_traversal() {
        assert!(!is_shareable("../x"));
        assert!(!is_shareable("/abs"));
        assert!(!is_shareable("a/../b"));
        assert!(!is_shareable("a//b"));
        assert!(!is_shareable("C:\\x"));
        assert!(!is_shareable(""));
    }

    #[test]
    fn refuses_windows_separators_and_rooted_paths() {
        if cfg!(windows) {
            assert!(!is_shareable(r"..\x"));
            assert!(!is_shareable(r"a\..\b"));
            assert!(
                !is_shareable(r"\Users\me\.git\config"),
                "a rooted path escapes the shared folder"
            );
            assert!(
                !is_shareable(r"node_modules\x\index.js"),
                "backslash form of a skipped dir"
            );
            assert!(!is_shareable(r".ssh\config"));
        } else {
            assert!(
                is_shareable(r"weird\name.txt"),
                "a backslash is legal in a POSIX name"
            );
        }
        assert!(!is_shareable(r"C:\Windows\win.ini"));
        assert!(!is_shareable("C:/Windows/win.ini"));
    }

    #[test]
    fn refuses_denied_names_case_insensitively() {
        assert!(!is_shareable(".SSH/config"));
        assert!(!is_shareable(".AWS/credentials"));
        assert!(!is_shareable(".GIT/config"));
        assert!(!is_shareable("NODE_MODULES/x.js"));
        assert!(!is_shareable(".ENV"));
    }

    #[test]
    fn refuses_names_that_fold_to_a_denied_one() {
        assert!(
            !is_shareable(".gıt/config"),
            "dotless i uppercases to I on NTFS"
        );
        assert!(
            !is_shareable(".ſsh/config"),
            "long s uppercases to S on NTFS"
        );
        assert!(!is_shareable(".ssh/CONFIG"));
    }

    #[test]
    fn refuses_more_credential_names() {
        assert!(!is_shareable(".envrc"), "direnv holds cloud tokens");
        assert!(!is_shareable("credentials"));
        assert!(!is_shareable("credentials.json"), "GCP service account");
        assert!(!is_shareable("id_dsa"));
    }

    #[test]
    fn safe_components_returns_only_plain_names() {
        assert_eq!(
            safe_components("src/main.rs").unwrap(),
            vec!["src".to_string(), "main.rs".to_string()]
        );
        assert!(safe_components("../x").is_none());
        assert!(safe_components("").is_none());
    }

    #[test]
    fn ensure_shareable_reports_the_file_name() {
        assert!(ensure_shareable("src/main.rs").is_ok());
        let env = ensure_shareable(".env").unwrap_err().to_string();
        assert!(env.contains("\".env\" can't be shared."), "{env}");
        let skipped = ensure_shareable("node_modules/x").unwrap_err().to_string();
        assert!(skipped.contains("\"x\" can't be shared."), "{skipped}");
    }
}
