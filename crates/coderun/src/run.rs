use std::env;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::discovery::CodeRunInstall;
#[cfg(test)]
use crate::discovery::DiscoverySource;
use crate::error::{CodeRunError, Result};
use crate::languages::{Language, language_for_path};

/// What CodeRun should do with the source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    /// Compile when needed, run, and forward program arguments.
    Run,
    /// Compile without running.
    Compile,
    /// Remove generated artifacts.
    Clean,
}

impl RunMode {
    pub fn option(self) -> Option<&'static str> {
        match self {
            Self::Run => None,
            Self::Compile => Some("--compile"),
            Self::Clean => Some("--clean"),
        }
    }

    pub fn allows_program_arguments(self) -> bool {
        self == Self::Run
    }
}

impl fmt::Display for RunMode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Run => formatter.write_str("run"),
            Self::Compile => formatter.write_str("compile"),
            Self::Clean => formatter.write_str("clean"),
        }
    }
}

/// The runtime CodeRun uses for JavaScript and TypeScript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsRuntime {
    Node,
    Bun,
    Deno,
}

impl JsRuntime {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::Bun => "bun",
            Self::Deno => "deno",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "node" => Some(Self::Node),
            "bun" => Some(Self::Bun),
            "deno" => Some(Self::Deno),
            _ => None,
        }
    }
}

impl fmt::Display for JsRuntime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Where the program runs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum WorkingDirectory {
    /// The workspace root, falling back to the source file's directory.
    #[default]
    Workspace,
    /// The directory containing the source file.
    SourceParent,
    /// An explicit directory. A missing directory is an error.
    Custom(PathBuf),
}

/// A request to run, compile, or clean a file with CodeRun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRequest {
    pub source: PathBuf,
    pub arguments: Vec<String>,
    pub workspace: Option<PathBuf>,
    pub working_directory: WorkingDirectory,
    pub environment: Vec<(String, String)>,
    pub mode: RunMode,
    pub runtime: Option<JsRuntime>,
    pub output: Option<PathBuf>,
    pub quiet: bool,
    pub time: bool,
}

impl RunRequest {
    pub fn new(source: impl Into<PathBuf>) -> Self {
        Self {
            source: source.into(),
            arguments: Vec::new(),
            workspace: None,
            working_directory: WorkingDirectory::Workspace,
            environment: Vec::new(),
            mode: RunMode::Run,
            runtime: None,
            output: None,
            quiet: false,
            time: false,
        }
    }

