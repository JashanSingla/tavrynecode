use serde::{Deserialize, Serialize};

use crate::keybinding::{KeyChord, KeyName};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    File,
    Edit,
    Selection,
    View,
    Run,
    Terminal,
    Theme,
    Help,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Edit => "Edit",
            Self::Selection => "Selection",
            Self::View => "View",
            Self::Run => "Run",
            Self::Terminal => "Terminal",
            Self::Theme => "Theme",
            Self::Help => "Help",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    // File
    NewFile,
    OpenFile,
    OpenFolder,
    CloneRepository,
    Save,
    SaveAs,
    SaveAll,
    CloseTab,
    ReopenClosedTab,
    Exit,

    // Edit
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Find,
    Replace,
    FindInFiles,
    SelectAll,
    SelectLine,
    SelectWord,
    AddCursorAbove,
    AddCursorBelow,
    GoToLine,
    ToggleComment,
    FormatDocument,
    FormatSelection,
    PreviewFormat,
    DuplicateLine,
    DeleteLine,
    MoveLineUp,
    MoveLineDown,
    Indent,
    Outdent,
    ToggleWordWrap,
    ToggleLineNumbers,

    // Navigation and view
    NextTab,
    PreviousTab,
    CommandPalette,
    QuickOpen,
    ToggleSidebar,
    ToggleTerminal,
    SplitEditor,
    FocusExplorer,
    FocusSourceControl,
    FocusEditor,
    FocusTerminal,
    RefreshExplorer,
    ZoomIn,
    ZoomOut,
    ZoomReset,

    // Run
    RunFile,
    RunWithoutDebugging,
    RunWithArgs,
    StopRun,

    // Terminal
    NewTerminal,
    KillTerminal,
    ClearTerminal,
    NextTerminal,
    PreviousTerminal,

    // Theme and settings
    NextTheme,
    PreviousTheme,
    OpenSettings,
    OpenKeybindings,
    KeyboardShortcuts,

    // Help
    Welcome,
    Walkthroughs,
    About,
    Documentation,
}

pub const ALL_COMMANDS: &[Command] = &[
    Command::NewFile,
    Command::OpenFile,
    Command::OpenFolder,
    Command::CloneRepository,
    Command::Save,
    Command::SaveAs,
    Command::SaveAll,
    Command::CloseTab,
    Command::ReopenClosedTab,
    Command::Exit,
    Command::Undo,
    Command::Redo,
    Command::Cut,
    Command::Copy,
    Command::Paste,
    Command::Find,
    Command::Replace,
    Command::FindInFiles,
    Command::SelectAll,
    Command::SelectLine,
    Command::SelectWord,
    Command::AddCursorAbove,
    Command::AddCursorBelow,
    Command::GoToLine,
    Command::ToggleComment,
    Command::FormatDocument,
    Command::FormatSelection,
    Command::PreviewFormat,
    Command::DuplicateLine,
    Command::DeleteLine,
    Command::MoveLineUp,
    Command::MoveLineDown,
    Command::Indent,
    Command::Outdent,
    Command::ToggleWordWrap,
    Command::ToggleLineNumbers,
    Command::NextTab,
    Command::PreviousTab,
    Command::CommandPalette,
    Command::QuickOpen,
    Command::ToggleSidebar,
    Command::ToggleTerminal,
    Command::SplitEditor,
    Command::FocusExplorer,
    Command::FocusSourceControl,
    Command::FocusEditor,
    Command::FocusTerminal,
    Command::RefreshExplorer,
    Command::ZoomIn,
    Command::ZoomOut,
    Command::ZoomReset,
    Command::RunFile,
    Command::RunWithoutDebugging,
    Command::RunWithArgs,
    Command::StopRun,
    Command::NewTerminal,
    Command::KillTerminal,
    Command::ClearTerminal,
    Command::NextTerminal,
    Command::PreviousTerminal,
    Command::NextTheme,
    Command::PreviousTheme,
    Command::OpenSettings,
    Command::OpenKeybindings,
    Command::KeyboardShortcuts,
    Command::Welcome,
    Command::Walkthroughs,
    Command::About,
    Command::Documentation,
];

