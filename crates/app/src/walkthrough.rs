//! Native walkthrough definitions and progress state.
//!
//! A walkthrough is a small, ordered guide. Every step can offer real editor
//! actions; the UI turns them into ordinary commands, so tutorials never
//! pretend to do something the editor cannot do. Progress is kept in memory for
//! the window and resets when the application exits.

use std::collections::BTreeSet;

use tavryne_commands::Command;

/// One of the five guides shown on the Welcome page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WalkthroughId {
    GetStarted,
    EditorFundamentals,
    GitAndSourceControl,
    RustDevelopment,
    ExtensionsAndCustomization,
}

impl WalkthroughId {
    /// Guides in the order they are shown.
    pub const ALL: [Self; 5] = [
        Self::GetStarted,
        Self::EditorFundamentals,
        Self::GitAndSourceControl,
        Self::RustDevelopment,
        Self::ExtensionsAndCustomization,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::GetStarted => "Get Started with Tavryne Code",
            Self::EditorFundamentals => "Learn the Editor Fundamentals",
            Self::GitAndSourceControl => "Git and Source Control",
            Self::RustDevelopment => "Rust Development Setup",
            Self::ExtensionsAndCustomization => "Extensions and Customization",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::GetStarted => "Tabs, panes, the command palette and core shortcuts.",
            Self::EditorFundamentals => "Navigation, multi-cursor editing, search and replace.",
            Self::GitAndSourceControl => "Review changes, clone repositories and use Git.",
            Self::RustDevelopment => "Formatting, CodeRun and the tools that ship with Tavryne.",
            Self::ExtensionsAndCustomization => {
                "Themes, keybindings and settings for your workflow."
            }
        }
    }

    pub fn steps(self) -> &'static [WalkthroughStep] {
        match self {
            Self::GetStarted => GET_STARTED,
            Self::EditorFundamentals => EDITOR_FUNDAMENTALS,
            Self::GitAndSourceControl => GIT_SOURCE_CONTROL,
            Self::RustDevelopment => RUST_DEVELOPMENT,
            Self::ExtensionsAndCustomization => EXTENSIONS_CUSTOMIZATION,
        }
    }

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|candidate| *candidate == self)
            .unwrap_or(0)
    }
}

/// One page of a guide.
#[derive(Debug, Clone, Copy)]
pub struct WalkthroughStep {
    pub title: &'static str,
    pub body: &'static str,
    /// Commands the user can try without leaving the guide.
    pub actions: &'static [WalkthroughAction],
}

/// A real editor command offered by a walkthrough step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalkthroughAction {
    NewFile,
    OpenFile,
    OpenFolder,
    CommandPalette,
    QuickOpen,
    Find,
    Replace,
    FindInFiles,
    GoToLine,
    SelectLine,
    AddCursorAbove,
    AddCursorBelow,
    ToggleComment,
    FormatDocument,
    DuplicateLine,
    ToggleWordWrap,
    ToggleSidebar,
    ToggleTerminal,
    SplitEditor,
    FocusExplorer,
    NewTerminal,
    RunFile,
    OpenSettings,
    OpenKeybindings,
    KeyboardShortcuts,
    NextTheme,
    RefreshExplorer,
    Welcome,
}

impl WalkthroughAction {
    /// The command this tutorial action runs.
    pub fn command(self) -> Command {
        match self {
            Self::NewFile => Command::NewFile,
            Self::OpenFile => Command::OpenFile,
            Self::OpenFolder => Command::OpenFolder,
            Self::CommandPalette => Command::CommandPalette,
            Self::QuickOpen => Command::QuickOpen,
            Self::Find => Command::Find,
            Self::Replace => Command::Replace,
            Self::FindInFiles => Command::FindInFiles,
            Self::GoToLine => Command::GoToLine,
            Self::SelectLine => Command::SelectLine,
            Self::AddCursorAbove => Command::AddCursorAbove,
            Self::AddCursorBelow => Command::AddCursorBelow,
            Self::ToggleComment => Command::ToggleComment,
            Self::FormatDocument => Command::FormatDocument,
            Self::DuplicateLine => Command::DuplicateLine,
            Self::ToggleWordWrap => Command::ToggleWordWrap,
            Self::ToggleSidebar => Command::ToggleSidebar,
            Self::ToggleTerminal => Command::ToggleTerminal,
            Self::SplitEditor => Command::SplitEditor,
            Self::FocusExplorer => Command::FocusExplorer,
            Self::NewTerminal => Command::NewTerminal,
            Self::RunFile => Command::RunFile,
            Self::OpenSettings => Command::OpenSettings,
            Self::OpenKeybindings => Command::OpenKeybindings,
            Self::KeyboardShortcuts => Command::KeyboardShortcuts,
            Self::NextTheme => Command::NextTheme,
            Self::RefreshExplorer => Command::RefreshExplorer,
            Self::Welcome => Command::Welcome,
        }
    }

