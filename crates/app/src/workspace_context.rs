//! A compact description of the open workspace, sent with an agent message.
//!
//! The agent starts every chat without knowing what the project looks like.
//! Re-reading a large repository on every turn is wasteful, so the overview is
//! built only when the workspace signature changes: folder layout, manifests,
//! README, file map, language counts, Git state and open tabs. It is capped so
//! a monorepo cannot flood the prompt.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use tavryne_filesystem::{GitStatus, GitStatuses};

/// Hard cap for the whole block, matching the reference's context budget.
pub const MAX_CHARS: usize = 14_000;
const MAP_CHARS: usize = 7_000;
const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
const MAX_README_CHARS: usize = 400;

const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    ".git",
    "dist",
    "build",
    ".venv",
    "venv",
    "env",
    "__pycache__",
    ".next",
    ".cache",
    "vendor",
    ".idea",
    ".vscode",
    "out",
    "coverage",
    "obj",
    "Pods",
];

/// Everything the overview needs, gathered by the application core.
pub struct Inputs<'a> {
    pub root: &'a Path,
    pub files: &'a [PathBuf],
    pub git: Option<&'a GitStatuses>,
    pub tabs: &'a [String],
}

/// Build the text block prepended to an agent prompt.
pub fn overview(inputs: &Inputs<'_>) -> String {
    let name = inputs
        .root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| inputs.root.display().to_string());
    let mut out = String::from(
        "Workspace overview from Tavryne Code, the editor the user is working in. \
         Use it to understand what they mean; read files with your tools when you \
         need the details.\n",
    );
    let _ = writeln!(
        out,
        "\nFolder {name} (main folder, your working directory): {}",
        inputs.root.display()
    );
    for kind in project_kinds(inputs.root) {
        let _ = writeln!(out, "  - {kind}");
    }
    if let Some(readme) = readme(inputs.root) {
        let _ = writeln!(out, "  README: {readme}");
    }
    out.push_str(&layout(inputs.root, inputs.files));
    out.push_str(&file_map(inputs.root, inputs.files, MAP_CHARS));

    let _ = writeln!(
        out,
        "\nFiles: {} in total; by language: {}",
        inputs.files.len(),
        languages(inputs.files)
    );
    if let Some(git) = inputs.git.filter(|git| git.is_repository()) {
        let _ = writeln!(out, "{}", git_line(git, inputs.root));
    }
    if !inputs.tabs.is_empty() {
        let _ = writeln!(
            out,
            "Open in the editor: {}",
            first_n(inputs.tabs.iter().cloned(), 12)
        );
    }
    if out.len() > MAX_CHARS {
        let cut = (0..=MAX_CHARS)
            .rev()
            .find(|index| out.is_char_boundary(*index))
            .unwrap_or(0);
        out.truncate(cut);
        out.push_str("\n(overview cut short)\n");
    }
    out
}

/// A stable hash of the facts that change the overview.
///
/// Open tabs are deliberately left out: switching tabs should not resend a
/// whole project map. A new or removed file, a branch change or a different
/// set of uncommitted paths does.
pub fn signature(root: &Path, file_count: usize, git: Option<&GitStatuses>) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    root.hash(&mut hasher);
    file_count.hash(&mut hasher);
    if let Some(git) = git.filter(|git| git.is_repository()) {
        git.branch.hash(&mut hasher);
        git.files.len().hash(&mut hasher);
        git.staged_count().hash(&mut hasher);
        git.unstaged_count().hash(&mut hasher);
    }
    hasher.finish()
}

