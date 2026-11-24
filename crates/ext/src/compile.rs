//! Validation for VS Code extension manifests.
//!
//! The checker is deliberately read-only and dependency-free: it receives an
//! already parsed JSON value and returns human-readable problems. An empty
//! vector means the manifest has the shape VS Code expects. It never panics,
//! whatever the input contains.

use std::collections::BTreeSet;

use serde_json::Value;

/// Validate a parsed `package.json` / `extension.json` manifest.
///
/// Returns one message per problem, in the order the fields are checked.
/// Unknown keys are allowed, because VS Code ignores them too.
pub fn validate_manifest(manifest: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(object) = manifest.as_object() else {
        problems.push("the manifest must be a JSON object".to_string());
        return problems;
    };

    check_name(object.get("publisher"), "publisher", &mut problems);
    check_name(object.get("name"), "name", &mut problems);

    match object.get("version").and_then(Value::as_str) {
        None => problems.push("`version` is missing or not a string".to_string()),
        Some(version) if version.trim().is_empty() => {
            problems.push("`version` is empty".to_string())
        }
        Some(version) if !valid_version(version) => problems.push(format!(
            "`version` `{version}` is not a semantic version (expected major.minor.patch)"
        )),
        Some(_) => {}
    }

    for key in ["displayName", "description", "icon", "main", "browser"] {
        if let Some(value) = object.get(key) {
            if !value.is_string() {
                problems.push(format!("`{key}` must be a string"));
            }
        }
    }

    for key in ["main", "browser"] {
        if let Some(path) = object.get(key).and_then(Value::as_str) {
            if !path.is_empty() && !safe_relative(path) {
                problems.push(format!(
                    "`{key}` `{path}` must be a relative path inside the extension"
                ));
            }
        }
    }
    if let Some(icon) = object.get("icon").and_then(Value::as_str) {
        if !icon.is_empty() && !safe_relative(icon) {
            problems.push(format!(
                "`icon` `{icon}` must be a relative path inside the extension"
            ));
        }
    }

    match object.get("engines") {
        None => problems.push("`engines.vscode` is missing".to_string()),
        Some(Value::Object(engines)) => match engines.get("vscode") {
            None => problems.push("`engines.vscode` is missing".to_string()),
            Some(value) if !value.is_string() => {
                problems.push("`engines.vscode` must be a string".to_string())
            }
            Some(_) => {}
        },
        Some(_) => problems.push("`engines` must be an object".to_string()),
    }

    for key in ["activationEvents", "extensionDependencies", "extensionPack"] {
        if let Some(value) = object.get(key) {
            string_array(value, key, &mut problems);
        }
    }

    if let Some(contributes) = object.get("contributes") {
        validate_contributes(contributes, &mut problems);
    }

    problems
}

/// Parse JSON-with-comments and validate it.
///
/// A document that cannot be parsed produces exactly one problem.
pub fn validate_manifest_str(text: &str) -> Vec<String> {
    match crate::jsonc::parse(text) {
        Some(value) => validate_manifest(&value),
        None => vec!["the manifest is not valid JSON".to_string()],
    }
}

fn check_name(value: Option<&Value>, key: &str, problems: &mut Vec<String>) {
    let Some(value) = value else {
        problems.push(format!("`{key}` is missing"));
        return;
    };
    let Some(text) = value.as_str() else {
        problems.push(format!("`{key}` must be a string"));
        return;
    };
    let text = text.trim();
    if text.is_empty() {
        problems.push(format!("`{key}` is empty"));
    } else if !text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        problems.push(format!(
            "`{key}` `{text}` may only contain letters, digits, and `.`, `-` or `_`"
        ));
    }
}

fn valid_version(version: &str) -> bool {
    let core = version.trim().split(['-', '+']).next().unwrap_or_default();
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
        && !version.trim().is_empty()
}

fn safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.starts_with('\\')
        && !path.contains("..")
        && !path.contains(':')
        && !path.chars().any(char::is_control)
}

fn string_array(value: &Value, key: &str, problems: &mut Vec<String>) {
    let Some(items) = value.as_array() else {
        problems.push(format!("`{key}` must be an array"));
        return;
    };
    let mut seen = BTreeSet::new();
    for (index, item) in items.iter().enumerate() {
        match item.as_str().map(str::trim).filter(|text| !text.is_empty()) {
            None => problems.push(format!("`{key}[{index}]` must be a non-empty string")),
            Some(text) if !seen.insert(text) => problems.push(format!("`{key}` repeats `{text}`")),
            Some(_) => {}
        }
    }
}