    pub fn with_arguments<I, S>(mut self, arguments: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.arguments = arguments.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_argument(mut self, argument: impl Into<String>) -> Self {
        self.arguments.push(argument.into());
        self
    }

    pub fn with_workspace(mut self, workspace: impl Into<PathBuf>) -> Self {
        self.workspace = Some(workspace.into());
        self
    }

    pub fn with_working_directory(mut self, directory: WorkingDirectory) -> Self {
        self.working_directory = directory;
        self
    }

    pub fn with_environment<I, K, V>(mut self, variables: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.environment = variables
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect();
        self
    }

    pub fn with_environment_variable(
        mut self,
        key: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        self.environment.push((key.into(), value.into()));
        self
    }

    pub fn with_mode(mut self, mode: RunMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn with_runtime(mut self, runtime: JsRuntime) -> Self {
        self.runtime = Some(runtime);
        self
    }

    pub fn with_output(mut self, output: impl Into<PathBuf>) -> Self {
        self.output = Some(output.into());
        self
    }

    pub fn with_quiet(mut self, quiet: bool) -> Self {
        self.quiet = quiet;
        self
    }

    pub fn with_timing(mut self, time: bool) -> Self {
        self.time = time;
        self
    }

    /// Validate the request and produce the exact CodeRun invocation.
    pub fn build(&self, install: &CodeRunInstall) -> Result<RunPlan> {
        let source = canonical_source(&self.source)?;
        let language = language_for_path(&source).copied().ok_or_else(|| {
            CodeRunError::UnsupportedLanguage {
                path: source.clone(),
            }
        })?;

        // CodeRun drops one `--` separator immediately after the source file.
        let mut program_arguments = self.arguments.clone();
        if program_arguments
            .first()
            .is_some_and(|argument| argument == "--")
        {
            program_arguments.remove(0);
        }

        if !self.mode.allows_program_arguments() && !program_arguments.is_empty() {
            return Err(CodeRunError::InvalidRequest(format!(
                "`{}` does not accept program arguments",
                self.mode
            )));
        }
        if self.mode == RunMode::Compile && !language.compiled {
            return Err(CodeRunError::InvalidRequest(format!(
                "{} is interpreted, so it cannot be compiled",
                language.name
            )));
        }
        if let Some(runtime) = self.runtime {
            if !language.supports_runtime() {
                return Err(CodeRunError::InvalidRequest(format!(
                    "`--runtime {}` is only supported for JavaScript and TypeScript, not {}",
                    runtime.as_str(),
                    language.name
                )));
            }
        }
        if self.output.is_some() && !language.supports_output() {
            return Err(CodeRunError::InvalidRequest(format!(
                "custom output is not supported for {}",
                language.name
            )));
        }

        let working_directory = self.resolve_working_directory(&source)?;
        let output = self
            .output
            .as_ref()
            .map(|output| canonicalize_allow_missing(&absolute_from(&working_directory, output)));
        if let Some(output) = &output {
            if output == &source {
                return Err(CodeRunError::InvalidRequest(
                    "the output path must not be the source file".to_string(),
                ));
            }
        }

        let source_argument = source
            .strip_prefix(&working_directory)
            .map(Path::to_path_buf)
            .unwrap_or_else(|_| source.clone());

        let mut arguments = Vec::new();
        if let Some(option) = self.mode.option() {
            arguments.push(option.to_string());
        }
        if self.quiet {
            arguments.push("--quiet".to_string());
        }
        if self.time {
            arguments.push("--time".to_string());
        }
        if let Some(runtime) = self.runtime {
            arguments.push("--runtime".to_string());
            arguments.push(runtime.as_str().to_string());
        }
        if let Some(output) = &output {
            arguments.push("--output".to_string());
            arguments.push(output.to_string_lossy().into_owned());
        }
        arguments.push(source_argument.to_string_lossy().into_owned());

        if self.mode.allows_program_arguments() {
            arguments.extend(program_arguments.iter().cloned());
        }

        Ok(RunPlan {
            executable: install.executable().to_path_buf(),
            arguments,
            program_arguments,
            working_directory,
            environment: self.environment.clone(),
            source,
            language,
            mode: self.mode,
        })
    }

    fn resolve_working_directory(&self, source: &Path) -> Result<PathBuf> {
        match &self.working_directory {
            WorkingDirectory::Custom(directory) => {
                let directory = absolute(directory);
                if !directory.is_dir() {
                    return Err(CodeRunError::InvalidWorkingDirectory { path: directory });
                }
                fs::canonicalize(&directory).map_err(|error| CodeRunError::io(&directory, error))
            }
            WorkingDirectory::SourceParent => canonical_source_parent(source),
            WorkingDirectory::Workspace => {
                if let Some(workspace) = &self.workspace {
                    let workspace = absolute(workspace);
                    if workspace.is_dir() {
                        return fs::canonicalize(&workspace)
                            .map_err(|error| CodeRunError::io(&workspace, error));
                    }
                    log::debug!(
                        "workspace {} is unavailable; using the source directory",
                        workspace.display()
                    );
                }
                canonical_source_parent(source)
            }
        }
    }
}

/// A fully resolved CodeRun invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPlan {
    executable: PathBuf,
    arguments: Vec<String>,
    program_arguments: Vec<String>,
    working_directory: PathBuf,
    environment: Vec<(String, String)>,
    source: PathBuf,
    language: Language,
    mode: RunMode,
}

impl RunPlan {
    pub fn executable(&self) -> &Path {
        &self.executable
    }