/// What kind of project each manifest in the folder describes.
///
/// This is a deliberately small set of cheap checks. It is not a build-system
/// detector; it gives the agent enough vocabulary to understand a request such
/// as "add a route" or "fix the Gradle build" before it reads files.
pub fn project_kinds(root: &Path) -> Vec<String> {
    let mut kinds = Vec::new();

    if let Some(text) = read_small(&root.join("package.json")) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            let name = value
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("(unnamed)");
            let mut line = format!("Node.js package \"{name}\"");
            let scripts = json_keys(&value, "scripts");
            if !scripts.is_empty() {
                let _ = write!(line, "; npm scripts: {}", first_n(scripts, 10));
            }
            let mut deps = json_keys(&value, "dependencies");
            deps.extend(json_keys(&value, "devDependencies"));
            deps.sort();
            deps.dedup();
            if !deps.is_empty() {
                let _ = write!(line, "; dependencies: {}", first_n(deps, 14));
            }
            kinds.push(line);
        }
    }

    for (file, label) in [
        ("tsconfig.json", "TypeScript"),
        ("vite.config.ts", "Vite"),
        ("vite.config.js", "Vite"),
        ("next.config.js", "Next.js"),
        ("next.config.mjs", "Next.js"),
        ("next.config.ts", "Next.js"),
        ("nuxt.config.ts", "Nuxt"),
        ("svelte.config.js", "SvelteKit"),
        ("astro.config.mjs", "Astro"),
        ("tailwind.config.js", "Tailwind CSS"),
        ("tailwind.config.ts", "Tailwind CSS"),
        ("manage.py", "Django (manage.py)"),
        ("Dockerfile", "Docker (Dockerfile)"),
        ("docker-compose.yml", "Docker Compose"),
        ("compose.yaml", "Docker Compose"),
        ("tauri.conf.json", "Tauri"),
        ("pubspec.yaml", "Flutter / Dart (pubspec.yaml)"),
        ("build.gradle", "Gradle"),
        ("build.gradle.kts", "Gradle (Kotlin)"),
        ("CMakeLists.txt", "CMake"),
        ("Gemfile", "Ruby (Gemfile)"),
        ("mix.exs", "Elixir (mix.exs)"),
        ("deno.json", "Deno"),
        ("bun.lockb", "Bun"),
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "Yarn"),
    ] {
        if root.join(file).exists() {
            push_unique(&mut kinds, label);
        }
    }

    if let Some(text) = read_small(&root.join("Cargo.toml")) {
        let name = toml_value(&text, "package", "name")
            .or_else(|| {
                text.contains("[workspace]")
                    .then(|| "workspace".to_string())
            })
            .unwrap_or_else(|| "(unnamed)".to_string());
        let deps = toml_keys(&text, "dependencies");
        let mut line = format!("Rust crate \"{name}\"");
        if !deps.is_empty() {
            let _ = write!(line, "; dependencies: {}", first_n(deps, 14));
        }
        kinds.push(line);
    }

    if let Some(text) = read_small(&root.join("pyproject.toml")) {
        let name = toml_value(&text, "project", "name")
            .or_else(|| toml_value(&text, "tool.poetry", "name"))
            .unwrap_or_else(|| "(unnamed)".to_string());
        let deps = pyproject_dependencies(&text);
        let mut line = format!("Python project \"{name}\" (pyproject.toml)");
        if !deps.is_empty() {
            let _ = write!(line, "; dependencies: {}", first_n(deps, 14));
        }
        kinds.push(line);
    }

    if let Some(text) = read_small(&root.join("requirements.txt")) {
        let deps: Vec<String> = text.lines().filter_map(requirement_name).collect();
        kinds.push(format!("Python requirements.txt: {}", first_n(deps, 16)));
    }

    if let Some(text) = read_small(&root.join("go.mod")) {
        let module = text
            .lines()
            .find_map(|line| line.strip_prefix("module "))
            .unwrap_or("?")
            .trim();
        kinds.push(format!("Go module {module}"));
    }

    if let Some(text) = read_small(&root.join("composer.json")) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            let name = value
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("(unnamed)");
            let requires = json_keys(&value, "require");
            kinds.push(format!(
                "PHP Composer package {name}; requires: {}",
                first_n(requires, 12)
            ));
        }
    }

    if let Some(text) = read_small(&root.join("pom.xml")) {
        let id = text
            .split("<artifactId>")
            .nth(1)
            .and_then(|rest| rest.split('<').next())
            .unwrap_or("?");
        kinds.push(format!("Maven project {id}"));
    }

    if let Some(text) = read_small(&root.join("plugin.yml"))
        .or_else(|| read_small(&root.join("src/main/resources/plugin.yml")))
    {
        let name = text
            .lines()
            .find_map(|line| line.strip_prefix("name:"))
            .unwrap_or("?")
            .trim();
        kinds.push(format!("Minecraft (Bukkit/Paper) plugin {name}"));
    }

    if root.join("server.properties").exists() {
        kinds.push("Minecraft server folder (server.properties)".to_string());
    }

    if let Some(text) = read_small(&root.join("Makefile")) {
        let targets: Vec<String> = text
            .lines()
            .filter_map(|line| line.split_once(':').map(|(target, _)| target))
            .filter(|target| {
                !target.is_empty()
                    && !target.starts_with(['\t', '.', '#', ' '])
                    && !target.contains(['=', '$', ' '])
            })
            .map(str::to_string)
            .collect();
        if !targets.is_empty() {
            kinds.push(format!("Makefile targets: {}", first_n(targets, 10)));
        }
    }

    if let Ok(entries) = std::fs::read_dir(root.join(".github").join("workflows")) {
        let workflows: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.path().is_file())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        if !workflows.is_empty() {
            kinds.push(format!(
                "GitHub Actions workflows: {}",
                first_n(workflows, 8)
            ));
        }
    }

    for venv in [".venv", "venv", "env"] {
        if root.join(venv).join("pyvenv.cfg").is_file() {
            kinds.push(format!("Python virtual environment in {venv}/"));
            break;
        }
    }

    kinds
}

