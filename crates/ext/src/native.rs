//! Native extension manifests.
//!
//! An "extension" here is a folder under a root directory named
//! `<publisher>.<name>` (optionally with a `-version` suffix), holding either an
//! `extension.json` or a VS Code style `package.json`. Loading never executes
//! anything: it only reads and normalizes JSON.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::jsonc;
use crate::{Error, Result};

/// A loaded extension manifest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NativeExt {
    /// `publisher.name`, lower-cased.
    pub id: String,
    /// Extension name.
    pub name: String,
    /// Publisher id.
    pub publisher: String,
    /// Version string as declared.
    pub version: String,
    /// One-line description, with `package.nls.json` substitutions applied.
    pub description: String,
    /// Entry point declared by `main` (or `browser`). Never run by this crate.
    pub main: String,
    /// The raw `contributes` object, or `null`.
    pub contributes: Value,
}

/// Whether `id` is safe to use as a single folder name.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && !id.contains("..")
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Load one extension by id from `root`.
///
/// Accepts both a plain `<root>/<id>` folder and the versioned
/// `<root>/<id>-<version>` shape produced by VSIX installers.
pub fn load(root: &Path, id: &str) -> Option<NativeExt> {
    let id = id.trim().to_lowercase();
    if !valid_id(&id) {
        return None;
    }
    let folder = folder_for(root, &id)?;
    read_folder(&folder)
}

/// Every extension under `root`, sorted by display name.
///
/// Folders without a readable manifest are skipped; one bad extension never
/// hides the others.
pub fn installed(root: &Path) -> Vec<NativeExt> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut extensions: Vec<NativeExt> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| read_folder(&entry.path()))
        .filter(|extension| !extension.id.is_empty())
        .collect();
    extensions.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    extensions
}

/// Remove an installed extension folder.
///
/// The id must be a plain extension id and must resolve to a directory whose
/// canonical parent is `root`; anything else is refused. This is the only
/// destructive operation in the crate.
pub fn remove(root: &Path, id: &str) -> Result<()> {
    let id = id.trim().to_lowercase();
    if !valid_id(&id) {
        return Err(Error::InvalidName(id));
    }
    let folder = folder_for(root, &id)
        .ok_or_else(|| Error::NotFound(format!("{id} is not installed in {}", root.display())))?;
    let canonical_root = root
        .canonicalize()
        .map_err(|error| Error::read(root, error))?;
    let canonical_folder = folder
        .canonicalize()
        .map_err(|error| Error::read(&folder, error))?;
    if canonical_folder == canonical_root
        || canonical_folder.parent() != Some(canonical_root.as_path())
    {
        return Err(Error::UnsafeEntry(folder.display().to_string()));
    }
    std::fs::remove_dir_all(&canonical_folder)
        .map_err(|error| Error::write(&canonical_folder, error))
}

fn folder_for(root: &Path, id: &str) -> Option<PathBuf> {
    let direct = root.join(id);
    if direct.is_dir() {
        return Some(direct);
    }
    let mut versioned = None;
    for entry in std::fs::read_dir(root).ok()?.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name == id {
            return Some(path);
        }
        if name
            .strip_prefix(id)
            .is_some_and(|rest| rest.starts_with('-') && rest.len() > 1)
        {
            versioned = Some(path);
        }
    }
    versioned
}

fn read_folder(folder: &Path) -> Option<NativeExt> {
    for name in ["extension.json", "package.json"] {
        let path = folder.join(name);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(value) = jsonc::parse(&text) else {
            continue;
        };
        if !value.is_object() {
            continue;
        }
        return Some(from_manifest(&value, folder));
    }
    None
}

fn string(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or("")
        .to_string()
}

fn from_manifest(value: &Value, folder: &Path) -> NativeExt {
    let mut publisher = string(value, "publisher");
    let mut name = string(value, "name");
    if publisher.is_empty() || name.is_empty() {
        if let Some((from_publisher, from_name)) = folder_id(folder) {
            if publisher.is_empty() {
                publisher = from_publisher;
            }
            if name.is_empty() {
                name = from_name;
            }
        }
    }
    let declared = string(value, "id");
    let id = if declared.is_empty() {
        if publisher.is_empty() || name.is_empty() {
            String::new()
        } else {
            format!("{publisher}.{name}").to_lowercase()
        }
    } else {
        declared.to_lowercase()
    };
    let main = {
        let main = string(value, "main");
        if main.is_empty() {
            string(value, "browser")
        } else {
            main
        }
    };
    NativeExt {
        id,
        name,
        publisher,
        version: string(value, "version"),
        description: localized(folder, &string(value, "description")),
        main,
        contributes: value.get("contributes").cloned().unwrap_or(Value::Null),
    }
}

/// Derive `(publisher, name)` from a `publisher.name-version` folder name.
fn folder_id(folder: &Path) -> Option<(String, String)> {
    let folder = folder.file_name()?.to_string_lossy().to_lowercase();
    let (publisher, rest) = folder.split_once('.')?;
    let name = rest.split('-').next()?.trim();
    if publisher.is_empty() || name.is_empty() {
        return None;
    }
    Some((publisher.to_string(), name.to_string()))
}