fn validate_contributes(contributes: &Value, problems: &mut Vec<String>) {
    let Some(object) = contributes.as_object() else {
        problems.push("`contributes` must be an object".to_string());
        return;
    };

    // Keys whose value has to be an array.
    for key in [
        "themes",
        "iconThemes",
        "productIconThemes",
        "languages",
        "grammars",
        "snippets",
        "commands",
        "keybindings",
        "debuggers",
        "taskDefinitions",
        "problemMatchers",
        "problemPatterns",
        "colors",
        "jsonValidation",
        "localizations",
        "walkthroughs",
        "semanticTokenModifiers",
        "semanticTokenScopes",
        "notebooks",
        "notebookRenderer",
        "customEditors",
        "authentication",
        "resourceLabelFormatters",
    ] {
        if let Some(value) = object.get(key) {
            if !value.is_array() {
                problems.push(format!("`contributes.{key}` must be an array"));
            }
        }
    }

    // Keys whose value has to be an object.
    for key in ["menus", "views", "viewsContainers", "submenus"] {
        if let Some(value) = object.get(key) {
            if !value.is_object() {
                problems.push(format!("`contributes.{key}` must be an object"));
            }
        }
    }

    if let Some(value) = object.get("configuration") {
        if !value.is_object() && !value.is_array() {
            problems.push("`contributes.configuration` must be an object or an array".to_string());
        }
    }

    for key in ["themes", "iconThemes", "productIconThemes"] {
        if let Some(entries) = object.get(key).and_then(Value::as_array) {
            for (index, entry) in entries.iter().enumerate() {
                check_path_entry(entry, &format!("contributes.{key}[{index}]"), problems);
            }
        }
    }

    if let Some(languages) = object.get("languages").and_then(Value::as_array) {
        for (index, language) in languages.iter().enumerate() {
            let label = format!("contributes.languages[{index}]");
            let Some(language) = language.as_object() else {
                problems.push(format!("`{label}` must be an object"));
                continue;
            };
            let _ = required_string(language.get("id"), "id", &label, problems);
            for key in ["extensions", "filenames"] {
                if let Some(value) = language.get(key) {
                    string_array(value, &format!("{label}.{key}"), problems);
                }
            }
        }
    }

    if let Some(grammars) = object.get("grammars").and_then(Value::as_array) {
        for (index, grammar) in grammars.iter().enumerate() {
            check_required_path(grammar, &format!("contributes.grammars[{index}]"), problems);
        }
    }

    if let Some(snippets) = object.get("snippets").and_then(Value::as_array) {
        for (index, snippet) in snippets.iter().enumerate() {
            check_required_path(snippet, &format!("contributes.snippets[{index}]"), problems);
        }
    }

    if let Some(commands) = object.get("commands").and_then(Value::as_array) {
        let mut seen = BTreeSet::new();
        for (index, command) in commands.iter().enumerate() {
            let label = format!("contributes.commands[{index}]");
            let Some(command) = command.as_object() else {
                problems.push(format!("`{label}` must be an object"));
                continue;
            };
            let id = required_string(command.get("command"), "command", &label, problems);
            let _ = required_string(command.get("title"), "title", &label, problems);
            if let Some(id) = id {
                if !seen.insert(id.to_string()) {
                    problems.push(format!("`contributes.commands` repeats `{id}`"));
                }
            }
        }
    }

    if let Some(keybindings) = object.get("keybindings").and_then(Value::as_array) {
        for (index, binding) in keybindings.iter().enumerate() {
            let label = format!("contributes.keybindings[{index}]");
            let Some(binding) = binding.as_object() else {
                problems.push(format!("`{label}` must be an object"));
                continue;
            };
            let _ = required_string(binding.get("key"), "key", &label, problems);
            let _ = required_string(binding.get("command"), "command", &label, problems);
        }
    }

    if let Some(debuggers) = object.get("debuggers").and_then(Value::as_array) {
        for (index, debugger) in debuggers.iter().enumerate() {
            let label = format!("contributes.debuggers[{index}]");
            let Some(debugger) = debugger.as_object() else {
                problems.push(format!("`{label}` must be an object"));
                continue;
            };
            let _ = required_string(debugger.get("type"), "type", &label, problems);
        }
    }

    if let Some(menus) = object.get("menus").and_then(Value::as_object) {
        for (menu, items) in menus {
            let Some(items) = items.as_array() else {
                problems.push(format!("`contributes.menus.{menu}` must be an array"));
                continue;
            };
            for (index, item) in items.iter().enumerate() {
                let label = format!("contributes.menus.{menu}[{index}]");
                let Some(item) = item.as_object() else {
                    problems.push(format!("`{label}` must be an object"));
                    continue;
                };
                let _ = required_string(item.get("command"), "command", &label, problems);
            }
        }
    }
}

fn check_path_entry(entry: &Value, label: &str, problems: &mut Vec<String>) {
    let Some(entry) = entry.as_object() else {
        problems.push(format!("`{label}` must be an object"));
        return;
    };
    required_path(entry.get("path"), "path", label, problems);
}

fn check_required_path(entry: &Value, label: &str, problems: &mut Vec<String>) {
    let Some(entry) = entry.as_object() else {
        problems.push(format!("`{label}` must be an object"));
        return;
    };
    required_path(entry.get("path"), "path", label, problems);
    if entry.get("scopeName").is_some() {
        let _ = required_string(entry.get("scopeName"), "scopeName", label, problems);
    }
}