fn readme(root: &Path) -> Option<String> {
    let text = [
        "README.md",
        "readme.md",
        "README.MD",
        "README.txt",
        "README",
    ]
    .iter()
    .find_map(|name| read_small(&root.join(name)))?;
    let mut out = String::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            if out.len() > 60 {
                break;
            }
            continue;
        }
        if line.starts_with('<') || line.starts_with("[![") || line.starts_with("![") {
            continue;
        }
        let line = line.trim_start_matches('#').trim();
        if line.is_empty() || line.starts_with("---") {
            continue;
        }
        out.push_str(line);
        out.push(' ');
        if out.len() > MAX_README_CHARS {
            break;
        }
    }
    let out = out.trim();
    (!out.is_empty()).then(|| out.chars().take(MAX_README_CHARS).collect())
}

fn layout(root: &Path, files: &[PathBuf]) -> String {
    let mut dirs: BTreeMap<String, usize> = BTreeMap::new();
    let mut top: Vec<String> = Vec::new();
    for file in files {
        let Some(relative) = relative(root, file) else {
            continue;
        };
        match relative.split_once('/') {
            Some((directory, _)) => {
                if !skip_dir(directory) {
                    *dirs.entry(directory.to_string()).or_default() += 1;
                }
            }
            None => top.push(relative.to_string()),
        }
    }
    let mut out = String::new();
    if !dirs.is_empty() {
        let shown = dirs.iter().map(|(dir, count)| format!("{dir}/ ({count})"));
        let _ = writeln!(out, "  folders: {}", first_n(shown, 24));
    }
    if !top.is_empty() {
        let _ = writeln!(out, "  files: {}", first_n(top, 24));
    }
    out
}