    /// Arguments passed to CodeRun, excluding the executable itself.
    pub fn arguments(&self) -> &[String] {
        &self.arguments
    }

    /// Arguments forwarded to the program, after the source file.
    pub fn program_arguments(&self) -> &[String] {
        &self.program_arguments
    }

    pub fn working_directory(&self) -> &Path {
        &self.working_directory
    }

    pub fn environment(&self) -> &[(String, String)] {
        &self.environment
    }

    pub fn source(&self) -> &Path {
        &self.source
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn mode(&self) -> RunMode {
        self.mode
    }

    /// The full argv vector, starting with the executable.
    pub fn argv(&self) -> Vec<String> {
        let mut argv = Vec::with_capacity(self.arguments.len() + 1);
        argv.push(self.executable.to_string_lossy().into_owned());
        argv.extend(self.arguments.iter().cloned());
        argv
    }

    /// A shell-ready command line using the current platform's quoting rules.
    pub fn command_line(&self) -> String {
        self.command_line_with(QuoteStyle::current())
    }

    /// A shell-ready command line using explicit quoting rules.
    pub fn command_line_with(&self, style: QuoteStyle) -> String {
        self.argv()
            .iter()
            .map(|argument| style.quote(argument))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// A short label for the status bar and terminal tab.
    pub fn label(&self) -> String {
        let name = self
            .source
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.source.display().to_string());
        format!("{} {}", self.mode, name)
    }
}

/// Shell quoting rules for displaying a command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteStyle {
    /// POSIX shells (bash, zsh, sh).
    Posix,
    /// Windows PowerShell.
    PowerShell,
    /// Windows `cmd.exe`.
    Cmd,
}

impl QuoteStyle {
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::PowerShell
        } else {
            Self::Posix
        }
    }

    pub fn quote(self, value: &str) -> String {
        match self {
            Self::Posix => quote_posix(value),
            Self::PowerShell => quote_powershell(value),
            Self::Cmd => quote_cmd(value),
        }
    }
}

fn quote_posix(value: &str) -> String {
    if is_safe(value, "_-.:/@%+,=") {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn quote_powershell(value: &str) -> String {
    if is_safe(value, "_-.:/\\@+,") {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "''"))
}

fn quote_cmd(value: &str) -> String {
    if is_safe(value, "_-.:/\\@+,") {
        return value.to_string();
    }
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn is_safe(value: &str, extra: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || extra.contains(character))
}

fn canonical_source(path: &Path) -> Result<PathBuf> {
    let metadata = fs::metadata(path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => CodeRunError::SourceNotFound {
            path: path.to_path_buf(),
        },
        _ => CodeRunError::io(path, error),
    })?;
    if !metadata.is_file() {
        return Err(CodeRunError::SourceNotFile {
            path: path.to_path_buf(),
        });
    }
    fs::canonicalize(path).map_err(|error| CodeRunError::io(path, error))
}

fn canonical_source_parent(source: &Path) -> Result<PathBuf> {
    let parent = source
        .parent()
        .ok_or_else(|| CodeRunError::InvalidWorkingDirectory {
            path: source.to_path_buf(),
        })?;
    fs::canonicalize(parent).map_err(|error| CodeRunError::io(parent, error))
}

fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()
            .map(|directory| directory.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}