impl Command {
    pub fn id(self) -> &'static str {
        match self {
            Self::NewFile => "file.new",
            Self::OpenFile => "file.open",
            Self::OpenFolder => "file.open_folder",
            Self::CloneRepository => "file.clone_repository",
            Self::Save => "file.save",
            Self::SaveAs => "file.save_as",
            Self::SaveAll => "file.save_all",
            Self::CloseTab => "file.close_tab",
            Self::ReopenClosedTab => "file.reopen_closed_tab",
            Self::Exit => "file.exit",
            Self::Undo => "edit.undo",
            Self::Redo => "edit.redo",
            Self::Cut => "edit.cut",
            Self::Copy => "edit.copy",
            Self::Paste => "edit.paste",
            Self::Find => "edit.find",
            Self::Replace => "edit.replace",
            Self::FindInFiles => "edit.find_in_files",
            Self::SelectAll => "selection.select_all",
            Self::SelectLine => "selection.select_line",
            Self::SelectWord => "selection.select_word",
            Self::AddCursorAbove => "selection.add_cursor_above",
            Self::AddCursorBelow => "selection.add_cursor_below",
            Self::GoToLine => "view.go_to_line",
            Self::ToggleComment => "edit.toggle_comment",
            Self::FormatDocument => "edit.format_document",
            Self::FormatSelection => "edit.format_selection",
            Self::PreviewFormat => "edit.preview_format",
            Self::DuplicateLine => "edit.duplicate_line",
            Self::DeleteLine => "edit.delete_line",
            Self::MoveLineUp => "edit.move_line_up",
            Self::MoveLineDown => "edit.move_line_down",
            Self::Indent => "edit.indent",
            Self::Outdent => "edit.outdent",
            Self::ToggleWordWrap => "view.toggle_word_wrap",
            Self::ToggleLineNumbers => "view.toggle_line_numbers",
            Self::NextTab => "view.next_tab",
            Self::PreviousTab => "view.previous_tab",
            Self::CommandPalette => "view.command_palette",
            Self::QuickOpen => "view.quick_open",
            Self::ToggleSidebar => "view.toggle_sidebar",
            Self::ToggleTerminal => "view.toggle_terminal",
            Self::SplitEditor => "view.split_editor",
            Self::FocusExplorer => "view.focus_explorer",
            Self::FocusSourceControl => "view.focus_source_control",
            Self::FocusEditor => "view.focus_editor",
            Self::FocusTerminal => "view.focus_terminal",
            Self::RefreshExplorer => "view.refresh_explorer",
            Self::ZoomIn => "view.zoom_in",
            Self::ZoomOut => "view.zoom_out",
            Self::ZoomReset => "view.zoom_reset",
            Self::RunFile => "run.run_file",
            Self::RunWithoutDebugging => "run.run_without_debugging",
            Self::RunWithArgs => "run.run_with_args",
            Self::StopRun => "run.stop",
            Self::NewTerminal => "terminal.new",
            Self::KillTerminal => "terminal.kill",
            Self::ClearTerminal => "terminal.clear",
            Self::NextTerminal => "terminal.next",
            Self::PreviousTerminal => "terminal.previous",
            Self::NextTheme => "theme.next",
            Self::PreviousTheme => "theme.previous",
            Self::OpenSettings => "settings.open",
            Self::OpenKeybindings => "settings.keybindings",
            Self::KeyboardShortcuts => "help.keyboard_shortcuts",
            Self::Welcome => "help.welcome",
            Self::Walkthroughs => "help.walkthroughs",
            Self::About => "help.about",
            Self::Documentation => "help.documentation",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        ALL_COMMANDS
            .iter()
            .copied()
            .find(|command| command.id() == id)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::NewFile => "New File",
            Self::OpenFile => "Open File…",
            Self::OpenFolder => "Open Folder…",
            Self::CloneRepository => "Clone Git Repository…",
            Self::Save => "Save",
            Self::SaveAs => "Save As…",
            Self::SaveAll => "Save All",
            Self::CloseTab => "Close Tab",
            Self::ReopenClosedTab => "Reopen Closed Tab",
            Self::Exit => "Exit",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::Cut => "Cut",
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::Find => "Find",
            Self::Replace => "Replace",
            Self::FindInFiles => "Find in Files",
            Self::SelectAll => "Select All",
            Self::SelectLine => "Select Line",
            Self::SelectWord => "Select Word",
            Self::AddCursorAbove => "Add Cursor Above",
            Self::AddCursorBelow => "Add Cursor Below",
            Self::GoToLine => "Go to Line…",
            Self::ToggleComment => "Toggle Line Comment",
            Self::FormatDocument => "Format Document",
            Self::FormatSelection => "Format Selection",
            Self::PreviewFormat => "Preview Formatting…",
            Self::DuplicateLine => "Duplicate Line",
            Self::DeleteLine => "Delete Line",
            Self::MoveLineUp => "Move Line Up",
            Self::MoveLineDown => "Move Line Down",
            Self::Indent => "Indent",
            Self::Outdent => "Outdent",
            Self::ToggleWordWrap => "Toggle Word Wrap",
            Self::ToggleLineNumbers => "Toggle Line Numbers",
            Self::NextTab => "Next Tab",
            Self::PreviousTab => "Previous Tab",
            Self::CommandPalette => "Command Palette",
            Self::QuickOpen => "Quick Open…",
            Self::ToggleSidebar => "Toggle Sidebar",
            Self::ToggleTerminal => "Toggle Terminal",
            Self::SplitEditor => "Split Editor",
            Self::FocusExplorer => "Focus Explorer",
            Self::FocusSourceControl => "Focus Source Control",
            Self::FocusEditor => "Focus Editor",
            Self::FocusTerminal => "Focus Terminal",
            Self::RefreshExplorer => "Refresh Explorer",
            Self::ZoomIn => "Zoom In",
            Self::ZoomOut => "Zoom Out",
            Self::ZoomReset => "Reset Zoom",
            Self::RunFile => "Run File",
            Self::RunWithoutDebugging => "Run Without Debugging",
            Self::RunWithArgs => "Run with Arguments…",
            Self::StopRun => "Stop Running Process",
            Self::NewTerminal => "New Terminal",
            Self::KillTerminal => "Kill Terminal",
            Self::ClearTerminal => "Clear Terminal",
            Self::NextTerminal => "Next Terminal",
            Self::PreviousTerminal => "Previous Terminal",
            Self::NextTheme => "Next Theme",
            Self::PreviousTheme => "Previous Theme",
            Self::OpenSettings => "Settings",
            Self::OpenKeybindings => "Keyboard Shortcuts File",
            Self::KeyboardShortcuts => "Keyboard Shortcuts",
            Self::Welcome => "Welcome",
            Self::Walkthroughs => "Walkthroughs",
            Self::About => "About Tavryne Code",
            Self::Documentation => "Documentation",
        }
    }

    pub fn category(self) -> Category {
        match self {
            Self::NewFile
            | Self::OpenFile
            | Self::OpenFolder
            | Self::CloneRepository
            | Self::Save
            | Self::SaveAs
            | Self::SaveAll
            | Self::CloseTab
            | Self::ReopenClosedTab
            | Self::Exit => Category::File,

            Self::Undo
            | Self::Redo
            | Self::Cut
            | Self::Copy
            | Self::Paste
            | Self::Find
            | Self::Replace
            | Self::FindInFiles
            | Self::ToggleComment
            | Self::FormatDocument
            | Self::FormatSelection
            | Self::PreviewFormat
            | Self::DuplicateLine
            | Self::DeleteLine
            | Self::MoveLineUp
            | Self::MoveLineDown
            | Self::Indent
            | Self::Outdent => Category::Edit,

            Self::SelectAll
            | Self::SelectLine
            | Self::SelectWord
            | Self::AddCursorAbove
            | Self::AddCursorBelow => Category::Selection,

            Self::GoToLine
            | Self::ToggleWordWrap
            | Self::ToggleLineNumbers
            | Self::NextTab
            | Self::PreviousTab
            | Self::CommandPalette
            | Self::QuickOpen
            | Self::ToggleSidebar
            | Self::ToggleTerminal
            | Self::SplitEditor
            | Self::FocusExplorer
            | Self::FocusSourceControl
            | Self::FocusEditor
            | Self::FocusTerminal
            | Self::RefreshExplorer
            | Self::ZoomIn
            | Self::ZoomOut
            | Self::ZoomReset => Category::View,

            Self::RunFile | Self::RunWithoutDebugging | Self::RunWithArgs | Self::StopRun => {
                Category::Run
            }

            Self::NewTerminal
            | Self::KillTerminal
            | Self::ClearTerminal
            | Self::NextTerminal
            | Self::PreviousTerminal => Category::Terminal,

            Self::NextTheme | Self::PreviousTheme | Self::OpenSettings | Self::OpenKeybindings => {
                Category::Theme
            }

            Self::KeyboardShortcuts
            | Self::Welcome
            | Self::Walkthroughs
            | Self::About
            | Self::Documentation => Category::Help,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::NewFile => "Create an untitled document",
            Self::OpenFile => "Open a file from disk",
            Self::OpenFolder => "Open a project folder",
            Self::CloneRepository => "Clone a Git repository into a new folder",
            Self::Save => "Save the active document",
            Self::SaveAs => "Save the active document under a new path",
            Self::SaveAll => "Save every dirty document",
            Self::CloseTab => "Close the active editor tab",
            Self::ReopenClosedTab => "Reopen the most recently closed tab",
            Self::Exit => "Quit Tavryne Code",
            Self::Undo => "Undo the last edit",
            Self::Redo => "Redo the last undone edit",
            Self::Cut => "Cut the selection to the clipboard",
            Self::Copy => "Copy the selection to the clipboard",
            Self::Paste => "Paste the clipboard at every cursor",
            Self::Find => "Search the current document",
            Self::Replace => "Search and replace in the current document",
            Self::FindInFiles => "Search the whole workspace",
            Self::SelectAll => "Select the entire document",
            Self::SelectLine => "Select the current line",
            Self::SelectWord => "Select the word under the cursor",
            Self::AddCursorAbove => "Add another cursor on the line above",
            Self::AddCursorBelow => "Add another cursor on the line below",
            Self::GoToLine => "Jump to a line number",
            Self::ToggleComment => "Comment or uncomment the selected lines",
            Self::FormatDocument => "Format the active document",
            Self::FormatSelection => "Format the selected text",
            Self::PreviewFormat => "Preview formatting changes before applying them",
            Self::DuplicateLine => "Duplicate the current line or selection",
            Self::DeleteLine => "Delete the current line or selection",
            Self::MoveLineUp => "Move the selected lines up",
            Self::MoveLineDown => "Move the selected lines down",
            Self::Indent => "Indent the selected lines",
            Self::Outdent => "Outdent the selected lines",
            Self::ToggleWordWrap => "Toggle soft wrapping for the editor",
            Self::ToggleLineNumbers => "Show or hide the line number gutter",
            Self::NextTab => "Activate the next tab",
            Self::PreviousTab => "Activate the previous tab",
            Self::CommandPalette => "Run any command by name",
            Self::QuickOpen => "Open a workspace file by name",
            Self::ToggleSidebar => "Show or hide the sidebar",
            Self::ToggleTerminal => "Show or hide the integrated terminal",
            Self::SplitEditor => "Split the editor into two panes",
            Self::FocusExplorer => "Focus the file explorer",
            Self::FocusSourceControl => "Show the Git source control view",
            Self::FocusEditor => "Focus the code editor",
            Self::FocusTerminal => "Focus the terminal",
            Self::RefreshExplorer => "Reload the project tree",
            Self::ZoomIn => "Increase the interface scale",
            Self::ZoomOut => "Decrease the interface scale",
            Self::ZoomReset => "Reset the interface scale",
            Self::RunFile => "Run the active file with CodeRun",
            Self::RunWithoutDebugging => "Run the active file without debugging",
            Self::RunWithArgs => "Run the active file with arguments",
            Self::StopRun => "Stop the running CodeRun process",
            Self::NewTerminal => "Start another terminal session",
            Self::KillTerminal => "Terminate the active terminal",
            Self::ClearTerminal => "Clear the terminal scrollback",
            Self::NextTerminal => "Switch to the next terminal",
            Self::PreviousTerminal => "Switch to the previous terminal",
            Self::NextTheme => "Switch to the next theme",
            Self::PreviousTheme => "Switch to the previous theme",
            Self::OpenSettings => "Open settings.toml",
            Self::OpenKeybindings => "Open keybindings.toml",
            Self::KeyboardShortcuts => "Show all keyboard shortcuts",
            Self::Welcome => "Open the Welcome page",
            Self::Walkthroughs => "Open the interactive walkthroughs",
            Self::About => "About this build",
            Self::Documentation => "Open the Tavryne Code documentation",
        }
    }

    /// The shortcuts shown in menus and documentation. This is the single
    /// source of truth for the default keymap.
    pub fn default_keys(self) -> Vec<Vec<KeyChord>> {
        use KeyChord as K;
        use KeyName as N;

        let mut out: Vec<Vec<KeyChord>> = Vec::new();
        let mut one = |chord: KeyChord| out.push(vec![chord]);

        match self {
            Self::NewFile => one(primary('N')),
            Self::OpenFile => one(primary('O')),
            Self::OpenFolder => out.push(vec![primary('K'), primary('O')]),
            Self::CloneRepository => {}
            Self::Save => one(primary('S')),
            Self::SaveAs => one(primary_alt('S')),
            Self::SaveAll => one(primary_shift('S')),
            Self::CloseTab => one(primary('W')),
            Self::ReopenClosedTab => one(primary_shift('T')),
            Self::Exit => {}
            Self::Undo => one(primary('Z')),
            Self::Redo => one(primary_shift('Z')),
            Self::Cut => one(primary('X')),
            Self::Copy => one(primary('C')),
            Self::Paste => one(primary('V')),
            Self::Find => one(primary('F')),
            Self::Replace => one(primary('H')),
            Self::FindInFiles => one(primary_shift('F')),
            Self::SelectAll => one(primary('A')),
            Self::SelectLine => one(primary('L')),
            Self::SelectWord => {}
            Self::AddCursorAbove => one(K::new(N::Up).ctrl().alt()),
            Self::AddCursorBelow => one(K::new(N::Down).ctrl().alt()),
            Self::GoToLine => one(primary('G')),
            Self::ToggleComment => one(primary('/')),
            Self::FormatDocument => one(K::new(N::Char('F')).shift().alt()),
            Self::FormatSelection => {}
            Self::PreviewFormat => {}
            Self::DuplicateLine => one(K::new(N::Down).shift().alt()),
            Self::DeleteLine => one(K::new(N::Char('K')).ctrl().shift()),
            Self::MoveLineUp => one(K::new(N::Up).alt()),
            Self::MoveLineDown => one(K::new(N::Down).alt()),
            Self::Indent => one(K::new(N::Char(']')).ctrl()),
            Self::Outdent => one(K::new(N::Char('[')).ctrl()),
            Self::ToggleWordWrap => one(K::new(N::Char('Z')).alt()),
            Self::ToggleLineNumbers => {}
            Self::NextTab => {
                if cfg!(target_os = "macos") {
                    one(K::new(N::Right).meta().alt());
                } else {
                    one(K::new(N::Tab).ctrl());
                }
            }
            Self::PreviousTab => {
                if cfg!(target_os = "macos") {
                    one(K::new(N::Left).meta().alt());
                } else {
                    one(K::new(N::Tab).ctrl().shift());
                }
            }
            Self::CommandPalette => one(primary_shift('P')),
            Self::QuickOpen => one(primary('P')),
            Self::ToggleSidebar => one(primary('B')),
            Self::ToggleTerminal => {
                one(K::new(N::Backtick).ctrl());
                one(K::new(N::Char('J')).ctrl());
            }
            Self::SplitEditor => one(primary('\\')),
            Self::FocusExplorer => one(K::new(N::Char('E')).ctrl().shift()),
            Self::FocusSourceControl => one(K::new(N::Char('G')).ctrl().shift()),
            Self::FocusEditor => one(K::new(N::Char('1')).ctrl()),
            Self::FocusTerminal => {}
            Self::RefreshExplorer => {}
            Self::ZoomIn => one(primary('=')),
            Self::ZoomOut => one(primary('-')),
            Self::ZoomReset => one(primary('0')),
            Self::RunFile => one(K::new(N::F5).ctrl()),
            Self::RunWithoutDebugging => {}
            Self::RunWithArgs => {}
            Self::StopRun => one(K::new(N::F5).shift()),
            Self::NewTerminal => one(K::new(N::Backtick).ctrl().shift()),
            Self::KillTerminal => {}
            Self::ClearTerminal => {}
            Self::NextTerminal => one(K::new(N::PageDown).ctrl()),
            Self::PreviousTerminal => one(K::new(N::PageUp).ctrl()),
            Self::NextTheme => {}
            Self::PreviousTheme => {}
            Self::OpenSettings => one(primary(',')),
            Self::OpenKeybindings => {}
            Self::KeyboardShortcuts => {}
            Self::Welcome => {}
            Self::Walkthroughs => {}
            Self::About => {}
            Self::Documentation => {}
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandDef {
    pub command: Command,
    pub title: &'static str,
    pub category: Category,
    pub description: &'static str,
}

#[derive(Debug, Clone, Default)]
pub struct CommandRegistry {
    commands: Vec<CommandDef>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        let commands = ALL_COMMANDS
            .iter()
            .map(|&command| CommandDef {
                command,
                title: command.title(),
                category: command.category(),
                description: command.description(),
            })
            .collect();
        Self { commands }
    }

    pub fn all(&self) -> &[CommandDef] {
        &self.commands
    }

    pub fn get(&self, command: Command) -> Option<&CommandDef> {
        self.commands.iter().find(|def| def.command == command)
    }

    pub fn search(&self, query: &str) -> Vec<&CommandDef> {
        let query = query.trim().to_ascii_lowercase();
        if query.is_empty() {
            return self.commands.iter().collect();
        }
        let terms: Vec<&str> = query.split_whitespace().collect();
        self.commands
            .iter()
            .filter(|def| {
                let haystack =
                    format!("{} {} {}", def.category.label(), def.title, def.description)
                        .to_ascii_lowercase();
                terms.iter().all(|term| haystack.contains(term))
            })
            .collect()
    }
}

fn primary(key: char) -> KeyChord {
    if cfg!(target_os = "macos") {
        KeyChord::new(KeyName::Char(key)).meta()
    } else {
        KeyChord::new(KeyName::Char(key)).ctrl()
    }
}

fn primary_shift(key: char) -> KeyChord {
    primary(key).shift()
}

fn primary_alt(key: char) -> KeyChord {
    primary(key).alt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_unique_id() {
        let mut ids = std::collections::BTreeSet::new();
        for command in ALL_COMMANDS {
            assert!(ids.insert(command.id()), "duplicate id {}", command.id());
        }
    }

    #[test]
    fn ids_round_trip() {
        for command in ALL_COMMANDS {
            assert_eq!(Command::from_id(command.id()), Some(*command));
        }
    }

    #[test]
    fn search_matches_category_and_title() {
        let registry = CommandRegistry::new();
        let results = registry.search("format document");
        assert!(
            results
                .iter()
                .any(|def| def.command == Command::FormatDocument)
        );
        let results = registry.search("terminal");
        assert!(
            results
                .iter()
                .any(|def| def.command == Command::ToggleTerminal)
        );
    }

    #[test]
    fn plan_shortcuts_are_present() {
        let keymap = crate::Keymap::defaults();
        let save = keymap
            .lookup(&[primary('S')])
            .command()
            .expect("save binding");
        assert_eq!(save, Command::Save);
        let palette = keymap
            .lookup(&[primary_shift('P')])
            .command()
            .expect("palette binding");
        assert_eq!(palette, Command::CommandPalette);
        let folder = keymap
            .lookup(&[primary('K'), primary('O')])
            .command()
            .expect("open folder chord");
        assert_eq!(folder, Command::OpenFolder);
    }
}