    /// Button label used by the walkthrough page.
    pub fn label(self) -> &'static str {
        match self {
            Self::NewFile => "New File",
            Self::OpenFile => "Open File\u{2026}",
            Self::OpenFolder => "Open Folder\u{2026}",
            Self::CommandPalette => "Open Command Palette",
            Self::QuickOpen => "Quick Open\u{2026}",
            Self::Find => "Find in File",
            Self::Replace => "Replace in File",
            Self::FindInFiles => "Find in Files",
            Self::GoToLine => "Go to Line\u{2026}",
            Self::SelectLine => "Select Line",
            Self::AddCursorAbove => "Add Cursor Above",
            Self::AddCursorBelow => "Add Cursor Below",
            Self::ToggleComment => "Toggle Comment",
            Self::FormatDocument => "Format Document",
            Self::DuplicateLine => "Duplicate Line",
            Self::ToggleWordWrap => "Toggle Word Wrap",
            Self::ToggleSidebar => "Toggle Sidebar",
            Self::ToggleTerminal => "Toggle Terminal",
            Self::SplitEditor => "Split Editor",
            Self::FocusExplorer => "Focus Explorer",
            Self::NewTerminal => "New Terminal",
            Self::RunFile => "Run File",
            Self::OpenSettings => "Open Settings",
            Self::OpenKeybindings => "Open Keybindings",
            Self::KeyboardShortcuts => "Keyboard Shortcuts",
            Self::NextTheme => "Next Theme",
            Self::RefreshExplorer => "Refresh Explorer",
            Self::Welcome => "Open Welcome",
        }
    }
}

/// Which guide and step the Walkthroughs tab is showing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalkthroughState {
    guide: WalkthroughId,
    step: usize,
    completed: BTreeSet<(WalkthroughId, usize)>,
}

impl Default for WalkthroughState {
    fn default() -> Self {
        Self {
            guide: WalkthroughId::GetStarted,
            step: 0,
            completed: BTreeSet::new(),
        }
    }
}

impl WalkthroughState {
    pub fn guide(&self) -> WalkthroughId {
        self.guide
    }

    pub fn step(&self) -> usize {
        self.step
    }

    pub fn step_count(&self) -> usize {
        self.guide.steps().len()
    }

    pub fn current_step(&self) -> Option<&'static WalkthroughStep> {
        self.guide.steps().get(self.step)
    }

    /// Switch guides, starting at the first unfinished step.
    pub fn select_guide(&mut self, guide: WalkthroughId) {
        if self.guide == guide {
            return;
        }
        self.guide = guide;
        self.step = self.first_incomplete_step();
    }

    /// Move to the next step. Returns whether the step changed.
    pub fn advance(&mut self) -> bool {
        let next = (self.step + 1).min(self.step_count().saturating_sub(1));
        if next == self.step {
            return false;
        }
        self.step = next;
        true
    }

    /// Move to the previous step. Returns whether the step changed.
    pub fn retreat(&mut self) -> bool {
        let previous = self.step.saturating_sub(1);
        if previous == self.step {
            return false;
        }
        self.step = previous;
        true
    }

    pub fn is_step_complete(&self, guide: WalkthroughId, step: usize) -> bool {
        self.completed.contains(&(guide, step))
    }

    pub fn current_step_complete(&self) -> bool {
        self.is_step_complete(self.guide, self.step)
    }

    /// Mark the current step done or not done.
    pub fn toggle_current_step(&mut self) {
        let key = (self.guide, self.step);
        if !self.completed.remove(&key) {
            self.completed.insert(key);
        }
    }

    /// Completed steps out of the total for one guide.
    pub fn progress(&self, guide: WalkthroughId) -> (usize, usize) {
        let total = guide.steps().len();
        let done = (0..total)
            .filter(|step| self.is_step_complete(guide, *step))
            .count();
        (done, total)
    }

    /// Clear completion marks for the current guide and return to its start.
    pub fn reset_current_guide(&mut self) {
        let guide = self.guide;
        self.completed.retain(|(candidate, _)| *candidate != guide);
        self.step = 0;
    }

    fn first_incomplete_step(&self) -> usize {
        (0..self.step_count())
            .find(|step| !self.is_step_complete(self.guide, *step))
            .unwrap_or(0)
    }
}