fn file_map(root: &Path, files: &[PathBuf], budget: usize) -> String {
    let mut by_dir: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in files {
        let Some(relative) = relative(root, file) else {
            continue;
        };
        let (directory, name) = match relative.rsplit_once('/') {
            Some((directory, name)) => (directory, name),
            None => ("", relative.as_str()),
        };
        if directory.split('/').any(skip_dir) || name.is_empty() {
            continue;
        }
        by_dir
            .entry(directory.to_string())
            .or_default()
            .push(name.to_string());
    }
    if by_dir.is_empty() {
        return String::new();
    }

    let total: usize = by_dir.values().map(Vec::len).sum();
    // Start by showing every name. If the whole map is over budget, halve the
    // per-folder allowance until it fits, matching the reference's behaviour.
    let mut per = usize::MAX;
    loop {
        let size: usize = by_dir
            .iter()
            .map(|(directory, names)| {
                directory.len()
                    + 4
                    + names
                        .iter()
                        .take(per)
                        .map(|name| name.len() + 2)
                        .sum::<usize>()
                    + 8
            })
            .sum();
        if size <= budget || per <= 3 {
            break;
        }
        per = if per == usize::MAX {
            by_dir.values().map(Vec::len).max().unwrap_or(1) / 2
        } else {
            (per * 2 / 3).max(3)
        };
    }

    let mut out = format!(
        "  file map ({total} files; open what you need directly, no need to list every folder):\n"
    );
    for (directory, mut names) in by_dir {
        if out.len() > budget {
            out.push_str("    … (more folders: use your search tools)\n");
            break;
        }
        names.sort_unstable();
        let shown = first_n(names.iter().cloned(), per.max(1));
        let label = if directory.is_empty() {
            "./".to_string()
        } else {
            format!("{directory}/")
        };
        let _ = writeln!(out, "    {label}: {shown}");
    }
    out
}

fn languages(files: &[PathBuf]) -> String {
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for file in files {
        let Some(extension) = file.extension().and_then(|extension| extension.to_str()) else {
            continue;
        };
        if let Some(label) = language(extension) {
            *counts.entry(label).or_default() += 1;
        }
    }
    let mut counts: Vec<(&str, usize)> = counts.into_iter().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    first_n(
        counts
            .into_iter()
            .map(|(language, count)| format!("{language} {count}")),
        8,
    )
}

fn language(extension: &str) -> Option<&'static str> {
    Some(match extension.to_ascii_lowercase().as_str() {
        "rs" => "Rust",
        "py" | "pyw" => "Python",
        "js" | "mjs" | "cjs" => "JavaScript",
        "jsx" => "JavaScript JSX",
        "ts" | "mts" | "cts" => "TypeScript",
        "tsx" => "TypeScript JSX",
        "go" => "Go",
        "java" => "Java",
        "kt" | "kts" => "Kotlin",
        "c" => "C",
        "h" => "C/C++ header",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" => "C++",
        "cs" => "C#",
        "rb" => "Ruby",
        "php" => "PHP",
        "swift" => "Swift",
        "dart" => "Dart",
        "html" | "htm" => "HTML",
        "css" => "CSS",
        "scss" | "sass" => "Sass",
        "vue" => "Vue",
        "svelte" => "Svelte",
        "md" | "markdown" => "Markdown",
        "json" => "JSON",
        "toml" => "TOML",
        "yaml" | "yml" => "YAML",
        "xml" => "XML",
        "sql" => "SQL",
        "sh" | "bash" | "zsh" => "Shell",
        "ps1" => "PowerShell",
        "lua" => "Lua",
        "r" => "R",
        "ex" | "exs" => "Elixir",
        "hs" => "Haskell",
        "zig" => "Zig",
        "nim" => "Nim",
        "scala" => "Scala",
        "pl" => "Perl",
        _ => return None,
    })
}

fn git_line(git: &GitStatuses, workspace_root: &Path) -> String {
    let branch = git.branch.as_deref().unwrap_or("(detached)");
    let mut line = format!("Git: branch {branch}");
    if let Some(upstream) = &git.upstream {
        let _ = write!(
            line,
            ", tracking {upstream} ({} ahead, {} behind)",
            git.ahead, git.behind
        );
    }
    let base = git.root.as_deref().unwrap_or(workspace_root);
    let changed: Vec<String> = git
        .files
        .iter()
        .filter_map(|(path, status)| {
            let marker = status
                .decoration()
                .filter(|status| *status != GitStatus::Ignored)?;
            let path = relative(base, path)
                .or_else(|| relative(workspace_root, path))
                .unwrap_or_else(|| path.display().to_string());
            Some(format!("{} {path}", marker.letter()))
        })
        .collect();
    if changed.is_empty() {
        line.push_str("; no uncommitted changes");
    } else {
        let _ = write!(line, "; uncommitted: {}", first_n(changed, 15));
    }
    line
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    let text = relative.to_string_lossy().replace('\\', "/");
    let text = text.trim_matches('/');
    (!text.is_empty()).then(|| text.to_string())
}