fn absolute_from(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

/// Resolve symlinks in a path whose final component may not exist yet.
///
/// The output file is usually created by CodeRun, so it cannot be
/// canonicalized directly. Canonicalizing the parent keeps the comparison
/// with the (already canonical) source path accurate on macOS, where `/var`
/// is a symlink to `/private/var`.
fn canonicalize_allow_missing(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
        if let Ok(parent) = fs::canonicalize(parent) {
            return parent.join(name);
        }
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    fn install() -> CodeRunInstall {
        CodeRunInstall::new(
            PathBuf::from("/opt/coderun/bin/coderun"),
            DiscoverySource::Path,
        )
    }

    fn project() -> TempDir {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("main.py"), "print('hi')\n").unwrap();
        fs::write(directory.path().join("main.cpp"), "int main() {}\n").unwrap();
        fs::create_dir(directory.path().join("src")).unwrap();
        fs::write(
            directory.path().join("src").join("main.rs"),
            "fn main() {}\n",
        )
        .unwrap();
        directory
    }

    fn plan(request: &RunRequest) -> RunPlan {
        request.build(&install()).unwrap()
    }

    #[test]
    fn builds_a_default_run_in_the_source_directory() {
        let project = project();
        let source = project.path().join("main.cpp");
        let plan = plan(&RunRequest::new(&source));

        assert_eq!(plan.language().id, "cpp");
        assert_eq!(plan.mode(), RunMode::Run);
        assert_eq!(plan.arguments(), &["main.cpp".to_string()]);
        assert_eq!(
            plan.working_directory(),
            fs::canonicalize(project.path()).unwrap()
        );
        assert_eq!(
            plan.command_line_with(QuoteStyle::Posix),
            "/opt/coderun/bin/coderun main.cpp"
        );
    }

    #[test]
    fn forwards_program_arguments_and_drops_one_separator() {
        let project = project();
        let source = project.path().join("main.py");
        let plan =
            plan(&RunRequest::new(&source).with_arguments(["--", "--flag", "value with space"]));
        assert_eq!(plan.program_arguments(), &["--flag", "value with space"]);
        assert_eq!(plan.arguments().last().unwrap(), "value with space");
        assert!(plan.arguments().contains(&"--flag".to_string()));
    }

    #[test]
    fn builds_compile_and_clean_invocations() {
        let project = project();
        let source = project.path().join("main.cpp");

        let compile = plan(&RunRequest::new(&source).with_mode(RunMode::Compile));
        assert_eq!(
            compile.arguments(),
            &["--compile".to_string(), "main.cpp".to_string()]
        );

        let clean = plan(&RunRequest::new(&source).with_mode(RunMode::Clean));
        assert_eq!(
            clean.arguments(),
            &["--clean".to_string(), "main.cpp".to_string()]
        );
    }

    #[test]
    fn adds_quiet_timing_runtime_and_output_options_before_the_source() {
        let project = project();
        let script = project.path().join("app.ts");
        fs::write(&script, "console.log('hi')\n").unwrap();

        let runtime_plan = plan(
            &RunRequest::new(&script)
                .with_quiet(true)
                .with_timing(true)
                .with_runtime(JsRuntime::Bun),
        );
        let arguments = runtime_plan.arguments();
        let source_index = arguments
            .iter()
            .position(|argument| argument == "app.ts")
            .unwrap();
        for option in ["--quiet", "--time", "--runtime", "bun"] {
            let index = arguments
                .iter()
                .position(|argument| argument == option)
                .unwrap();
            assert!(index < source_index, "{option} must precede the source");
        }

        let rust = project.path().join("src").join("main.rs");
        let output_plan = plan(
            &RunRequest::new(&rust)
                .with_workspace(project.path())
                .with_quiet(true)
                .with_timing(true)
                .with_output("build/app"),
        );
        let arguments = output_plan.arguments();
        let relative_source = Path::new("src").join("main.rs");
        let source_index = arguments
            .iter()
            .position(|argument| argument == &relative_source.to_string_lossy())
            .unwrap();
        let output = output_plan.working_directory().join("build/app");
        let output_index = arguments
            .iter()
            .position(|argument| argument == &output.to_string_lossy())
            .unwrap();
        assert!(output_index < source_index);
        assert!(
            arguments
                .iter()
                .position(|argument| argument == "--output")
                .unwrap()
                < output_index
        );
    }

    #[test]
    fn uses_the_workspace_as_the_working_directory() {
        let project = project();
        let source = project.path().join("src").join("main.rs");
        let plan = plan(&RunRequest::new(&source).with_workspace(project.path()));

        assert_eq!(
            plan.working_directory(),
            fs::canonicalize(project.path()).unwrap()
        );
        assert_eq!(
            plan.arguments(),
            &[Path::new("src")
                .join("main.rs")
                .to_string_lossy()
                .into_owned()]
        );
    }

    #[test]
    fn falls_back_to_the_source_directory_when_the_workspace_is_missing() {
        let project = project();
        let source = project.path().join("main.py");
        let plan = plan(&RunRequest::new(&source).with_workspace(project.path().join("missing")));

        assert_eq!(
            plan.working_directory(),
            fs::canonicalize(project.path()).unwrap()
        );
    }

    #[test]
    fn supports_an_explicit_working_directory() {
        let project = project();
        let source = project.path().join("main.py");
        let plan = plan(
            &RunRequest::new(&source)
                .with_working_directory(WorkingDirectory::Custom(project.path().join("src"))),
        );

        assert_eq!(
            plan.working_directory(),
            fs::canonicalize(project.path().join("src")).unwrap()
        );
        assert_eq!(
            plan.arguments(),
            &[fs::canonicalize(&source)
                .unwrap()
                .to_string_lossy()
                .into_owned()]
        );
    }

    #[test]
    fn source_parent_ignores_the_workspace() {
        let project = project();
        let source = project.path().join("src").join("main.rs");
        let plan = plan(
            &RunRequest::new(&source)
                .with_workspace(project.path())
                .with_working_directory(WorkingDirectory::SourceParent),
        );
        assert_eq!(
            plan.working_directory(),
            fs::canonicalize(project.path().join("src")).unwrap()
        );
        assert_eq!(plan.arguments(), &["main.rs".to_string()]);
    }

    #[test]
    fn carries_environment_variables() {
        let project = project();
        let source = project.path().join("main.py");
        let plan = plan(
            &RunRequest::new(&source)
                .with_environment([("APP_ENV", "test")])
                .with_environment_variable("DEBUG", "1"),
        );
        assert_eq!(
            plan.environment(),
            &[
                ("APP_ENV".to_string(), "test".to_string()),
                ("DEBUG".to_string(), "1".to_string())
            ]
        );
    }

    #[test]
    fn rejects_missing_and_unsupported_sources() {
        let project = project();
        assert!(matches!(
            RunRequest::new(project.path().join("missing.py")).build(&install()),
            Err(CodeRunError::SourceNotFound { .. })
        ));

        let notes = project.path().join("notes.txt");
        fs::write(&notes, "hello").unwrap();
        assert!(matches!(
            RunRequest::new(&notes).build(&install()),
            Err(CodeRunError::UnsupportedLanguage { .. })
        ));

        assert!(matches!(
            RunRequest::new(project.path()).build(&install()),
            Err(CodeRunError::SourceNotFile { .. })
        ));
    }

    #[test]
    fn compile_rejects_interpreted_languages_and_program_arguments() {
        let project = project();
        let source = project.path().join("main.py");
        assert!(matches!(
            RunRequest::new(&source)
                .with_mode(RunMode::Compile)
                .build(&install()),
            Err(CodeRunError::InvalidRequest(_))
        ));

        let cpp = project.path().join("main.cpp");
        assert!(matches!(
            RunRequest::new(&cpp)
                .with_mode(RunMode::Compile)
                .with_argument("--verbose")
                .build(&install()),
            Err(CodeRunError::InvalidRequest(_))
        ));
        // A lone separator is dropped before validation.
        assert!(
            RunRequest::new(&cpp)
                .with_mode(RunMode::Compile)
                .with_argument("--")
                .build(&install())
                .is_ok()
        );
    }

    #[test]
    fn runtime_is_restricted_to_javascript_and_typescript() {
        let project = project();
        let source = project.path().join("main.py");
        assert!(matches!(
            RunRequest::new(&source)
                .with_runtime(JsRuntime::Node)
                .build(&install()),
            Err(CodeRunError::InvalidRequest(_))
        ));
    }

    #[test]
    fn output_is_restricted_and_cannot_be_the_source() {
        let project = project();
        let python = project.path().join("main.py");
        assert!(matches!(
            RunRequest::new(&python)
                .with_output("app")
                .build(&install()),
            Err(CodeRunError::InvalidRequest(_))
        ));

        let cpp = project.path().join("main.cpp");
        assert!(matches!(
            RunRequest::new(&cpp)
                .with_output(project.path().join("main.cpp"))
                .build(&install()),
            Err(CodeRunError::InvalidRequest(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn output_reached_through_a_symlink_cannot_be_the_source() {
        let project = project();
        let source = project.path().join("main.cpp");
        let link = project.path().join("link");
        std::os::unix::fs::symlink(project.path(), &link).unwrap();

        assert!(matches!(
            RunRequest::new(&source)
                .with_output(link.join("main.cpp"))
                .build(&install()),
            Err(CodeRunError::InvalidRequest(_))
        ));
    }

    #[test]
    fn rejects_a_missing_custom_working_directory() {
        let project = project();
        let source = project.path().join("main.py");
        assert!(matches!(
            RunRequest::new(&source)
                .with_working_directory(WorkingDirectory::Custom(project.path().join("missing")))
                .build(&install()),
            Err(CodeRunError::InvalidWorkingDirectory { .. })
        ));
    }

    #[test]
    fn runtime_values_parse_and_display() {
        assert_eq!(JsRuntime::parse("NODE"), Some(JsRuntime::Node));
        assert_eq!(JsRuntime::parse("bun"), Some(JsRuntime::Bun));
        assert_eq!(JsRuntime::parse("deno"), Some(JsRuntime::Deno));
        assert_eq!(JsRuntime::parse("python"), None);
        assert_eq!(JsRuntime::Bun.to_string(), "bun");
    }

    #[test]
    fn run_modes_display_and_validate_arguments() {
        assert_eq!(RunMode::Run.to_string(), "run");
        assert_eq!(RunMode::Compile.to_string(), "compile");
        assert_eq!(RunMode::Clean.to_string(), "clean");
        assert!(RunMode::Run.allows_program_arguments());
        assert!(!RunMode::Compile.allows_program_arguments());
        assert_eq!(RunMode::Compile.option(), Some("--compile"));
        assert_eq!(RunMode::Clean.option(), Some("--clean"));
        assert_eq!(RunMode::Run.option(), None);
    }

    #[test]
    fn posix_quoting_handles_spaces_quotes_and_empty_values() {
        assert_eq!(QuoteStyle::Posix.quote("main.cpp"), "main.cpp");
        assert_eq!(QuoteStyle::Posix.quote("my file.cpp"), "'my file.cpp'");
        assert_eq!(QuoteStyle::Posix.quote("it's"), "'it'\\''s'");
        assert_eq!(QuoteStyle::Posix.quote(""), "''");
        assert_eq!(
            QuoteStyle::Posix.quote("$HOME;rm -rf /"),
            "'$HOME;rm -rf /'"
        );
    }

    #[test]
    fn powershell_and_cmd_quoting_are_distinct() {
        assert_eq!(QuoteStyle::PowerShell.quote("main.cpp"), "main.cpp");
        assert_eq!(QuoteStyle::PowerShell.quote("it's here"), "'it''s here'");
        assert_eq!(QuoteStyle::PowerShell.quote("$HOME"), "'$HOME'");
        assert_eq!(QuoteStyle::Cmd.quote("my file.cpp"), "\"my file.cpp\"");
        assert_eq!(QuoteStyle::Cmd.quote("a\"b"), "\"a\"\"b\"");
    }

    #[test]
    fn command_line_quotes_every_argument() {
        let project = project();
        let source = project.path().join("main.py");
        let plan = plan(&RunRequest::new(&source).with_argument("two words"));
        assert_eq!(
            plan.command_line_with(QuoteStyle::Posix),
            "/opt/coderun/bin/coderun main.py 'two words'"
        );
        assert_eq!(plan.label(), "run main.py");
    }
}