/// Resolve a `%key%` description through `package.nls.json` when present.
fn localized(folder: &Path, text: &str) -> String {
    let Some(key) = text
        .strip_prefix('%')
        .and_then(|text| text.strip_suffix('%'))
    else {
        return text.to_string();
    };
    let Some(nls) = std::fs::read_to_string(folder.join("package.nls.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    else {
        return text.to_string();
    };
    match nls.get(key) {
        Some(Value::String(value)) => value.clone(),
        Some(object) => object
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or(text)
            .to_string(),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn extension(root: &Path, folder: &str, file: &str, text: &str) {
        let dir = root.join(folder);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(file), text).unwrap();
    }

    #[test]
    fn loads_package_json_and_extension_json() {
        let root = tempfile::tempdir().unwrap();
        extension(
            root.path(),
            "acme.night-1.2.3",
            "package.json",
            r#"{ "publisher": "acme", "name": "night", "version": "1.2.3",
                 "displayName": "Night", "description": "%desc%", "main": "./out/main.js",
                 "contributes": { "themes": [{ "path": "./themes/night.json" }] } }"#,
        );
        fs::write(
            root.path().join("acme.night-1.2.3/package.nls.json"),
            r#"{ "desc": "A dark theme" }"#,
        )
        .unwrap();
        extension(
            root.path(),
            "other.tool",
            "extension.json",
            "// a native manifest\n{ \"id\": \"other.tool\", \"name\": \"tool\", \"publisher\": \"other\", \"version\": \"0.1.0\", \"description\": \"Tool\", }",
        );

        let night = load(root.path(), "ACME.NIGHT").unwrap();
        assert_eq!(night.id, "acme.night");
        assert_eq!(
            (night.name.as_str(), night.publisher.as_str()),
            ("night", "acme")
        );
        assert_eq!(night.version, "1.2.3");
        assert_eq!(night.description, "A dark theme");
        assert_eq!(night.main, "./out/main.js");
        assert_eq!(
            night.contributes["themes"][0]["path"],
            json!("./themes/night.json")
        );

        let tool = load(root.path(), "other.tool").unwrap();
        assert_eq!(
            (
                tool.id.as_str(),
                tool.description.as_str(),
                tool.main.as_str()
            ),
            ("other.tool", "Tool", "")
        );
        assert_eq!(tool.contributes, Value::Null);

        let all = installed(root.path());
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, "acme.night");
    }

    #[test]
    fn tolerates_missing_fields_and_bad_folders() {
        let root = tempfile::tempdir().unwrap();
        extension(root.path(), "broken", "package.json", "not json");
        extension(
            root.path(),
            "partial",
            "package.json",
            r#"{ "name": "partial" }"#,
        );
        extension(
            root.path(),
            "full.thing",
            "package.json",
            r#"{ "publisher": "full", "name": "thing", "browser": "browser.js" }"#,
        );
        let all = installed(root.path());
        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(all[0].id, "full.thing");
        let full = load(root.path(), "full.thing").unwrap();
        assert_eq!(
            (full.main.as_str(), full.version.as_str()),
            ("browser.js", "")
        );
        let partial = load(root.path(), "partial").unwrap();
        assert_eq!(partial.id, "");
        assert_eq!(load(root.path(), "../escape"), None);
        assert_eq!(load(root.path(), ""), None);
        assert!(installed(&root.path().join("missing")).is_empty());
    }

    #[test]
    fn remove_validates_paths() {
        let root = tempfile::tempdir().unwrap();
        extension(
            root.path(),
            "acme.night-1.0.0",
            "package.json",
            r#"{ "publisher": "acme", "name": "night", "version": "1.0.0" }"#,
        );
        assert!(matches!(
            remove(root.path(), "../acme.night"),
            Err(Error::InvalidName(_))
        ));
        assert!(matches!(
            remove(root.path(), "a/b"),
            Err(Error::InvalidName(_))
        ));
        assert!(matches!(remove(root.path(), "acme.night"), Ok(())));
        assert!(!root.path().join("acme.night-1.0.0").exists());
        assert!(matches!(
            remove(root.path(), "acme.night"),
            Err(Error::NotFound(_))
        ));
        assert!(matches!(
            remove(root.path(), ""),
            Err(Error::InvalidName(_))
        ));
    }

    #[test]
    fn folder_ids_split_publisher_name_and_version() {
        assert_eq!(
            folder_id(Path::new("/x/ms-python.python-2024.1.0")),
            Some(("ms-python".to_string(), "python".to_string()))
        );
        assert_eq!(folder_id(Path::new("/x/no-dot")), None);
        assert_eq!(
            folder_id(Path::new("/x/a.b-1.0.0")),
            Some(("a".to_string(), "b".to_string()))
        );
    }
}