fn skip_dir(name: &str) -> bool {
    SKIP_DIRS.contains(&name) || (name.starts_with('.') && name != ".github")
}

fn read_small(path: &Path) -> Option<String> {
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn json_keys(value: &serde_json::Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(serde_json::Value::as_object)
        .map(|object| object.keys().cloned().collect())
        .unwrap_or_default()
}

fn toml_keys(text: &str, section: &str) -> Vec<String> {
    let mut in_section = false;
    let mut keys = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_section = line == format!("[{section}]");
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some((key, _)) = line.split_once('=') {
            let key = key.trim().trim_matches('"');
            if !key.is_empty() && !key.starts_with('#') {
                keys.push(key.to_string());
            }
        }
    }
    keys
}

fn toml_value(text: &str, section: &str, key: &str) -> Option<String> {
    let mut in_section = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_section = line == format!("[{section}]");
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some((candidate, value)) = line.split_once('=') {
            if candidate.trim() == key {
                return Some(value.trim().trim_matches('"').to_string());
            }
        }
    }
    None
}

fn pyproject_dependencies(text: &str) -> Vec<String> {
    let mut deps: Vec<String> = toml_keys(text, "tool.poetry.dependencies")
        .into_iter()
        .filter(|dependency| dependency != "python")
        .collect();
    if let Some(start) = text.find("dependencies = [") {
        let rest = &text[start + "dependencies = [".len()..];
        let body = rest.split(']').next().unwrap_or(rest);
        for dependency in body.split(',') {
            let dependency = dependency
                .trim()
                .trim_matches(['"', '\'', '\n', '\r', '\t', ' ']);
            if let Some(name) = requirement_name(dependency) {
                if !deps.contains(&name) {
                    deps.push(name);
                }
            }
        }
    }
    deps
}

fn requirement_name(line: &str) -> Option<String> {
    let line = line.split(" #").next()?.trim();
    if line.is_empty() || line.starts_with('#') || line.starts_with('-') {
        return None;
    }
    let end = line
        .find(|character: char| "=<>~!;[@ ".contains(character))
        .unwrap_or(line.len());
    let name = line[..end].trim();
    (!name.is_empty()).then(|| name.to_string())
}

fn first_n(items: impl IntoIterator<Item = String>, max: usize) -> String {
    let mut items = items.into_iter();
    let mut shown = Vec::with_capacity(max.min(64));
    for _ in 0..max {
        match items.next() {
            Some(item) => shown.push(item),
            None => return shown.join(", "),
        }
    }
    let more = items.count();
    let mut text = shown.join(", ");
    if more > 0 {
        let _ = write!(text, " (+{more})");
    }
    text
}