const GET_STARTED: &[WalkthroughStep] = &[
    WalkthroughStep {
        title: "Welcome to Tavryne Code",
        body: "Tavryne Code is a native, Rust-first editor. Welcome and Walkthroughs are \
               ordinary editor tabs: close them with the tab's \u{00D7} and reopen them from \
               the command palette whenever you need them.",
        actions: &[WalkthroughAction::CommandPalette],
    },
    WalkthroughStep {
        title: "Open a project",
        body: "Use Open Folder to load a workspace. The explorer shows the project tree, and \
               the Recent section on the Welcome page keeps your last projects one click away.",
        actions: &[WalkthroughAction::OpenFolder],
    },
    WalkthroughStep {
        title: "Find anything",
        body: "The command palette runs any command by name. Quick Open jumps to a file. Both \
               stay on the keyboard, so you rarely need to reach for a menu.",
        actions: &[
            WalkthroughAction::CommandPalette,
            WalkthroughAction::QuickOpen,
        ],
    },
    WalkthroughStep {
        title: "Work with tabs",
        body: "New File creates an untitled tab. Close a tab with its \u{00D7} or Primary+W, \
               and reopen the last closed tab with Primary+Shift+T. Tabs can also be split \
               across two panes.",
        actions: &[WalkthroughAction::NewFile, WalkthroughAction::SplitEditor],
    },
    WalkthroughStep {
        title: "Make it yours",
        body: "Settings control the editor, terminal, tools and appearance. The checkbox at \
               the bottom of Welcome decides whether this page opens automatically at startup.",
        actions: &[WalkthroughAction::OpenSettings, WalkthroughAction::Welcome],
    },
];

const EDITOR_FUNDAMENTALS: &[WalkthroughStep] = &[
    WalkthroughStep {
        title: "Move and select",
        body: "Arrow keys move the caret, Home and End move within a line, and Page Up/Down \
               move by page. Hold Shift with any motion to extend the selection.",
        actions: &[WalkthroughAction::OpenFile],
    },
    WalkthroughStep {
        title: "Edit several lines",
        body: "Add cursors with Ctrl+Alt+Up and Ctrl+Alt+Down, or select a line with Primary+L. \
               Every edit then applies at every cursor.",
        actions: &[
            WalkthroughAction::SelectLine,
            WalkthroughAction::AddCursorAbove,
            WalkthroughAction::AddCursorBelow,
        ],
    },
    WalkthroughStep {
        title: "Search inside a file",
        body: "Primary+F opens Find and Primary+H opens Replace. The find bar toggles case \
               sensitivity, whole-word matching and regular expressions.",
        actions: &[WalkthroughAction::Find, WalkthroughAction::Replace],
    },
    WalkthroughStep {
        title: "Search the whole workspace",
        body: "Primary+Shift+F searches every file in the workspace. Results are grouped by \
               file and open at the matching line.",
        actions: &[WalkthroughAction::FindInFiles],
    },
    WalkthroughStep {
        title: "Format and comment",
        body: "Toggle line comments with Primary+/ and format the active document with \
               Shift+Alt+F. Format on save is available in Settings.",
        actions: &[
            WalkthroughAction::ToggleComment,
            WalkthroughAction::FormatDocument,
        ],
    },
];

const GIT_SOURCE_CONTROL: &[WalkthroughStep] = &[
    WalkthroughStep {
        title: "Open a repository",
        body: "Open any folder that contains a Git repository. Tavryne Code reads status in \
               the background, so a missing git executable never blocks the editor.",
        actions: &[WalkthroughAction::OpenFolder],
    },
    WalkthroughStep {
        title: "Read status markers",
        body: "Changed files show a letter in the explorer: M modified, U untracked, A added, \
               D deleted and R renamed. The status bar shows the current branch.",
        actions: &[
            WalkthroughAction::RefreshExplorer,
            WalkthroughAction::FocusExplorer,
        ],
    },
    WalkthroughStep {
        title: "Clone a repository",
        body: "Start Clone Git Repository from Welcome, paste the URL, and choose a destination \
               folder. The clone runs in the background and the new workspace opens when it \
               finishes.",
        actions: &[WalkthroughAction::Welcome],
    },
    WalkthroughStep {
        title: "Use the terminal for Git",
        body: "The integrated terminal starts in the project root, so git commands run in the \
               right place. New Terminal opens another shell session.",
        actions: &[
            WalkthroughAction::ToggleTerminal,
            WalkthroughAction::NewTerminal,
        ],
    },
];

