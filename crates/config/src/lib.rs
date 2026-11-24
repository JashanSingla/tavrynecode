//! TOML settings, portable mode and platform configuration paths.
//!
//! Settings are deliberately plain data. The crate also provides small
//! conversion methods that turn a settings section into the option struct used
//! by the editor, formatter, filesystem, terminal and CodeRun crates, so the
//! application core never has to duplicate defaults.
//!
//! A missing `settings.toml` means "use defaults". Portable mode is detected
//! from a writable `portable/` directory beside the executable; `--portable`
//! can require it explicitly.

mod error;
mod paths;
mod settings;

pub use error::{ConfigError, Result};
pub use paths::{ConfigPaths, PortableMode, is_writable};
pub use settings::{
    AppearanceSettings, BackgroundVisibility, CodeRunSettings, Config, DirectorySetting,
    EditorSettings, FileSettings, FormatterSettings, LineEndingSetting, SearchSettings,
    SessionSettings, Settings, TerminalSettings, ToolsSettings, WorkbenchSettings,
    WorkingDirectoryPreset, WslSettings,
};