fn required_path(value: Option<&Value>, key: &str, label: &str, problems: &mut Vec<String>) {
    match value.and_then(Value::as_str) {
        None => problems.push(format!("`{label}.{key}` is missing or not a string")),
        Some(path) if !safe_relative(path) => problems.push(format!(
            "`{label}.{key}` `{path}` must be a relative path inside the extension"
        )),
        Some(_) => {}
    }
}

fn required_string<'a>(
    value: Option<&'a Value>,
    key: &str,
    label: &str,
    problems: &mut Vec<String>,
) -> Option<&'a str> {
    match value.and_then(Value::as_str).map(str::trim) {
        None | Some("") => {
            problems.push(format!("`{label}.{key}` is missing or empty"));
            None
        }
        Some(text) => Some(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn valid() -> Value {
        json!({
            "publisher": "acme",
            "name": "night",
            "version": "1.2.3",
            "displayName": "Night",
            "description": "A theme",
            "engines": { "vscode": "^1.85.0" },
            "main": "./out/main.js",
            "activationEvents": ["onStartupFinished"],
            "contributes": {
                "themes": [{ "label": "Night", "path": "./themes/night.json" }],
                "languages": [{ "id": "night", "extensions": [".night"] }],
                "commands": [{ "command": "night.open", "title": "Open Night" }],
                "keybindings": [{ "key": "ctrl+k", "command": "night.open" }]
            }
        })
    }

    #[test]
    fn a_complete_manifest_has_no_problems() {
        assert_eq!(validate_manifest(&valid()), Vec::<String>::new());
    }

    #[test]
    fn missing_required_fields_are_reported() {
        let problems = validate_manifest(&json!({}));
        for expected in [
            "`publisher` is missing",
            "`name` is missing",
            "`version` is missing",
        ] {
            assert!(
                problems.iter().any(|problem| problem.contains(expected)),
                "{expected} in {problems:?}"
            );
        }
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("engines.vscode"))
        );
        assert!(validate_manifest(&json!([])).len() == 1);
    }

    #[test]
    fn bad_values_and_versions_are_reported() {
        let mut manifest = valid();
        manifest["version"] = json!("1.0");
        manifest["main"] = json!("../escape.js");
        manifest["icon"] = json!("/abs/icon.png");
        manifest["publisher"] = json!("bad publisher");
        manifest["engines"] = json!("nope");
        let problems = validate_manifest(&manifest);
        assert!(
            problems.iter().any(|p| p.contains("semantic version")),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.contains("`main`")),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.contains("`icon`")),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.contains("`publisher`")),
            "{problems:?}"
        );
        assert!(
            problems
                .iter()
                .any(|p| p.contains("`engines` must be an object")),
            "{problems:?}"
        );

        assert!(valid_version("1.2.3"));
        assert!(valid_version("1.2.3-beta.1"));
        assert!(!valid_version("1.2"));
        assert!(!valid_version("v1.2.3"));
        assert!(!valid_version("1.2.x"));
    }

    #[test]
    fn contributes_are_checked() {
        let mut manifest = valid();
        manifest["contributes"]["themes"][0]["path"] = json!("../../outside.json");
        manifest["contributes"]["commands"] = json!([
            { "command": "a", "title": "A" },
            { "command": "a" },
            { "title": "no command" }
        ]);
        manifest["contributes"]["menus"] = json!({ "editor/context": [{ "title": "no command" }] });
        manifest["contributes"]["languages"] = json!([{ "extensions": [".x"] }]);
        manifest["contributes"]["snippets"] = json!([{ "language": "x" }]);
        manifest["contributes"]["views"] = json!([]);
        let problems = validate_manifest(&manifest);
        let text = problems.join("\n");
        assert!(text.contains("contributes.themes[0].path"), "{text}");
        assert!(text.contains("repeats `a`"), "{text}");
        assert!(text.contains("contributes.commands[1].title"), "{text}");
        assert!(text.contains("contributes.commands[2].command"), "{text}");
        assert!(
            text.contains("contributes.menus.editor/context[0].command"),
            "{text}"
        );
        assert!(text.contains("contributes.languages[0].id"), "{text}");
        assert!(text.contains("contributes.snippets[0].path"), "{text}");
        assert!(
            text.contains("`contributes.views` must be an object"),
            "{text}"
        );
    }

    #[test]
    fn strings_that_are_not_manifests_are_reported() {
        assert_eq!(
            validate_manifest_str("not json"),
            vec!["the manifest is not valid JSON".to_string()]
        );
        assert!(
            validate_manifest_str(r#"{ "publisher": "a", }"#)
                .iter()
                .any(|problem| problem.contains("`name` is missing"))
        );
        let problems = validate_manifest(&json!({
            "publisher": "acme", "name": "night", "version": "1.0.0",
            "engines": { "vscode": "^1.85.0" },
            "activationEvents": ["a", "a", 3]
        }));
        assert!(
            problems.iter().any(|p| p.contains("repeats `a`")),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.contains("activationEvents[2]")),
            "{problems:?}"
        );
    }
}