const RUST_DEVELOPMENT: &[WalkthroughStep] = &[
    WalkthroughStep {
        title: "Open a Rust project",
        body: "Open the folder that contains Cargo.toml. The explorer, Quick Open and workspace \
               search all work on the project tree.",
        actions: &[WalkthroughAction::OpenFolder, WalkthroughAction::QuickOpen],
    },
    WalkthroughStep {
        title: "Format Rust code",
        body: "Format Document uses rustfmt when it is available. Enable Format on save in \
               Settings to keep files tidy automatically.",
        actions: &[
            WalkthroughAction::OpenFile,
            WalkthroughAction::FormatDocument,
        ],
    },
    WalkthroughStep {
        title: "Run with CodeRun",
        body: "Run File hands the active file to CodeRun in a dedicated terminal. If CodeRun is \
               not installed, Tavryne Code can install it from Settings.",
        actions: &[WalkthroughAction::RunFile, WalkthroughAction::OpenSettings],
    },
    WalkthroughStep {
        title: "Build in the terminal",
        body: "Use the integrated terminal for cargo build, cargo test and cargo clippy. New \
               Terminal starts another shell session without leaving the editor.",
        actions: &[
            WalkthroughAction::ToggleTerminal,
            WalkthroughAction::NewTerminal,
        ],
    },
];

const EXTENSIONS_CUSTOMIZATION: &[WalkthroughStep] = &[
    WalkthroughStep {
        title: "Pick a theme",
        body: "Cycle through the installed themes. Tavryne Code ships with native themes and \
               loads additional ones from the user configuration directory.",
        actions: &[
            WalkthroughAction::NextTheme,
            WalkthroughAction::OpenSettings,
        ],
    },
    WalkthroughStep {
        title: "Change keybindings",
        body: "Open keybindings.toml to override any command. The Keyboard Shortcuts dialog \
               lists every default binding.",
        actions: &[
            WalkthroughAction::OpenKeybindings,
            WalkthroughAction::KeyboardShortcuts,
        ],
    },
    WalkthroughStep {
        title: "Shape the layout",
        body: "Toggle the sidebar, terminal and editor split to match your workflow. The layout \
               is restored with your session.",
        actions: &[
            WalkthroughAction::ToggleSidebar,
            WalkthroughAction::ToggleTerminal,
            WalkthroughAction::SplitEditor,
        ],
    },
    WalkthroughStep {
        title: "Start where you left off",
        body: "The Welcome checkbox controls automatic startup. Session restore reopens your \
               workspace and files when it is enabled.",
        actions: &[WalkthroughAction::Welcome, WalkthroughAction::OpenSettings],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_guide_has_steps_and_unique_titles() {
        let mut titles = BTreeSet::new();
        for guide in WalkthroughId::ALL {
            assert!(!guide.steps().is_empty(), "{} has no steps", guide.title());
            assert!(titles.insert(guide.title()), "duplicate guide title");
            for step in guide.steps() {
                assert!(!step.title.is_empty());
                assert!(!step.body.is_empty());
            }
        }
    }

    #[test]
    fn tutorial_actions_map_to_real_commands() {
        for guide in WalkthroughId::ALL {
            for step in guide.steps() {
                for action in step.actions {
                    let command = action.command();
                    assert!(!command.id().is_empty());
                    assert!(!command.title().is_empty());
                    assert!(!action.label().is_empty());
                }
            }
        }
    }

    #[test]
    fn progress_and_navigation_are_bounded() {
        let mut state = WalkthroughState::default();
        assert_eq!(state.guide(), WalkthroughId::GetStarted);
        assert_eq!(state.step(), 0);

        assert!(state.advance());
        assert_eq!(state.step(), 1);
        state.toggle_current_step();
        assert!(state.current_step_complete());
        assert_eq!(state.progress(WalkthroughId::GetStarted), (1, 5));

        state.retreat();
        assert_eq!(state.step(), 0);
        assert!(!state.retreat());

        for _ in 0..20 {
            state.advance();
        }
        assert_eq!(state.step(), 4);
        assert!(!state.advance());

        state.reset_current_guide();
        assert_eq!(state.step(), 0);
        assert_eq!(state.progress(WalkthroughId::GetStarted), (0, 5));

        state.select_guide(WalkthroughId::RustDevelopment);
        assert_eq!(state.guide(), WalkthroughId::RustDevelopment);
        assert_eq!(state.step(), 0);
        assert_eq!(state.step_count(), 4);
    }

    #[test]
    fn switching_back_to_a_guide_starts_at_its_first_unfinished_step() {
        let mut state = WalkthroughState::default();
        state.toggle_current_step();
        state.advance();
        state.advance();
        state.select_guide(WalkthroughId::EditorFundamentals);
        state.select_guide(WalkthroughId::GetStarted);
        assert_eq!(state.step(), 1);
    }
}