fn push_unique(values: &mut Vec<String>, value: &str) {
    if !values.iter().any(|existing| existing == value) {
        values.push(value.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs;

    use tavryne_filesystem::GitFileStatus;

    #[test]
    fn summarises_manifests_readme_layout_and_files() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"demo\"\n[dependencies]\nserde = \"1\"\ntokio = \"1\"\n",
        )
        .unwrap();
        fs::write(root.join("README.md"), "# Demo\n\nA small service.\n").unwrap();
        let files = vec![root.join("src").join("main.rs"), root.join("Cargo.toml")];
        let overview = overview(&Inputs {
            root,
            files: &files,
            git: None,
            tabs: &["src/main.rs (active, line 3)".to_string()],
        });
        assert!(overview.contains("Rust crate \"demo\""), "{overview}");
        assert!(
            overview.contains("dependencies: serde, tokio"),
            "{overview}"
        );
        assert!(
            overview.contains("README: Demo A small service."),
            "{overview}"
        );
        assert!(overview.contains("folders: src/ (1)"), "{overview}");
        assert!(overview.contains("src/: main.rs"), "{overview}");
        assert!(overview.contains("Rust 1"), "{overview}");
        assert!(
            overview.contains("Open in the editor: src/main.rs (active, line 3)"),
            "{overview}"
        );
    }

    #[test]
    fn parses_node_python_and_requirements_manifests() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fs::write(
            root.join("package.json"),
            r#"{"name":"shop","scripts":{"dev":"vite","build":"vite build"},"dependencies":{"react":"18"}}"#,
        )
        .unwrap();
        fs::write(
            root.join("pyproject.toml"),
            "[project]\nname = \"api\"\ndependencies = [\n  \"flask>=3\",\n  \"requests; python_version > '3.8'\",\n]\n",
        )
        .unwrap();
        fs::write(
            root.join("requirements.txt"),
            "django==5\n# note\n-c constraints.txt\n",
        )
        .unwrap();
        let kinds = project_kinds(root);
        assert!(
            kinds
                .iter()
                .any(|kind| kind.contains("Node.js package \"shop\"")
                    && kind.contains("npm scripts: dev, build")),
            "{kinds:?}"
        );
        assert!(
            kinds
                .iter()
                .any(|kind| kind.contains("Python project \"api\"")
                    && kind.contains("flask")
                    && kind.contains("requests")),
            "{kinds:?}"
        );
        assert!(
            kinds
                .iter()
                .any(|kind| kind.contains("requirements.txt: django")),
            "{kinds:?}"
        );
    }

    #[test]
    fn summarises_git_and_changes_the_signature() {
        let root = PathBuf::from("/work/demo");
        let mut git = GitStatuses {
            root: Some(root.clone()),
            branch: Some("main".to_string()),
            upstream: Some("origin/main".to_string()),
            ahead: 2,
            behind: 1,
            detached: false,
            operation: None,
            files: BTreeMap::new(),
            renamed_from: BTreeMap::new(),
        };
        git.files.insert(
            root.join("src/lib.rs"),
            GitFileStatus::new(None, Some(GitStatus::Modified)),
        );
        git.files.insert(
            root.join("src/new.rs"),
            GitFileStatus::new(None, Some(GitStatus::Untracked)),
        );
        let overview = overview(&Inputs {
            root: &root,
            files: &[],
            git: Some(&git),
            tabs: &[],
        });
        assert!(
            overview.contains("Git: branch main, tracking origin/main (2 ahead, 1 behind)"),
            "{overview}"
        );
        assert!(overview.contains("M src/lib.rs"), "{overview}");
        assert!(overview.contains("U src/new.rs"), "{overview}");

        let before = signature(&root, 2, Some(&git));
        git.files.insert(
            root.join("src/extra.rs"),
            GitFileStatus::new(None, Some(GitStatus::Modified)),
        );
        assert_ne!(before, signature(&root, 2, Some(&git)));
        assert_ne!(before, signature(&root, 3, Some(&git)));
    }

    #[test]
    fn the_overview_stays_bounded() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let files: Vec<PathBuf> = (0..20_000)
            .map(|index| root.join(format!("folder{}/file_{index}.rs", index % 80)))
            .collect();
        let overview = overview(&Inputs {
            root,
            files: &files,
            git: None,
            tabs: &[],
        });
        assert!(overview.len() <= MAX_CHARS);
        // The file map shows a few names per folder instead of all 20,000.
        assert!(overview.matches("file_").count() < 1_000, "{overview}");
        assert!(overview.contains("file map (20000 files"), "{overview}");
    }

    #[test]
    fn the_final_size_guard_truncates() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let name = "x".repeat(20_000);
        fs::write(root.join("package.json"), format!(r#"{{"name":"{name}"}}"#)).unwrap();
        let overview = overview(&Inputs {
            root,
            files: &[],
            git: None,
            tabs: &[],
        });
        assert!(overview.contains("overview cut short"));
        assert!(overview.len() <= MAX_CHARS + "\n(overview cut short)\n".len());
    }
}
