use crate::core;
use crate::files;
use crate::i18n::tr;
use crate::proc::{ProcEvent, Procs};
use crate::theme::{self, c};
use crate::ui;
use futures::StreamExt;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    input::{Editor, EditorState, InputEvent, InputState, Position, RopeExt, TabSize},
    menu::{ContextMenuExt, PopupMenuItem},
    resizable::{h_resizable, resizable_panel, v_resizable},
    v_flex, Icon, IconName, Sizable, TitleBar,
};
use gpui_kit::{prelude::FluentBuilder, *};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

pub(crate) mod backup;
mod disk;
pub(crate) use disk::{DiskFile, DiskVersion};

const LARGE_FILE_BYTES: usize = 2 * 1024 * 1024;
const READ_OFF_THREAD_BYTES: u64 = 64 * 1024;
const SAVE_OFF_THREAD_BYTES: u64 = 64 * 1024;
const MAX_AUTO_WRAP_BYTES: usize = 512 * 1024;
const MAX_COMPLEX_LINE_BYTES: usize = 8 * 1024;
const MAX_WARM_EDITORS: usize = 12;
const FAST_SWITCH_WINDOW_MS: u64 = 220;
const FAST_SETTLE_DELAY_MS: u64 = 85;
const PANE_ANIM_MS: u64 = 185;

actions!(
    tavrynecode,
    [
        Save,
        SaveAs,
        SaveAll,
        CloseTab,
        CloseOtherTabs,
        CloseSavedTabs,
        CloseFolder,
        OpenFolder,
        AddFolderToWorkspace,
        TrustFolder,
        UntrustFolder,
        OpenFolderInWsl,
        OpenFile,
        NewTextFile,
        NewWindow,
        ToggleAutoSave,
        RevertFile,
        LocalHistory,
        RestoreLocalHistory,
        Quit,
        ToggleSidebar,
        NextTab,
        PrevTab,
        ShowExplorer,
        FindInFiles,
        ShowRun,
        ShowAgent,
        TogglePanel,
        ToggleTerminal,
        ShowOutput,
        ShowProblems,
        RunFile,
        StopRun,
        NewTerminal,
        NewTerminalCommand,
        RunSelectedText,
        ExplorerNewFile,
        ExplorerNewFolder,
        ExplorerRename,
        ExplorerDelete,
        ExplorerRefresh,
        ExplorerUp,
        ExplorerDown,
        ExplorerLeft,
        ExplorerRight,
        ExplorerOpen,
        CopyPath,
        CopyRelativePath,
        CancelPending,
        RevealInExplorer,
        ShowSettings,
        ImportVsCodeSettings,
        About,
        TogglePreview,
        ReloadPreview,
        NextTheme,
        NextIconTheme,
        ChooseTheme,
        ChooseIconTheme,
        TabAccept,
        TermHistoryPrev,
        TermHistoryNext,
        TermComplete,
        TermInterrupt,
        TermEscape,
        TermClear,
        GoToProblem,
        PrevProblem,
        ScmShow,
        ScmCommitPush,
        ScmCommitSync,
        ScmCommitAmend,
        ScmCommitDefault,
        ScmCommitSignoff,
        ScmCheckout,
        ScmManage,
        ScmFileHistory,
        ScmPull,
        ScmPush,
        ScmSync,
        ScmFetch,
        ScmStageAll,
        ScmUnstageAll,
        ScmCreatePr,
        ScmOpenGithub,
        ScmRemoveGit,
        QuickOpenFile,
        QuickClose,
        QuickUp,
        QuickDown,
        AgentUseOpenCode,
        AgentMentionUp,
        AgentMentionDown,
        AgentMentionAccept,
        AgentMentionClose,
        AgentForceSend,
        AgentMenuUp,
        AgentMenuDown,
        AgentMenuPick,
        AgentMenuClose,
        AgentMenuEffortFocus,
        AgentInsertCode,
        RemoveFolder,
        AgentShowOptions,
        ToggleAgent,
        AgentAccessRead,
        AgentAccessWrite,
        AgentAccessFull,
        CheckUpdates,
        ToggleLineComment,
        ToggleBlockComment,
        DuplicateSelection,
        ExpandSelection,
        ShrinkSelection,
        MoveLineUp,
        MoveLineDown,
        CopyLineUp,
        CopyLineDown,
        DeleteLine,
        InsertLineBelow,
        InsertLineAbove,
        GoToLine,
        CommandPalette,
        ReopenClosedTab,
        CloseAllTabs,
        ToggleWordWrap,
        ToggleFullscreen,
        MinimizeWindow,
        HideApp,
        ToggleLineNumbers,
        ToggleRenderWhitespace,
        ToggleGlass,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        ShowWhatsNew,
        ShowExtensions,
        ShowMcbe,
        ShowWizTree,
        NavBack,
        NavForward,
        PrevScmHunk,
        NextScmHunk,
        ToggleScmHunkPreview,
        CloseScmHunkPreview,
        FocusMenuBar,
        MenuMnemonicF,
        MenuMnemonicE,
        MenuMnemonicS,
        MenuMnemonicV,
        MenuMnemonicG,
        MenuMnemonicR,
        MenuMnemonicT,
        MenuMnemonicH
    ]
);

pub fn bind_keys(cx: &mut App) {
    #[cfg(target_os = "macos")]
    macro_rules! mod_key {
        ($k:expr) => {
            concat!("cmd-", $k)
        };
    }
    #[cfg(not(target_os = "macos"))]
    macro_rules! mod_key {
        ($k:expr) => {
            concat!("ctrl-", $k)
        };
    }
    cx.bind_keys([
        KeyBinding::new(mod_key!("s"), Save, None),
        KeyBinding::new(mod_key!("shift-s"), SaveAs, None),
        KeyBinding::new(mod_key!("alt-s"), SaveAll, None),
        KeyBinding::new(mod_key!("n"), NewTextFile, None),
        KeyBinding::new(mod_key!("shift-n"), NewWindow, None),
        KeyBinding::new(mod_key!("w"), CloseTab, None),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-k cmd-o"
            } else {
                "ctrl-k ctrl-o"
            },
            OpenFolder,
            None,
        ),
        KeyBinding::new(mod_key!("k f"), CloseFolder, None),
        KeyBinding::new(mod_key!("o"), OpenFile, None),
        KeyBinding::new(mod_key!("b"), ToggleSidebar, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new(mod_key!("shift-e"), ShowExplorer, None),
        KeyBinding::new(mod_key!("shift-f"), FindInFiles, None),
        KeyBinding::new(mod_key!("shift-d"), ShowRun, None),
        KeyBinding::new(mod_key!("shift-x"), ShowExtensions, None),
        KeyBinding::new(mod_key!("shift-y"), ShowWizTree, None),
        KeyBinding::new(
            "ctrl-space",
            gpui_kit::component::input::ShowCompletions,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new("alt-left", NavBack, None),
        KeyBinding::new("alt-right", NavForward, None),
        KeyBinding::new(mod_key!("shift-a"), ShowAgent, None),
        KeyBinding::new(mod_key!("l"), ToggleAgent, None),
        KeyBinding::new(mod_key!("shift-g"), ScmShow, None),
        KeyBinding::new(
            mod_key!("enter"),
            ScmCommitDefault,
            Some("ScmMessage > Input"),
        ),
        KeyBinding::new(mod_key!("p"), QuickOpenFile, None),
        KeyBinding::new("up", QuickUp, Some("QuickOpen > Input")),
        KeyBinding::new("down", QuickDown, Some("QuickOpen > Input")),
        KeyBinding::new("escape", QuickClose, Some("QuickOpen > Input")),
        KeyBinding::new("up", AgentMentionUp, Some("AgentInput > Input")),
        KeyBinding::new("down", AgentMentionDown, Some("AgentInput > Input")),
        KeyBinding::new("tab", AgentMentionAccept, Some("AgentInput > Input")),
        KeyBinding::new("escape", AgentMentionClose, Some("AgentInput > Input")),
        KeyBinding::new("ctrl-enter", AgentForceSend, Some("AgentInput > Input")),
        KeyBinding::new("up", AgentMenuUp, Some("AgentMenu")),
        KeyBinding::new("down", AgentMenuDown, Some("AgentMenu")),
        KeyBinding::new("enter", AgentMenuPick, Some("AgentMenu")),
        KeyBinding::new("escape", AgentMenuClose, Some("AgentMenu")),
        KeyBinding::new("up", AgentMenuUp, Some("AgentMenu > Input")),
        KeyBinding::new("down", AgentMenuDown, Some("AgentMenu > Input")),
        KeyBinding::new("enter", AgentMenuPick, Some("AgentMenu > Input")),
        KeyBinding::new("escape", AgentMenuClose, Some("AgentMenu > Input")),
        KeyBinding::new("tab", AgentMenuEffortFocus, Some("AgentMenu")),
        KeyBinding::new("shift-tab", AgentMenuEffortFocus, Some("AgentMenu")),
        KeyBinding::new("tab", AgentMenuEffortFocus, Some("AgentMenu > Input")),
        KeyBinding::new("shift-tab", AgentMenuEffortFocus, Some("AgentMenu > Input")),
        KeyBinding::new(mod_key!("j"), TogglePanel, None),
        KeyBinding::new("ctrl-`", ToggleTerminal, None),
        KeyBinding::new("ctrl-shift-`", NewTerminal, None),
        KeyBinding::new(mod_key!("shift-u"), ShowOutput, None),
        KeyBinding::new(mod_key!("shift-m"), ShowProblems, None),
        KeyBinding::new("f8", GoToProblem, None),
        KeyBinding::new("shift-f8", PrevProblem, None),
        KeyBinding::new("f5", RunFile, None),
        KeyBinding::new("ctrl-f5", RunFile, None),
        KeyBinding::new("shift-f5", StopRun, None),
        KeyBinding::new("f11", ToggleFullscreen, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("ctrl-cmd-f", ToggleFullscreen, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-m", MinimizeWindow, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-h", HideApp, None),
        KeyBinding::new("alt-f10", FocusMenuBar, None),
        KeyBinding::new("alt-f", MenuMnemonicF, None),
        KeyBinding::new("alt-e", MenuMnemonicE, None),
        KeyBinding::new("alt-s", MenuMnemonicS, None),
        KeyBinding::new("alt-v", MenuMnemonicV, None),
        KeyBinding::new("alt-g", MenuMnemonicG, None),
        KeyBinding::new("alt-r", MenuMnemonicR, None),
        KeyBinding::new("alt-t", MenuMnemonicT, None),
        KeyBinding::new("alt-h", MenuMnemonicH, None),
        KeyBinding::new(mod_key!(","), ShowSettings, None),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-k cmd-t"
            } else {
                "ctrl-k ctrl-t"
            },
            ChooseTheme,
            None,
        ),
        KeyBinding::new(mod_key!("k v"), TogglePreview, None),
        KeyBinding::new("up", ExplorerUp, Some("Explorer")),
        KeyBinding::new("down", ExplorerDown, Some("Explorer")),
        KeyBinding::new("left", ExplorerLeft, Some("Explorer")),
        KeyBinding::new("right", ExplorerRight, Some("Explorer")),
        KeyBinding::new("enter", ExplorerOpen, Some("Explorer")),
        KeyBinding::new("f2", ExplorerRename, Some("Explorer")),
        KeyBinding::new("delete", ExplorerDelete, Some("Explorer")),
        KeyBinding::new("escape", CancelPending, Some("Explorer > Input")),
        KeyBinding::new("escape", CancelPending, Some("Explorer")),
        KeyBinding::new("tab", TabAccept, Some("Input && mode == editor")),
        KeyBinding::new("up", TermHistoryPrev, Some("Terminal > Input")),
        KeyBinding::new("down", TermHistoryNext, Some("Terminal > Input")),
        KeyBinding::new("tab", TermComplete, Some("Terminal > Input")),
        KeyBinding::new("ctrl-c", TermInterrupt, Some("Terminal > Input")),
        KeyBinding::new("escape", TermEscape, Some("Terminal > Input")),
        KeyBinding::new("ctrl-l", TermClear, Some("Terminal > Input")),
        #[cfg(target_os = "linux")]
        KeyBinding::new("ctrl-c", TermInterrupt, Some("TerminalPty")),
        #[cfg(target_os = "linux")]
        KeyBinding::new("ctrl-l", TermClear, Some("TerminalPty")),
        KeyBinding::new(mod_key!("shift-p"), CommandPalette, None),
        KeyBinding::new("f1", CommandPalette, None),
        KeyBinding::new(mod_key!("g"), GoToLine, None),
        KeyBinding::new(mod_key!("shift-t"), ReopenClosedTab, None),
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-k cmd-w"
            } else {
                "ctrl-k ctrl-w"
            },
            CloseAllTabs,
            None,
        ),
        KeyBinding::new(mod_key!("k s"), SaveAll, None),
        KeyBinding::new("ctrl-f4", CloseTab, None),
        KeyBinding::new("ctrl-pageup", PrevTab, None),
        KeyBinding::new("ctrl-pagedown", NextTab, None),
        KeyBinding::new("alt-z", ToggleWordWrap, None),
        KeyBinding::new("shift-f7", PrevScmHunk, None),
        KeyBinding::new("f7", NextScmHunk, None),
        KeyBinding::new("alt-f7", ToggleScmHunkPreview, None),
        KeyBinding::new("escape", CloseScmHunkPreview, Some("ScmHunkPreview")),
        KeyBinding::new(mod_key!("="), ZoomIn, None),
        KeyBinding::new(mod_key!("shift-="), ZoomIn, None),
        KeyBinding::new(mod_key!("-"), ZoomOut, None),
        KeyBinding::new(mod_key!("0"), ZoomReset, None),
        KeyBinding::new(
            mod_key!("/"),
            ToggleLineComment,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "shift-alt-a",
            ToggleBlockComment,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "shift-alt-right",
            ExpandSelection,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            "shift-alt-left",
            ShrinkSelection,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new("alt-up", MoveLineUp, Some("Input && mode == editor")),
        KeyBinding::new("alt-down", MoveLineDown, Some("Input && mode == editor")),
        KeyBinding::new("shift-alt-up", CopyLineUp, Some("Input && mode == editor")),
        KeyBinding::new(
            "shift-alt-down",
            CopyLineDown,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            mod_key!("shift-k"),
            DeleteLine,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            mod_key!("enter"),
            InsertLineBelow,
            Some("Input && mode == editor"),
        ),
        KeyBinding::new(
            mod_key!("shift-enter"),
            InsertLineAbove,
            Some("Input && mode == editor"),
        ),
    ]);
    #[cfg(target_os = "macos")]
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
}

#[cfg(any(target_os = "macos", test))]
fn build_macos_menus() -> Vec<Menu> {
    use gpui_kit::component::input;
    vec![
        Menu {
            name: tr("Tavryne Code").into(),
            disabled: false,
            items: vec![
                MenuItem::action(tr("About Tavryne Code"), About),
                MenuItem::separator(),
                MenuItem::action(tr("Settings..."), ShowSettings),
                MenuItem::separator(),
                MenuItem::action(tr("Hide Tavryne Code"), HideApp),
                MenuItem::separator(),
                MenuItem::action(tr("Quit Tavryne Code"), Quit),
            ],
        },
        Menu {
            name: tr("File").into(),
            disabled: false,
            items: vec![
                MenuItem::action(tr("New Text File"), NewTextFile),
                MenuItem::action(tr("New File..."), ExplorerNewFile),
                MenuItem::action(tr("New Folder..."), ExplorerNewFolder),
                MenuItem::action(tr("New Window"), NewWindow),
                MenuItem::separator(),
                MenuItem::action(tr("Open File..."), OpenFile),
                MenuItem::action(tr("Open Folder..."), OpenFolder),
                MenuItem::action(tr("Add Folder to Workspace..."), AddFolderToWorkspace),
                MenuItem::separator(),
                MenuItem::action(tr("Save"), Save),
                MenuItem::action(tr("Save As..."), SaveAs),
                MenuItem::action(tr("Save All"), SaveAll),
                MenuItem::separator(),
                MenuItem::action(tr("Auto Save"), ToggleAutoSave),
                MenuItem::action(tr("Revert File"), RevertFile),
                MenuItem::separator(),
                MenuItem::action(tr("Close Editor"), CloseTab),
                MenuItem::action(tr("Close Other Editors"), CloseOtherTabs),
                MenuItem::action(tr("Close Saved Editors"), CloseSavedTabs),
                MenuItem::action(tr("Close All Editors"), CloseAllTabs),
                MenuItem::action(tr("Close Folder"), CloseFolder),
            ],
        },
        Menu {
            name: tr("Edit").into(),
            disabled: false,
            items: vec![
                MenuItem::os_action(tr("Undo"), input::Undo, OsAction::Undo),
                MenuItem::os_action(tr("Redo"), input::Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action(tr("Cut"), input::Cut, OsAction::Cut),
                MenuItem::os_action(tr("Copy"), input::Copy, OsAction::Copy),
                MenuItem::os_action(tr("Paste"), input::Paste, OsAction::Paste),
                MenuItem::os_action(tr("Select All"), input::SelectAll, OsAction::SelectAll),
                MenuItem::separator(),
                MenuItem::action(tr("Find in Files"), FindInFiles),
                MenuItem::separator(),
                MenuItem::action(tr("Toggle Line Comment"), ToggleLineComment),
                MenuItem::action(tr("Toggle Block Comment"), ToggleBlockComment),
            ],
        },
        Menu {
            name: tr("Selection").into(),
            disabled: false,
            items: vec![
                MenuItem::action(tr("Expand Selection"), ExpandSelection),
                MenuItem::action(tr("Shrink Selection"), ShrinkSelection),
                MenuItem::separator(),
                MenuItem::action(tr("Copy Line Up"), CopyLineUp),
                MenuItem::action(tr("Copy Line Down"), CopyLineDown),
                MenuItem::action(tr("Move Line Up"), MoveLineUp),
                MenuItem::action(tr("Move Line Down"), MoveLineDown),
                MenuItem::action(tr("Duplicate Selection"), DuplicateSelection),
                MenuItem::separator(),
                MenuItem::action(tr("Insert Line Below"), InsertLineBelow),
                MenuItem::action(tr("Insert Line Above"), InsertLineAbove),
                MenuItem::action(tr("Delete Line"), DeleteLine),
            ],
        },
        Menu {
            name: tr("View").into(),
            disabled: false,
            items: vec![
                MenuItem::action(tr("Command Palette..."), CommandPalette),
                MenuItem::action(tr("Quick Open..."), QuickOpenFile),
                MenuItem::separator(),
                MenuItem::action(tr("Explorer"), ShowExplorer),
                MenuItem::action(tr("Search"), FindInFiles),
                MenuItem::action(tr("Source Control"), ScmShow),
                MenuItem::action(tr("Run"), ShowRun),
                MenuItem::action(tr("Extensions"), ShowExtensions),
                MenuItem::action(tr("AI Agent"), ShowAgent),
                MenuItem::action(tr("WizTree"), ShowWizTree),
                MenuItem::separator(),
                MenuItem::action(tr("Toggle Sidebar"), ToggleSidebar),
                MenuItem::action(tr("Toggle Panel"), TogglePanel),
                MenuItem::action(tr("Toggle AI Agent"), ToggleAgent),
                MenuItem::action(tr("Toggle Terminal"), ToggleTerminal),
                MenuItem::action(tr("Show Output"), ShowOutput),
                MenuItem::action(tr("Show Problems"), ShowProblems),
                MenuItem::separator(),
                MenuItem::action(tr("Toggle Preview"), TogglePreview),
                MenuItem::action(tr("Reload Preview"), ReloadPreview),
                MenuItem::separator(),
                MenuItem::action(tr("Word Wrap"), ToggleWordWrap),
                MenuItem::action(tr("Line Numbers"), ToggleLineNumbers),
                MenuItem::action(tr("Render Whitespace"), ToggleRenderWhitespace),
                MenuItem::action(tr("Liquid Glass"), ToggleGlass),
                MenuItem::separator(),
                MenuItem::action(tr("Color Theme..."), ChooseTheme),
                MenuItem::action(tr("Next Color Theme"), NextTheme),
                MenuItem::action(tr("Icon Theme..."), ChooseIconTheme),
                MenuItem::action(tr("Next Icon Theme"), NextIconTheme),
                MenuItem::separator(),
                MenuItem::action(tr("Full Screen"), ToggleFullscreen),
                MenuItem::action(tr("Zoom In"), ZoomIn),
                MenuItem::action(tr("Zoom Out"), ZoomOut),
                MenuItem::action(tr("Reset Zoom"), ZoomReset),
            ],
        },
        Menu {
            name: tr("Go").into(),
            disabled: false,
            items: vec![
                MenuItem::action(tr("Back"), NavBack),
                MenuItem::action(tr("Forward"), NavForward),
                MenuItem::separator(),
                MenuItem::action(tr("Go to File..."), QuickOpenFile),
                MenuItem::action(tr("Go to Line..."), GoToLine),
                MenuItem::separator(),
                MenuItem::action(tr("Next Editor"), NextTab),
                MenuItem::action(tr("Previous Editor"), PrevTab),
                MenuItem::action(tr("Reopen Closed Editor"), ReopenClosedTab),
                MenuItem::separator(),
                MenuItem::action(tr("Next Problem"), GoToProblem),
                MenuItem::action(tr("Previous Problem"), PrevProblem),
            ],
        },
        Menu {
            name: tr("Run").into(),
            disabled: false,
            items: vec![
                MenuItem::action(tr("Run File"), RunFile),
                MenuItem::action(tr("Run Selected Text"), RunSelectedText),
                MenuItem::action(tr("Stop"), StopRun),
                MenuItem::separator(),
                MenuItem::action(tr("Show Run View"), ShowRun),
            ],
        },
        Menu {
            name: tr("Terminal").into(),
            disabled: false,
            items: vec![
                MenuItem::action(tr("New Terminal"), NewTerminal),
                MenuItem::action(tr("Toggle Terminal"), ToggleTerminal),
                MenuItem::action(tr("Clear Terminal"), TermClear),
                MenuItem::separator(),
                MenuItem::action(tr("Show Output"), ShowOutput),
                MenuItem::action(tr("Show Problems"), ShowProblems),
            ],
        },
        Menu {
            name: tr("Window").into(),
            disabled: false,
            items: vec![
                MenuItem::action(tr("Minimize"), MinimizeWindow),
                MenuItem::action(tr("Full Screen"), ToggleFullscreen),
            ],
        },
        Menu {
            name: tr("Help").into(),
            disabled: false,
            items: vec![
                MenuItem::action(tr("Show All Commands"), CommandPalette),
                MenuItem::action(tr("What's New"), ShowWhatsNew),
                MenuItem::action(tr("Check for Updates..."), CheckUpdates),
                MenuItem::separator(),
                MenuItem::action(tr("About Tavryne Code"), About),
            ],
        },
    ]
}

#[cfg(target_os = "macos")]
pub fn set_macos_menus(cx: &mut App) {
    cx.set_menus(build_macos_menus());
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SideView {
    Explorer,
    Search,
    Run,
    Scm,
    Agent,
    Extensions,
    Mcbe,
    Ext(u16),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PanelTab {
    Terminal,
    Output,
    Problems,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NavTarget {
    File(PathBuf),
    WizTree,
}

fn push_nav_stack(stack: &mut Vec<NavTarget>, target: NavTarget) {
    if stack.last() == Some(&target) {
        return;
    }
    stack.push(target);
    if stack.len() > 60 {
        stack.remove(0);
    }
}

pub(crate) use crate::term::LineKind;

pub(crate) struct Line {
    pub text: SharedString,
    pub kind: LineKind,
    pub open: bool,
    pub err: bool,
    pub meta: SharedString,
    pub link: Option<(SharedString, u32, u32)>,
    pub run: Option<SharedString>,
    pub spans: Option<Vec<crate::term::AnsiSpan>>,
    /// Where a terminal program left the cursor on this open line, in chars. None is the end.
    pub cursor: Option<usize>,
}

impl Line {
    pub fn new(text: &str, kind: LineKind) -> Self {
        Self {
            text: text.to_string().into(),
            kind,
            open: false,
            err: false,
            meta: SharedString::default(),
            link: None,
            run: None,
            spans: None,
            cursor: None,
        }
    }
}

pub(crate) struct Doc {
    pub path: PathBuf,
    pub name: SharedString,
    pub lang: &'static str,
    pub label: &'static str,
    pub read_only: bool,
    pub nbt_format: Option<crate::nbt::NbtFormat>,
    pub banner: Option<SharedString>,
    pub crlf: bool,
    pub editor: Option<Entity<EditorState>>,
    pub dirty: bool,
    pub gen: u64,
    pub _sub: Option<Subscription>,
    pub image: Option<ImageDoc>,
    pub flux: Option<crate::fluxdoc::view::FluxView>,
    pub flux_source: bool,
    pub flux_lazy: bool,
    pub diff: Option<crate::diff_view::DiffDoc>,
    pub long_lines: bool,
    pub complex: bool,
    pub wrap_override: Option<bool>,
    pub saved_cursor: Position,
    pub saved_scroll: Point<Pixels>,
    pub last_used: u64,
    pub loading: bool,
    pub diagnostics: Vec<crate::diagnostics::CodeDiag>,
    pub error_count: usize,
    pub warn_count: usize,
    pub diag_ranges: Option<gpui_kit::component::input::RangeDecorationCollection>,
    pub diag_ruler: Option<gpui_kit::component::input::OverviewRulerDecorationCollection>,
    pub scm_gutter: Option<gpui_kit::component::input::GutterDecorationCollection>,
    pub scm_diff: Option<crate::scm_editor::Snapshot>,
    pub scm_preview: Option<usize>,
    pub scm_error: Option<SharedString>,
    pub runnable_runtime: Option<&'static str>,
    pub disk: Option<DiskFile>,
}

impl Doc {
    pub fn dormant(path: PathBuf) -> Self {
        let name: SharedString = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
            .into();
        let is_img = files::is_image(&path);
        let (lang, label) = if is_img {
            ("image", "Image")
        } else {
            files::language_for(&path, "")
        };
        Self {
            path,
            name,
            lang,
            label,
            read_only: is_img,
            nbt_format: None,
            banner: None,
            crlf: false,
            editor: None,
            dirty: false,
            gen: 0,
            _sub: None,
            image: None,
            flux: None,
            flux_source: false,
            flux_lazy: false,
            diff: None,
            long_lines: false,
            complex: false,
            wrap_override: None,
            saved_cursor: Position::default(),
            saved_scroll: Point::default(),
            last_used: 0,
            loading: false,
            diagnostics: Vec::new(),
            error_count: 0,
            warn_count: 0,
            diag_ranges: None,
            diag_ruler: None,
            scm_gutter: None,
            scm_diff: None,
            scm_preview: None,
            scm_error: None,
            runnable_runtime: None,
            disk: None,
        }
    }

    pub fn wraps(&self, setting: bool) -> bool {
        self.wrap_override.unwrap_or(setting || self.long_lines)
    }

    pub fn text(&self, cx: &App) -> String {
        match (&self.flux, self.flux_lazy, &self.editor) {
            (Some(v), true, _) => v.source(),
            (_, _, Some(ed)) => ed.read(cx).value().to_string(),
            (_, _, None) => core::read_text(&self.path)
                .map(|f| f.text)
                .or_else(|_| {
                    crate::nbt::decode_path(&self.path)
                        .map(|d| d.snbt)
                        .ok_or(())
                })
                .unwrap_or_default(),
        }
    }

    pub fn cursor_position(&self, cx: &App) -> Position {
        self.editor
            .as_ref()
            .map(|e| e.read(cx).cursor_position())
            .unwrap_or(self.saved_cursor)
    }
}

pub(crate) struct ImageDoc {
    pub size: Option<(u32, u32)>,
    pub bytes: u64,
    pub zoom: Option<f32>,
}

const ZOOM_STEPS: &[f32] = &[
    0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1., 1.5, 2., 3., 5., 7., 10., 15., 20., 30., 50.,
    75., 100.,
];
const ZOOM_MIN: f32 = 0.1;
const ZOOM_MAX: f32 = 100.;

#[derive(Clone)]
pub(crate) enum PendingOp {
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
    Delete(PathBuf),
}

pub struct Workbench {
    pub(crate) root: Option<PathBuf>,
    pub(crate) update: crate::update::UpdateUi,
    pub(crate) title_menu_end: Rc<std::cell::Cell<f32>>,
    pub(crate) menubar: crate::menubar::MenubarState,
    pub(crate) sel_history: Vec<std::ops::Range<usize>>,
    pub(crate) workspace: crate::workspace::Workspace,
    pub(crate) drop_focus: FocusHandle,
    pub(crate) smooth: Option<SmoothScroll>,
    welcome_w: std::rc::Rc<std::cell::Cell<f32>>,
    pub(crate) status_seen: SharedString,
    pub(crate) explorer: crate::explorer::ExplorerState,
    pub(crate) tree_nodes: Vec<crate::files::Node>,
    pub(crate) expanded: std::collections::HashSet<String>,
    pub(crate) dirs: Rc<std::collections::HashSet<String>>,
    pub(crate) docs: Vec<Doc>,
    pub(crate) pending_dirty_docs: Vec<crate::settings::DirtyDocDraft>,
    pub(crate) active: Option<usize>,
    doc_use_clock: u64,
    last_switch: Option<std::time::Instant>,
    switch_fast: bool,
    tab_settle_seq: u64,
    session_save_pending: bool,
    pub(crate) view: SideView,
    pub(crate) sidebar_open: bool,
    pub(crate) agent_open: bool,
    pub(crate) agent_width: f32,
    pub(crate) agent_full: bool,
    pub(crate) pop_shut: Option<(&'static str, std::time::Instant)>,
    pub(crate) right_view: SideView,
    pub(crate) sidebar_width: f32,
    pub(crate) resizing: u8,
    pub(crate) diff_ruler_drag: Option<crate::diff_view::DiffRulerDrag>,
    pub(crate) focus: FocusHandle,
    pub(crate) status: SharedString,
    pub(crate) settings: crate::settings::Settings,
    pub(crate) settings_open: bool,
    pub(crate) settings_section: crate::settings::SettingsSection,
    pub(crate) settings_scroll: ScrollHandle,
    pub(crate) settings_search: Entity<InputState>,
    pub(crate) settings_focus: FocusHandle,
    pub(crate) settings_anim: std::cell::Cell<(bool, u64)>,
    pub(crate) settings_sec_anim: std::cell::Cell<(crate::settings::SettingsSection, u64)>,
    pub(crate) whats_new: Option<crate::whatsnew::Page>,
    pub(crate) closed_tabs: Vec<PathBuf>,
    pub(crate) nav_back: Vec<NavTarget>,
    pub(crate) nav_forward: Vec<NavTarget>,
    pub(crate) nav_replaying: bool,
    pub(crate) nav_suppress_path: Option<PathBuf>,
    pub(crate) wiztree: crate::wiztree::WizTreeState,
    pub(crate) ctx_target: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) selected: Option<PathBuf>,
    pub(crate) pending: Option<PendingOp>,
    pub(crate) name_input: Entity<InputState>,
    pub(crate) pending_icon: Option<crate::ext::vsx_icons::IconKey>,
    pub(crate) search_input: Entity<InputState>,
    pub(crate) match_case: bool,
    pub(crate) whole_word: bool,
    pub(crate) search: core::SearchResult,
    pub(crate) searching: bool,
    pub(crate) search_rows: Vec<(usize, Option<usize>)>,
    pub(crate) search_unfolded: std::collections::HashSet<usize>,
    pub(crate) search_closed: std::collections::HashSet<usize>,
    pub(crate) procs: Procs,
    pub(crate) local_servers: Arc<crate::local_server::LocalServerManager>,
    pub(crate) panel_open: bool,
    pub(crate) panel_maximized: bool,
    pub(crate) panel_tab: PanelTab,
    pub(crate) terms: Vec<crate::panel::TermTab>,
    pub(crate) term_ix: usize,
    pub(crate) term_default_profile: crate::proc::ShellProfile,
    pub(crate) term_tabs_scroll: ScrollHandle,
    pub(crate) term_tabs_width: Rc<std::cell::Cell<f32>>,
    pub(crate) term_rename: Option<(usize, Entity<InputState>, Subscription)>,
    pub(crate) wsl: Option<crate::remote::WslTarget>,
    pub(crate) term_input: Entity<InputState>,
    pub(crate) out_lines: Vec<Line>,
    pub(crate) out_proc: Option<u32>,
    pub(crate) out_scroll: UniformListScrollHandle,
    pub(crate) out_wrap: crate::panel::WrapCache,
    pub(crate) panel_size: Rc<std::cell::Cell<(f32, f32)>>,
    pub(crate) panel_left: Rc<std::cell::Cell<f32>>,
    pub(crate) panel_sel: Option<crate::panel::PanelSel>,
    pub(crate) image_box: Rc<std::cell::Cell<(f32, f32)>>,
    pub(crate) tabs_scroll: ScrollHandle,
    pub(crate) tabs_width: Rc<std::cell::Cell<f32>>,
    pub(crate) tabs_scroll_x: Rc<std::cell::Cell<f32>>,
    pub(crate) opened_tab: Option<(PathBuf, u64)>,
    pub(crate) tab_switch_seq: u64,
    pub(crate) file_jump_anim: Option<(PathBuf, u64)>,
    pub(crate) tab_liq: std::cell::RefCell<crate::ui::liquid::LiquidTrackState>,
    pub(crate) tab_liq_scroll_x: std::cell::Cell<f32>,
    pub(crate) problems_scroll: UniformListScrollHandle,
    pub(crate) side_anim: std::cell::Cell<(bool, u64)>,
    pub(crate) panel_anim: std::cell::Cell<(bool, u64)>,
    pub(crate) right_anim: std::cell::Cell<(bool, u64)>,
    pub(crate) panel_tab_anim: std::cell::Cell<(PanelTab, u64)>,
    pub(crate) side_closing: Option<u64>,
    pub(crate) right_closing: Option<u64>,
    pub(crate) panel_closing: Option<u64>,
    pub(crate) anim_seq: u64,
    pub(crate) ab_liq: std::cell::RefCell<crate::ui::liquid::LiquidTrackState>,
    pub(crate) side_view_anim: std::cell::Cell<(SideView, i8, u64)>,
    pub(crate) wsl_runtimes: u32,
    pub(crate) wash: std::cell::Cell<(bool, u64)>,
    pub(crate) out_run: Option<crate::panel::RunInfo>,
    pub(crate) problems: Vec<crate::panel::Problem>,
    pub(crate) python_version: Option<SharedString>,
    pub(crate) agent: crate::agent::AgentState,
    pub(crate) scm: crate::scm::Scm,
    pub(crate) scm_editor: crate::scm_editor::ScmEditorState,
    pub(crate) ext: crate::ext::Ext,
    pub(crate) ext_containers: Vec<String>,
    pub(crate) ext_host: crate::ext::host::ExtHostState,
    pub(crate) native_webviews: crate::ext::native_webview::NativeWebviewManager,
    pub(crate) wv_frame_seq: u64,
    pub(crate) ext_drawer_open: std::collections::HashSet<String>,
    pub(crate) ext_submenu_open: Option<(String, String)>,
    pub(crate) mcbe: crate::ext::mcbe_view::McbeState,
    pub(crate) ink: Rc<RefCell<crate::fluxdoc::view::InkState>>,
    pub(crate) ink_bounds: Rc<std::cell::Cell<Option<[f32; 4]>>>,
    pub(crate) theme_menu: bool,
    pub(crate) settings_theme_open: bool,
    pub(crate) settings_theme_focus: FocusHandle,
    pub(crate) settings_theme_sel: usize,
    pub(crate) settings_theme_anim: u64,
    pub(crate) settings_icon_open: bool,
    pub(crate) settings_icon_focus: FocusHandle,
    pub(crate) settings_lang_open: bool,
    pub(crate) settings_lang_focus: FocusHandle,
    pub(crate) settings_font_open: bool,
    pub(crate) settings_font_focus: FocusHandle,
    pub(crate) theme_preview_origin: Option<crate::settings::ThemeSnapshot>,
    pub(crate) quick: crate::quick::QuickOpen,
    pub(crate) all_files: Arc<Vec<String>>,
    pub(crate) all_lower: Arc<crate::memtrim::FlatStrings>,
    pub(crate) preview_server: Option<crate::preview::PreviewServer>,
    pub(crate) github: Option<crate::github::Account>,
    pub(crate) github_input: Entity<InputState>,
    pub(crate) copilot: crate::copilot::Copilot,
    pub(crate) copilot_installing: bool,
    pub(crate) hidden_to_tray: bool,
    pub(crate) force_quit: bool,
    pub(crate) restarting_for_update: bool,
    #[cfg(feature = "embedded-preview")]
    pub(crate) preview: Option<(Entity<gpui_webview::WebView>, String)>,
    #[cfg(not(feature = "embedded-preview"))]
    pub(crate) preview: Option<((), String)>,
    #[cfg(feature = "embedded-preview")]
    pub(crate) preview_ask: bool,
    #[cfg(feature = "embedded-preview")]
    pub(crate) preview_ask_hide: bool,
    #[cfg(feature = "embedded-preview")]
    pub(crate) preview_ask_focus: FocusHandle,
    _subs: Vec<Subscription>,
}

impl Workbench {
    pub fn new(
        root: Option<PathBuf>,
        open: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        crate::boot::mark("workbench new");
        let explorer = crate::explorer::ExplorerState::new(cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let name_input = cx.new(|cx| InputState::new(window, cx));
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
        let term_input = cx.new(|cx| InputState::new(window, cx));
        let settings_search =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search settings…")));
        let settings_focus = cx.focus_handle();
        let github_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(tr("Personal access token"))
        });
        crate::boot::mark("  inputs");
        let ink = Rc::new(RefCell::new(crate::fluxdoc::view::InkState::new()));
        let ink_keys = ink.clone();
        let ink_window = window.window_handle();
        let ink_view = cx.entity_id();
        let mut subs = vec![
            cx.intercept_keystrokes(move |ev, window, cx| {
                if window.window_handle() != ink_window {
                    return;
                }
                let mut ink = ink_keys.borrow_mut();
                if ink.draw {
                    cx.stop_propagation();
                    if ink.handle_shortcut(&ev.keystroke) {
                        cx.notify(ink_view);
                    }
                }
            }),
            cx.subscribe_in(
                &name_input,
                window,
                |this, _, ev: &InputEvent, window, cx| match ev {
                    InputEvent::PressEnter { .. } => this.commit_pending(window, cx),
                    InputEvent::Change => {
                        if let Some(icon) = this.pending_file_icon(cx) {
                            if this.pending_icon != Some(icon) {
                                this.pending_icon = Some(icon);
                                cx.notify();
                            }
                        }
                    }
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &search_input,
                window,
                |this, _, ev: &InputEvent, _, cx| match ev {
                    InputEvent::PressEnter { .. } => this.run_search(cx),
                    InputEvent::Change => this.search_soon(cx),
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &term_input,
                window,
                |this, _, ev: &InputEvent, window, cx| match ev {
                    InputEvent::PressEnter { .. } => this.terminal_enter(window, cx),
                    InputEvent::Change => {
                        let val = this.term_input.read(cx).value();
                        let typed = !val.is_empty();
                        let ix = this.term_ix;
                        if let Some(cycle) = &this.terms[ix].tab_cycle {
                            if cycle.items.get(cycle.ix).map(String::as_str) != Some(val.as_ref()) {
                                this.terms[ix].tab_cycle = None;
                            }
                        }
                        if typed != this.terms[ix].typed {
                            this.terms[ix].typed = typed;
                            cx.notify();
                        }
                    }
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &settings_search,
                window,
                |this, _, ev: &InputEvent, _, cx| {
                    if matches!(ev, InputEvent::Change) {
                        this.settings_scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }
                },
            ),
        ];

        let (procs, rx) = Procs::new();
        cx.spawn_in(window, async move |this, cx| {
            let mut rx = rx;
            while let Some(first) = rx.next().await {
                let mut batch: Vec<ProcEvent> = Vec::with_capacity(8);
                batch.push(first);
                while batch.len() < 64 {
                    match rx.try_recv() {
                        Ok(ev) => {
                            // Coalesce adjacent output chunks for the same process & stream to avoid UI redraw storms.
                            match (batch.last_mut(), ev) {
                                (
                                    Some(ProcEvent::Output {
                                        id: lid,
                                        text: ltext,
                                        err: lerr,
                                    }),
                                    ProcEvent::Output { id, text, err },
                                ) if *lid == id && *lerr == err => {
                                    ltext.push_str(&text);
                                }
                                (_, ev) => batch.push(ev),
                            }
                        }
                        _ => break,
                    }
                }
                if this
                    .update_in(cx, |this, window, cx| {
                        let exited = batch.iter().any(|ev| matches!(ev, ProcEvent::Exit { .. }));
                        for ev in batch {
                            this.on_proc_event(ev, cx);
                        }
                        if exited && window.is_window_active() {
                            this.check_open_files(true, window, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        cx.on_app_quit(|this, _| {
            crate::wintitle::tray_hide();
            crate::instance::set_hidden(false);
            this.native_webviews.shutdown();
            this.agent_stop_all();
            this.ext_host.host.shutdown();
            if !this.restarting_for_update {
                this.local_servers.stop_all();
            }
            this.procs.kill_all();
            this.copilot.stop_and_wait();
            async {}
        })
        .detach();

        let close_weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            close_weak
                .update(cx, |this, cx| this.handle_close_request(window, cx))
                .unwrap_or(true)
        });

        let local_servers = crate::local_server::LocalServerManager::new();
        let (ls_tx, mut ls_rx) = futures::channel::mpsc::unbounded();
        local_servers.set_on_change(ls_tx);
        cx.spawn_in(window, async move |this, cx| {
            while let Some(()) = ls_rx.next().await {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut settings = crate::settings::Settings::load();
        crate::agent::worktree::prune_accounts(&mut settings);
        crate::i18n::set(&settings.language);
        crate::remote::set_helper_enabled(settings.wsl_helper);
        let copilot_enabled = settings.copilot;
        let mut settings = settings;
        if settings.agent_hint < AGENT_HINT_LAUNCHES {
            settings.agent_hint += 1;
            settings.save();
        }
        crate::agent::set_choice(&settings.agent_cli);
        let term_cwd = root
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();
        crate::boot::mark("  settings");
        let mut agent = crate::agent::AgentState::new(window, cx);
        agent.run.agent = settings.agent_cli.clone();
        crate::boot::mark("  agent state");
        let (scm, scm_sub) = crate::scm::Scm::new(window, cx);
        let ext = crate::ext::Ext::new(window, cx);
        let (ext_tx, mut ext_rx) = futures::channel::mpsc::unbounded();
        let ext_host = crate::ext::host::ExtHostState::new(ext_tx);
        let native_webviews = crate::ext::native_webview::NativeWebviewManager::new();
        let (wv_tx, mut wv_rx) = futures::channel::mpsc::unbounded();
        native_webviews.set_on_state_change(wv_tx);
        cx.spawn_in(window, async move |this, cx| {
            while let Some(()) = wv_rx.next().await {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            while let Some(ev) = ext_rx.next().await {
                if this
                    .update_in(cx, |this, window, cx| {
                        this.on_ext_host_event(ev, window, cx)
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let mcbe = crate::ext::mcbe_view::McbeState::new(window, cx);
        subs.push(scm_sub);
        crate::boot::mark("  scm");
        let (quick, quick_sub) = crate::quick::QuickOpen::new(window, cx);
        crate::boot::mark("  quick open");
        subs.push(quick_sub);
        subs.push(cx.observe_window_activation(window, |this, window, cx| {
            let recent = this
                .scm
                .last_refresh
                .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(2));
            let active = window.is_window_active();
            if active && !recent {
                this.scm_refresh(cx);
            } else if active && this.scm_editor_is_watch_degraded() {
                this.invalidate_scm_editor_diffs(cx);
            }
            if active {
                this.check_open_files(true, window, cx);
                crate::wintitle::capture_main_hwnd();
                this.scm_on_return(cx);
                this.ext_host.host.wake();
                this.agent_wake_if_cooled();
                this.native_webviews.maintenance_tick(true);
                cx.notify();
            } else {
                this.ext_host.host.cool(true);
                this.native_webviews.maintenance_tick(false);
            }
        }));
        cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_secs(10))
                .await;
            if this
                .update_in(cx, |this, window, cx| {
                    if window.is_window_active() {
                        this.check_open_files(false, window, cx);
                    }
                    this.native_webviews
                        .maintenance_tick(window.is_window_active());
                })
                .is_err()
            {
                break;
            }
        })
        .detach();
        let mut this = Self {
            root: None,
            workspace: Default::default(),
            drop_focus: cx.focus_handle(),
            smooth: None,
            welcome_w: std::rc::Rc::new(std::cell::Cell::new(f32::MAX)),
            status_seen: SharedString::default(),
            explorer,
            dirs: Rc::default(),
            docs: Vec::new(),
            pending_dirty_docs: Vec::new(),
            active: None,
            doc_use_clock: 0,
            view: SideView::Explorer,
            sidebar_open: true,
            agent_open: false,
            agent_width: 380.,
            agent_full: false,
            pop_shut: None,
            right_view: SideView::Agent,
            sidebar_width: 260.,
            resizing: 0,
            diff_ruler_drag: None,
            focus,
            status: SharedString::default(),
            settings,
            settings_open: false,
            settings_section: crate::settings::SettingsSection::Appearance,
            settings_scroll: ScrollHandle::new(),
            settings_search,
            settings_focus,
            settings_anim: std::cell::Cell::new((false, 0)),
            settings_sec_anim: std::cell::Cell::new((
                crate::settings::SettingsSection::Appearance,
                0,
            )),
            whats_new: None,
            closed_tabs: Vec::new(),
            nav_back: Vec::new(),
            nav_forward: Vec::new(),
            nav_replaying: false,
            nav_suppress_path: None,
            last_switch: None,
            switch_fast: false,
            tab_settle_seq: 0,
            session_save_pending: false,
            wiztree: crate::wiztree::WizTreeState::new(window, cx),
            ctx_target: Rc::new(RefCell::new(None)),
            selected: None,
            pending: None,
            pending_icon: None,
            name_input,
            search_input,
            match_case: false,
            whole_word: false,
            search: core::SearchResult::default(),
            searching: false,
            search_rows: Vec::new(),
            search_unfolded: Default::default(),
            search_closed: Default::default(),
            procs,
            local_servers,
            panel_open: false,
            panel_maximized: false,
            panel_tab: PanelTab::Terminal,
            terms: vec![crate::panel::TermTab::new(
                term_cwd,
                crate::proc::ShellProfile::default_for(false),
            )],
            term_ix: 0,
            term_default_profile: crate::proc::ShellProfile::default_for(false),
            term_tabs_scroll: ScrollHandle::new(),
            term_tabs_width: Rc::new(std::cell::Cell::new(240.)),
            term_rename: None,
            wsl: None,
            term_input,
            out_lines: Vec::new(),
            out_proc: None,
            out_scroll: UniformListScrollHandle::new(),
            out_wrap: Default::default(),
            panel_size: Rc::default(),
            panel_left: Rc::default(),
            panel_sel: None,
            image_box: Rc::default(),
            tabs_scroll: ScrollHandle::new(),
            tabs_width: Rc::new(std::cell::Cell::new(960.)),
            tabs_scroll_x: Rc::new(std::cell::Cell::new(0.)),
            opened_tab: None,
            tab_switch_seq: 0,
            file_jump_anim: None,
            tab_liq: std::cell::RefCell::new(crate::ui::liquid::LiquidTrackState::default()),
            tab_liq_scroll_x: std::cell::Cell::new(0.),
            problems_scroll: UniformListScrollHandle::new(),
            side_anim: std::cell::Cell::new((true, 0)),
            panel_anim: std::cell::Cell::new((false, 0)),
            right_anim: std::cell::Cell::new((false, 0)),
            panel_tab_anim: std::cell::Cell::new((PanelTab::Terminal, 0)),
            side_closing: None,
            right_closing: None,
            panel_closing: None,
            anim_seq: 0,
            ab_liq: std::cell::RefCell::new(crate::ui::liquid::LiquidTrackState::default()),
            side_view_anim: std::cell::Cell::new((SideView::Explorer, 1, 0)),
            wsl_runtimes: 0,
            wash: std::cell::Cell::new((false, 0)),
            out_run: None,
            problems: Vec::new(),
            python_version: None,
            agent,
            scm,
            scm_editor: Default::default(),
            ext,
            ext_containers: Vec::new(),
            ext_host,
            native_webviews,
            wv_frame_seq: 0,
            ext_drawer_open: Default::default(),
            ext_submenu_open: None,
            mcbe,
            ink,
            ink_bounds: Rc::new(std::cell::Cell::new(None)),
            theme_menu: false,
            settings_theme_open: false,
            settings_theme_focus: cx.focus_handle(),
            settings_theme_sel: 0,
            settings_theme_anim: 0,
            settings_icon_open: false,
            settings_icon_focus: cx.focus_handle(),
            settings_lang_open: false,
            settings_lang_focus: cx.focus_handle(),
            settings_font_open: false,
            settings_font_focus: cx.focus_handle(),
            theme_preview_origin: None,
            quick,
            tree_nodes: Vec::new(),
            expanded: std::collections::HashSet::new(),
            all_files: Arc::default(),
            all_lower: Arc::default(),
            preview_server: None,
            github: crate::github::load(),
            github_input,
            copilot: crate::copilot::Copilot::new(copilot_enabled),
            copilot_installing: false,
            hidden_to_tray: false,
            force_quit: false,
            restarting_for_update: false,
            preview: None,
            #[cfg(feature = "embedded-preview")]
            preview_ask: false,
            #[cfg(feature = "embedded-preview")]
            preview_ask_hide: false,
            #[cfg(feature = "embedded-preview")]
            preview_ask_focus: cx.focus_handle(),
            update: Default::default(),
            title_menu_end: Rc::default(),
            menubar: crate::menubar::MenubarState::new(cx),
            sel_history: Vec::new(),
            _subs: subs,
        };
        crate::boot::mark("  struct");
        this.sync_local_server_policy();
        this.reconcile_ext_views();
        let update_resume = crate::settings::UpdateResume::take();
        if this.settings.last_build != crate::update::BUILD {
            let before = std::mem::replace(
                &mut this.settings.last_build,
                crate::update::BUILD.to_string(),
            );
            if update_resume.is_none() {
                if crate::update::is_release_tag(&before) {
                    this.whats_new = Some(crate::whatsnew::Page::after_update(&before));
                } else if before.is_empty() && crate::settings::existed_before_start() {
                    this.whats_new = Some(crate::whatsnew::Page::after_update(""));
                }
            }
            this.settings.save();
        }
        if let Some(root) = root {
            this.open_folder(root, cx);
            for path in open {
                this.open_file(path, window, cx);
            }
            if let Some(resume) = update_resume {
                this.apply_update_resume(resume, window, cx);
            }
            this.queue_backups();
            this.apply_pending_dirty_docs(window, cx);
        } else {
            if let Some(resume) = update_resume {
                this.apply_update_resume(resume, window, cx);
            }
            this.queue_backups();
            this.restore_session(open, window, cx);
        }
        this.take_forwarded_files(window, cx);
        crate::boot::mark("  folder + session");
        this.start_update_checks(cx);
        this.start_agent_update_checks(cx);
        crate::boot::mark("  update check scheduled");
        this.start_copilot(cx);
        this.probe_runtimes(cx);
        cx.background_spawn(async { crate::agent::shots::prune_cache() })
            .detach();
        crate::memtrim::watch(window, cx);
        this
    }

    pub(crate) fn probe_runtimes(&self, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let wsl = self.wsl.clone();
        cx.spawn(async move |this, cx| {
            let wsl_mask = cx
                .background_spawn(async move {
                    let _ = crate::panel::probe_local_runtimes(root.as_deref());
                    wsl.as_ref()
                        .map(crate::panel::probe_wsl_runtimes)
                        .unwrap_or(0)
                })
                .await;
            _ = this.update(cx, |this, cx| {
                this.wsl_runtimes = wsl_mask;
                this.refresh_all_doc_runnability(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn effective_runtimes_mask(&self) -> u32 {
        if self.wsl.is_some() {
            self.wsl_runtimes
        } else {
            crate::panel::local_runtimes_mask()
        }
    }

    pub(crate) fn refresh_doc_runnability_with(&mut self, ix: usize, source: &str) {
        let root = self.root.as_deref();
        let wsl = self.wsl.is_some();
        let mask = self.effective_runtimes_mask();
        let Some(d) = self.docs.get_mut(ix) else {
            return;
        };
        d.runnable_runtime =
            if d.read_only || d.image.is_some() || d.nbt_format.is_some() || d.diff.is_some() {
                None
            } else {
                match crate::panel::check_script_runnable(&d.path, source, root, wsl, mask) {
                    crate::panel::RunVerdict::Runnable(rt) => Some(rt),
                    crate::panel::RunVerdict::NotRunnable(_) => None,
                }
            };
    }

    pub(crate) fn refresh_all_doc_runnability(&mut self, cx: &App) {
        let mask = self.effective_runtimes_mask();
        let wsl = self.wsl.is_some();
        let root = self.root.clone();
        for d in &mut self.docs {
            if d.read_only || d.image.is_some() || d.nbt_format.is_some() || d.diff.is_some() {
                d.runnable_runtime = None;
                continue;
            }
            if d.editor.is_none() && d.flux.is_none() {
                continue;
            }
            let src = d.text(cx);
            d.runnable_runtime = match crate::panel::check_script_runnable(
                &d.path,
                &src,
                root.as_deref(),
                wsl,
                mask,
            ) {
                crate::panel::RunVerdict::Runnable(rt) => Some(rt),
                crate::panel::RunVerdict::NotRunnable(_) => None,
            };
        }
    }

    fn start_copilot(&mut self, cx: &mut Context<Self>) {
        let mut changes = self.copilot.watch();
        cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while changes.next().await.is_some() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        self.kick_copilot(cx);
    }

    pub(crate) fn kick_copilot(&mut self, cx: &mut Context<Self>) {
        if !self.copilot.untried() {
            return;
        }
        let copilot = self.copilot.clone();
        let folder = self.root.clone();
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1500))
                .await;
            if copilot.untried() {
                cx.background_spawn(async move { copilot.start_in(folder) })
                    .await
                    .ok();
            }
        })
        .detach();
    }

    pub(crate) fn open_folder(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        // Before push_folder: the first trust load seeds from Open Recent and must not see this folder.
        crate::workspace::note_roots(
            &std::iter::once(root.clone())
                .chain(self.workspace.extra.iter().cloned())
                .collect::<Vec<_>>(),
        );
        if self.root.as_ref() != Some(&root) {
            self.scm_reset_workspace();
            self.reset_scm_editor_workspace(cx);
        }
        self.menubar.recent.push_folder(root.clone());
        self.root = Some(root.clone());
        let previous = std::mem::replace(&mut self.wsl, crate::remote::WslTarget::from_path(&root));
        if previous.as_ref().map(|t| t.distro.clone())
            != self.wsl.as_ref().map(|t| t.distro.clone())
        {
            crate::remote::drop_client();
        }
        if let Some(t) = &self.wsl {
            crate::remote::warm(&t.distro);
        }
        if !self.terms[self.term_ix]
            .proc
            .is_some_and(|id| self.procs.is_running(id))
        {
            self.terms[self.term_ix].cwd = root.clone();
            if self.terms[self.term_ix].lines.is_empty() && self.terms[self.term_ix].title.is_none()
            {
                let prof = crate::proc::ShellProfile::default_for(self.wsl.is_some());
                self.terms[self.term_ix].profile = prof;
                self.term_default_profile = prof;
            }
        }
        self.tree_nodes.clear();
        self.expanded.clear();
        self.explorer.rows.clear();
        self.explorer.revealed_tab = None;
        *self.explorer.liq.borrow_mut() = crate::ui::liquid::LiquidTrackState::default();
        self.selected = None;
        self.explorer.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.explorer.bump_workspace_anim(Vec::new());
        self.reveal_view(SideView::Explorer, cx);
        self.refresh_tree(cx);
        self.sync_local_server_policy();
        self.save_session(cx);
        self.detect_python(cx);
        self.probe_runtimes(cx);
        self.scm_refresh(cx);
        cx.notify();
    }

    pub(crate) fn detect_python(&mut self, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let wsl = self.wsl.clone();
        cx.spawn(async move |this, cx| {
            let v = cx
                .background_spawn(async move {
                    crate::panel::detect_python(root.as_deref(), wsl.as_ref())
                })
                .await;
            _ = this.update(cx, |this, cx| {
                this.python_version = v.map(Into::into);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn refresh_tree(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let roots = self.roots();
        let multi = roots.len() > 1;
        let wsl = self.wsl.clone();
        self.explorer.invalidate();
        let gen = self.explorer.gen;
        let expanded_snap: std::collections::HashSet<String> = self
            .expanded
            .iter()
            .filter(|e| {
                let p = Path::new(e.as_str());
                roots.iter().any(|r| p.starts_with(r))
            })
            .cloned()
            .collect();
        let (root2, roots2) = (root.clone(), roots.clone());
        cx.spawn(async move |this, cx| {
            let listing = cx
                .background_spawn(async move {
                    let mut nodes = if let Some(t) = &wsl {
                        remote_listing(t, &root2, multi).unwrap_or_else(|| {
                            if multi {
                                files::scan_roots_shallow(&roots2)
                            } else {
                                files::scan_shallow(&root2)
                            }
                        })
                    } else if multi {
                        files::scan_roots_shallow(&roots2)
                    } else {
                        files::scan_shallow(&root2)
                    };
                    files::hydrate_expanded(&mut nodes, &expanded_snap, &|p| {
                        wsl.as_ref()
                            .and_then(|t| remote_dir(t, p))
                            .unwrap_or_else(|| files::scan_dir(p))
                    });
                    nodes
                })
                .await;
            _ = this.update(cx, |this, cx| {
                if this.explorer.gen != gen {
                    return;
                }
                let old = std::mem::take(&mut this.tree_nodes);
                this.tree_nodes = files::merge_nodes(old, listing);
                this.explorer.loading.clear();
                this.start_explorer_watch(cx);
                this.rebuild_explorer_rows(cx);
            });
        })
        .detach();
        let wsl_scan = self.wsl.clone();
        cx.spawn(async move |this, cx| {
            let (all, lower) = cx
                .background_spawn(async move {
                    let mut all = if let Some(paths) = wsl_scan
                        .as_ref()
                        .and_then(|t| remote_scan(t, &root, files::MAX_ENTRIES))
                    {
                        paths
                    } else if multi {
                        let mut paths = Vec::new();
                        for r in &roots {
                            let rem = files::MAX_ENTRIES.saturating_sub(paths.len());
                            if rem == 0 {
                                break;
                            }
                            paths.extend(files::scan_paths(r, rem));
                        }
                        paths
                    } else {
                        files::scan_paths(&root, files::MAX_ENTRIES)
                    };
                    all.shrink_to_fit();
                    let lower = crate::memtrim::FlatStrings::from_iter(all.iter().map(|p| {
                        crate::workspace::rel_display_for(p, &roots, multi).to_lowercase()
                    }));
                    (all, lower)
                })
                .await;
            _ = this.update(cx, |this, cx| {
                if this.explorer.gen != gen {
                    return;
                }
                this.all_lower = Arc::new(lower);
                this.all_files = Arc::new(all);
                this.ext_scan(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if path.is_file() {
            self.menubar.recent.push_file(path.clone());
        }
        if self.open_file_early(path.clone(), window, cx) {
            return;
        }
        if self.wsl.is_some()
            || crate::remote::WslTarget::from_path(&path).is_some()
            || read_off_thread(&path)
        {
            let wsl = self.wsl.clone();
            cx.spawn_in(window, async move |this, cx| {
                let p = path.clone();
                let res = cx
                    .background_spawn(async move { disk::read_prepared(wsl.as_ref(), &p) })
                    .await;
                this.update_in(cx, |this, window, cx| {
                    this.finish_open_prepared(path, res, window, cx)
                })
                .ok()
            })
            .detach();
            return;
        }
        let res = disk::read_prepared(None, &path);
        self.finish_open_prepared(path, res, window, cx);
    }

    pub(crate) fn open_file_now(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.open_file_early(path.clone(), window, cx) {
            return;
        }
        let res = disk::read_prepared(self.wsl.as_ref(), &path);
        self.finish_open_prepared(path, res, window, cx);
    }

    pub(crate) fn close_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = false;
        self.settings_theme_open = false;
        self.settings_icon_open = false;
        self.settings_lang_open = false;
        self.settings_font_open = false;
        self.cancel_theme_preview(window, cx);
        self.wiztree.page = false;
        self.wiztree.settings_open = false;
        self.mcbe.page = false;
        self.ext.page = None;
        self.whats_new = None;
        self.theme_menu = false;
    }

    fn open_file_early(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.wiztree.page && !self.nav_replaying {
            self.push_nav_history(NavTarget::WizTree);
            self.nav_suppress_path = Some(path.clone());
        }
        self.close_pages(window, cx);
        if let Some(ix) = self.docs.iter().position(|d| d.path == path) {
            self.activate(ix, window, cx);
            return true;
        }
        if files::is_image(&path) {
            self.open_image(path, window, cx);
            return true;
        }
        false
    }

    fn build_doc_editor(
        &self,
        path: &PathBuf,
        prep: &mut PreparedFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> BuiltDocEditor {
        let s = &self.settings;
        let too_big_for_wrap = prep.text.len() > MAX_AUTO_WRAP_BYTES;
        let (tab, wrap, dots) = (
            s.tab_size,
            !too_big_for_wrap && (s.word_wrap || prep.long_lines),
            s.show_whitespace,
        );
        let opts = crate::settings::EditorOpts::of(s);
        let lang = prep.lang;
        let read_only = prep.read_only;
        let complex = prep.complex;
        let text = std::mem::take(&mut prep.text);
        let diff = prep
            .is_diff
            .then(|| crate::diff_view::parse_with_state(&text, cx));
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(lang)
                .line_number(opts.line_numbers)
                .indent_guides(!read_only && !complex)
                .show_whitespaces(dots && !read_only)
                .tab_size(TabSize {
                    tab_size: tab,
                    hard_tabs: false,
                })
                .soft_wrap(wrap)
                .default_value(text)
        });
        let (diag_ranges, diag_ruler, scm_gutter) = editor.update(cx, |e, cx| {
            opts.apply(e, window, cx);
            if complex || read_only {
                e.set_folding(false, window, cx);
            }
            (
                e.create_range_decorations_collection(Vec::new(), cx),
                e.create_overview_ruler_decorations_collection(Vec::new(), cx),
                e.create_gutter_decorations_collection(Vec::new(), cx),
            )
        });
        if read_only {
            editor.update(cx, |e, cx| e.set_readonly(true, cx));
        } else {
            crate::complete::attach(&editor, lang, path, tab, self.copilot.clone(), cx);
        }
        let sub = cx.subscribe(&editor, |this, editor, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                let auto = this.settings.auto_save;
                let doc_ix = this
                    .docs
                    .iter()
                    .position(|d| d.editor.as_ref() == Some(&editor) && !d.read_only);
                if let Some(d) = doc_ix.and_then(|ix| this.docs.get_mut(ix)) {
                    d.dirty = true;
                    d.gen += 1;
                    let gen = d.gen;
                    let checked = editor.clone();
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(300))
                            .await;
                        _ =
                            this.update(cx, |this, cx| {
                                if let Some(ix) = this.docs.iter().position(|d| {
                                    d.editor.as_ref() == Some(&checked) && d.gen == gen
                                }) {
                                    this.apply_problems_to(ix, cx);
                                }
                            });
                    })
                    .detach();
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(1000))
                            .await;
                        _ = this.update(cx, |this, cx| {
                            if let Some(ix) = this.docs.iter().position(|d| {
                                d.editor.as_ref() == Some(&editor) && d.gen == gen && d.dirty
                            }) {
                                if auto {
                                    this.save_doc(ix, true, cx);
                                    cx.notify();
                                }
                                this.backup_doc(ix, cx);
                            }
                        });
                    })
                    .detach();
                }
                if let Some(ix) = doc_ix {
                    this.schedule_scm_editor_diff(ix, cx);
                }
                cx.notify();
            }
        });
        let base = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let lang_ui = crate::fluxdoc::view::ui_lang();
        let mut rest: Option<String> = None;
        let flux = prep.drawable.is_some().then(|| {
            if prep.file_text_for_flux.len() >= crate::fluxdoc::view::PROGRESSIVE_FROM {
                let v = crate::fluxdoc::view::FluxView::first_part(
                    &prep.file_text_for_flux,
                    base.clone(),
                    lang_ui,
                );
                rest = Some(std::mem::take(&mut prep.file_text_for_flux));
                v
            } else {
                crate::fluxdoc::view::FluxView::new(
                    std::mem::take(&mut prep.file_text_for_flux),
                    base.clone(),
                    lang_ui,
                )
            }
        });
        if let Some(full) = rest {
            let editor_id = editor.entity_id();
            let task = cx.background_spawn(async move { crate::fluxdoc::view::prepare(full) });
            cx.spawn(async move |this, cx| {
                let p = task.await;
                _ = this.update(cx, |this, cx| {
                    if let Some(v) = this
                        .docs
                        .iter_mut()
                        .find(|d| {
                            d.editor
                                .as_ref()
                                .is_some_and(|ed| ed.entity_id() == editor_id)
                        })
                        .and_then(|d| d.flux.as_mut())
                        .filter(|v| v.pending)
                    {
                        v.install(p, crate::fluxdoc::view::ui_lang());
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        BuiltDocEditor {
            editor,
            sub,
            diff,
            flux,
            diag_ranges,
            diag_ruler,
            scm_gutter,
        }
    }

    fn report_open_error(&mut self, path: &Path, e: String, cx: &mut Context<Self>) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.status = if e.contains("os error 32") || e.contains("os error 33") {
            crate::trf!("{name} is in use by another program (a running server, for example), so it can't be opened now"; name => name)
        } else {
            crate::trf!("Couldn't open {name}: {e}"; name => name, e => e)
        }
        .into();
        cx.notify();
    }

    fn finish_open_prepared(
        &mut self,
        path: PathBuf,
        prep: Result<PreparedFile, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ix) = self.docs.iter().position(|d| d.path == path) {
            self.activate(ix, window, cx);
            return;
        }
        let mut prep = match prep {
            Ok(p) => p,
            Err(e) => return self.report_open_error(&path, e, cx),
        };
        if prep.large && !prep.read_only {
            self.status = crate::i18n::tr("Large file: syntax colors are off").into();
        } else if prep.complex && !prep.read_only {
            self.status =
                crate::i18n::tr("Long lines detected: syntax colors and folding are off").into();
        }
        let is_markdown = prep.drawable == Some(true);
        let built = self.build_doc_editor(&path, &mut prep, window, cx);
        let name: SharedString = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
            .into();
        let banner = prep.banner.map(SharedString::from);
        self.anim_seq = self.anim_seq.wrapping_add(1);
        self.opened_tab = Some((path.clone(), self.anim_seq));
        self.docs.push(Doc {
            path,
            name,
            lang: prep.lang,
            label: prep.label,
            read_only: prep.read_only,
            nbt_format: prep.nbt_format,
            banner,
            crlf: prep.crlf,
            editor: Some(built.editor),
            dirty: false,
            gen: 0,
            _sub: Some(built.sub),
            image: None,
            flux: built.flux,
            flux_source: is_markdown,
            flux_lazy: prep.flux_lazy,
            diff: built.diff,
            long_lines: prep.long_lines,
            complex: prep.complex,
            wrap_override: None,
            saved_cursor: Position::default(),
            saved_scroll: Point::default(),
            last_used: 0,
            loading: false,
            diagnostics: Vec::new(),
            error_count: 0,
            warn_count: 0,
            diag_ranges: Some(built.diag_ranges),
            diag_ruler: Some(built.diag_ruler),
            scm_gutter: Some(built.scm_gutter),
            scm_diff: None,
            scm_preview: None,
            scm_error: None,
            runnable_runtime: None,
            disk: Some(DiskFile::new(prep.version)),
        });
        let ix = self.docs.len() - 1;
        let doc_text = self.docs[ix].text(cx);
        self.refresh_doc_runnability_with(ix, &doc_text);
        self.apply_problems_to(ix, cx);
        self.activate(ix, window, cx);
        self.save_session(cx);
    }

    fn hydrate_doc(&mut self, ix: usize, sync: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.docs.get(ix) else { return };
        if doc.editor.is_some() || doc.image.is_some() || doc.diff.is_some() {
            return;
        }
        let path = doc.path.clone();
        if files::is_image(&path) {
            let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let size = image::image_dimensions(&path).ok();
            let d = &mut self.docs[ix];
            d.image = Some(ImageDoc {
                size,
                bytes,
                zoom: None,
            });
            d.read_only = true;
            d.loading = false;
            cx.notify();
            return;
        }
        if doc.loading && !sync {
            return;
        }
        if !sync {
            self.docs[ix].loading = true;
            cx.notify();
            let wsl = self.wsl.clone();
            cx.spawn_in(window, async move |this, cx| {
                let p = path.clone();
                let res = cx
                    .background_spawn(async move { disk::read_prepared(wsl.as_ref(), &p) })
                    .await;
                this.update_in(cx, |this, window, cx| {
                    this.install_hydrated(path, res, window, cx)
                })
                .ok()
            })
            .detach();
            return;
        }
        let res = disk::read_prepared(self.wsl.as_ref(), &path);
        self.install_hydrated(path, res, window, cx);
    }

    fn install_hydrated(
        &mut self,
        path: PathBuf,
        prep: Result<PreparedFile, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ix) = self.docs.iter().position(|d| d.path == path) else {
            return;
        };
        self.docs[ix].loading = false;
        let prep = match prep {
            Ok(p) => p,
            Err(e) => return self.report_open_error(&path, e, cx),
        };
        if self.docs[ix].editor.is_some() || (self.switch_fast && self.active != Some(ix)) {
            return;
        }
        self.install_doc_editor(ix, prep, window, cx);
    }

    fn install_doc_editor(
        &mut self,
        ix: usize,
        mut prep: PreparedFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let doc = &self.docs[ix];
        let focus_editor = self.active == Some(ix)
            && doc.editor.as_ref().is_none_or(|ed| {
                ed.focus_handle(cx).is_focused(window)
                    || doc
                        .diff
                        .as_ref()
                        .and_then(|d| d.state.as_ref())
                        .is_some_and(|state| state.focus_handle(cx).is_focused(window))
            });
        let (start, end, reversed, scroll) = if let Some(ed) = &doc.editor {
            let state = ed.read(cx);
            let range = state.selected_range();
            (
                state.text().offset_to_position(range.start),
                state.text().offset_to_position(range.end),
                state.is_selection_reversed(),
                state.scroll_offset(),
            )
        } else {
            (doc.saved_cursor, doc.saved_cursor, false, doc.saved_scroll)
        };
        let flux_source = if doc.flux.is_some() {
            doc.flux_source
        } else {
            prep.drawable == Some(true)
        };
        let mut built = self.build_doc_editor(&doc.path, &mut prep, window, cx);
        if let (Some(old), Some(new)) = (&doc.diff, &mut built.diff) {
            new.source = old.source;
        }
        built.editor.update(cx, |ed, cx| {
            let range = ed.text().position_to_offset(&start)..ed.text().position_to_offset(&end);
            ed.set_selected_range_with_direction(range, reversed, cx);
            ed.set_scroll_offset(scroll, cx);
            if let Some(wrap) = doc.wrap_override {
                ed.set_soft_wrap(wrap, window, cx);
            }
        });
        let editor = built.editor.clone();
        let d = &mut self.docs[ix];
        d.lang = prep.lang;
        d.disk = Some(DiskFile::new(prep.version));
        d.label = prep.label;
        d.read_only = prep.read_only;
        d.nbt_format = prep.nbt_format;
        d.banner = prep.banner.map(SharedString::from);
        d.crlf = prep.crlf;
        d.editor = Some(built.editor);
        d._sub = Some(built.sub);
        d.flux = built.flux;
        d.flux_source = flux_source;
        d.flux_lazy = prep.flux_lazy;
        d.diff = built.diff;
        d.long_lines = prep.long_lines;
        d.complex = prep.complex;
        d.diag_ranges = Some(built.diag_ranges);
        d.diag_ruler = Some(built.diag_ruler);
        d.scm_gutter = Some(built.scm_gutter);
        let doc_text = d.text(cx);
        self.refresh_doc_runnability_with(ix, &doc_text);
        self.apply_problems_to(ix, cx);
        if self.active == Some(ix) {
            self.schedule_scm_editor_diff(ix, cx);
        }
        if focus_editor {
            let d = &self.docs[ix];
            let handle = if let Some(st) = d
                .diff
                .as_ref()
                .filter(|x| !x.source)
                .and_then(|x| x.state.as_ref())
            {
                st.focus_handle(cx)
            } else if d.image.is_some()
                || d.diff.as_ref().is_some_and(|x| !x.source)
                || (d.flux.is_some() && !d.flux_source)
            {
                self.focus.clone()
            } else {
                editor.focus_handle(cx)
            };
            handle.focus(window, cx);
        }
        self.evict_cold_tabs(cx);
        cx.notify();
    }

    pub(crate) fn ensure_doc_editor(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<EditorState>> {
        if ix >= self.docs.len()
            || self.docs[ix].image.is_some()
            || (self.docs[ix].diff.is_some() && self.docs[ix].editor.is_none())
        {
            return None;
        }
        if self.docs[ix].editor.is_none() {
            self.hydrate_doc(ix, true, window, cx);
        }
        self.docs.get(ix).and_then(|d| d.editor.clone())
    }

    fn evict_cold_tabs(&mut self, cx: &App) {
        let entries: Vec<(usize, bool, u64)> = self
            .docs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.editor.is_some())
            .map(|(i, d)| {
                let pinned = Some(i) == self.active
                    || d.dirty
                    || d.image.is_some()
                    || d.loading
                    || d.flux.as_ref().is_some_and(|f| f.pending);
                (i, pinned, d.last_used)
            })
            .collect();
        let evicted = select_eviction_indices(&entries, MAX_WARM_EDITORS);
        let any_evicted = !evicted.is_empty();
        for ix in evicted {
            if let Some(ed) = self.docs[ix].editor.take() {
                let state = ed.read(cx);
                self.docs[ix].saved_cursor = state.cursor_position();
                self.docs[ix].saved_scroll = state.scroll_offset();
            }
            self.docs[ix]._sub = None;
            self.docs[ix].diff = None;
            self.docs[ix].flux = None;
            self.docs[ix].diag_ranges = None;
            self.docs[ix].diag_ruler = None;
            self.docs[ix].scm_gutter = None;
            self.docs[ix].scm_diff = None;
            self.docs[ix].scm_preview = None;
            self.docs[ix].scm_error = None;
        }
        if any_evicted {
            crate::memtrim::trim_if_needed(false, false);
        }
    }

    fn open_image(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let size = image::image_dimensions(&path).ok();
        let name: SharedString = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
            .into();
        self.anim_seq = self.anim_seq.wrapping_add(1);
        self.opened_tab = Some((path.clone(), self.anim_seq));
        self.docs.push(Doc {
            path,
            name,
            lang: "image",
            label: "Image",
            read_only: true,
            nbt_format: None,
            banner: None,
            crlf: false,
            editor: None,
            dirty: false,
            gen: 0,
            _sub: None,
            image: Some(ImageDoc {
                size,
                bytes,
                zoom: None,
            }),
            flux: None,
            flux_source: false,
            flux_lazy: false,
            diff: None,
            long_lines: false,
            complex: false,
            wrap_override: None,
            saved_cursor: Position::default(),
            saved_scroll: Point::default(),
            last_used: 0,
            loading: false,
            diagnostics: Vec::new(),
            error_count: 0,
            warn_count: 0,
            diag_ranges: None,
            diag_ruler: None,
            scm_gutter: None,
            scm_diff: None,
            scm_preview: None,
            scm_error: None,
            runnable_runtime: None,
            disk: None,
        });
        self.activate(self.docs.len() - 1, window, cx);
        self.save_session(cx);
    }

    fn image_fit_scale(&self, im: &ImageDoc, scale: f32) -> Option<f32> {
        let (w, h) = im.size?;
        let (bw, bh) = self.image_box.get();
        let (aw, ah) = ((bw - 48.).max(16.), (bh - 48.).max(16.));
        let (lw, lh) = (w.max(1) as f32 / scale, h.max(1) as f32 / scale);
        Some((aw / lw).min(ah / lh))
    }

    pub(crate) fn image_zoom_step(
        &mut self,
        ix: usize,
        dir: i32,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let scale = window.scale_factor().max(0.5);
        let Some(im) = self.docs.get(ix).and_then(|d| d.image.as_ref()) else {
            return;
        };
        let Some(now) = im.zoom.or_else(|| self.image_fit_scale(im, scale)) else {
            return;
        };
        let next = if dir > 0 {
            ZOOM_STEPS
                .iter()
                .copied()
                .find(|z| *z > now * 1.001)
                .unwrap_or(ZOOM_MAX)
        } else {
            ZOOM_STEPS
                .iter()
                .rev()
                .copied()
                .find(|z| *z < now * 0.999)
                .unwrap_or(ZOOM_MIN)
        };
        if let Some(im) = self.docs.get_mut(ix).and_then(|d| d.image.as_mut()) {
            im.zoom = Some(next);
        }
        cx.notify();
    }

    pub(crate) fn image_set_zoom(&mut self, ix: usize, zoom: Option<f32>, cx: &mut Context<Self>) {
        if let Some(im) = self.docs.get_mut(ix).and_then(|d| d.image.as_mut()) {
            im.zoom = zoom.map(|z| z.clamp(ZOOM_MIN, ZOOM_MAX));
        }
        cx.notify();
    }

    fn render_image_tools(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(im) = self.docs[ix].image.as_ref() else {
            return div().into_any_element();
        };
        let info = match im.size {
            Some((w, h)) => format!("{w} × {h} · {}", human_size(im.bytes)),
            None => human_size(im.bytes),
        };
        let can_zoom = im.size.is_some();
        let label: SharedString = match im.zoom {
            None => tr("Fit").into(),
            Some(z) => format!("{}%", (z * 100.).round()).into(),
        };
        let fitted = im.zoom.is_none();
        h_flex()
            .flex_none()
            .gap_0p5()
            .child(
                div()
                    .pr_2()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(info),
            )
            .when(can_zoom, |h| {
                h.child(
                    ui::tool_button("img-zoom-out", gpui_kit::assets::IconName::ZoomOut, false)
                        .tooltip(|w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tr(
                                "Zoom out (Ctrl+click, Ctrl+scroll)",
                            ))
                            .build(w, cx)
                        })
                        .on_click(
                            cx.listener(move |this, _, w, cx| this.image_zoom_step(ix, -1, w, cx)),
                        ),
                )
                .child(
                    div()
                        .id("img-zoom-label")
                        .h(theme::u(22.))
                        .min_w(theme::u(46.))
                        .px_1p5()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .cursor_pointer()
                        .text_xs()
                        .text_color(c(theme::FG))
                        .hover(|s| s.bg(c(theme::BG_HOVER)))
                        .tooltip(move |w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(if fitted {
                                tr("Fitted to the editor. Click for 100%")
                            } else {
                                tr("Click to fit the image to the editor")
                            })
                            .build(w, cx)
                        })
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.image_set_zoom(ix, if fitted { Some(1.) } else { None }, cx)
                        })),
                )
                .child(
                    ui::tool_button("img-zoom-in", gpui_kit::assets::IconName::ZoomIn, false)
                        .tooltip(|w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tr(
                                "Zoom in (click the image, Ctrl+scroll)",
                            ))
                            .build(w, cx)
                        })
                        .on_click(
                            cx.listener(move |this, _, w, cx| this.image_zoom_step(ix, 1, w, cx)),
                        ),
                )
            })
            .into_any_element()
    }

    fn render_image(&self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let d = &self.docs[ix];
        let Some(im) = &d.image else {
            return div().into_any_element();
        };
        let path = d.path.clone();
        let scale = window.scale_factor().max(0.5);
        let picture = img(path).id(("image", ix)).object_fit(ObjectFit::Contain);
        let (bw, bh) = self.image_box.get();
        let view: AnyElement = match (im.size, im.zoom.or_else(|| self.image_fit_scale(im, scale)))
        {
            (Some((w, h)), Some(k)) => {
                let (pw, ph) = (
                    (w as f32 / scale * k).round().max(1.),
                    (h as f32 / scale * k).round().max(1.),
                );
                div()
                    .id(("image-scroll", ix))
                    .size_full()
                    .overflow_scroll()
                    .child(
                        div()
                            .min_w(px(bw))
                            .min_h(px(bh))
                            .w(px(pw + 48.))
                            .h(px(ph + 48.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(picture.w(px(pw)).h(px(ph))),
                    )
                    .into_any_element()
            }
            _ => {
                let (aw, ah) = ((bw - 48.).max(16.), (bh - 48.).max(16.));
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(picture.w(px(aw)).h(px(ah)))
                    .into_any_element()
            }
        };
        let probe = {
            let cell = self.image_box.clone();
            let id = cx.entity_id();
            canvas(
                move |b, _, cx| {
                    let s = (f32::from(b.size.width), f32::from(b.size.height));
                    let old = cell.get();
                    if (old.0 - s.0).abs() > 0.5 || (old.1 - s.1).abs() > 0.5 {
                        cell.set(s);
                        cx.defer(move |cx| cx.notify(id));
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        };
        let can_zoom = im.size.is_some();
        div()
            .id(("image-view", ix))
            .size_full()
            .relative()
            .overflow_hidden()
            .child(probe)
            .when(can_zoom, |d| d.cursor(CursorStyle::PointingHand))
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                let m = e.modifiers();
                this.image_zoom_step(ix, if m.control || m.alt { -1 } else { 1 }, w, cx);
            }))
            .on_scroll(cx.listener(move |this, e: &ScrollEvent, w, cx| {
                if !e.modifiers.control {
                    return;
                }
                cx.stop_propagation();
                let dy = f32::from(e.delta.pixel_delta(px(20.)).y);
                if dy.abs() < 0.5 {
                    return;
                }
                let scale = w.scale_factor().max(0.5);
                let Some(now) = this
                    .docs
                    .get(ix)
                    .and_then(|d| d.image.as_ref())
                    .and_then(|im| im.zoom.or_else(|| this.image_fit_scale(im, scale)))
                else {
                    return;
                };
                let k = if dy > 0. { 1.08 } else { 1. / 1.08 };
                this.image_set_zoom(ix, Some(now * k), cx);
            }))
            .child(view)
            .into_any_element()
    }

    fn tab_scroll_target_for(&self, ix: usize, cur: f32) -> Option<f32> {
        if ix >= self.docs.len() {
            return None;
        }
        let scale = f32::from(theme::u(1.));
        let widths: Vec<f32> = self
            .docs
            .iter()
            .map(|d| tab_width(&d.name, d.error_count > 0 || d.warn_count > 0, scale))
            .collect();
        let vw = self.tabs_width.get().max(120.);
        Some(tab_scroll_target(&widths, ix, cur, vw, scale))
    }

    fn scroll_tab_into_view(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.docs.len() {
            return;
        }
        let gen = TAB_SCROLL_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let weak = cx.entity().downgrade();
        // Wait one frame so newly opened tabs lay out and update ScrollHandle's max_offset first.
        window.on_next_frame(move |window, cx| {
            if TAB_SCROLL_GEN.load(std::sync::atomic::Ordering::Relaxed) != gen {
                return;
            }
            let reduce = cx.reduce_motion();
            let mut next_step: Option<(f32, std::time::Instant)> = None;
            _ = weak.update(cx, |this, cx| {
                let instant = reduce || this.switch_fast;
                let cur = (-f32::from(this.tabs_scroll.offset().x)).max(0.);
                let Some(target) = this.tab_scroll_target_for(ix, cur) else {
                    return;
                };
                if (target - cur).abs() < 0.75 {
                    return;
                }
                {
                    let mut liq = this.tab_liq.borrow_mut();
                    liq.hover_ix = None;
                    liq.leave = None;
                }
                if instant {
                    this.tabs_scroll.set_offset(point(px(-target), px(0.)));
                    this.tabs_scroll_x.set(target);
                    cx.notify();
                } else {
                    next_step = Some((cur, std::time::Instant::now()));
                }
            });
            if let Some((start, started)) = next_step {
                step_tab_scroll(gen, weak, ix, start, started, window, cx);
            }
        });
    }

    pub(crate) fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.docs.len() {
            return;
        }
        let suppressed = self
            .nav_suppress_path
            .as_ref()
            .is_some_and(|p| *p == self.docs[ix].path);
        if suppressed {
            self.nav_suppress_path = None;
        }
        if let Some(prev) = self.active.filter(|&p| p < self.docs.len() && p != ix) {
            if !self.nav_replaying && !suppressed {
                let prev_path = self.docs[prev].path.clone();
                self.push_nav_history(NavTarget::File(prev_path));
            }
            if let Some(ed) = &self.docs[prev].editor {
                let state = ed.read(cx);
                self.docs[prev].saved_cursor = state.cursor_position();
                self.docs[prev].saved_scroll = state.scroll_offset();
            }
        }
        self.doc_use_clock = self.doc_use_clock.wrapping_add(1);
        self.docs[ix].last_used = self.doc_use_clock;
        let now = std::time::Instant::now();
        self.switch_fast = is_fast_switch(self.last_switch, now);
        self.last_switch = Some(now);
        if self.active != Some(ix) {
            self.tab_switch_seq = self.tab_switch_seq.wrapping_add(1);
        }
        self.active = Some(ix);
        self.scroll_tab_into_view(ix, window, cx);
        let d = &self.docs[ix];
        let handle = if let Some(st) = d
            .diff
            .as_ref()
            .filter(|x| !x.source)
            .and_then(|x| x.state.as_ref())
        {
            st.focus_handle(cx)
        } else if d.image.is_some()
            || d.diff.as_ref().is_some_and(|x| !x.source)
            || (d.flux.is_some() && !d.flux_source)
        {
            self.focus.clone()
        } else {
            d.editor
                .as_ref()
                .map(|e| e.focus_handle(cx))
                .unwrap_or_else(|| self.focus.clone())
        };
        handle.focus(window, cx);
        let path = self.docs[ix].path.clone();
        self.schedule_tab_settle(ix, path, window, cx);
        cx.notify();
    }

    /// Defers non-essential post-switch work so rapid Ctrl+W / tab bursts stay at 60+ fps.
    fn schedule_tab_settle(
        &mut self,
        ix: usize,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.switch_fast && self.docs[ix].editor.is_none() && self.docs[ix].image.is_none() {
            self.hydrate_doc(ix, false, window, cx);
        }
        self.tab_settle_seq = self.tab_settle_seq.wrapping_add(1);
        let seq = self.tab_settle_seq;
        let delay = if self.switch_fast {
            FAST_SETTLE_DELAY_MS
        } else {
            35
        };
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(delay))
                .await;
            _ = this.update_in(cx, |this, window, cx| {
                if this.tab_settle_seq != seq || this.active != Some(ix) {
                    return;
                }
                if this.docs.get(ix).is_none_or(|d| d.path != path) {
                    return;
                }
                this.switch_fast = false;
                this.check_external_file(ix, false, window, cx);
                if this.docs[ix].editor.is_none() && this.docs[ix].image.is_none() {
                    this.hydrate_doc(ix, false, window, cx);
                }
                this.schedule_scm_editor_diff(ix, cx);
                this.reveal_active_in_explorer(cx);
                this.evict_cold_tabs(cx);
            });
        })
        .detach();
    }

    /// Jumps from an agent chip or reference to a file with a brief arrival highlight.
    pub(crate) fn jump_to_file_smooth(
        &mut self,
        path: PathBuf,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.agent.user_nav = Some(std::time::Instant::now());
        self.agent_full = false;
        self.close_pages(window, cx);
        if let Some(ln) = line {
            self.open_location(path.clone(), ln, 0, window, cx);
        } else if let Some(ix) = self.docs.iter().position(|d| d.path == path) {
            self.activate(ix, window, cx);
        } else if path.is_file() {
            self.open_file(path.clone(), window, cx);
        }
        self.selected = Some(path.clone());
        self.explorer.revealed_tab = None;
        self.reveal_active_in_explorer(cx);
        self.switch_fast = false;
        self.tab_switch_seq = self.tab_switch_seq.wrapping_add(1);
        let seq = self.tab_switch_seq;
        if !cx.reduce_motion() {
            self.file_jump_anim = Some((path, seq));
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(460))
                    .await;
                _ = this.update(cx, |this, cx| {
                    if this.file_jump_anim.as_ref().is_some_and(|(_, s)| *s == seq) {
                        this.file_jump_anim = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    pub(crate) fn active_doc_path(&self) -> Option<PathBuf> {
        self.active
            .and_then(|ix| self.docs.get(ix))
            .map(|d| d.path.clone())
    }

    pub(crate) fn push_nav_history(&mut self, target: NavTarget) {
        if self.nav_replaying {
            return;
        }
        push_nav_stack(&mut self.nav_back, target);
        self.nav_forward.clear();
    }

    fn nav_target_valid(&self, target: &NavTarget) -> bool {
        match target {
            NavTarget::WizTree => true,
            NavTarget::File(p) => self.docs.iter().any(|d| d.path == *p) || p.is_file(),
        }
    }

    fn nav_current_target(&self) -> Option<NavTarget> {
        if self.wiztree.page && !self.settings_open {
            Some(NavTarget::WizTree)
        } else {
            self.active_doc_path().map(NavTarget::File)
        }
    }

    fn nav_apply_target(&mut self, target: NavTarget, window: &mut Window, cx: &mut Context<Self>) {
        self.nav_replaying = true;
        match target {
            NavTarget::WizTree => {
                self.close_pages(window, cx);
                self.agent_full = false;
                self.wiztree.page = true;
                self.wiztree.open_seq = self.wiztree.open_seq.wrapping_add(1);
                if self.wiztree.tree.is_none() && self.wiztree.scanning.is_none() {
                    if let Some(dir) = self.wiztree.target.clone().or_else(|| self.root.clone()) {
                        self.wiztree_scan(dir, window, cx);
                    }
                }
                cx.notify();
            }
            NavTarget::File(path) => {
                self.nav_suppress_path = Some(path.clone());
                self.jump_to_file_smooth(path, None, window, cx);
            }
        }
        self.nav_replaying = false;
    }

    pub(crate) fn workbench_nav_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.wiztree.page && !self.settings_open && self.wiztree_back(cx) {
            return;
        }
        let current = self.nav_current_target();
        let mut next = None;
        while let Some(cand) = self.nav_back.pop() {
            if current.as_ref() != Some(&cand) && self.nav_target_valid(&cand) {
                next = Some(cand);
                break;
            }
        }
        let Some(target) = next else { return };
        if let Some(cur) = current {
            push_nav_stack(&mut self.nav_forward, cur);
        }
        self.nav_apply_target(target, window, cx);
    }

    pub(crate) fn workbench_nav_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.wiztree.page && !self.settings_open && self.wiztree_forward(cx) {
            return;
        }
        let current = self.nav_current_target();
        let mut next = None;
        while let Some(cand) = self.nav_forward.pop() {
            if current.as_ref() != Some(&cand) && self.nav_target_valid(&cand) {
                next = Some(cand);
                break;
            }
        }
        let Some(target) = next else { return };
        if let Some(cur) = current {
            push_nav_stack(&mut self.nav_back, cur);
        }
        self.nav_apply_target(target, window, cx);
    }

    pub(crate) fn close(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.docs.len() {
            return;
        }
        let prev_active = self.active;
        let closed = self.docs.remove(ix);
        self.scm.diff_requests.remove(&closed.path);
        backup::remove(&closed.path);
        if !closed.read_only {
            self.scm_editor.remove_disk_stamp(&closed.path);
            self.copilot.did_close(&closed.path);
            self.closed_tabs.retain(|p| *p != closed.path);
            self.closed_tabs.push(closed.path);
            if self.closed_tabs.len() > 24 {
                self.closed_tabs.remove(0);
            }
        }
        let (next_active, active_changed) =
            next_active_after_close(prev_active, ix, self.docs.len());
        if active_changed {
            // Clear before activate() so closed tab is not pushed into nav_history
            // and tab_switch_seq advances even when indices shifted onto ix.
            self.active = None;
            match next_active {
                Some(a) => self.activate(a, window, cx),
                None => {
                    self.tab_settle_seq = self.tab_settle_seq.wrapping_add(1);
                    self.switch_fast = false;
                    self.cancel_scm_editor_diff();
                    self.sync_scm_editor_watches(cx);
                    self.focus.focus(window, cx);
                    cx.notify();
                }
            }
        } else {
            self.active = next_active;
            TAB_SCROLL_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.tab_liq.borrow_mut().hover_ix = None;
            cx.notify();
        }
        self.save_session(cx);
    }

    fn save_doc(&mut self, ix: usize, auto: bool, cx: &mut Context<Self>) -> bool {
        if self.docs[ix].image.is_some() || self.docs[ix].read_only || self.docs[ix].flux_lazy {
            return true;
        }
        let Some(ed) = self.docs[ix].editor.as_ref() else {
            return true;
        };
        let (text, path, crlf, gen, name, nbt_format) = {
            let doc = &self.docs[ix];
            (
                ed.read(cx).value(),
                doc.path.clone(),
                doc.crlf,
                doc.gen,
                doc.name.clone(),
                doc.nbt_format,
            )
        };
        let expected = self.docs[ix]
            .disk
            .as_ref()
            .filter(|_| auto)
            .map(DiskFile::version);
        let editor_id = ed.entity_id();
        let off_thread = self.wsl.is_some()
            || crate::remote::WslTarget::from_path(&path).is_some()
            || text.len() as u64 > SAVE_OFF_THREAD_BYTES;
        if off_thread {
            let wsl = self
                .wsl
                .clone()
                .or_else(|| crate::remote::WslTarget::from_path(&path));
            cx.spawn(async move |this, cx| {
                let p = path.clone();
                let r = cx
                    .background_spawn(async move {
                        disk::write_doc(wsl.as_ref(), &p, &text, crlf, nbt_format, expected)
                    })
                    .await;
                _ = this.update(cx, |this, cx| {
                    this.finish_save(&path, editor_id, gen, name, r, cx);
                });
            })
            .detach();
            return true;
        }
        let r = disk::write_doc(None, &path, &text, crlf, nbt_format, expected);
        self.finish_save(&path, editor_id, gen, name, r, cx)
    }

    fn finish_save(
        &mut self,
        path: &Path,
        editor_id: EntityId,
        gen: u64,
        name: SharedString,
        r: Result<DiskVersion, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        match r {
            Ok(version) => {
                if let Some(d) = self.docs.iter_mut().find(|d| {
                    d.path.as_path() == path
                        && d.editor
                            .as_ref()
                            .is_some_and(|ed| ed.entity_id() == editor_id)
                }) {
                    if d.gen == gen {
                        d.dirty = false;
                        backup::remove(path);
                    }
                    d.disk = Some(DiskFile::new(version));
                }
                self.scm_editor.record_disk_stamp(path);
                self.status = crate::trf!("Saved {0}"; 0 => name).into();
                if let Some(s) = &self.preview_server {
                    s.reload();
                }
                self.scm_refresh(cx);
                true
            }
            Err(e) => {
                self.status = crate::trf!("Save failed: {e}"; e => e).into();
                false
            }
        }
    }

    pub(crate) fn save_session(&mut self, cx: &mut Context<Self>) {
        if self.session_save_pending {
            return;
        }
        self.session_save_pending = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(500))
                .await;
            _ = this.update(cx, |this, _cx| {
                this.session_save_pending = false;
                this.save_session_now();
            });
        })
        .detach();
    }

    pub(crate) fn save_session_now(&self) {
        crate::settings::Session {
            root: self.root.clone(),
            extra: self.workspace.extra.clone(),
            files: self.docs.iter().map(|d| d.path.clone()).collect(),
            active: self.active,
            agent_open: self.agent_open,
            agent_full: self.agent_full,
            active_chat_id: self.agent.chat_id,
            agent_draft: self.agent.draft_text.clone(),
        }
        .save();
    }

    pub(crate) fn prepare_update_restart(&mut self, cx: &mut Context<Self>) {
        self.agent.draft_text = self.agent.input.read(cx).value().to_string();
        self.agent_save_all_runs();
        self.save_session_now();

        let mut dirty_docs = Vec::new();
        for d in &self.docs {
            if !d.dirty || d.editor.is_none() || d.read_only {
                continue;
            }
            let text = d.text(cx);
            if text.len() > 4 * 1024 * 1024 {
                continue;
            }
            let pos = d.cursor_position(cx);
            dirty_docs.push(crate::settings::DirtyDocDraft {
                path: d.path.clone(),
                text,
                line: pos.line,
                col: pos.character,
            });
        }

        let resume_prompt = if self.agent.working()
            || (self.agent.active_user_prompt.is_some()
                && self.agent.status == crate::agent::Status::Busy)
        {
            Some(match &self.agent.active_user_prompt {
                Some(p) if !p.trim().is_empty() => format!(
                    "Tavryne Code just restarted after an update while working on this task. Continue seamlessly from where you left off without repeating completed work:\n\n{p}"
                ),
                _ => "Tavryne Code just restarted after an update while working. Continue seamlessly from where you left off.".into(),
            })
        } else {
            None
        };

        let created_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let resume = crate::settings::UpdateResume {
            created_ms,
            agent_open: self.agent_open,
            agent_full: self.agent_full,
            sidebar_open: self.sidebar_open,
            panel_open: self.panel_open,
            active_chat_id: self.agent.chat_id,
            agent_draft: self.agent.draft_text.clone(),
            agent_attachments: self.agent.attachments.clone(),
            agent_queue: self
                .agent
                .queue
                .iter()
                .map(|q| (q.text.clone(), q.files.clone()))
                .collect(),
            resume_prompt,
            dirty_docs,
            local_servers: self.local_servers.snapshot_for_restart(),
        };
        resume.save();
        self.restarting_for_update = true;
        self.force_quit = true;
    }

    fn apply_pending_dirty_docs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let drafts = std::mem::take(&mut self.pending_dirty_docs);
        let mut restored = 0;
        for draft in drafts {
            let ix = self
                .docs
                .iter()
                .position(|d| d.path == draft.path)
                .unwrap_or_else(|| {
                    self.docs.push(Doc::dormant(draft.path.clone()));
                    self.docs.len() - 1
                });
            let ed = if draft.path.is_file() {
                self.ensure_doc_editor(ix, window, cx)
            } else {
                let prep = disk::prepare_unsaved(&draft.path, &draft.text);
                // Dirty first so install's cold-tab eviction can't drop an editor that has no file behind it.
                self.docs[ix].dirty = true;
                self.install_doc_editor(ix, prep, window, cx);
                self.docs[ix].disk = None;
                self.docs[ix].editor.clone()
            };
            let Some(ed) = ed else {
                continue;
            };
            let disk_text = self.docs[ix].disk.is_some().then(|| ed.read(cx).value());
            if backup::restore_kind(disk_text.as_deref(), &draft.text) == backup::Restore::Saved {
                backup::remove(&draft.path);
                continue;
            }
            restored += 1;
            let pos = Position::new(draft.line, draft.col);
            ed.update(cx, |e, cx| {
                e.set_value(draft.text.clone(), window, cx);
                let off = e.text().position_to_offset(&pos);
                e.set_selected_range_with_direction(off..off, false, cx);
            });
            self.docs[ix].dirty = true;
            self.docs[ix].saved_cursor = pos;
        }
        if restored > 0 {
            self.status = tr("Restored unsaved edits from your last session").into();
        }
    }

    fn apply_update_resume(
        &mut self,
        resume: crate::settings::UpdateResume,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.local_servers.reattach(resume.local_servers);
        self.sidebar_open = resume.sidebar_open;
        self.panel_open = resume.panel_open;
        self.agent_open = resume.agent_open;
        self.agent_full = resume.agent_full;
        self.pending_dirty_docs = resume.dirty_docs;
        if let Some(cid) = resume.active_chat_id {
            self.agent_open_chat(cid, cx);
        }
        if !resume.agent_draft.is_empty() {
            self.agent.draft_text = resume.agent_draft.clone();
            self.agent
                .input
                .update(cx, |s, cx| s.set_value(resume.agent_draft, window, cx));
        }
        self.agent.attachments = resume
            .agent_attachments
            .into_iter()
            .filter(|p| p.exists())
            .collect();
        for (text, files) in resume.agent_queue {
            self.agent.queue.push(crate::agent::Queued { text, files });
        }
        if let Some(prompt) = resume.resume_prompt {
            self.agent.queue.insert(
                0,
                crate::agent::Queued {
                    text: prompt,
                    files: Vec::new(),
                },
            );
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                _ = this.update(cx, |this, cx| this.agent_start(cx));
            })
            .detach();
        }
        self.status = tr("Updated and resumed your session").into();
        cx.notify();
    }

    fn restore_agent_session_state(
        &mut self,
        s: &crate::settings::Session,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.agent.chat_id.is_some()
            || !self.agent.draft_text.is_empty()
            || self.agent_open
            || self.agent_full
        {
            return;
        }
        self.agent_open = s.agent_open;
        self.agent_full = s.agent_full;
        if let Some(cid) = s.active_chat_id {
            if self.agent.history.iter().any(|c| c.id == cid) {
                self.agent_open_chat(cid, cx);
            }
        }
        if !s.agent_draft.is_empty() {
            self.agent.draft_text = s.agent_draft.clone();
            self.agent
                .input
                .update(cx, |ed, cx| ed.set_value(s.agent_draft.clone(), window, cx));
        }
    }

    fn take_forwarded_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use futures::StreamExt;
        let Some(mut rx) = crate::instance::listen() else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            while let Some(paths) = rx.next().await {
                let alive = this.update_in(cx, |this, window, cx| {
                    this.restore_from_background(window, cx);
                    for p in paths {
                        if p.is_dir() {
                            this.open_folder(p, cx);
                        } else if p.is_file() {
                            this.open_file(p, window, cx);
                        }
                    }
                    window.activate_window();
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn restore_session(&mut self, then: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let s = crate::settings::Session::load();
        self.restore_agent_session_state(&s, window, cx);
        let has_wsl_root = s
            .root
            .as_ref()
            .is_some_and(|r| crate::remote::WslTarget::from_path(r).is_some())
            || s.extra
                .iter()
                .any(|p| crate::remote::WslTarget::from_path(p).is_some());
        if has_wsl_root {
            // Validate WSL UNC roots off the UI thread too; a stopped distro can block `is_dir` for seconds.
            if let Some(t) = s
                .root
                .as_ref()
                .and_then(|r| crate::remote::WslTarget::from_path(r))
            {
                crate::remote::warm(&t.distro);
            }
            let raw_root = s.root;
            let raw_extra = s.extra;
            let raw_files = s.files;
            let active = s.active;
            cx.spawn_in(window, async move |this, cx| {
                let (saved_root, extra, existing) = cx
                    .background_spawn(async move {
                        let saved_root = raw_root.filter(|r| r.is_dir());
                        let extra: Vec<PathBuf> =
                            raw_extra.into_iter().filter(|p| p.is_dir()).collect();
                        let existing: Vec<PathBuf> =
                            raw_files.into_iter().filter(|f| f.is_file()).collect();
                        (saved_root, extra, existing)
                    })
                    .await;
                this.update_in(cx, |this, window, cx| {
                    this.workspace.extra = extra;
                    if let Some(root) = saved_root {
                        this.open_folder(root, cx);
                    }
                    this.finish_restore_files(existing, active, then, window, cx);
                })
                .ok()
            })
            .detach();
            return;
        }
        self.workspace.extra = s.extra.into_iter().filter(|p| p.is_dir()).collect();
        let saved_root = s.root.filter(|r| r.is_dir());
        if let Some(root) = saved_root {
            self.open_folder(root, cx);
        }
        let raw_files = s.files;
        let active = s.active;
        if raw_files.is_empty() {
            for p in then {
                self.open_file(p, window, cx);
            }
            self.apply_pending_dirty_docs(window, cx);
            return;
        }
        // Only check existence off-thread; background tabs stay dormant until clicked.
        cx.spawn_in(window, async move |this, cx| {
            let existing: Vec<PathBuf> = cx
                .background_spawn(
                    async move { raw_files.into_iter().filter(|f| f.is_file()).collect() },
                )
                .await;
            this.update_in(cx, |this, window, cx| {
                this.finish_restore_files(existing, active, then, window, cx);
            })
            .ok()
        })
        .detach();
    }

    fn finish_restore_files(
        &mut self,
        existing: Vec<PathBuf>,
        active: Option<usize>,
        then: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for p in existing {
            if !self.docs.iter().any(|d| d.path == p) {
                self.docs.push(Doc::dormant(p));
            }
        }
        if then.is_empty() {
            if let Some(a) = active
                .filter(|a| *a < self.docs.len())
                .or((!self.docs.is_empty()).then_some(0))
            {
                self.activate(a, window, cx);
            }
        }
        for p in then {
            self.open_file(p, window, cx);
        }
        self.apply_pending_dirty_docs(window, cx);
        cx.notify();
    }

    fn on_save(&mut self, _: &Save, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.active {
            self.save_doc(ix, false, cx);
            cx.notify();
        }
    }

    fn on_save_all(&mut self, _: &SaveAll, _: &mut Window, cx: &mut Context<Self>) {
        for ix in 0..self.docs.len() {
            if self.docs[ix].dirty {
                self.save_doc(ix, false, cx);
            }
        }
        cx.notify();
    }

    fn on_close_tab(&mut self, _: &CloseTab, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.active {
            self.close(ix, window, cx);
        }
    }

    fn on_open_folder(&mut self, _: &OpenFolder, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open Folder".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = paths.await.ok()?.ok()??.into_iter().next()?;
            this.update(cx, |this, cx| {
                this.workspace.extra.clear();
                this.open_folder(path, cx)
            })
            .ok()
        })
        .detach();
    }

    fn on_open_folder_in_wsl(
        &mut self,
        _: &OpenFolderInWsl,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !crate::remote::available() {
            self.status = tr("WSL is only available on Windows.").into();
            cx.notify();
            return;
        }
        self.quick.wsl_browse = None;
        self.quick.wsl_dirs.clear();
        self.quick.wsl_rows.clear();
        self.quick_open_with("wsl:", window, cx);
    }

    pub(crate) fn on_remove_folder(
        &mut self,
        _: &RemoveFolder,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = self.ctx_target.borrow_mut().take();
        if let Some(p) = target {
            self.remove_folder(&p, cx);
        }
    }

    fn on_open_file(&mut self, _: &OpenFile, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Open File".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let paths = paths.await.ok()?.ok()??;
            this.update_in(cx, |this, window, cx| {
                for p in paths {
                    this.open_file(p, window, cx);
                }
            })
            .ok()
        })
        .detach();
    }

    pub(crate) fn handle_close_request(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.save_session_now();
        self.agent_save();
        if !self.force_quit && self.any_agent_working() && cfg!(windows) {
            if !self.hidden_to_tray && crate::wintitle::hide_main_window() {
                self.hidden_to_tray = true;
                crate::instance::set_hidden(true);
                if let Some(mut rx) = crate::wintitle::tray_show(
                    tr("Tavryne Code - AI Agent running (click to open)"),
                    Some(tr("Tavryne Code AI Agent")),
                    Some(tr("Still running in background. Click the tray icon or reopen Tavryne Code to return.")),
                    tr("Open Tavryne Code"),
                    tr("Stop AI Agent & Exit"),
                ) {
                    cx.spawn_in(window, async move |this, cx| {
                        use futures::StreamExt;
                        while let Some(act) = rx.next().await {
                            let keep = this
                                .update_in(cx, |this, window, cx| match act {
                                    crate::wintitle::TrayAction::Show => {
                                        this.restore_from_background(window, cx);
                                        false
                                    }
                                    crate::wintitle::TrayAction::StopAndQuit => {
                                        this.quit_full(cx);
                                        false
                                    }
                                })
                                .unwrap_or(false);
                            if !keep {
                                break;
                            }
                        }
                    })
                    .detach();
                }
            }
            return false;
        }
        self.quit_full(cx);
        true
    }

    pub(crate) fn restore_from_background(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.hidden_to_tray {
            return;
        }
        self.hidden_to_tray = false;
        crate::instance::set_hidden(false);
        crate::wintitle::tray_hide();
        crate::wintitle::restore_main_window();
        window.activate_window();
        cx.notify();
    }

    pub(crate) fn sync_tray_agent_state(&self) {
        if self.hidden_to_tray && !self.any_agent_working() {
            crate::wintitle::tray_update(
                tr("Tavryne Code - AI Agent finished (click to open)"),
                Some(tr("Tavryne Code AI Agent")),
                Some(tr("AI Agent finished its task. Click the tray icon or reopen Tavryne Code to view the result.")),
            );
        }
    }

    pub(crate) fn sync_local_server_policy(&self) {
        let ro = self.settings.access() == "read";
        self.local_servers.sync_policy(ro, self.roots());
    }

    pub(crate) fn quit_full(&mut self, cx: &mut Context<Self>) {
        self.force_quit = true;
        self.hidden_to_tray = false;
        self.save_session_now();
        self.backup_dirty_docs(cx);
        self.agent_stop_all();
        if !self.restarting_for_update {
            self.local_servers.stop_all();
        }
        self.procs.kill_all();
        self.copilot.stop_and_wait();
        crate::wintitle::tray_hide();
        crate::instance::set_hidden(false);
        cx.quit();
    }

    fn on_quit(&mut self, _: &Quit, window: &mut Window, cx: &mut Context<Self>) {
        self.handle_close_request(window, cx);
    }

    pub(crate) fn set_sidebar_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if open {
            self.sidebar_open = true;
            self.side_closing = None;
        } else if self.sidebar_open {
            self.sidebar_open = false;
            if cx.reduce_motion() {
                self.side_closing = None;
            } else {
                self.anim_seq = self.anim_seq.wrapping_add(1);
                let seq = self.anim_seq;
                self.side_closing = Some(seq);
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(PANE_ANIM_MS))
                        .await;
                    _ = this.update(cx, |this, cx| {
                        if this.side_closing == Some(seq) {
                            this.side_closing = None;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    pub(crate) fn set_right_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if open {
            self.agent_open = true;
            self.right_closing = None;
        } else if self.agent_open {
            self.agent_open = false;
            if cx.reduce_motion() {
                self.right_closing = None;
            } else {
                self.anim_seq = self.anim_seq.wrapping_add(1);
                let seq = self.anim_seq;
                self.right_closing = Some(seq);
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(PANE_ANIM_MS))
                        .await;
                    _ = this.update(cx, |this, cx| {
                        if this.right_closing == Some(seq) {
                            this.right_closing = None;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    pub(crate) fn set_panel_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if open {
            self.panel_open = true;
            self.panel_closing = None;
        } else if self.panel_open {
            self.panel_open = false;
            self.panel_maximized = false;
            self.term_rename = None;
            if cx.reduce_motion() {
                self.panel_closing = None;
            } else {
                self.anim_seq = self.anim_seq.wrapping_add(1);
                let seq = self.anim_seq;
                self.panel_closing = Some(seq);
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(PANE_ANIM_MS))
                        .await;
                    _ = this.update(cx, |this, cx| {
                        if this.panel_closing == Some(seq) {
                            this.panel_closing = None;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    fn on_toggle_sidebar(&mut self, _: &ToggleSidebar, _: &mut Window, cx: &mut Context<Self>) {
        if self.agent_full && self.agent_docked_visible() {
            self.agent_full = false;
            self.set_sidebar_open(true, cx);
            return;
        }
        self.set_sidebar_open(!self.sidebar_open, cx);
    }

    fn show_view(&mut self, view: SideView, cx: &mut Context<Self>) {
        self.reveal_view(view, cx);
    }

    fn on_show_explorer(&mut self, _: &ShowExplorer, _: &mut Window, cx: &mut Context<Self>) {
        self.show_view(SideView::Explorer, cx);
    }

    fn on_find_in_files(&mut self, _: &FindInFiles, window: &mut Window, cx: &mut Context<Self>) {
        self.show_view(SideView::Search, cx);
        let h = self.search_input.focus_handle(cx);
        h.focus(window, cx);
    }

    fn on_show_run(&mut self, _: &ShowRun, _: &mut Window, cx: &mut Context<Self>) {
        self.show_view(SideView::Run, cx);
    }

    fn on_show_extensions(
        &mut self,
        _: &ShowExtensions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_view(SideView::Extensions, cx);
        let h = self.ext.query.focus_handle(cx);
        h.focus(window, cx);
    }

    fn on_show_mcbe(&mut self, _: &ShowMcbe, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_mcbe(window, cx);
    }

    pub(crate) fn on_show_agent(
        &mut self,
        _: &ShowAgent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.agent_right {
            self.right_view = SideView::Agent;
            self.settings_open = false;
            self.set_right_open(true, cx);
            let h = self.agent_input_focus(cx);
            h.focus(window, cx);
        } else {
            self.show_view(SideView::Agent, cx);
        }
    }

    fn on_toggle_agent(&mut self, _: &ToggleAgent, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.agent_hint < AGENT_HINT_DONE {
            self.settings.agent_hint = AGENT_HINT_DONE;
            self.settings.save();
        }
        let open = self.view_shown(SideView::Agent);
        if !open {
            return self.on_show_agent(&ShowAgent, window, cx);
        }
        if self.settings.agent_right {
            self.set_right_open(false, cx);
        } else {
            self.view = SideView::Explorer;
            cx.notify();
        }
        self.focus.focus(window, cx);
    }

    fn on_show_settings(&mut self, _: &ShowSettings, window: &mut Window, cx: &mut Context<Self>) {
        let opening = !self.settings_open;
        self.close_pages(window, cx);
        self.settings_open = opening;
        if self.settings_open {
            self.settings_scroll.set_offset(point(px(0.), px(0.)));
            self.settings_search.focus_handle(cx).focus(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    fn on_next_theme(&mut self, _: &NextTheme, window: &mut Window, cx: &mut Context<Self>) {
        let all = theme::all();
        let ix = all
            .iter()
            .position(|p| p.id == theme::palette().id)
            .unwrap_or(0);
        let next = all[(ix + 1) % all.len()].id;
        self.set_theme(next, window, cx);
    }

    fn on_next_icon_theme(&mut self, _: &NextIconTheme, _: &mut Window, cx: &mut Context<Self>) {
        let list = crate::ext::vsx_icons::list();
        if list.is_empty() {
            return;
        }
        let cur = crate::ext::vsx_icons::active_id();
        let ix = list.iter().position(|m| m.id == cur).unwrap_or(0);
        let next = list[(ix + 1) % list.len()].id.clone();
        self.set_icon_theme(&next, cx);
    }

    fn on_tab_accept(&mut self, _: &TabAccept, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::component::input::{Enter, IndentInline};
        let editor = self
            .active
            .and_then(|ix| self.docs.get(ix))
            .and_then(|d| d.editor.clone());
        let accepted = editor.is_some_and(|editor| {
            editor.update(cx, |state, cx| {
                state.completion_menu_state().open
                    && state.route_overlay_action(
                        Box::new(Enter {
                            secondary: false,
                            shift: false,
                        }),
                        window,
                        cx,
                    )
            })
        });
        if !accepted {
            window.dispatch_action(Box::new(IndentInline), cx);
        }
    }

    fn on_about(&mut self, _: &About, _: &mut Window, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(crate::update::BUILD.to_string()));
        self.status = crate::trf!("Tavryne Code {0} (copied)"; 0 => crate::update::BUILD).into();
        cx.notify();
    }

    fn on_next_tab(&mut self, _: &NextTab, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(a) = self.active {
            self.activate((a + 1) % self.docs.len(), window, cx);
        }
    }

    fn on_prev_tab(&mut self, _: &PrevTab, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(a) = self.active {
            self.activate((a + self.docs.len() - 1) % self.docs.len(), window, cx);
        }
    }

    pub(crate) fn on_proc_event(&mut self, ev: ProcEvent, cx: &mut Context<Self>) {
        let mut notify_now = false;
        let mut defer_delay: Option<std::time::Duration> = None;
        match ev {
            ProcEvent::Output { id, text, err } => {
                if let Some(ix) = self.terms.iter().position(|t| t.proc == Some(id)) {
                    let tab = &mut self.terms[ix];
                    let mut raw = std::mem::take(&mut tab.esc_tail);
                    raw.push_str(&text);
                    let used = push_text_ansi(&mut tab.lines, &raw, err, &mut tab.ansi);
                    tab.esc_tail = raw.split_off(used);
                    tab.scroll.scroll_to_bottom();
                    notify_now = true;
                } else if Some(id) == self.out_proc {
                    push_text(&mut self.out_lines, &text, err);
                    self.ext_fold();
                    self.out_scroll.scroll_to_bottom();
                    notify_now = true;
                } else if self.agent.owns(id) {
                    match self.agent_on_output(&text, err, cx) {
                        crate::agent::opt::NotifyAction::None => {}
                        crate::agent::opt::NotifyAction::Immediate => notify_now = true,
                        crate::agent::opt::NotifyAction::Defer(d) => defer_delay = Some(d),
                    }
                } else if let Some(key) = self.agent.run_of(id) {
                    let mut act = crate::agent::opt::NotifyAction::None;
                    self.agent_with_run(key, cx, |this, cx| {
                        act = this.agent_on_output(&text, err, cx);
                    });
                    if matches!(act, crate::agent::opt::NotifyAction::Immediate) {
                        notify_now = true;
                    }
                }
            }
            ProcEvent::Exit { id, code } => {
                notify_now = true;
                self.procs.forget(id);
                if let Some(ix) = self.terms.iter().position(|t| t.proc == Some(id)) {
                    self.terms[ix].proc = None;
                    self.terms[ix].ansi = crate::term::AnsiState::default();
                    self.terms[ix].esc_tail.clear();
                    self.terms[ix].last_exit = code;
                    self.finish_run(Some(ix), code, cx);
                } else if Some(id) == self.out_proc {
                    self.out_proc = None;
                    self.finish_run(None, code, cx);
                } else if self.agent.owns(id) {
                    self.agent_on_exit(cx);
                } else if let Some(key) = self.agent.run_of(id) {
                    self.agent_with_run(key, cx, |this, cx| this.agent_on_exit(cx));
                }
            }
        }
        if notify_now {
            self.agent.notify_pending = false;
            self.agent.coalescer.mark_flushed(std::time::Instant::now());
            cx.notify();
        } else if let Some(delay) = defer_delay {
            if !self.agent.notify_pending {
                self.agent.notify_pending = true;
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(delay).await;
                    _ = this.update(cx, |this, cx| {
                        this.agent.notify_pending = false;
                        this.agent.coalescer.mark_flushed(std::time::Instant::now());
                        cx.notify();
                    });
                })
                .detach();
            }
        }
    }

    fn render_title_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let folder = self
            .root
            .as_deref()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned());
        let drag = |id: &'static str| {
            div().id(id).flex_1().h_full().min_w(px(8.)).on_mouse_down(
                MouseButton::Left,
                |ev: &MouseDownEvent, window, _| {
                    if ev.click_count >= 2 {
                        window.zoom_window();
                    } else {
                        window.start_window_move();
                    }
                },
            )
        };
        let label = match &folder {
            Some(_) if !self.workspace.extra.is_empty() => {
                tr("Search files in the workspace").to_string()
            }
            Some(f) => crate::trf!("Search files in {f}"; f => f),
            None => "Open a folder to search its files".to_string(),
        };
        let center = h_flex()
            .id("cmd-center")
            .text_xs()
            .flex_shrink_1()
            .min_w(px(0.))
            .w(theme::u(420.))
            .max_w(relative(0.3))
            .h(theme::u(24.))
            .px_2()
            .gap_2()
            .rounded(px(6.))
            .cursor_pointer()
            .bg(c(theme::BG_SIDE))
            .border_1()
            .border_color(c(theme::BORDER))
            .hover(|s| {
                s.bg(c(theme::BG_HOVER))
                    .border_color(c(theme::BORDER_STRONG))
            })
            .tooltip(|w, cx| {
                let tip = if cfg!(target_os = "macos") {
                    tr("Go to File (Cmd+P)")
                } else {
                    tr("Go to File (Ctrl+P)")
                };
                gpui_kit::component::tooltip::Tooltip::new(tip).build(w, cx)
            })
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    cx.stop_propagation();
                    this.on_quick_open(&QuickOpenFile, w, cx);
                }),
            )
            .child(
                Icon::new(IconName::Search)
                    .xsmall()
                    .text_color(c(theme::FG_MUTED)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(c(theme::FG_MUTED))
                    .child(label),
            )
            .child(div().flex_none().text_color(c(theme::FG_DIM)).child(
                if cfg!(target_os = "macos") {
                    "Cmd+P"
                } else {
                    "Ctrl+P"
                },
            ));
        let row = h_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .h_full()
            .pl_3()
            .items_center()
            .gap_1()
            .text_xs()
            .text_color(c(theme::FG_MUTED))
            .child(div().flex_none().text_sm().text_color(c(theme::FG_STRONG)).font_weight(FontWeight::SEMIBOLD).child(tr("Tavryne Code")))
            .child(
                div()
                    .id("build-mark")
                    .mr_2()
                    .flex_none()
                    .px_1p5()
                    .py(px(1.))
                    .rounded(px(3.))
                    .border_1()
                    .border_color(c(theme::BORDER))
                    .text_size(theme::u(10.))
                    .font_family("Cascadia Code")
                    .text_color(c(theme::FG_MUTED))
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(c(theme::BG_HOVER))
                            .border_color(c(theme::BORDER_STRONG))
                            .text_color(c(theme::FG_STRONG))
                    })
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.settings_open = false;
                            this.whats_new = Some(crate::whatsnew::Page::all());
                            cx.notify();
                        }),
                    )
                    .child(crate::update::BUILD)
                    .tooltip(|w, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(
                            crate::trf!("Tavryne Code {0} · Click to view changelog"; 0 => crate::update::BUILD),
                        )
                        .build(w, cx)
                    }),
            )
            .when(!cfg!(target_os = "macos"), |el| {
                el.child(self.render_menubar(window, cx))
            })
            .child(self.render_title_nav(cx))
            .child({
                let cell = self.title_menu_end.clone();
                let id = cx.entity_id();
                canvas(
                    move |b, _, cx| {
                        let x = f32::from(b.origin.x);
                        if (cell.get() - x).abs() > 0.5 {
                            cell.set(x);
                            cx.defer(move |cx| cx.notify(id));
                        }
                    },
                    |_, _, _, _| {},
                )
                .w(px(0.))
                .h_full()
            })
            .child(drag("tb-drag"))
            .children(self.update_waiting().map(|r| {
                let tip: SharedString = crate::trf!("Update ready: {0}"; 0 => crate::update::build_time(&r.tag).unwrap_or_else(|| r.tag.clone())).into();
                h_flex()
                    .id("tb-update")
                    .flex_none()
                    .mr_2()
                    .h(theme::u(22.))
                    .px_2()
                    .gap_1()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .border_1()
                    .border_color(c(theme::ACCENT).opacity(0.5))
                    .text_color(c(theme::ACCENT))
                    .hover(|s| s.bg(c(theme::BG_HOVER)))
                    .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.update.hidden = None;
                        cx.notify();
                    }))
                    .child(Icon::new(IconName::ArrowDown).size(theme::u(12.)))
                    .child(tr("Update"))
            }));
        let settings_w = theme::u(36.);
        let settings_active = self.settings_open;
        let settings_btn = h_flex()
            .id("tb-settings")
            .relative()
            .w(settings_w)
            .h_full()
            .flex_none()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .occlude()
            .when(settings_active, |d| {
                d.bg(c(theme::BG_HOVER)).text_color(c(theme::ACCENT_TEXT))
            })
            .when(!settings_active, |d| {
                d.text_color(c(theme::FG_MUTED))
                    .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
            })
            .active(|s| s.bg(c(theme::BG_ELEVATED)))
            .when(settings_active, |d| {
                d.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left(px(6.))
                        .right(px(6.))
                        .h(px(2.))
                        .rounded_t_full()
                        .bg(c(theme::ACCENT)),
                )
            })
            .child(Icon::new(IconName::Settings).size(theme::u(14.)))
            .tooltip(|w, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tr("Settings (Ctrl+,)")).build(w, cx)
            })
            .on_click(cx.listener(|this, _, w, cx| this.on_show_settings(&ShowSettings, w, cx)));

        let ink_tools = self.render_title_ink_tools(cx);
        let show_center = window.viewport_size().width > px(900.);
        if !cfg!(windows) {
            return TitleBar::new()
                .child(
                    row.when(show_center, |r| r.child(center).child(div().flex_1()))
                        .child(ink_tools)
                        .child(settings_btn),
                )
                .into_any_element();
        }
        let win_w = f32::from(window.viewport_size().width);
        let box_w = f32::from(theme::u(420.)).min(win_w * 0.3);
        let menus = self.title_menu_end.get() + 12.;
        let left = ((win_w - box_w) / 2.).max(menus);
        let ctl_w = theme::u(44.);
        // Reserve space for Ink tools + Settings + separator + Min + Max + Close and optional Update badge.
        let right_reserve = f32::from(ctl_w) * 3.
            + f32::from(settings_w)
            + self.title_ink_reserve()
            + 8.
            + if self.update_waiting().is_some() {
                96.
            } else {
                0.
            };
        let w = box_w.min(win_w - right_reserve - 12. - left);
        let center_layer = div()
            .absolute()
            .top_0()
            .left(px(left))
            .w(px(w.max(0.)))
            .h_full()
            .flex()
            .items_center()
            .when(show_center && w >= 180., |d| {
                d.child(center.w_full().max_w(relative(1.)))
            });
        let maximized = window.is_maximized();
        // Centered 24x24 minimize bar (gpui-kit-assets window-minimize.svg sits above y=12).
        const MINIMIZE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><rect x="4" y="11.2" width="16" height="1.6" rx="0.8" fill="#000000"/></svg>"##;
        let ctl = |id: &'static str, icon: Icon, close: bool| {
            h_flex()
                .id(id)
                .w(ctl_w)
                .h_full()
                .flex_none()
                .items_center()
                .justify_center()
                .text_color(c(theme::FG_MUTED))
                .hover(move |s| {
                    if close {
                        s.bg(gpui_kit::Hsla::from(rgb(0xe81123)))
                            .text_color(gpui_kit::white())
                    } else {
                        s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG))
                    }
                })
                .child(icon)
        };

        h_flex()
            .id("title-bar")
            .relative()
            .w_full()
            .h(theme::u(34.))
            .flex_none()
            .bg(c(theme::BG_TITLE))
            .border_b_1()
            .border_color(c(theme::BORDER))
            .child(row)
            .child(ink_tools)
            .child(settings_btn)
            .child(
                div()
                    .w(px(1.))
                    .h(theme::u(14.))
                    .my_auto()
                    .bg(c(theme::BORDER)),
            )
            .child(
                ctl(
                    "tb-min",
                    Icon::default().data(MINIMIZE_SVG).size(theme::u(14.)),
                    false,
                )
                .on_click(|_, w, _| w.minimize_window()),
            )
            .child(
                ctl(
                    "tb-max",
                    Icon::new(if maximized {
                        IconName::WindowRestore
                    } else {
                        IconName::WindowMaximize
                    })
                    .size(theme::u(14.)),
                    false,
                )
                .on_click(|_, w, _| w.zoom_window()),
            )
            .child(
                ctl(
                    "tb-close",
                    Icon::new(IconName::WindowClose).size(theme::u(14.)),
                    true,
                )
                .on_click(cx.listener(|this, _, w, cx| {
                    this.handle_close_request(w, cx);
                })),
            )
            .child(center_layer)
            .into_any_element()
    }

    fn render_title_nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let can_back = !self.nav_back.is_empty()
            || (self.wiztree.page && !self.wiztree.history.back.is_empty());
        let can_fwd = !self.nav_forward.is_empty()
            || (self.wiztree.page && !self.wiztree.history.forward.is_empty());
        let nav_btn = |id: &'static str, icon: IconName, enabled: bool, tip: &'static str| {
            div()
                .id(id)
                .flex_none()
                .size(theme::u(22.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .occlude()
                .when(enabled, |d| {
                    d.cursor_pointer()
                        .text_color(c(theme::FG_MUTED))
                        .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
                })
                .when(!enabled, |d| d.text_color(c(theme::FG_DIM)).opacity(0.38))
                .tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tr(tip)).build(w, cx)
                })
                .child(Icon::new(icon).size(theme::u(13.)))
        };
        h_flex()
            .flex_none()
            .items_center()
            .gap_0p5()
            .child(div().w(px(1.)).h(theme::u(14.)).mx_1().bg(c(theme::BORDER)))
            .child(
                nav_btn(
                    "tb-nav-back",
                    IconName::ArrowLeft,
                    can_back,
                    "Back (Mouse Back / Alt+Left)",
                )
                .when(can_back, |d| {
                    d.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, w, cx| {
                            cx.stop_propagation();
                            this.workbench_nav_back(w, cx);
                        }),
                    )
                }),
            )
            .child(
                nav_btn(
                    "tb-nav-fwd",
                    IconName::ArrowRight,
                    can_fwd,
                    "Forward (Mouse Forward / Alt+Right)",
                )
                .when(can_fwd, |d| {
                    d.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, w, cx| {
                            cx.stop_propagation();
                            this.workbench_nav_forward(w, cx);
                        }),
                    )
                }),
            )
    }

    pub(crate) fn primary_ab_slot(&self) -> Option<usize> {
        if self.settings_open {
            None
        } else if self.agent_full && self.agent_docked_visible() {
            Some(self.side_view_slot(SideView::Agent))
        } else if self.mcbe.page && self.has_mcbe_workspace() {
            Some(6)
        } else if self.wiztree.page {
            Some(if self.has_mcbe_workspace() { 7 } else { 6 })
        } else if self.sidebar_open && !self.on_right(self.view) {
            Some(self.side_view_slot(self.view))
        } else if self.right_dock_on() {
            Some(self.side_view_slot(self.right_view))
        } else {
            None
        }
    }

    fn side_view_slot(&self, view: SideView) -> usize {
        let ext_base = if self.has_mcbe_workspace() { 8 } else { 7 };
        match view {
            SideView::Explorer => 0,
            SideView::Search => 1,
            SideView::Scm => 2,
            SideView::Run => 3,
            SideView::Extensions => 4,
            SideView::Agent => 5,
            SideView::Mcbe => 6,
            SideView::Ext(ix) => ext_base + ix as usize,
        }
    }

    fn ab_slot_top(&self, slot: usize, slot_h: f32, pill_h: f32) -> f32 {
        let ext_base = if self.has_mcbe_workspace() { 8 } else { 7 };
        let extra = if !self.ext_containers.is_empty() && slot >= ext_base {
            9.0
        } else {
            0.0
        };
        slot as f32 * slot_h + extra + (slot_h - pill_h) * 0.5
    }

    fn ab_hover_enter(&mut self, slot: usize, cx: &mut Context<Self>) {
        let bar_w = f32::from(theme::u(40.));
        let slot_h = f32::from(theme::u(36.));
        let pill_h = (slot_h - 6.).max(20.);
        let pill_w = (bar_w - 8.).max(20.);
        let rect = crate::ui::liquid::Rect1D {
            pos: self.ab_slot_top(slot, slot_h, pill_h),
            len: pill_h,
        };
        if self.ab_liq.borrow_mut().hover_enter(
            slot,
            Some(rect),
            pill_w,
            165,
            std::time::Instant::now(),
        ) {
            cx.notify();
        }
    }

    fn ab_hover_clear(&mut self, cx: &mut Context<Self>) {
        if self
            .ab_liq
            .borrow_mut()
            .hover_clear(std::time::Instant::now())
        {
            cx.notify();
        }
    }

    fn render_activity_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bar_w = f32::from(theme::u(40.));
        let slot_h = f32::from(theme::u(36.));
        let pill_h = (slot_h - 6.).max(20.);
        let pill_w = (bar_w - 8.).max(20.);
        let motion = crate::ui::liquid::motion(cx);
        let primary_slot = self.primary_ab_slot();
        let now = std::time::Instant::now();

        let liquid_layer: Option<AnyElement> = if !motion {
            None
        } else {
            let mut ab = self.ab_liq.borrow_mut();
            let act_rect = primary_slot.map(|s| crate::ui::liquid::Rect1D {
                pos: self.ab_slot_top(s, slot_h, pill_h),
                len: pill_h,
            });
            ab.sync_active(primary_slot, act_rect, pill_w, 225, now);
            ab.sample_frame(pill_w, now).map(|fr| {
                let st = crate::ui::liquid::LiquidStyle {
                    inset_a: 4.0,
                    inset_b: 4.0,
                    cross_base: pill_w,
                    max_squeeze: 3.5,
                    radius: 8.0,
                    capillary: slot_h * 0.95,
                    active_bg: c(theme::ACCENT).opacity(0.18),
                    active_border: c(theme::ACCENT).opacity(0.55),
                    hover_bg: c(theme::BG_HOVER).opacity(0.76),
                    hover_border: c(theme::BORDER_STRONG).opacity(0.70),
                    union_border: c(theme::ACCENT).opacity(0.62),
                    bridge_bg: c(theme::ACCENT).opacity(0.18),
                };
                crate::ui::liquid::render_coalesced_layer("ab-liq", true, st, fr)
            })
        };

        let slot_box_el = |id: ElementId,
                           slot: usize,
                           icon: AnyElement,
                           active: bool,
                           tip: SharedString,
                           cx: &mut Context<Self>| {
            let static_active = active && !motion;
            let secondary_active = active && motion && primary_slot != Some(slot);
            div()
                .id(id)
                .relative()
                .w(px(bar_w))
                .h(px(slot_h))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(c(if active {
                    theme::FG_STRONG
                } else {
                    theme::FG_DIM
                }))
                .when(!active, |d| d.hover(|s| s.text_color(c(theme::FG))))
                .when(static_active, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(4.))
                            .right(px(4.))
                            .top(px(3.))
                            .bottom(px(3.))
                            .rounded(px(8.))
                            .bg(c(theme::ACCENT).opacity(0.18))
                            .border_1()
                            .border_color(c(theme::ACCENT).opacity(0.55)),
                    )
                })
                .when(secondary_active, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(4.))
                            .right(px(4.))
                            .top(px(3.))
                            .bottom(px(3.))
                            .rounded(px(8.))
                            .bg(c(theme::ACCENT).opacity(0.09))
                            .border_1()
                            .border_color(c(theme::ACCENT).opacity(0.24)),
                    )
                })
                .tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                })
                .on_hover(cx.listener(move |this, entered: &bool, _, cx| {
                    if *entered {
                        this.ab_hover_enter(slot, cx);
                    }
                }))
                .child(icon)
        };

        let slot_box = |id: &'static str,
                        slot: usize,
                        icon: Icon,
                        active: bool,
                        tip: &'static str,
                        cx: &mut Context<Self>| {
            slot_box_el(
                ElementId::Name(id.into()),
                slot,
                icon.size(theme::u(17.)).into_any_element(),
                active,
                tr(tip).into(),
                cx,
            )
        };

        let view_item = |id: &'static str,
                         slot: usize,
                         icon: Icon,
                         view: SideView,
                         this: &Self,
                         cx: &mut Context<Self>| {
            let active = this.view_shown(view);
            let weak = cx.entity().downgrade();
            div()
                .id((id, 0usize))
                .child(slot_box(id, slot, icon, active, view.label(), cx))
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.toggle_view(view, cx);
                    if view == SideView::Search && this.view_shown(view) {
                        let h = this.search_input.focus_handle(cx);
                        h.focus(w, cx);
                    }
                    if view == SideView::Extensions && this.view_shown(view) {
                        let h = this.ext.query.focus_handle(cx);
                        h.focus(w, cx);
                    }
                }))
                .context_menu(move |menu, _, cx| match weak.upgrade() {
                    Some(wb) => wb.update(cx, |this, cx| this.view_side_menu(view, menu, cx)),
                    None => menu,
                })
        };

        let mcbe_active = self.mcbe.page && !self.settings_open;
        let wiztree_active = self.wiztree.page && !self.settings_open;
        let mcbe_on = self.has_mcbe_workspace();
        let ext_base = if mcbe_on { 8 } else { 7 };
        let ext_containers = crate::ext::vsc_registry::activitybar_containers();
        let has_ext = !ext_containers.is_empty();
        let slots = v_flex()
            .id("ab-slots")
            .relative()
            .w_full()
            .on_hover(cx.listener(|this, entered: &bool, _, cx| {
                if !*entered {
                    this.ab_hover_clear(cx);
                }
            }))
            .children(liquid_layer)
            .child(view_item(
                "ab-explorer",
                0,
                Icon::new(IconName::FolderOpen),
                SideView::Explorer,
                self,
                cx,
            ))
            .child(view_item(
                "ab-search",
                1,
                Icon::new(IconName::Search),
                SideView::Search,
                self,
                cx,
            ))
            .child({
                let n = self.scm.status.count();
                let incoming = self.scm_has_incoming();
                div()
                    .relative()
                    .child(view_item(
                        "ab-scm",
                        2,
                        Icon::new(gpui_kit::assets::IconName::GitBranch),
                        SideView::Scm,
                        self,
                        cx,
                    ))
                    .when(incoming, |d| {
                        d.child(
                            div()
                                .absolute()
                                .right(theme::u(6.))
                                .top(theme::u(5.))
                                .size(theme::u(7.))
                                .rounded_full()
                                .bg(c(theme::BLUE))
                                .border_1()
                                .border_color(c(theme::BG_TITLE)),
                        )
                    })
                    .when(n > 0, |d| {
                        d.child(
                            div()
                                .absolute()
                                .right(theme::u(4.))
                                .bottom(theme::u(4.))
                                .min_w(theme::u(15.))
                                .h(theme::u(15.))
                                .px_1()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(c(theme::ACCENT))
                                .text_color(c(theme::ON_ACCENT))
                                .text_size(theme::u(9.5))
                                .font_weight(FontWeight::BOLD)
                                .child(if n > 99 {
                                    "99+".to_string()
                                } else {
                                    n.to_string()
                                }),
                        )
                    })
            })
            .child(view_item(
                "ab-run",
                3,
                Icon::new(IconName::Play),
                SideView::Run,
                self,
                cx,
            ))
            .child(view_item(
                "ab-ext",
                4,
                Icon::new(gpui_kit::assets::IconName::Blocks),
                SideView::Extensions,
                self,
                cx,
            ))
            .child(view_item(
                "ab-agent",
                5,
                Icon::new(gpui_kit::assets::IconName::MessageSquareCode),
                SideView::Agent,
                self,
                cx,
            ))
            .when(mcbe_on, |d| {
                d.child(
                    div()
                        .id("ab-mcbe-page")
                        .relative()
                        .child(slot_box(
                            "ab-mcbe",
                            6,
                            Icon::new(crate::ext::mcbe_view::MCBE_ICON),
                            mcbe_active,
                            "Minecraft Bedrock",
                            cx,
                        ))
                        .on_click(cx.listener(|this, _, w, cx| this.toggle_mcbe(w, cx))),
                )
            })
            .child(
                div()
                    .id("ab-wiztree-page")
                    .relative()
                    .child(slot_box(
                        "ab-wiztree",
                        if mcbe_on { 7 } else { 6 },
                        Icon::new(gpui_kit::assets::IconName::HardDrive),
                        wiztree_active,
                        "Disk Usage (WizTree)",
                        cx,
                    ))
                    .on_click(cx.listener(|this, _, w, cx| this.toggle_wiztree(w, cx))),
            )
            .when(has_ext, |d| {
                d.child(
                    div()
                        .w_full()
                        .h(px(9.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().w(theme::u(20.)).h(px(1.)).bg(c(theme::BORDER))),
                )
            })
            .children(ext_containers.into_iter().enumerate().map(|(ix, cdesc)| {
                let view = SideView::Ext(ix as u16);
                let slot = ext_base + ix;
                let active = self.view_shown(view);
                let cid = cdesc.id.clone();
                let icon_el = crate::ext::vsc_view::render_ext_icon(&cdesc.icon, theme::u(17.));
                let weak = cx.entity().downgrade();
                div()
                    .id(("ab-vsc-ext", ix))
                    .child(slot_box_el(
                        ElementId::from(("ab-vsc-slot", ix)),
                        slot,
                        icon_el,
                        active,
                        cdesc.title.into(),
                        cx,
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_view(view, cx);
                        if this.view_shown(view) {
                            this.activate_ext_container(&cid, cx);
                        }
                    }))
                    .context_menu(move |menu, _, cx| match weak.upgrade() {
                        Some(wb) => wb.update(cx, |this, cx| this.view_side_menu(view, menu, cx)),
                        None => menu,
                    })
            }));

        v_flex()
            .w(theme::u(40.))
            .h_full()
            .py_1()
            .items_center()
            .bg(c(theme::BG_TITLE))
            .border_r_1()
            .border_color(c(theme::BORDER))
            .child(slots)
            .child(div().flex_1())
    }

    fn render_side_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.render_view_panel(self.view, false, window, cx)
    }

    pub(crate) fn render_view_panel(
        &self,
        view: SideView,
        right: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title: SharedString = match (view, self.root.as_deref().and_then(Path::file_name)) {
            (SideView::Explorer, Some(_)) if !self.workspace.extra.is_empty() => {
                tr("WORKSPACE").into()
            }
            (SideView::Explorer, Some(name)) => name.to_string_lossy().to_uppercase().into(),
            (SideView::Ext(_), _) => self.view_display_label(view).to_uppercase().into(),
            _ => match view {
                SideView::Explorer => tr("EXPLORER").into(),
                SideView::Search => tr("SEARCH").into(),
                SideView::Run => tr("RUN").into(),
                SideView::Extensions => tr("EXTENSIONS").into(),
                SideView::Scm => tr("SOURCE CONTROL").into(),
                SideView::Agent => crate::agent::agent_name().into(),
                SideView::Mcbe => tr("MINECRAFT BEDROCK").into(),
                SideView::Ext(_) => tr("EXTENSION").into(),
            },
        };
        let title_el: AnyElement = {
            let label = div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(theme::FG_MUTED))
                .child(title);
            let ws_anim = self.explorer.workspace_anim;
            if view == SideView::Explorer && ws_anim > 0 && !cx.reduce_motion() {
                label
                    .with_animation(
                        SharedString::from(format!("ws-title-{ws_anim}")),
                        Animation::new(Duration::from_millis(200))
                            .with_easing(gpui_kit::ease_out_quint()),
                        |d, t| d.opacity(0.25 + 0.75 * t).ml(px((1. - t) * 6.)),
                    )
                    .into_any_element()
            } else {
                label.into_any_element()
            }
        };
        let header = h_flex()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h(theme::u(35.))
            .pl_5()
            .pr_2()
            .gap_2()
            .flex_none()
            .when(view != SideView::Agent, |h| h.child(title_el))
            .when(view == SideView::Agent, |h| {
                h.child(
                    div()
                        .min_w_0()
                        .flex_shrink(1.)
                        .overflow_hidden()
                        .child(self.render_agent_picker(cx)),
                )
                .child(div().flex_none().child(self.render_agent_switch(cx)))
                .children(self.render_agent_opt_badge(self.sidebar_width, cx))
                .children(self.render_antigravity_accounts(cx))
                .child(div().flex_1())
            })
            .when(view == SideView::Scm && self.scm.repo.is_some(), |h| {
                h.child(div().flex_none().child(self.render_scm_header(cx)))
            })
            .when(view == SideView::Mcbe, |h| {
                h.child(div().flex_none().child(tool_button(
                    "mcbe-refresh",
                    IconName::RefreshCw,
                    tr("Refresh"),
                    cx,
                    |this, _, cx| this.mcbe_refresh(cx),
                )))
            })
            .when_some(self.ext_container_id(view).map(str::to_string), |h, cid| {
                let dock_icon = if right {
                    IconName::PanelLeft
                } else {
                    IconName::PanelRight
                };
                let dock_tip = tr(if right {
                    "Move to Left Side Bar"
                } else {
                    "Move to Right Side Bar"
                });
                h.child(
                    h_flex()
                        .flex_none()
                        .gap_0p5()
                        .child(self.render_vsc_header_actions(&cid, cx))
                        .child(tool_button(
                            if right { "vsc-move-l" } else { "vsc-move-r" },
                            dock_icon,
                            dock_tip,
                            cx,
                            move |this, _, cx| this.move_view(view, !right, cx),
                        )),
                )
            })
            .when(view == SideView::Agent, |h| {
                h.child(div().flex_none().child(self.render_agent_tools(cx)))
            })
            .when(view == SideView::Explorer && self.root.is_some(), |h| {
                h.child(
                    h_flex()
                        .flex_none()
                        .gap_0p5()
                        .child(tool_button(
                            "x-newfile",
                            IconName::Plus,
                            tr("New File"),
                            cx,
                            |this, w, cx| this.on_explorer_new_file(&ExplorerNewFile, w, cx),
                        ))
                        .child(tool_button(
                            "x-newdir",
                            IconName::FolderClosed,
                            tr("New Folder"),
                            cx,
                            |this, w, cx| this.on_explorer_new_folder(&ExplorerNewFolder, w, cx),
                        ))
                        .child(tool_button(
                            "x-addws",
                            IconName::FolderOpen,
                            tr("Add Folder to Workspace"),
                            cx,
                            |this, w, cx| {
                                this.on_add_folder_to_workspace(&AddFolderToWorkspace, w, cx)
                            },
                        ))
                        .child(tool_button(
                            "x-refresh",
                            IconName::RefreshCw,
                            tr("Refresh"),
                            cx,
                            |this, w, cx| this.on_explorer_refresh(&ExplorerRefresh, w, cx),
                        )),
                )
            })
            .when(right, |h| {
                h.children(self.render_right_tabs(cx))
                    .child(div().flex_none().child(self.right_close_button(cx)))
            });
        let body: AnyElement = match view {
            SideView::Explorer => self.render_explorer(window, cx),
            SideView::Search => self.render_search(cx),
            SideView::Run => self.render_run_view(cx),
            SideView::Extensions => self.render_ext_view(cx),
            SideView::Scm => self.render_scm(cx),
            SideView::Agent => self.render_agent(window, cx),
            SideView::Mcbe => self.render_mcbe_view(cx),
            SideView::Ext(ix) => self.render_vsc_sidebar_view(ix, window, cx),
        };
        let (_, view_dir, view_seq) = self.side_view_anim.get();
        let skip_side_anim = matches!(view, SideView::Ext(_))
            && crate::ext::native_webview::NativeWebviewManager::is_available();
        let animated_body: AnyElement =
            if !right && !skip_side_anim && view_seq > 0 && !cx.reduce_motion() {
                div()
                    .flex_1()
                    .min_h_0()
                    .size_full()
                    .overflow_hidden()
                    .child(body)
                    .with_animation(
                        SharedString::from(format!("side-tab-{view_seq}")),
                        Animation::new(Duration::from_millis(180)),
                        move |d, t| {
                            let s = crate::ui::liquid::critically_damped(t, 9.5);
                            d.opacity(0.28 + 0.72 * s)
                                .mt(px(view_dir as f32 * 9.0 * (1.0 - s)))
                        },
                    )
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_h_0()
                    .size_full()
                    .child(body)
                    .into_any_element()
            };
        v_flex()
            .size_full()
            .bg(c(theme::BG_SIDE))
            .when(right, |d| d.border_l_1())
            .when(!right, |d| d.border_r_1())
            .border_color(c(theme::BORDER))
            .child(header)
            .child(animated_body)
            .into_any_element()
    }

    fn render_run_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let doc = self.active.map(|a| &self.docs[a]);
        let runnable = doc.filter(|d| d.runnable_runtime.is_some());
        let (lead, holds_file) = self.ext_lead();
        let file_leads = runnable.is_some() && !holds_file;
        let projects = self.render_ext_run(if file_leads { None } else { lead }, cx);
        let has_projects = projects.is_some();
        let file_running = self.out_proc.is_some() && self.ext.running.is_none();
        let mut v = v_flex()
            .id("run-view")
            .size_full()
            .overflow_y_scroll()
            .px_3()
            .pt_1()
            .pb_4()
            .gap(theme::u(20.))
            .when_some(projects, |v, p| v.child(p));
        if let Some(d) = runnable {
            let label: SharedString = crate::trf!("Run {f}"; f => d.name).into();
            let tip: SharedString = crate::trf!("Run {f} (F5)"; f => d.name).into();
            let run = |this: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
                this.on_run_file(&RunFile, w, cx)
            };
            let body = if !file_leads {
                crate::ext::view::run_row(
                    "run-file".into(),
                    gpui_kit::assets::IconName::Play,
                    label,
                    file_running,
                    tip,
                )
                .on_click(cx.listener(move |this, _, w, cx| run(this, w, cx)))
                .when(file_running, |r| {
                    r.child(self.run_stop("run-file-stop", 20., cx))
                })
                .when(!file_running, |r| {
                    r.child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(c(theme::FG_DIM))
                            .child("F5"),
                    )
                })
                .into_any_element()
            } else {
                h_flex()
                    .w_full()
                    .gap_1p5()
                    .child(
                        crate::ext::view::run_main_button(
                            "run-file".into(),
                            gpui_kit::assets::IconName::Play,
                            label,
                            file_running,
                            true,
                            tip,
                        )
                        .on_click(cx.listener(move |this, _, w, cx| run(this, w, cx))),
                    )
                    .when(file_running, |h| {
                        h.child(self.run_stop("run-file-stop", 30., cx))
                    })
                    .into_any_element()
            };
            v = v.child(
                v_flex()
                    .w_full()
                    .gap_1()
                    .when(has_projects, |b| {
                        b.child(div().h(px(1.)).bg(c(theme::BORDER))).child(
                            div()
                                .px_2()
                                .pt_3()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c(theme::FG_MUTED))
                                .child(tr("This file")),
                        )
                    })
                    .child(body),
            );
        } else if !has_projects && self.has_mcbe_workspace() {
            v = v.child(
                v_flex()
                    .w_full()
                    .px_2()
                    .pt_2()
                    .gap_1()
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(c(theme::FG_STRONG)).child(tr("Minecraft Bedrock")))
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::FG_MUTED))
                            .child(tr("This workspace is a Minecraft Bedrock add-on. Deploy, manifest sync, and Script API tools live in the Minecraft Bedrock sidebar.")),
                    )
                    .child(
                        h_flex().pt_2().child(
                            self.action_button("run-open-mcbe", tr("Open Minecraft Bedrock Tools"), ui::Kind::Primary, cx, |this, w, cx| {
                                this.open_mcbe(w, cx);
                            }),
                        ),
                    ),
            );
        } else if !has_projects {
            let (title, text): (SharedString, SharedString) = match (doc, &self.root) {
                (Some(d), _) => (
                    crate::trf!("{f} can't be run"; f => d.name).into(),
                    tr("F5 runs Python, JavaScript, TypeScript, PowerShell, batch, shell, Rust and Go files. Build tasks for a project come from its extension.").into(),
                ),
                (None, None) => (tr("Nothing to run yet").into(), tr("Open a project folder to get its build tasks here, or open a script and press F5.").into()),
                (None, Some(_)) if self.ext.scanning => (tr("Looking for projects…").into(), tr("Build tasks show up here for each project an extension knows.").into()),
                (None, Some(_)) => (tr("Nothing to run yet").into(), tr("No project here has an installed extension. Open a script and press F5, or find an extension for your project.").into()),
            };
            let button = if self.root.is_none() {
                self.action_button(
                    "run-open-folder",
                    tr("Open folder"),
                    ui::Kind::Plain,
                    cx,
                    |this, w, cx| this.on_open_folder(&OpenFolder, w, cx),
                )
                .into_any_element()
            } else {
                self.action_button(
                    "run-browse-ext",
                    tr("Browse extensions"),
                    ui::Kind::Plain,
                    cx,
                    |this, _, cx| this.show_view(SideView::Extensions, cx),
                )
                .into_any_element()
            };
            v = v.child(
                v_flex()
                    .w_full()
                    .px_2()
                    .pt_2()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(theme::FG_STRONG))
                            .child(title),
                    )
                    .child(div().text_xs().text_color(c(theme::FG_MUTED)).child(text))
                    .child(h_flex().pt_2().child(button)),
            );
        }
        if file_running && runnable.is_none() {
            let what = self
                .out_run
                .as_ref()
                .map(|r| r.command.clone())
                .unwrap_or_default();
            v = v.child(
                crate::ext::view::run_row(
                    "run-file-bg".into(),
                    gpui_kit::assets::IconName::Play,
                    crate::trf!("Running {what}"; what => what).into(),
                    true,
                    tr("Show the output").into(),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.panel_open = true;
                    this.panel_tab = PanelTab::Output;
                    cx.notify();
                }))
                .child(self.run_stop("run-file-bg-stop", 20., cx)),
            );
        }
        v.into_any_element()
    }

    fn tab_hover_enter(&mut self, ix: usize, left_px: f32, width_px: f32, cx: &mut Context<Self>) {
        let bar_h = f32::from(theme::u(33.));
        let rect = crate::ui::liquid::Rect1D {
            pos: left_px,
            len: width_px.max(4.),
        };
        if self.tab_liq.borrow_mut().hover_enter(
            ix,
            Some(rect),
            bar_h,
            155,
            std::time::Instant::now(),
        ) {
            cx.notify();
        }
    }

    fn tab_hover_clear(&mut self, cx: &mut Context<Self>) {
        if self
            .tab_liq
            .borrow_mut()
            .hover_clear(std::time::Instant::now())
        {
            cx.notify();
        }
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = f32::from(theme::u(1.));
        let mut tab_lefts: Vec<f32> = Vec::with_capacity(self.docs.len() + 1);
        let mut total_w = 0.0f32;
        tab_lefts.push(0.0);
        for d in &self.docs {
            let w = tab_width(&d.name, d.error_count > 0 || d.warn_count > 0, scale);
            total_w += w;
            tab_lefts.push(total_w);
        }
        let viewport_w = self.tabs_width.get().max(240.);
        let max_scroll_x = (total_w - viewport_w).max(0.);
        let scroll_x = (-f32::from(self.tabs_scroll.offset().x)).clamp(0., max_scroll_x);
        self.tabs_scroll_x.set(scroll_x);
        let (range, left_w, right_w) =
            visible_tab_window_from_offsets(&tab_lefts, scroll_x, viewport_w);
        let motion = crate::ui::liquid::motion(cx);
        let opened_tab = self.opened_tab.as_ref();
        let top_inset = (2.0 * scale).round();
        let bar_h = (f32::from(theme::u(35.)) - top_inset).max(20.);
        let now = std::time::Instant::now();

        let liquid_layer: Option<AnyElement> = if !motion {
            None
        } else {
            let scrolled = (self.tab_liq_scroll_x.get() - scroll_x).abs() > 0.5;
            self.tab_liq_scroll_x.set(scroll_x);
            let mut liq = self.tab_liq.borrow_mut();
            let rect_for = |i: usize| -> Option<crate::ui::liquid::Rect1D> {
                let left = *tab_lefts.get(i)?;
                let right = *tab_lefts.get(i + 1)?;
                Some(crate::ui::liquid::Rect1D {
                    pos: left - scroll_x,
                    len: (right - left).max(4.),
                })
            };
            let act_rect = self.active.and_then(rect_for);
            if scrolled || self.switch_fast {
                if let Some(r) = act_rect {
                    liq.active_ix = self.active;
                    liq.active.snap(r, false);
                }
            } else {
                liq.sync_active(self.active, act_rect, bar_h, 200, now);
            }
            let hov_rect = liq.hover_ix.and_then(rect_for);
            liq.sync_hover_rect(hov_rect, bar_h, now);
            liq.sample_frame(bar_h, now).map(|fr| {
                // Attached tab geometry: crisp 3px top corners, flat open bottom meeting BG_EDITOR.
                let st = crate::ui::liquid::LiquidStyle {
                    inset_a: top_inset,
                    inset_b: 0.0,
                    cross_base: bar_h,
                    max_squeeze: 0.8,
                    radius: 3.0,
                    capillary: 14.0,
                    active_bg: c(theme::BG_EDITOR),
                    active_border: c(theme::ACCENT).opacity(0.48),
                    hover_bg: c(theme::BG_HOVER).opacity(0.72),
                    hover_border: c(theme::BORDER_STRONG).opacity(0.65),
                    union_border: c(theme::ACCENT).opacity(0.52),
                    bridge_bg: c(theme::ACCENT).opacity(0.14),
                };
                crate::ui::liquid::render_attached_tab_layer("tab-liq", st, fr)
            })
        };

        let probe = {
            let w_cell = self.tabs_width.clone();
            let sx_cell = self.tabs_scroll_x.clone();
            let scroll = self.tabs_scroll.clone();
            let id = cx.entity_id();
            canvas(
                move |b, _, cx| {
                    let w = f32::from(b.size.width);
                    let sx = (-f32::from(scroll.offset().x)).max(0.);
                    let mut dirty = false;
                    if (w_cell.get() - w).abs() > 1.0 && w > 10. {
                        w_cell.set(w);
                        dirty = true;
                    }
                    if (sx_cell.get() - sx).abs() > 1.0 {
                        sx_cell.set(sx);
                        dirty = true;
                    }
                    if dirty {
                        cx.defer(move |cx| cx.notify(id));
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        };

        let visible_tabs: Vec<AnyElement> = range
            .map(|ix| {
                let d = &self.docs[ix];
                let w = tab_lefts[ix + 1] - tab_lefts[ix];
                let left_in_view = tab_lefts[ix] - scroll_x;
                let active = self.active == Some(ix);
                let show_sep = !active && self.active != Some(ix + 1);
                let errs = d.error_count;
                let warns = d.warn_count;
                let id_hash = {
                    use std::hash::{Hash, Hasher};
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    d.path.hash(&mut h);
                    h.finish() as usize
                };
                let tab = h_flex()
                    .id(("tab", id_hash))
                    .w(px(w))
                    .h(px(bar_h))
                    .pl(theme::u(10.))
                    .pr(theme::u(6.))
                    .gap(theme::u(5.))
                    .flex_none()
                    .text_sm()
                    .when(show_sep, |s| {
                        s.border_r_1().border_color(c(theme::BORDER).opacity(0.7))
                    })
                    .relative()
                    .cursor_pointer()
                    .when(active && !motion, |s| {
                        s.bg(c(theme::BG_EDITOR))
                            .rounded_t(px(3.))
                            .border_t_1()
                            .border_l_1()
                            .border_r_1()
                            .border_color(c(theme::ACCENT).opacity(0.48))
                    })
                    .when(!active && !motion, |s| {
                        s.hover(|s| {
                            s.bg(c(theme::BG_HOVER))
                                .rounded_t(px(3.))
                                .text_color(c(theme::FG))
                        })
                    })
                    .when(!active && motion, |s| {
                        s.hover(|s| s.text_color(c(theme::FG)))
                    })
                    .on_hover(cx.listener(move |this, entered: &bool, _, cx| {
                        if *entered {
                            this.tab_hover_enter(ix, left_in_view, w, cx);
                        }
                    }))
                    .text_color(if active {
                        c(theme::FG_STRONG)
                    } else {
                        c(theme::FG_MUTED)
                    })
                    .child(files::file_icon_el(&d.name, theme::u(15.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .whitespace_nowrap()
                            .child(d.name.clone()),
                    )
                    .when(errs > 0 || warns > 0, |s| {
                        let (badge_icon, col, count) = if errs > 0 {
                            (IconName::CircleX, theme::DANGER, errs)
                        } else {
                            (IconName::TriangleAlert, theme::WARN, warns)
                        };
                        s.child(
                            h_flex()
                                .flex_none()
                                .gap(px(2.))
                                .text_xs()
                                .text_color(c(col))
                                .child(Icon::new(badge_icon).size(theme::u(11.)))
                                .child(if count > 99 {
                                    "99+".to_string()
                                } else {
                                    count.to_string()
                                }),
                        )
                    })
                    .when(
                        self.settings.show_tab_close_button || Some(ix) == self.active || d.dirty,
                        |el| {
                            el.child(
                                div()
                                    .id(("tab-x", id_hash))
                                    .flex_none()
                                    .size(theme::u(20.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(3.))
                                    .text_color(if d.dirty {
                                        c(theme::ACCENT_TEXT)
                                    } else {
                                        c(theme::FG_MUTED)
                                    })
                                    .hover(|s| {
                                        s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG))
                                    })
                                    .child(if d.dirty { "●" } else { "×" })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.close(ix, window, cx);
                                    })),
                            )
                        },
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.agent.user_nav = Some(std::time::Instant::now());
                        this.activate(ix, window, cx)
                    }))
                    .context_menu({
                        let weak = cx.entity().downgrade();
                        let path = d.path.clone();
                        move |menu, _, _| {
                            let item = |label: &'static str,
                                        f: Box<
                                dyn Fn(&mut Workbench, &mut Window, &mut Context<Workbench>),
                            >| {
                                let weak = weak.clone();
                                PopupMenuItem::new(tr(label)).on_click(move |_, w, cx| {
                                    _ = weak.update(cx, |this, cx| f(this, w, cx));
                                })
                            };
                            let full = path.to_string_lossy().into_owned();
                            let rel_path = full.clone();
                            let reveal = path.clone();
                            menu.item(item(
                                "Close",
                                Box::new(move |this, w, cx| this.close(ix, w, cx)),
                            ))
                            .item(item(
                                "Close Others",
                                Box::new(move |this, w, cx| {
                                    this.close_tabs_where(w, cx, |i, d| i != ix && !d.dirty)
                                }),
                            ))
                            .item(item(
                                "Close to the Right",
                                Box::new(move |this, w, cx| {
                                    this.close_tabs_where(w, cx, |i, d| i > ix && !d.dirty)
                                }),
                            ))
                            .item(item(
                                "Close Saved",
                                Box::new(move |this, w, cx| {
                                    this.close_tabs_where(w, cx, |_, d| !d.dirty)
                                }),
                            ))
                            .item(item(
                                "Close All",
                                Box::new(move |this, w, cx| {
                                    this.close_tabs_where(w, cx, |_, d| !d.dirty)
                                }),
                            ))
                            .separator()
                            .item(item(
                                "Copy Path",
                                Box::new(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(full.clone()))
                                }),
                            ))
                            .item(item(
                                "Copy Relative Path",
                                Box::new(move |this, _, cx| {
                                    let rel = this.rel_display(&rel_path);
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        rel.replace('\\', "/"),
                                    ))
                                }),
                            ))
                            .separator()
                            .item(item(
                                "Reveal in File Explorer",
                                Box::new(move |_, _, cx| cx.reveal_path(&reveal)),
                            ))
                            .item(item(
                                "Go to File...",
                                Box::new(|_, w, cx| w.dispatch_action(Box::new(QuickOpenFile), cx)),
                            ))
                        }
                    });
                if motion {
                    if let Some((op, seq)) = opened_tab {
                        if *op == d.path {
                            return tab
                                .with_animation(
                                    SharedString::from(format!("tab-open-{seq}")),
                                    Animation::new(Duration::from_millis(150))
                                        .with_easing(gpui_kit::ease_out_quint()),
                                    |el, t| el.opacity(0.2 + 0.8 * t),
                                )
                                .into_any_element();
                        }
                    }
                }
                tab.into_any_element()
            })
            .collect();

        div()
            .id("tabs-wrap")
            .relative()
            .w_full()
            .h(theme::u(35.))
            .flex_none()
            .overflow_hidden()
            .bg(c(theme::BG_SIDE))
            .on_hover(cx.listener(|this, entered: &bool, _, cx| {
                if !*entered {
                    this.tab_hover_clear(cx);
                }
            }))
            .child(probe)
            // Bottom hairline sits behind the active tab so BG_EDITOR merges directly into the editor below.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(1.))
                    .bg(c(theme::BORDER)),
            )
            .children(liquid_layer)
            .child(
                h_flex()
                    .id("tabs")
                    .items_end()
                    .size_full()
                    .overflow_x_scroll()
                    .track_scroll(&self.tabs_scroll)
                    .on_scroll(cx.listener(move |this, ev: &ScrollEvent, _, cx| {
                        let d = ev.delta.pixel_delta(px(36.));
                        let delta = if d.x.abs() > px(0.5) {
                            f32::from(d.x)
                        } else {
                            f32::from(d.y)
                        };
                        if delta.abs() < 0.5 {
                            return;
                        }
                        let vw = this.tabs_width.get().max(240.);
                        let max_x = (total_w - vw).max(0.);
                        let cur = (-f32::from(this.tabs_scroll.offset().x)).max(0.);
                        let next = (cur - delta).clamp(0., max_x);
                        if (next - cur).abs() > 0.5 {
                            TAB_SCROLL_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            cx.stop_propagation();
                            this.tabs_scroll.set_offset(point(px(-next), px(0.)));
                            this.tabs_scroll_x.set(next);
                            cx.notify();
                        }
                    }))
                    .when(left_w > 0.5, |h| {
                        h.child(div().flex_none().w(px(left_w)).h_full())
                    })
                    .children(visible_tabs)
                    .when(right_w > 0.5, |h| {
                        h.child(div().flex_none().w(px(right_w)).h_full())
                    }),
            )
    }

    pub(crate) fn close_tabs_where(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        close: impl Fn(usize, &Doc) -> bool,
    ) {
        let active = self
            .active
            .and_then(|a| self.docs.get(a))
            .map(|d| d.path.clone());
        let doomed: Vec<usize> = self
            .docs
            .iter()
            .enumerate()
            .filter(|(i, d)| close(*i, d))
            .map(|(i, _)| i)
            .collect();
        for &i in doomed.iter().rev() {
            let closed = self.docs.remove(i);
            self.scm.diff_requests.remove(&closed.path);
            backup::remove(&closed.path);
            if !closed.read_only {
                self.scm_editor.remove_disk_stamp(&closed.path);
                self.copilot.did_close(&closed.path);
                self.closed_tabs.retain(|p| *p != closed.path);
                self.closed_tabs.push(closed.path);
            }
        }
        let n = self.closed_tabs.len();
        if n > 24 {
            self.closed_tabs.drain(..n - 24);
        }
        self.active = active
            .and_then(|p| self.docs.iter().position(|d| d.path == p))
            .or((!self.docs.is_empty()).then(|| self.docs.len() - 1));
        match self.active {
            Some(a) => self.activate(a, window, cx),
            None => {
                self.cancel_scm_editor_diff();
                self.sync_scm_editor_watches(cx);
                self.focus.focus(window, cx);
                cx.notify();
            }
        }
        self.save_session(cx);
    }

    fn render_editor_header(&self, ix: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let d = &self.docs[ix];
        let run_btn = self.render_editor_run_button(ix, cx);
        let tools: AnyElement = if d.image.is_some() {
            self.render_image_tools(ix, cx)
        } else if d.flux.is_some() {
            h_flex()
                .gap_1()
                .items_center()
                .when_some(run_btn, |h, b| h.child(b))
                .when(d.flux_source, |h| h.child(self.wrap_button(ix, cx)))
                .child(self.render_flux_bar(ix, cx))
                .into_any_element()
        } else if d.diff.as_ref().is_some_and(|x| !x.source) {
            div().into_any_element()
        } else if let Some(b) = run_btn {
            h_flex()
                .gap_1()
                .items_center()
                .child(b)
                .child(self.wrap_button(ix, cx))
                .into_any_element()
        } else {
            self.wrap_button(ix, cx)
        };
        h_flex()
            .h(theme::u(28.))
            .flex_none()
            .pr_2()
            .gap_2()
            .child(div().flex_1().min_w_0().overflow_hidden().when(
                self.settings.show_breadcrumbs && !self.settings.compact_mode,
                |el| el.child(self.render_breadcrumbs(ix)),
            ))
            .child(tools)
    }

    fn render_editor_run_button(&self, ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.docs.get(ix)?;
        d.runnable_runtime?;
        if d.read_only || d.image.is_some() || d.nbt_format.is_some() || d.diff.is_some() {
            return None;
        }
        let running = self.out_proc.is_some() && self.ext.running.is_none();
        let name = d.name.clone();
        if running {
            let tip: SharedString = crate::trf!("Stop {f} (Shift+F5)"; f => name).into();
            return Some(
                h_flex()
                    .id("hdr-run")
                    .flex_none()
                    .h(theme::u(22.))
                    .px_1p5()
                    .gap_1()
                    .items_center()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .bg(c(theme::DANGER).opacity(0.14))
                    .text_color(c(theme::DANGER))
                    .hover(|s| s.bg(c(theme::DANGER).opacity(0.24)))
                    .active(|s| s.opacity(0.85))
                    .tooltip(move |w, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                    })
                    .on_click(cx.listener(|this, _, w, cx| this.on_stop_run(&StopRun, w, cx)))
                    .child(Icon::new(IconName::Square).size(theme::u(11.)))
                    .child(tr("Stop"))
                    .into_any_element(),
            );
        }
        let tip: SharedString = crate::trf!("Run {f} (F5)"; f => name).into();
        Some(
            h_flex()
                .id("hdr-run")
                .flex_none()
                .h(theme::u(22.))
                .px_1p5()
                .gap_1()
                .items_center()
                .rounded(px(4.))
                .cursor_pointer()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(theme::GREEN))
                .hover(|s| s.bg(c(theme::BG_HOVER)))
                .active(|s| s.bg(c(theme::BG_ELEVATED)))
                .tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                })
                .on_click(cx.listener(|this, _, w, cx| this.on_run_file(&RunFile, w, cx)))
                .child(Icon::new(IconName::Play).size(theme::u(12.)))
                .child(tr("Run"))
                .into_any_element(),
        )
    }

    fn wrap_button(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let on = self.docs[ix].wraps(self.settings.word_wrap);
        ui::tool_button("hdr-wrap", gpui_kit::assets::IconName::TextWrap, on)
            .tooltip(move |w, cx| {
                gpui_kit::component::tooltip::Tooltip::new(if on {
                    tr("Word wrap is on for this file (Alt+Z)")
                } else {
                    tr("Wrap long lines in this file (Alt+Z)")
                })
                .build(w, cx)
            })
            .on_click(cx.listener(|this, _, w, cx| this.toggle_wrap(w, cx)))
            .into_any_element()
    }

    fn render_breadcrumbs(&self, ix: usize) -> impl IntoElement {
        let d = &self.docs[ix];
        let shown = self.rel_display(&d.path.to_string_lossy());
        let rel = if shown == d.path.to_string_lossy() {
            PathBuf::from(d.name.as_ref())
        } else {
            PathBuf::from(shown)
        };
        let parts: Vec<String> = rel
            .components()
            .map(|p| p.as_os_str().to_string_lossy().into_owned())
            .collect();
        let last = parts.len().saturating_sub(1);
        h_flex()
            .h(theme::u(22.))
            .px_3()
            .gap_1()
            .flex_none()
            .text_xs()
            .text_color(c(theme::FG_MUTED))
            .children(parts.into_iter().enumerate().flat_map(move |(i, p)| {
                let sep = (i > 0).then(|| {
                    div()
                        .text_color(c(theme::FG_DIM))
                        .child("›")
                        .into_any_element()
                });
                let name = div()
                    .when(i == last, |d| d.text_color(c(theme::FG)))
                    .child(p)
                    .into_any_element();
                sep.into_iter().chain(std::iter::once(name))
            }))
    }

    fn render_editor_area(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.settings_open {
            return self.render_settings(window, cx);
        }
        if self.wiztree.page {
            return self.render_wiztree(window, cx);
        }
        if self.mcbe.page {
            return self.render_mcbe_page(window, cx);
        }
        if let Some(id) = self.ext.page.clone() {
            return self.render_ext_page(&id, cx);
        }
        if let Some(page) = &self.whats_new {
            return self.render_whats_new(page, cx);
        }
        let motion = !cx.reduce_motion();
        let backdrop = theme::has_backdrop() || crate::scene::active();
        let (had, mut gen) = self.wash.get();
        if had != self.active.is_some() {
            gen += 1;
            self.wash.set((self.active.is_some(), gen));
        }
        let wash_layer = |fade_in: bool| {
            let layer = div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(theme::editor_wash());
            if gen == 0 || !motion {
                return layer.when(!fade_in, |d| d.opacity(0.)).into_any_element();
            }
            layer
                .with_animation(
                    SharedString::from(format!("wash-{gen}")),
                    Animation::new(std::time::Duration::from_millis(if fade_in {
                        260
                    } else {
                        320
                    }))
                    .with_easing(gpui_kit::ease_in_out),
                    move |d, t| d.opacity(if fade_in { t } else { 1. - t }),
                )
                .into_any_element()
        };
        match self.active {
            Some(ix) => {
                let jump_seq = self
                    .file_jump_anim
                    .as_ref()
                    .filter(|(p, _)| *p == self.docs[ix].path)
                    .map(|(_, s)| *s);
                let accent = c(theme::ACCENT);
                let body: AnyElement = if self.docs[ix].image.is_some() {
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(self.render_image(ix, window, cx))
                        .into_any_element()
                } else if self.docs[ix].diff.as_ref().is_some_and(|d| !d.source) {
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(self.render_diff_doc(ix, cx))
                        .into_any_element()
                } else if self.docs[ix].flux.is_some() && !self.docs[ix].flux_source {
                    let weak = cx.entity().downgrade();
                    match self.docs[ix].flux.as_ref() {
                        Some(flux) => {
                            let view = flux.render(move |cx| {
                                _ = weak.update(cx, |_, cx| cx.notify());
                            });
                            div().flex_1().min_h_0().child(view).into_any_element()
                        }
                        None => div().flex_1().min_h_0().into_any_element(),
                    }
                } else if let Some(ed) = self.docs[ix].editor.as_ref() {
                    let mono_font = theme::resolve_mono_font(&self.settings.font_family, cx);
                    div()
                        .flex_1()
                        .min_h_0()
                        .relative()
                        .when(
                            self.docs[ix].scm_preview.is_some() && self.docs[ix].scm_diff.is_some(),
                            |pane| pane.key_context("ScmHunkPreview"),
                        )
                        .child(
                            Editor::new(ed)
                                .bordered(false)
                                .p_0()
                                .h_full()
                                .font_family(mono_font)
                                .text_size(px(self.settings.font_size))
                                .line_height(relative(
                                    self.settings.editor_line_height.clamp(1.0, 2.5),
                                )),
                        )
                        .child(self.smooth_scroll_layer(ScrollTarget::Editor(ed.clone()), cx))
                        .when_some(
                            self.render_scm_hunk_preview(ix, window, cx),
                            |pane, preview| pane.child(preview),
                        )
                        .into_any_element()
                } else {
                    let msg = if self.docs[ix].loading {
                        tr("Loading file…")
                    } else {
                        tr("Opening file…")
                    };
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_sm()
                        .text_color(c(theme::FG_MUTED))
                        .child(msg)
                        .into_any_element()
                };
                let animated_body: AnyElement = if self.switch_fast || !motion {
                    body
                } else {
                    let seq = self.tab_switch_seq;
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .child(body)
                        .with_animation(
                            SharedString::from(format!("doc-in-{seq}")),
                            Animation::new(Duration::from_millis(200))
                                .with_easing(gpui_kit::ease_out_quint()),
                            |el, t| el.opacity(0.32 + 0.68 * t).mt(px((1. - t) * 5.)),
                        )
                        .into_any_element()
                };
                v_flex()
                    .relative()
                    .size_full()
                    .when(!backdrop, |v| v.bg(theme::editor_wash()))
                    .when(backdrop, |v| v.child(wash_layer(true)))
                    .child(self.render_tabs(cx))
                    .child(self.render_editor_header(ix, cx))
                    .when_some(self.docs[ix].banner.clone(), |v, b| {
                        v.child(
                            h_flex()
                                .flex_none()
                                .mx_3()
                                .mb_1()
                                .px_2()
                                .py_1()
                                .gap_2()
                                .rounded(px(4.))
                                .bg(c(theme::BG_ELEVATED))
                                .text_xs()
                                .text_color(c(theme::FG_MUTED))
                                .child(
                                    Icon::new(if self.docs[ix].read_only {
                                        IconName::Eye
                                    } else {
                                        IconName::Info
                                    })
                                    .small()
                                    .text_color(c(theme::FG_DIM)),
                                )
                                .child(div().min_w_0().truncate().child(b)),
                        )
                    })
                    .child(animated_body)
                    .when_some(jump_seq.filter(|_| motion), |v, seq| {
                        v.child(
                            div()
                                .absolute()
                                .top(theme::u(35.))
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .border_2()
                                .rounded(px(2.))
                                .with_animation(
                                    SharedString::from(format!("doc-jump-{seq}")),
                                    Animation::new(Duration::from_millis(420))
                                        .with_easing(gpui_kit::ease_out_quint()),
                                    move |el, t| {
                                        el.border_color(accent.opacity((1. - t) * 0.55))
                                            .bg(accent.opacity((1. - t) * 0.06))
                                    },
                                ),
                        )
                    })
                    .into_any_element()
            }
            None if self.welcome_w.get() < 230. => div()
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .when(!backdrop, |d| d.bg(theme::editor_wash()))
                .when(backdrop, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .bg(theme::welcome_tint()),
                    )
                    .child(wash_layer(false))
                })
                .child(self.welcome_probe(cx))
                .when(self.welcome_w.get() >= 84., |d| {
                    d.child(ui::tavryne_mark(48.))
                })
                .into_any_element(),
            None => v_flex()
                .id("welcome")
                .relative()
                .size_full()
                .overflow_y_scroll()
                .when(!backdrop, |d| d.bg(theme::editor_wash()))
                .when(backdrop, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .bg(theme::welcome_tint()),
                    )
                    .child(wash_layer(false))
                })
                .child(self.welcome_probe(cx))
                .child(
                    v_flex()
                        .flex_none()
                        .w_full()
                        .min_h(relative(1.))
                        .px_4()
                        .py_6()
                        .items_center()
                        .justify_center()
                        .gap_5()
                        .child(
                            v_flex()
                                .w_full()
                                .max_w(theme::u(420.))
                                .items_center()
                                .gap_1()
                                .child(div().mb_4().child(ui::tavryne_mark(72.)))
                                .child(
                                    div()
                                        .max_w_full()
                                        .truncate()
                                        .text_size(theme::u(32.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(theme::FG_STRONG))
                                        .child(tr("Tavryne Code")),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .text_center()
                                        .text_sm()
                                        .text_color(c(theme::FG_MUTED))
                                        .child(tr(
                                            "A native code editor that runs as one process.",
                                        )),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_wrap()
                                .justify_center()
                                .gap_2()
                                .child(self.action_button(
                                    "w-open-folder",
                                    tr("Open folder"),
                                    ui::Kind::Primary,
                                    cx,
                                    |this, w, cx| this.on_open_folder(&OpenFolder, w, cx),
                                ))
                                .child(self.action_button(
                                    "w-open-file",
                                    tr("Open file"),
                                    ui::Kind::Plain,
                                    cx,
                                    |this, w, cx| this.on_open_file(&OpenFile, w, cx),
                                )),
                        )
                        .child(
                            v_flex()
                                .w_full()
                                .max_w(theme::u(320.))
                                .gap_2()
                                .pt_2()
                                .child(shortcut(
                                    tr("Find in files"),
                                    if cfg!(target_os = "macos") {
                                        "Cmd+Shift+F"
                                    } else {
                                        "Ctrl+Shift+F"
                                    },
                                ))
                                .child(shortcut(tr("Toggle terminal"), "Ctrl+`"))
                                .child(shortcut(tr("Run file"), "F5"))
                                .child(shortcut(
                                    tr("AI agent"),
                                    if cfg!(target_os = "macos") {
                                        "Cmd+L"
                                    } else {
                                        "Ctrl+L"
                                    },
                                ))
                                .child(shortcut(
                                    tr("Next color theme"),
                                    if cfg!(target_os = "macos") {
                                        "Cmd+K Cmd+T"
                                    } else {
                                        "Ctrl+K Ctrl+T"
                                    },
                                ))
                                .child(shortcut(
                                    tr("Extensions"),
                                    if cfg!(target_os = "macos") {
                                        "Cmd+Shift+X"
                                    } else {
                                        "Ctrl+Shift+X"
                                    },
                                ))
                                .child(shortcut(
                                    tr("Settings"),
                                    if cfg!(target_os = "macos") {
                                        "Cmd+,"
                                    } else {
                                        "Ctrl+,"
                                    },
                                )),
                        ),
                )
                .into_any_element(),
        }
    }

    fn welcome_probe(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let cell = self.welcome_w.clone();
        let eid = cx.entity_id();
        canvas(
            move |b, _, cx| {
                let w = f32::from(b.size.width);
                let was = cell.replace(w);
                let side = |v: f32| (v < 84., v < 230.);
                if side(was) != side(w) {
                    cx.defer(move |cx| cx.notify(eid));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn render_status_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp_w = f32::from(window.viewport_size().width);
        let wide = vp_w >= 820.;
        let medium = vp_w >= 640.;
        let (pos, lang) = match self.active {
            Some(ix) if self.docs[ix].image.is_some() => {
                let im = self.docs[ix].image.as_ref().unwrap();
                (
                    im.size
                        .map(|(w, h)| format!("{w} × {h}"))
                        .unwrap_or_default(),
                    "Image",
                )
            }
            Some(ix) => {
                let d = &self.docs[ix];
                let p = d.cursor_position(cx);
                (
                    crate::trf!("Ln {0}, Col {1}"; 0 => p.line + 1, 1 => p.character + 1),
                    d.label,
                )
            }
            None => (String::new(), ""),
        };
        let is_image = self
            .active
            .is_some_and(|a| self.docs[a].image.is_some() || self.docs[a].read_only);
        let crlf = self
            .active
            .filter(|_| !is_image)
            .map(|a| if self.docs[a].crlf { "CRLF" } else { "LF" })
            .unwrap_or("");
        let running = self.out_proc.is_some() || self.terms.iter().any(|t| t.proc.is_some());
        let code_errs: usize = self.docs.iter().map(|d| d.error_count).sum();
        let code_warns: usize = self.docs.iter().map(|d| d.warn_count).sum();
        let total_errs = self.problems.len() + code_errs;
        let seg = |s: SharedString| {
            div()
                .flex_none()
                .whitespace_nowrap()
                .h_full()
                .px_2()
                .flex()
                .items_center()
                .child(s)
        };
        let folder = self
            .root
            .as_deref()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned());
        h_flex()
            .h(theme::u(24.))
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .flex_none()
            .bg(c(theme::BG_TITLE))
            .border_t_1()
            .border_color(c(theme::BORDER))
            .text_xs()
            .text_color(c(theme::FG_MUTED))
            .when_some(folder.filter(|_| medium), |h, f| {
                h.child(
                    div()
                        .flex_none()
                        .max_w(theme::u(140.))
                        .truncate()
                        .h_full()
                        .pl_3()
                        .pr_2()
                        .flex()
                        .items_center()
                        .text_color(c(theme::FG))
                        .child(f),
                )
            })
            .when_some(
                self.wsl
                    .as_ref()
                    .map(|w| w.distro.clone())
                    .filter(|_| medium),
                |h, d| {
                    h.child(
                        h_flex()
                            .id("sb-wsl")
                            .flex_none()
                            .whitespace_nowrap()
                            .h_full()
                            .px_2()
                            .gap_1()
                            .text_color(c(theme::ACCENT_TEXT))
                            .child(format!("WSL: {d}")),
                    )
                },
            )
            .when(!self.restricted_roots().is_empty(), |h| {
                h.child(
                    h_flex()
                        .id("sb-restricted")
                        .flex_none()
                        .whitespace_nowrap()
                        .h_full()
                        .px_2()
                        .cursor_pointer()
                        .text_color(c(theme::WARN))
                        .hover(|s| s.bg(c(theme::BG_HOVER)))
                        .child(tr("Restricted Mode"))
                        .on_click(
                            cx.listener(|this, _, _, cx| this.reveal_view(SideView::Explorer, cx)),
                        ),
                )
            })
            .when_some(
                self.scm
                    .status
                    .branch
                    .clone()
                    .filter(|_| self.scm.repo.is_some()),
                |h, b| {
                    let st = &self.scm.status;
                    let dirty = if st.count() > 0 { "*" } else { "" };
                    let sync = match &st.upstream {
                        None => tr("Publish Branch").to_string(),
                        Some(_) if !st.upstream_available => tr("Upstream unavailable").to_string(),
                        Some(_) => format!("{}↓ {}↑", st.behind, st.ahead),
                    };
                    h.child(
                        h_flex()
                            .id("sb-branch")
                            .flex_none()
                            .max_w(theme::u(140.))
                            .h_full()
                            .px_2()
                            .gap_1()
                            .cursor_pointer()
                            .hover(|s| s.bg(c(theme::BG_HOVER)))
                            .child(
                                Icon::new(gpui_kit::assets::IconName::GitBranch)
                                    .flex_none()
                                    .size(theme::u(13.)),
                            )
                            .child(div().min_w_0().truncate().child(format!("{b}{dirty}")))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.on_scm_checkout(&ScmCheckout, w, cx)
                            })),
                    )
                    .when(st.branch.is_some() && st.head.is_some(), |h| {
                        h.child(
                            h_flex()
                                .id("sb-sync")
                                .flex_none()
                                .whitespace_nowrap()
                                .h_full()
                                .px_2()
                                .gap_1()
                                .when(!self.scm.is_busy(), |h| {
                                    h.cursor_pointer().hover(|s| s.bg(c(theme::BG_HOVER)))
                                })
                                .child(
                                    Icon::new(if st.upstream.is_some() {
                                        gpui_kit::assets::IconName::RefreshCcw
                                    } else {
                                        gpui_kit::assets::IconName::CloudUpload
                                    })
                                    .flex_none()
                                    .size(theme::u(13.)),
                                )
                                .child(if self.scm.is_busy() {
                                    "…".to_string()
                                } else {
                                    sync
                                })
                                .when(!self.scm.is_busy(), |h| {
                                    h.on_click(cx.listener(|this, _, w, cx| {
                                        this.on_scm_sync(&ScmSync, w, cx)
                                    }))
                                }),
                        )
                    })
                },
            )
            .when(running, |h| {
                h.child(
                    h_flex()
                        .id("sb-running")
                        .flex_none()
                        .whitespace_nowrap()
                        .h_full()
                        .px_2()
                        .gap_1()
                        .cursor_pointer()
                        .text_color(c(theme::GREEN))
                        .hover(|s| s.bg(c(theme::BG_HOVER)))
                        .child(
                            div()
                                .flex_none()
                                .size(px(6.))
                                .rounded_full()
                                .bg(c(theme::GREEN)),
                        )
                        .child(tr("Running"))
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.on_toggle_terminal(&ToggleTerminal, w, cx)
                        })),
                )
            })
            .children({
                let live_servers = self.local_servers.snapshot_running();
                (!live_servers.is_empty()).then(|| {
                    let count = live_servers.len();
                    let first = &live_servers[0];
                    let primary_url = first.urls.first().cloned();
                    let short_host = primary_url
                        .as_deref()
                        .map(|u| {
                            u.trim_start_matches("http://")
                                .trim_start_matches("https://")
                                .to_string()
                        })
                        .unwrap_or_else(|| first.name.clone());
                    let label = if count > 1 {
                        format!("{short_host} (+{})", count - 1)
                    } else {
                        short_host
                    };
                    let tip: SharedString = live_servers
                        .iter()
                        .map(|s| {
                            if let Some(u) = s.urls.first() {
                                format!("{} ({u})", s.name)
                            } else {
                                format!("{} (PID {})", s.name, s.pid)
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                        .into();
                    let open_url = primary_url.clone();
                    h_flex()
                        .id("sb-local-servers")
                        .flex_none()
                        .h_full()
                        .items_center()
                        .gap_0p5()
                        .pl_2()
                        .pr_1()
                        .text_color(c(theme::GREEN))
                        .child(
                            h_flex()
                                .id("sb-local-open")
                                .h_full()
                                .items_center()
                                .gap_1()
                                .px_1()
                                .rounded(px(3.))
                                .when(open_url.is_some(), |d| {
                                    d.cursor_pointer().hover(|s| s.bg(c(theme::BG_HOVER)))
                                })
                                .tooltip(move |w, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(tip.clone())
                                        .build(w, cx)
                                })
                                .when_some(open_url, |d, u| {
                                    d.on_click(move |_, _, cx| {
                                        crate::smart_link::open_in_browser(&u, cx);
                                    })
                                })
                                .child(
                                    div()
                                        .flex_none()
                                        .size(px(6.))
                                        .rounded_full()
                                        .bg(c(theme::GREEN)),
                                )
                                .child(div().whitespace_nowrap().child(label)),
                        )
                        .child(
                            div()
                                .id("sb-local-stop")
                                .flex_none()
                                .size(theme::u(18.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(3.))
                                .cursor_pointer()
                                .text_color(c(theme::FG_MUTED))
                                .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::DANGER)))
                                .tooltip(|w, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(tr(
                                        "Stop local servers",
                                    ))
                                    .build(w, cx)
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.local_servers.stop_all();
                                    cx.notify();
                                }))
                                .child(Icon::new(IconName::Square).size(theme::u(10.))),
                        )
                })
            })
            .when(total_errs > 0 || code_warns > 0, |h| {
                h.child(
                    h_flex()
                        .id("sb-problems")
                        .flex_none()
                        .whitespace_nowrap()
                        .h_full()
                        .px_2()
                        .gap_1p5()
                        .cursor_pointer()
                        .hover(|s| s.bg(c(theme::BG_HOVER)))
                        .tooltip(|w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tr(
                                "Show Problems (Ctrl+Shift+M)",
                            ))
                            .build(w, cx)
                        })
                        .when(total_errs > 0, |r| {
                            r.child(
                                h_flex()
                                    .gap_1()
                                    .text_color(c(theme::DANGER))
                                    .child(
                                        Icon::new(IconName::CircleX)
                                            .flex_none()
                                            .size(theme::u(13.)),
                                    )
                                    .child(total_errs.to_string()),
                            )
                        })
                        .when(code_warns > 0, |r| {
                            r.child(
                                h_flex()
                                    .gap_1()
                                    .text_color(c(theme::WARN))
                                    .child(
                                        Icon::new(IconName::TriangleAlert)
                                            .flex_none()
                                            .size(theme::u(13.)),
                                    )
                                    .child(code_warns.to_string()),
                            )
                        })
                        .on_click(cx.listener(|this, _, w, cx| {
                            this.on_show_problems(&ShowProblems, w, cx)
                        })),
                )
            })
            .child(
                div()
                    .px_2()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(c(theme::FG))
                    .child(self.status.clone()),
            )
            .when(wide && !self.ext_host.status_bar.is_empty(), |h| {
                h.children(
                    self.ext_host
                        .status_bar
                        .iter()
                        .take(4)
                        .enumerate()
                        .map(|(i, item)| {
                            let tip = item.tooltip.clone();
                            let cmd = item.command.clone();
                            let clickable = cmd.is_some();
                            let mut seg_el = div()
                                .id(("sb-vsc", i))
                                .flex_none()
                                .max_w(theme::u(140.))
                                .truncate()
                                .h_full()
                                .px_2()
                                .flex()
                                .items_center()
                                .child(item.text.clone());
                            if clickable {
                                seg_el =
                                    seg_el.cursor_pointer().hover(|s| s.bg(c(theme::BG_HOVER)));
                            }
                            if !tip.is_empty() {
                                seg_el = seg_el.tooltip(move |w, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(tip.clone())
                                        .build(w, cx)
                                });
                            }
                            if let Some(cmd_id) = cmd {
                                seg_el = seg_el.on_click(cx.listener(move |this, _, w, cx| {
                                    this.execute_ext_command(&cmd_id, Vec::new(), w, cx);
                                }));
                            }
                            seg_el
                        }),
                )
            })
            .child(self.render_agent_hint(!medium, cx))
            .when(!pos.is_empty(), |h| {
                h.when(wide, |h| h.child(self.render_copilot_hint(cx)))
                    .child(seg(pos.into()))
                    .when(wide && !is_image, |h| {
                        h.child(seg(crlf.into())).child(seg("UTF-8".into()))
                    })
                    .when(medium, |h| h.child(seg(lang.into())))
            })
            .child(self.render_theme_button(cx))
    }
}

pub(crate) fn fit_columns(total: f32, side: Option<f32>, agent: Option<f32>) -> (f32, f32) {
    const BAR: f32 = 40. + 8.; // activity bar and the two drag handles
    const EDITOR: f32 = 320.;
    const SIDE_MIN: f32 = 170.;
    const AGENT_MIN: f32 = 260.;
    let room = (total - BAR - EDITOR).max(0.);
    let (mut s, mut a) = (side.unwrap_or(0.), agent.unwrap_or(0.));
    if s + a > room {
        if side.is_some() {
            s = (room - a).max(SIDE_MIN).min(s);
        }
        if s + a > room && agent.is_some() {
            a = (room - s).max(AGENT_MIN).min(a);
        }
        if s + a > room {
            let all = (total - BAR).max(0.);
            let parts = 1. + side.is_some() as u8 as f32 + agent.is_some() as u8 as f32;
            let each = all / parts;
            if side.is_some() {
                s = s.min(each);
            }
            if agent.is_some() {
                a = a.min(each);
            }
        }
    }
    (s, a)
}

pub(crate) fn tool_button(
    id: &'static str,
    icon: IconName,
    tip: &'static str,
    cx: &mut Context<Workbench>,
    f: impl Fn(&mut Workbench, &mut Window, &mut Context<Workbench>) + 'static,
) -> impl IntoElement {
    Button::new(id)
        .icon(icon)
        .ghost()
        .xsmall()
        .tooltip(tip)
        .on_click(cx.listener(move |this, _, w, cx| f(this, w, cx)))
}

fn shortcut(label: &'static str, keys: &'static str) -> impl IntoElement {
    h_flex()
        .w_full()
        .gap_2()
        .text_sm()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(c(theme::FG_MUTED))
                .child(label),
        )
        .children(keys.split(['+', ' ']).map(|k| {
            div()
                .flex_none()
                .px_2()
                .rounded(px(3.))
                .text_xs()
                .bg(c(theme::BG_ELEVATED))
                .border_1()
                .border_color(c(theme::BORDER_STRONG))
                .text_color(c(theme::FG_STRONG))
                .child(k)
        }))
}

fn human_size(b: u64) -> String {
    match b {
        0..=1023 => format!("{b} B"),
        1024..=1_048_575 => format!("{:.0} KB", b as f64 / 1024.),
        _ => format!("{:.1} MB", b as f64 / 1_048_576.),
    }
}

fn clip(e: AnyElement) -> AnyElement {
    div()
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .child(e)
        .into_any_element()
}

const MAX_LINES: usize = 10_000;

pub(crate) fn push_line(lines: &mut Vec<Line>, text: &str, kind: LineKind) {
    close_line(lines);
    lines.push(Line::new(text, kind));
    trim(lines);
}

pub(crate) fn close_line(lines: &mut [Line]) {
    if let Some(l) = lines.last_mut() {
        l.open = false;
    }
}

pub(crate) fn push_text(lines: &mut Vec<Line>, text: &str, err: bool) {
    let clean = crate::proc::strip_ansi(text);
    let mut parts = clean.split('\n').peekable();
    while let Some(part) = parts.next() {
        let last_piece = parts.peek().is_none();
        match lines.last_mut() {
            Some(l) if l.open && l.err == err => {
                l.text = format!("{}{}", l.text, part).into();
            }
            _ if part.is_empty() && last_piece => break,
            _ => {
                let mut l = Line::new(part, LineKind::Normal);
                l.open = true;
                l.err = err;
                lines.push(l);
            }
        }
        retag_last(lines);
        if !last_piece {
            close_line(lines);
        }
    }
    trim(lines);
}

/// Writes PTY output the way a terminal would: `\r`, backspace, tabs and
/// erase-line edit the open last line instead of being appended to it.
/// Returns the bytes used; the rest is an unfinished escape for the next chunk.
pub(crate) fn push_text_ansi(
    lines: &mut Vec<Line>,
    text: &str,
    err: bool,
    ansi: &mut crate::term::AnsiState,
) -> usize {
    use crate::term::TtyOp;
    let mut cur: Option<TtyLine> = None;
    let used = crate::term::parse_tty(text, ansi, |op, st| match op {
        TtyOp::Newline => cur
            .take()
            .unwrap_or_else(|| TtyLine::load(lines, err))
            .store(lines, false),
        TtyOp::ClearScreen => {
            cur = None;
            // `clear` inside a shell wipes this run's output, never earlier commands.
            let keep = lines
                .iter()
                .rposition(|l| l.kind == LineKind::Cmd)
                .map_or(0, |i| i + 1);
            lines.truncate(keep);
        }
        op => cur
            .get_or_insert_with(|| TtyLine::load(lines, err))
            .apply(op, st),
    });
    if let Some(line) = cur {
        line.store(lines, true);
    }
    trim(lines);
    used
}

/// The open last line as cells while a chunk of PTY output edits it.
struct TtyLine {
    cells: Vec<(char, Option<(crate::term::AnsiColor, bool)>)>,
    col: usize,
    err: bool,
    existed: bool,
}

impl TtyLine {
    fn load(lines: &[Line], err: bool) -> Self {
        let Some(l) = lines.last().filter(|l| l.open && l.err == err) else {
            return Self {
                cells: Vec::new(),
                col: 0,
                err,
                existed: false,
            };
        };
        let spans = l.spans.as_deref().unwrap_or_default();
        let cells: Vec<_> = l
            .text
            .char_indices()
            .map(|(b, ch)| {
                let span = spans.iter().find(|s| s.start <= b && b < s.end);
                (ch, span.map(|s| (s.color, s.bold)))
            })
            .collect();
        Self {
            col: l.cursor.unwrap_or(cells.len()),
            cells,
            err,
            existed: true,
        }
    }

    fn apply(&mut self, op: crate::term::TtyOp, st: crate::term::AnsiState) {
        use crate::term::TtyOp;
        let len = self.cells.len();
        let last = crate::term::TTY_COLS as usize - 1;
        match op {
            TtyOp::Char(ch) => {
                let style = (!st.is_plain()).then(|| (st.effective_color(), st.bold));
                if self.col < len {
                    self.cells[self.col] = (ch, style);
                } else {
                    self.cells.resize(self.col, (' ', None));
                    self.cells.push((ch, style));
                }
                self.col += 1;
            }
            TtyOp::Return => self.col = 0,
            TtyOp::Tab => self.col = (self.col / 8 + 1) * 8,
            TtyOp::Left(n) => self.col = self.col.saturating_sub(n),
            TtyOp::Right(n) => self.col = (self.col + n).min(last.max(self.col)),
            TtyOp::Column(n) => self.col = n.min(last),
            TtyOp::Erase(0) => self.cells.truncate(self.col),
            TtyOp::Erase(1) => self.cells[..(self.col + 1).min(len)].fill((' ', None)),
            TtyOp::Erase(_) => self.cells.clear(),
            TtyOp::Delete(n) if self.col < len => {
                self.cells.drain(self.col..(self.col + n).min(len));
            }
            TtyOp::Insert(n) if self.col < len => {
                self.cells
                    .splice(self.col..self.col, std::iter::repeat_n((' ', None), n));
            }
            _ => {}
        }
    }

    fn store(self, lines: &mut Vec<Line>, open: bool) {
        if !self.existed {
            // A lone `\r` or colour reset must not leave an empty row behind.
            if open && self.cells.is_empty() {
                return;
            }
            let mut l = Line::new("", LineKind::Normal);
            l.err = self.err;
            lines.push(l);
        }
        let mut text = String::with_capacity(self.cells.len());
        let mut spans: Vec<crate::term::AnsiSpan> = Vec::new();
        for &(ch, style) in &self.cells {
            let start = text.len();
            text.push(ch);
            let Some((color, bold)) = style else { continue };
            match spans.last_mut() {
                Some(s) if s.end == start && s.color == color && s.bold == bold => {
                    s.end = text.len()
                }
                _ => spans.push(crate::term::AnsiSpan {
                    start,
                    end: text.len(),
                    color,
                    bold,
                }),
            }
        }
        let l = lines.last_mut().expect("line pushed above");
        l.text = text.into();
        l.spans = (!spans.is_empty()).then_some(spans);
        l.open = open;
        l.cursor = (open && self.col != self.cells.len()).then_some(self.col);
        retag_last(lines);
    }
}

fn retag_last(lines: &mut [Line]) {
    let n = lines.len();
    let prev = (n >= 2).then(|| lines[n - 2].kind);
    let Some(l) = lines.last_mut() else { return };
    l.kind = crate::term::classify(&l.text, l.err, prev);
    l.link = match l.kind {
        LineKind::Frame => crate::term::parse_frame(&l.text)
            .map(|(p, n, _)| (p.into(), n, 0))
            .or_else(|| crate::term::parse_path_loc(&l.text).map(|(p, n, c)| (p.into(), n, c))),
        LineKind::Blank | LineKind::Cmd | LineKind::Status | LineKind::Fixed => None,
        _ => crate::term::parse_path_loc(&l.text).map(|(p, n, c)| (p.into(), n, c)),
    };
}

fn trim(lines: &mut Vec<Line>) {
    if lines.len() > MAX_LINES {
        lines.drain(..lines.len() - MAX_LINES);
    }
}

impl Focusable for Workbench {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if crate::boot::pending() {
            crate::boot::mark("workbench render");
            window.on_next_frame(|_, _| {
                crate::boot::mark("first frame drawn");
                crate::boot::flush();
            });
        }
        if self.status != self.status_seen {
            self.status_seen = self.status.clone();
            if !self.status.is_empty() {
                let shown = self.status.clone();
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(6))
                        .await;
                    _ = this.update(cx, |this, cx| {
                        if this.status == shown {
                            this.status = SharedString::default();
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        if !self.agent.follow_q.is_empty() {
            self.apply_agent_follow(window, cx);
        }
        if !self.agent.reloads.is_empty() {
            self.apply_agent_reloads(window, cx);
        }
        if !self.agent.ask_clear.is_empty() {
            self.apply_ask_clear(window, cx);
        }
        if self.scm.clear_message {
            self.scm.clear_message = false;
            self.scm.msg_non_empty = false;
            self.scm
                .message
                .update(cx, |s, cx| s.set_value("", window, cx));
        }
        window.set_rem_size(theme::rem());
        apply_glass(window);
        if self.sidebar_open {
            self.side_closing = None;
        }
        if self.right_dock_on() {
            self.right_closing = None;
        }
        if self.panel_open {
            self.panel_closing = None;
        }
        let motion = !cx.reduce_motion();
        let next_slot = self.primary_ab_slot();
        if !motion {
            if let Some(slot) = next_slot {
                let mut ab = self.ab_liq.borrow_mut();
                ab.active_ix = Some(slot);
            }
        }
        let (prev_view, _, mut view_seq) = self.side_view_anim.get();
        if prev_view != self.view {
            let view_dir = if self.side_view_slot(self.view) >= self.side_view_slot(prev_view) {
                1
            } else {
                -1
            };
            view_seq = view_seq.wrapping_add(1);
            self.side_view_anim.set((self.view, view_dir, view_seq));
        }

        let full = self.agent_docked_visible() && self.agent_full && !self.settings_open;
        let side_visible = self.sidebar_open || self.side_closing.is_some();
        let right_on = self.right_dock_on() && !full && !self.settings_open;
        let right_close = (!right_on && !full && !self.settings_open && motion)
            .then_some(self.right_closing)
            .flatten();
        let right_visible = right_on || right_close.is_some();
        self.wv_frame_seq = self.wv_frame_seq.wrapping_add(1);
        let wv_frame_seq = self.wv_frame_seq;
        let preview_blocked = {
            #[cfg(feature = "embedded-preview")]
            {
                self.preview_ask
            }
            #[cfg(not(feature = "embedded-preview"))]
            {
                false
            }
        };
        let ext_wv_blocked = self.ink.borrow().draw
            || self.settings_open
            || self.quick.open
            || self.theme_menu
            || self.menubar.open_index().is_some()
            || self.agent.show_options
            || self.agent.lightbox.is_some()
            || self.workspace.ask.is_some()
            || self.workspace.ask_closing.is_some()
            || self.whats_new.is_some()
            || full
            || self.side_closing.is_some()
            || self.right_closing.is_some()
            || preview_blocked;
        self.native_webviews.begin_frame(
            wv_frame_seq,
            ext_wv_blocked,
            theme::palette().side,
            crate::wintitle::capture_main_hwnd(),
        );
        let panel_visible = self.panel_open || (motion && self.panel_closing.is_some());
        let editor_full_page = self.wiztree.page
            || self.mcbe.page
            || self.ext.page.is_some()
            || self.whats_new.is_some();
        let vis = compute_visible_regions(
            self.settings_open,
            full,
            side_visible,
            right_visible,
            panel_visible,
            self.preview.is_some(),
            editor_full_page,
        );

        let (side_w, agent_w) = fit_columns(
            f32::from(window.viewport_size().width),
            vis.sidebar.then_some(self.sidebar_width),
            (vis.right_dock && !vis.agent_full).then_some(self.agent_width),
        );
        let (was_panel, mut panel_gen) = self.panel_anim.get();
        if was_panel != self.panel_open {
            if self.panel_open {
                panel_gen += 1;
            }
            self.panel_anim.set((self.panel_open, panel_gen));
        }
        let editor_and_panel: Option<AnyElement> = if !vis.editor_area {
            None
        } else {
            let editor_view: AnyElement = if vis.preview {
                h_resizable("editor-preview-split")
                    .child(resizable_panel().child(clip(self.render_editor_area(window, cx))))
                    .child(
                        resizable_panel()
                            .size(px(520.))
                            .size_range(px(240.)..px(1400.))
                            .child(self.render_preview(cx)),
                    )
                    .into_any_element()
            } else {
                self.render_editor_area(window, cx)
            };
            let editor_view = div()
                .relative()
                .size_full()
                .child(editor_view)
                .child(self.render_drop_hint())
                .into_any_element();
            Some(if !vis.panel {
                editor_view
            } else if self.panel_open {
                let panel_body: AnyElement = if panel_gen > 0 && motion {
                    div()
                        .size_full()
                        .child(self.render_panel(window, cx))
                        .with_animation(
                            SharedString::from(format!("panel-in-{panel_gen}")),
                            Animation::new(Duration::from_millis(PANE_ANIM_MS))
                                .with_easing(gpui_kit::ease_out_quint()),
                            |d, t| d.opacity(0.3 + 0.7 * t).mt(px((1. - t) * 10.)),
                        )
                        .into_any_element()
                } else {
                    self.render_panel(window, cx).into_any_element()
                };
                if self.panel_maximized {
                    clip(panel_body)
                } else {
                    v_resizable("editor-panel-split")
                        .child(resizable_panel().child(clip(editor_view)))
                        .child(
                            resizable_panel()
                                .size(px(240.))
                                .size_range(px(80.)..px(900.))
                                .child(clip(panel_body)),
                        )
                        .into_any_element()
                }
            } else if let Some(seq) = self.panel_closing.filter(|_| motion) {
                let closing_panel = div()
                    .flex_none()
                    .w_full()
                    .overflow_hidden()
                    .child(self.render_panel(window, cx))
                    .with_animation(
                        SharedString::from(format!("panel-out-{seq}")),
                        Animation::new(Duration::from_millis(PANE_ANIM_MS))
                            .with_easing(gpui_kit::ease_out_quint()),
                        |d, t| d.h(px((220. * (1. - t)).max(0.))).opacity(1. - t),
                    );
                v_flex()
                    .size_full()
                    .child(div().flex_1().min_h_0().child(clip(editor_view)))
                    .child(closing_panel)
                    .into_any_element()
            } else {
                editor_view
            })
        };
        let handle = |id: &'static str, which: u8, this: &Self, cx: &mut Context<Self>| {
            div()
                .id(id)
                .w(px(4.))
                .h_full()
                .flex_none()
                .cursor_col_resize()
                .bg(c(theme::BG_SIDE))
                .hover(|s| s.bg(c(theme::ACCENT)))
                .when(this.resizing == which, |d| d.bg(c(theme::ACCENT)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.resizing = which;
                        cx.notify();
                    }),
                )
        };
        let (was_open, mut side_gen) = self.side_anim.get();
        if was_open != self.sidebar_open {
            if self.sidebar_open {
                side_gen += 1;
            }
            self.side_anim.set((self.sidebar_open, side_gen));
        }
        let side_column =
            |this: &Self, window: &mut Window, cx: &mut Context<Self>| -> AnyElement {
                let col = div()
                    .w(px(side_w))
                    .flex_none()
                    .h_full()
                    .overflow_hidden()
                    .child(this.render_side_bar(window, cx));
                if let Some(seq) = this.side_closing.filter(|_| !this.sidebar_open && motion) {
                    return col
                        .with_animation(
                            SharedString::from(format!("side-out-{seq}")),
                            Animation::new(Duration::from_millis(PANE_ANIM_MS))
                                .with_easing(gpui_kit::ease_out_quint()),
                            move |d, t| d.w(px((side_w * (1. - t)).max(0.))).opacity(1. - t),
                        )
                        .into_any_element();
                }
                if side_gen == 0 || !motion {
                    return col.into_any_element();
                }
                col.with_animation(
                    SharedString::from(format!("side-in-{side_gen}")),
                    Animation::new(Duration::from_millis(200))
                        .with_easing(gpui_kit::ease_out_quint()),
                    move |d, t| d.w(px((side_w * t).max(1.))).opacity(0.3 + 0.7 * t),
                )
                .into_any_element()
            };
        let (was_settings, mut settings_gen) = self.settings_anim.get();
        if was_settings != vis.settings {
            settings_gen += 1;
            self.settings_anim.set((vis.settings, settings_gen));
        }
        let settings_open = vis.settings;
        let fade = move |el: Div| -> AnyElement {
            if !motion {
                return el.into_any_element();
            }
            if settings_gen > 0 && !settings_open {
                return el
                    .with_animation(
                        SharedString::from(format!("settings-ret-{settings_gen}")),
                        Animation::new(Duration::from_millis(160))
                            .with_easing(gpui_kit::ease_out_quint()),
                        |d, t| d.opacity(0.35 + 0.65 * t),
                    )
                    .into_any_element();
            }
            el.into_any_element()
        };
        let center: AnyElement = if vis.settings {
            let box_el = div()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .child(self.render_settings(window, cx));
            if settings_gen > 0 && motion {
                box_el
                    .with_animation(
                        SharedString::from(format!("settings-open-{settings_gen}")),
                        Animation::new(Duration::from_millis(170))
                            .with_easing(gpui_kit::ease_out_quint()),
                        |d, t| d.opacity(0.2 + 0.8 * t).mt(px((1. - t) * 8.)),
                    )
                    .into_any_element()
            } else {
                box_el.into_any_element()
            }
        } else if vis.agent_full {
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .child(self.render_agent_full(window, cx))
                .into_any_element()
        } else {
            let ep = editor_and_panel.unwrap_or_else(|| div().into_any_element());
            if vis.sidebar {
                let editor_box = fade(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .child(ep),
                );
                if self.settings.sidebar_right {
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(editor_box)
                        .when(self.sidebar_open, |h| {
                            h.child(handle("sidebar-resize", 1, self, cx))
                        })
                        .child(side_column(self, window, cx))
                        .into_any_element()
                } else {
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(side_column(self, window, cx))
                        .when(self.sidebar_open, |h| {
                            h.child(handle("sidebar-resize", 1, self, cx))
                        })
                        .child(editor_box)
                        .into_any_element()
                }
            } else {
                fade(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .child(ep),
                )
            }
        };
        let (was_right, mut right_gen) = self.right_anim.get();
        if was_right != right_on {
            if right_on {
                right_gen += 1;
            }
            self.right_anim.set((right_on, right_gen));
        }
        let center: AnyElement = if !vis.right_dock {
            center
        } else {
            let dock = div()
                .w(px(agent_w))
                .flex_none()
                .h_full()
                .overflow_hidden()
                .child(self.render_right_dock(window, cx));
            let dock: AnyElement = if let Some(seq) = right_close {
                dock.with_animation(
                    SharedString::from(format!("right-out-{seq}")),
                    Animation::new(Duration::from_millis(PANE_ANIM_MS))
                        .with_easing(gpui_kit::ease_out_quint()),
                    move |d, t| d.w(px((agent_w * (1. - t)).max(0.))).opacity(1. - t),
                )
                .into_any_element()
            } else if right_gen > 0 && motion {
                dock.with_animation(
                    SharedString::from(format!("right-in-{right_gen}")),
                    Animation::new(Duration::from_millis(PANE_ANIM_MS))
                        .with_easing(gpui_kit::ease_out_quint()),
                    move |d, t| d.w(px((agent_w * t).max(1.))).opacity(0.35 + 0.65 * t),
                )
                .into_any_element()
            } else {
                dock.into_any_element()
            };
            if self.settings.sidebar_right {
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(dock)
                    .when(right_on, |h| h.child(handle("agent-resize", 2, self, cx)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .child(center),
                    )
            } else {
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .child(center),
                    )
                    .when(right_on, |h| h.child(handle("agent-resize", 2, self, cx)))
                    .child(dock)
            }
            .into_any_element()
        };
        let main = div()
            .relative()
            .flex_1()
            .min_h_0()
            .size_full()
            .child(if self.settings.sidebar_right {
                h_flex().size_full().child(center).when(
                    self.settings.show_activity_bar && !self.settings.compact_mode,
                    |el| el.child(self.render_activity_bar(cx)),
                )
            } else {
                h_flex()
                    .size_full()
                    .when(
                        self.settings.show_activity_bar && !self.settings.compact_mode,
                        |el| el.child(self.render_activity_bar(cx)),
                    )
                    .child(center)
            })
            .children(self.render_global_ink_overlay());
        let backdrop = self.settings.background().map(|p| {
            img(p.to_path_buf())
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .object_fit(ObjectFit::Cover)
        });
        v_flex()
            .id("workbench")
            .key_context("Workbench")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .bg(
                gpui_kit::Hsla::from(rgb(theme::live(theme::BG_SIDE))).opacity(
                    if crate::scene::active() {
                        0.
                    } else if theme::glass() && self.settings.background().is_none() {
                        0.42
                    } else {
                        1.
                    },
                ),
            )
            .text_color(c(theme::FG))
            .children(backdrop)
            .on_action(cx.listener(|_, _: &MinimizeWindow, w, _| w.minimize_window()))
            .on_action(cx.listener(|_, _: &HideApp, _, cx| cx.hide()))
            .on_action(cx.listener(Self::on_next_theme))
            .on_action(cx.listener(Self::on_next_icon_theme))
            .on_action(cx.listener(Self::on_choose_theme))
            .on_action(cx.listener(Self::on_choose_icon_theme))
            .on_action(cx.listener(Self::on_tab_accept))
            .on_action(cx.listener(Self::on_term_history_prev))
            .on_action(cx.listener(Self::on_term_history_next))
            .on_action(cx.listener(Self::on_term_complete))
            .on_action(cx.listener(Self::on_term_interrupt))
            .on_action(cx.listener(Self::on_term_escape))
            .on_action(cx.listener(Self::on_term_clear))
            .on_action(cx.listener(Self::on_go_to_problem))
            .on_action(cx.listener(Self::on_prev_problem))
            .on_action(cx.listener(Self::on_scm_show))
            .on_action(cx.listener(Self::on_prev_scm_hunk))
            .on_action(cx.listener(Self::on_next_scm_hunk))
            .on_action(cx.listener(Self::on_toggle_scm_hunk_preview))
            .on_action(cx.listener(Self::on_close_scm_hunk_preview))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                let total = f32::from(window.viewport_size().width);
                let x = f32::from(ev.position.x);
                let pane_x = if this.settings.sidebar_right {
                    total - x
                } else {
                    x
                };
                match this.resizing {
                    1 => {
                        let bar_width =
                            if this.settings.show_activity_bar && !this.settings.compact_mode {
                                f32::from(theme::u(40.))
                            } else {
                                0.
                            };
                        this.sidebar_width =
                            (pane_x - bar_width).clamp(160., (total * 0.45).max(200.));
                    }
                    2 => this.agent_width = (total - pane_x).clamp(260., (total * 0.6).max(300.)),
                    3 | 4 => {
                        let Some((x0, w0)) = this.agent.full.drag else {
                            return;
                        };
                        let w = if this.resizing == 3 {
                            w0 + (x - x0)
                        } else {
                            w0 - (x - x0)
                        };
                        let w =
                            w.clamp(crate::agent::full_bounds().0, crate::agent::full_bounds().1);
                        if this.resizing == 3 {
                            this.settings.full_left_w = w;
                        } else {
                            this.settings.full_right_w = w;
                        }
                    }
                    5 => this.scm_drag_pane(f32::from(ev.position.y)),
                    6 => {
                        if !this.diff_drag_ruler(f32::from(ev.position.y), cx) {
                            return;
                        }
                    }
                    _ => return,
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.resizing != 0 {
                        match this.resizing {
                            3 | 4 => {
                                this.agent.full.drag = None;
                                this.settings.save();
                            }
                            5 => this.scm.pane_drag = None,
                            6 => this.diff_ruler_drag = None,
                            _ => {}
                        }
                        this.resizing = 0;
                        cx.notify();
                    }
                }),
            )
            .on_action(cx.listener(Self::on_quick_open))
            .on_action(cx.listener(Self::on_scm_commit_default))
            .on_action(cx.listener(Self::on_scm_commit_signoff))
            .on_action(cx.listener(Self::on_scm_checkout))
            .on_action(cx.listener(Self::on_scm_manage))
            .on_action(cx.listener(Self::on_scm_file_history))
            .on_action(cx.listener(Self::on_local_history))
            .on_action(cx.listener(Self::on_restore_local_history))
            .on_action(cx.listener(Self::on_quick_close))
            .on_action(cx.listener(Self::on_quick_up))
            .on_action(cx.listener(Self::on_quick_down))
            .on_action(cx.listener(Self::on_agent_use_opencode))
            .on_action(cx.listener(Self::on_agent_mention_up))
            .on_action(cx.listener(Self::on_agent_mention_down))
            .on_action(cx.listener(Self::on_agent_mention_accept))
            .on_action(cx.listener(Self::on_agent_mention_close))
            .on_action(cx.listener(Self::on_agent_force_send))
            .on_action(cx.listener(Self::on_agent_menu_up))
            .on_action(cx.listener(Self::on_agent_menu_down))
            .on_action(cx.listener(Self::on_agent_menu_pick))
            .on_action(cx.listener(Self::on_agent_menu_close))
            .on_action(cx.listener(Self::on_agent_insert_code))
            .on_action(cx.listener(Self::on_agent_show_options))
            .on_action(cx.listener(Self::on_toggle_agent))
            .on_action(
                cx.listener(|this, _: &AgentAccessRead, _, cx| this.agent_set_access("read", cx)),
            )
            .on_action(
                cx.listener(|this, _: &AgentAccessWrite, _, cx| this.agent_set_access("write", cx)),
            )
            .on_action(
                cx.listener(|this, _: &AgentAccessFull, _, cx| this.agent_set_access("full", cx)),
            )
            .on_action(cx.listener(Self::on_scm_commit_push))
            .on_action(cx.listener(Self::on_scm_commit_sync))
            .on_action(cx.listener(Self::on_scm_commit_amend))
            .on_action(cx.listener(Self::on_scm_pull))
            .on_action(cx.listener(Self::on_scm_push))
            .on_action(cx.listener(Self::on_scm_sync))
            .on_action(cx.listener(Self::on_scm_fetch))
            .on_action(cx.listener(Self::on_scm_stage_all))
            .on_action(cx.listener(Self::on_scm_unstage_all))
            .on_action(cx.listener(Self::on_scm_create_pr))
            .on_action(cx.listener(Self::on_scm_open_github))
            .on_action(cx.listener(Self::on_scm_remove_git))
            .on_action(cx.listener(|this, _: &CheckUpdates, _, cx| this.check_updates_now(cx)))
            .on_action(cx.listener(Self::on_save))
            .on_action(cx.listener(Self::on_save_as))
            .on_action(cx.listener(Self::on_save_all))
            .on_action(cx.listener(Self::on_new_text_file))
            .on_action(cx.listener(Self::on_new_window))
            .on_action(cx.listener(Self::on_toggle_auto_save))
            .on_action(cx.listener(Self::on_revert_file))
            .on_action(cx.listener(Self::on_close_tab))
            .on_action(cx.listener(Self::on_close_other_tabs))
            .on_action(cx.listener(Self::on_close_saved_tabs))
            .on_action(cx.listener(Self::on_close_folder))
            .on_action(cx.listener(Self::on_open_folder))
            .on_action(cx.listener(Self::on_add_folder_to_workspace))
            .on_action(cx.listener(Self::on_trust_folder))
            .on_action(cx.listener(Self::on_untrust_folder))
            .on_action(cx.listener(Self::on_open_folder_in_wsl))
            .on_action(cx.listener(Self::on_open_file))
            .on_action(cx.listener(Self::on_quit))
            .on_action(cx.listener(Self::on_toggle_sidebar))
            .on_action(cx.listener(Self::on_next_tab))
            .on_action(cx.listener(Self::on_prev_tab))
            .on_action(cx.listener(Self::on_show_explorer))
            .on_action(cx.listener(Self::on_find_in_files))
            .on_action(cx.listener(Self::on_show_run))
            .on_action(cx.listener(Self::on_show_extensions))
            .on_action(cx.listener(Self::on_show_mcbe))
            .on_action(cx.listener(Self::on_show_agent))
            .on_action(cx.listener(Self::on_show_settings))
            .on_action(cx.listener(Self::on_about))
            .on_action(cx.listener(Self::on_toggle_panel))
            .on_action(cx.listener(Self::on_toggle_terminal))
            .on_action(cx.listener(Self::on_new_terminal))
            .on_action(cx.listener(Self::on_show_output))
            .on_action(cx.listener(Self::on_show_problems))
            .on_action(cx.listener(Self::on_run_file))
            .on_action(cx.listener(Self::on_stop_run))
            .on_action(cx.listener(Self::on_explorer_new_file))
            .on_action(cx.listener(Self::on_explorer_new_folder))
            .on_action(cx.listener(Self::on_explorer_rename))
            .on_action(cx.listener(Self::on_explorer_delete))
            .on_action(cx.listener(Self::on_explorer_refresh))
            .on_action(cx.listener(Self::on_copy_path))
            .on_action(cx.listener(Self::on_copy_relative_path))
            .on_action(cx.listener(Self::on_cancel_pending))
            .on_action(cx.listener(Self::on_reveal))
            .on_action(cx.listener(Self::on_toggle_preview))
            .on_action(cx.listener(Self::on_reload_preview))
            .on_action(cx.listener(Self::on_remove_folder))
            .on_action(cx.listener(Self::on_toggle_line_comment))
            .on_action(cx.listener(Self::on_toggle_block_comment))
            .on_action(cx.listener(Self::on_duplicate_selection))
            .on_action(cx.listener(Self::on_expand_selection))
            .on_action(cx.listener(Self::on_shrink_selection))
            .on_action(cx.listener(Self::on_move_line_up))
            .on_action(cx.listener(Self::on_move_line_down))
            .on_action(cx.listener(Self::on_copy_line_up))
            .on_action(cx.listener(Self::on_copy_line_down))
            .on_action(cx.listener(Self::on_delete_line))
            .on_action(cx.listener(Self::on_insert_line_below))
            .on_action(cx.listener(Self::on_insert_line_above))
            .on_action(cx.listener(Self::on_go_to_line))
            .on_action(cx.listener(Self::on_command_palette))
            .on_action(cx.listener(Self::on_reopen_closed_tab))
            .on_action(cx.listener(Self::on_close_all_tabs))
            .on_action(cx.listener(Self::on_toggle_word_wrap))
            .on_action(cx.listener(Self::on_toggle_fullscreen))
            .on_action(cx.listener(Self::on_toggle_line_numbers))
            .on_action(cx.listener(Self::on_toggle_render_whitespace))
            .on_action(cx.listener(Self::on_toggle_glass))
            .on_action(cx.listener(Self::on_import_vscode_settings))
            .on_action(cx.listener(Self::on_run_selected_text))
            .on_action(cx.listener(Self::on_focus_menu_bar))
            .on_action(
                cx.listener(|this, _: &MenuMnemonicF, w, cx| this.open_menu_by_mnemonic(0, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MenuMnemonicE, w, cx| this.open_menu_by_mnemonic(1, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MenuMnemonicS, w, cx| this.open_menu_by_mnemonic(2, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MenuMnemonicV, w, cx| this.open_menu_by_mnemonic(3, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MenuMnemonicG, w, cx| this.open_menu_by_mnemonic(4, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MenuMnemonicR, w, cx| this.open_menu_by_mnemonic(5, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MenuMnemonicT, w, cx| this.open_menu_by_mnemonic(6, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &MenuMnemonicH, w, cx| this.open_menu_by_mnemonic(7, w, cx)),
            )
            .on_action(cx.listener(Self::on_zoom_in))
            .on_action(cx.listener(Self::on_zoom_out))
            .on_action(cx.listener(Self::on_zoom_reset))
            .on_action(cx.listener(|this, _: &ShowWhatsNew, w, cx| {
                this.close_pages(w, cx);
                this.whats_new = Some(crate::whatsnew::Page::all());
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ShowWizTree, w, cx| {
                this.toggle_wiztree(w, cx);
            }))
            .on_action(cx.listener(|this, _: &NavBack, w, cx| {
                this.workbench_nav_back(w, cx);
            }))
            .on_action(cx.listener(|this, _: &NavForward, w, cx| {
                this.workbench_nav_forward(w, cx);
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, w, cx| {
                    cx.stop_propagation();
                    this.workbench_nav_back(w, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, w, cx| {
                    cx.stop_propagation();
                    this.workbench_nav_forward(w, cx);
                }),
            )
            .on_drop(
                cx.listener(|this, paths: &ExternalPaths, w, cx| this.on_drop_paths(paths, w, cx)),
            )
            .child(self.render_title_bar(window, cx))
            .child(main)
            .when(
                self.settings.show_status_bar && !self.settings.compact_mode,
                |el| el.child(self.render_status_bar(window, cx)),
            )
            .when(self.quick.open, |v| {
                v.child(self.render_quick_open(window, cx))
            })
            .children(self.render_drop_ask(cx))
            .children(self.render_preview_ask(cx))
            .children(self.render_update(cx))
            .children(self.render_agent_updates(window, cx))
            .children(self.render_theme_menu(cx))
            .children(self.render_agent_settings(window, cx))
            .children(self.render_lightbox(window, cx))
            .children(self.render_menubar_overlay(window, cx))
            .child(selection_guard())
            .child(native_wv_commit(
                wv_frame_seq,
                self.native_webviews.clone(),
                cx.entity().downgrade(),
            ))
            .children(self.render_global_ink_input(cx))
    }
}

fn native_wv_commit(
    frame_seq: u64,
    mgr: crate::ext::native_webview::NativeWebviewManager,
    weak: WeakEntity<Workbench>,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, _, cx| {
            let out = mgr.end_frame(frame_seq);
            if out.evicted_handles.is_empty() && out.visibility_changes.is_empty() {
                return;
            }
            cx.defer(move |cx| {
                _ = weak.update(cx, |this, _| {
                    for (h, vis) in out.visibility_changes {
                        this.ext_host.host.set_webview_visibility(&h, vis);
                    }
                    for h in out.evicted_handles {
                        this.ext_host.host.dispose_webview(&h);
                    }
                });
            });
        },
    )
    .absolute()
    .size(px(0.))
}

fn selection_guard() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, _| {
            window.on_mouse_event(|ev: &MouseDownEvent, phase, window, cx| {
                if phase.bubble()
                    && ev.button == MouseButton::Left
                    && !gpui_kit::base::TextSelection::is_selectable_at(ev.position, window, cx)
                {
                    gpui_kit::component::GlobalState::suppress_text_selection(cx);
                }
            });
        },
    )
    .absolute()
    .size(px(0.))
}

struct BuiltDocEditor {
    editor: Entity<EditorState>,
    sub: Subscription,
    diff: Option<crate::diff_view::DiffDoc>,
    flux: Option<crate::fluxdoc::view::FluxView>,
    diag_ranges: gpui_kit::component::input::RangeDecorationCollection,
    diag_ruler: gpui_kit::component::input::OverviewRulerDecorationCollection,
    scm_gutter: gpui_kit::component::input::GutterDecorationCollection,
}

struct PreparedFile {
    version: DiskVersion,
    text: String,
    crlf: bool,
    lang: &'static str,
    label: &'static str,
    banner: Option<String>,
    read_only: bool,
    nbt_format: Option<crate::nbt::NbtFormat>,
    large: bool,
    complex: bool,
    long_lines: bool,
    file_text_for_flux: String,
    drawable: Option<bool>,
    flux_lazy: bool,
    is_diff: bool,
}

fn prepare_file(path: &Path, bytes: Vec<u8>, version: DiskVersion) -> PreparedFile {
    let nbt = crate::nbt::decode_file(path, &bytes);
    let view = if nbt.is_none() {
        crate::viewer::view(path, &bytes)
    } else {
        None
    };
    let read_only = view.is_some();
    let nbt_format = nbt.as_ref().map(|d| d.format);
    let (text, crlf, mut lang, mut label, banner) = match (nbt, view) {
        (Some(d), _) => (d.snbt, false, "javascript", d.label, Some(d.banner)),
        (None, Some(v)) => (v.text, false, v.lang, v.label, Some(v.banner)),
        (None, None) => {
            let file = core::decode_text(&bytes);
            let first = file.text.lines().next().unwrap_or("");
            let (lang, label) = files::language_for(path, first);
            (file.text, file.crlf, lang, label, None)
        }
    };
    let stats = crate::accel::scan_file_stats(text.as_bytes(), 300);
    let large = text.len() > LARGE_FILE_BYTES;
    let very_complex =
        !read_only && nbt_format.is_none() && stats.max_line > MAX_COMPLEX_LINE_BYTES;
    let complex = !read_only && (large || very_complex);
    if complex {
        lang = "text";
        label = "Plain Text";
    }
    let drawable = if read_only || nbt_format.is_some() {
        None
    } else {
        crate::fluxdoc::view::drawable_kind(path)
    };
    let is_markdown = drawable == Some(true);
    let flux_lazy = drawable.is_some() && text.len() > LARGE_FILE_BYTES;
    let (file_text_for_flux, text) = match (drawable.is_some(), flux_lazy) {
        (true, true) => (
            if is_markdown {
                crate::fluxdoc::gfm::to_flux(&text)
            } else {
                text
            },
            String::new(),
        ),
        (true, false) if is_markdown => (crate::fluxdoc::gfm::to_flux(&text), text),
        (true, false) => (text.clone(), text),
        _ => (String::new(), text),
    };
    let is_diff = crate::diff_view::is_diff(lang) && !complex;
    let long_lines =
        !read_only && text.len() <= MAX_AUTO_WRAP_BYTES && stats.dominated_by_long_lines();
    PreparedFile {
        version,
        text,
        crlf,
        lang,
        label,
        banner,
        read_only,
        nbt_format,
        large,
        complex,
        long_lines,
        file_text_for_flux,
        drawable,
        flux_lazy,
        is_diff,
    }
}

fn read_off_thread(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.len() > READ_OFF_THREAD_BYTES)
        .unwrap_or(false)
}

pub(crate) fn remote_dir_pub(
    target: &crate::remote::WslTarget,
    path: &std::path::Path,
) -> Option<Vec<crate::files::Node>> {
    remote_dir(target, path)
}

fn remote_dir(
    target: &crate::remote::WslTarget,
    path: &std::path::Path,
) -> Option<Vec<crate::files::Node>> {
    let distro = target.distro.clone();
    let linux = target.linux_path(path)?;
    let entries = crate::remote::with_client(&distro, |c| c.list(&linux).ok())??;
    let entries = entries.into_iter().map(|e| (e.name, e.is_dir)).collect();
    Some(crate::files::nodes_from_remote(path, entries))
}

fn remote_listing(
    target: &crate::remote::WslTarget,
    root: &std::path::Path,
    multi: bool,
) -> Option<Vec<crate::files::Node>> {
    if !multi {
        return remote_dir(target, root);
    }
    None
}

fn remote_read(
    target: &crate::remote::WslTarget,
    path: &std::path::Path,
    limit: u64,
) -> Option<Vec<u8>> {
    let distro = target.distro.clone();
    let linux = target.linux_path(path)?;
    crate::remote::with_client(&distro, |c| c.read(&linux, limit).ok()).flatten()
}

fn remote_write(
    target: &crate::remote::WslTarget,
    path: &std::path::Path,
    bytes: &[u8],
    crlf: bool,
) -> Option<()> {
    let distro = target.distro.clone();
    let linux = target.linux_path(path)?;
    crate::remote::with_client(&distro, |c| c.write(&linux, bytes, crlf).ok()).flatten()
}

pub(crate) fn read_file_bytes(
    wsl: Option<&crate::remote::WslTarget>,
    path: &Path,
    limit: u64,
) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    if let Some(t) = wsl {
        if let Some(bytes) = remote_read(t, path, limit.saturating_add(1)) {
            return Ok(bytes);
        }
    }
    let mut bytes = Vec::new();
    let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
    if meta.is_symlink() {
        bytes = path
            .read_link()
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .as_bytes()
            .to_vec();
    } else if meta.is_file() {
        std::fs::File::open(path)
            .and_then(|file| file.take(limit.saturating_add(1)).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
    }
    Ok(bytes)
}

pub(crate) fn write_doc_to_disk(
    wsl: Option<&crate::remote::WslTarget>,
    path: &Path,
    text: &str,
    crlf: bool,
    nbt_format: Option<crate::nbt::NbtFormat>,
) -> Result<DiskVersion, String> {
    disk::write_doc(wsl, path, text, crlf, nbt_format, None)
}

fn remote_scan(
    target: &crate::remote::WslTarget,
    root: &std::path::Path,
    max: usize,
) -> Option<Vec<String>> {
    let distro = target.distro.clone();
    let linux = target.linux_path(root)?;
    let paths = crate::remote::with_client(&distro, |c| c.scan(&linux, max).ok()).flatten()?;
    Some(
        paths
            .into_iter()
            .map(|p| target.unc_path(&p).to_string_lossy().into_owned())
            .collect(),
    )
}

static TAB_SCROLL_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

const TAB_SCROLL_MS: f32 = 170.;

fn step_tab_scroll(
    gen: u64,
    weak: WeakEntity<Workbench>,
    ix: usize,
    start: f32,
    started: std::time::Instant,
    window: &mut Window,
    _cx: &mut App,
) {
    window.on_next_frame(move |window, cx| {
        if TAB_SCROLL_GEN.load(std::sync::atomic::Ordering::Relaxed) != gen {
            return;
        }
        let elapsed_ms = started.elapsed().as_secs_f32() * 1000.;
        let t = (elapsed_ms / TAB_SCROLL_MS).clamp(0., 1.);
        let ease = 1. - (1. - t).powi(3);
        let mut keep_going = false;
        _ = weak.update(cx, |this, cx| {
            if this.active != Some(ix) {
                return;
            }
            let Some(target) = this.tab_scroll_target_for(ix, start) else {
                return;
            };
            let x = if t >= 1. || (target - start).abs() < 0.75 {
                target
            } else {
                keep_going = true;
                start + (target - start) * ease
            };
            this.tabs_scroll.set_offset(point(px(-x), px(0.)));
            this.tabs_scroll_x.set(x);
            cx.notify();
        });
        if keep_going {
            step_tab_scroll(gen, weak, ix, start, started, window, cx);
        }
    });
}

pub(crate) fn tab_scroll_target(
    widths: &[f32],
    ix: usize,
    cur: f32,
    viewport_w: f32,
    scale: f32,
) -> f32 {
    if ix >= widths.len() {
        return cur.max(0.);
    }
    let total_w: f32 = widths.iter().sum();
    let max_x = (total_w - viewport_w).max(0.);
    if max_x <= 0.5 {
        return 0.;
    }
    let left: f32 = widths[..ix].iter().sum();
    let right = left + widths[ix];
    let margin = (32. * scale).min(viewport_w * 0.2);
    let cur = cur.clamp(0., max_x);
    if left < cur + margin {
        (left - margin).clamp(0., max_x)
    } else if right > cur + viewport_w - margin {
        (right + margin - viewport_w).clamp(0., max_x)
    } else {
        cur
    }
}

pub(crate) fn tab_width(name: &str, has_diag: bool, scale: f32) -> f32 {
    let chars = name.chars().count().clamp(4, 28) as f32;
    let badge = if has_diag { 28. } else { 0. };
    ((64. + chars * 7.6 + badge) * scale)
        .clamp(96. * scale, 240. * scale)
        .round()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VisibleRegions {
    pub settings: bool,
    pub agent_full: bool,
    pub editor_area: bool,
    pub preview: bool,
    pub panel: bool,
    pub sidebar: bool,
    pub right_dock: bool,
}

#[inline]
pub(crate) fn compute_visible_regions(
    settings_open: bool,
    agent_full: bool,
    sidebar_visible: bool,
    right_dock_visible: bool,
    panel_visible: bool,
    preview_open: bool,
    editor_full_page: bool,
) -> VisibleRegions {
    let settings = settings_open;
    let agent_full = !settings && agent_full;
    let editor_area = !settings && !agent_full;
    VisibleRegions {
        settings,
        agent_full,
        editor_area,
        preview: editor_area && preview_open && !editor_full_page,
        panel: editor_area && panel_visible,
        sidebar: editor_area && sidebar_visible,
        right_dock: !settings && !agent_full && right_dock_visible,
    }
}

pub(crate) fn visible_tab_window_from_offsets(
    offsets: &[f32],
    scroll_x: f32,
    viewport_w: f32,
) -> (std::ops::Range<usize>, f32, f32) {
    let n = offsets.len().saturating_sub(1);
    if n == 0 {
        return (0..0, 0., 0.);
    }
    const OVERSCAN_PX: f32 = 160.;
    let vis_start = (scroll_x - OVERSCAN_PX).max(0.);
    let vis_end = scroll_x + viewport_w.max(1.) + OVERSCAN_PX;
    let start = offsets[1..].partition_point(|&right| right <= vis_start);
    if start >= n {
        let last = n - 1;
        return (last..n, offsets[last], 0.);
    }
    let rel_end = offsets[start..n].partition_point(|&left| left < vis_end);
    let end = (start + rel_end).clamp(start + 1, n);
    let total = offsets[n];
    (start..end, offsets[start], (total - offsets[end]).max(0.))
}

#[cfg(test)]
pub(crate) fn visible_tab_window(
    widths: &[f32],
    scroll_x: f32,
    viewport_w: f32,
) -> (std::ops::Range<usize>, f32, f32) {
    if widths.is_empty() {
        return (0..0, 0., 0.);
    }
    let mut offsets = Vec::with_capacity(widths.len() + 1);
    let mut acc = 0.0f32;
    offsets.push(0.0);
    for &w in widths {
        acc += w;
        offsets.push(acc);
    }
    visible_tab_window_from_offsets(&offsets, scroll_x, viewport_w)
}

pub(crate) fn select_eviction_indices(
    entries: &[(usize, bool, u64)],
    max_warm: usize,
) -> Vec<usize> {
    if entries.len() <= max_warm {
        return Vec::new();
    }
    let excess = entries.len() - max_warm;
    let mut candidates: Vec<(usize, u64)> = entries
        .iter()
        .filter(|(_, pinned, _)| !*pinned)
        .map(|&(ix, _, used)| (ix, used))
        .collect();
    candidates.sort_by_key(|&(_, used)| used);
    candidates
        .into_iter()
        .take(excess)
        .map(|(ix, _)| ix)
        .collect()
}

fn read_head(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() <= core::MAX_FILE_BYTES {
        return std::fs::read(path).map_err(|e| e.to_string());
    }
    let mut buf = vec![0; 64 * 1024];
    let n = std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut buf))
        .map_err(|e| e.to_string())?;
    buf.truncate(n);
    if !buf.contains(&0) {
        return Err(
            crate::trf!("{0} is too large to open ({1} MB)."; 0 => path.display(), 1 => meta.len() / 1024 / 1024),
        );
    }
    Ok(buf)
}

impl Workbench {
    pub(crate) fn apply_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_input
            .update(cx, |s, cx| s.set_placeholder(tr("Search"), window, cx));
        self.settings_search.update(cx, |s, cx| {
            s.set_placeholder(tr("Search settings…"), window, cx)
        });
        self.github_input.update(cx, |s, cx| {
            s.set_placeholder(tr("Personal access token"), window, cx)
        });
        self.quick.input.update(cx, |s, cx| {
            s.set_placeholder(tr("Type part of a file name"), window, cx)
        });
        self.scm.message.update(cx, |s, cx| {
            s.set_placeholder(tr("Commit message"), window, cx)
        });
        self.agent.input.update(cx, |s, cx| {
            s.set_placeholder(tr("Message the agent…"), window, cx)
        });
        #[cfg(target_os = "macos")]
        set_macos_menus(cx);
        cx.notify();
    }
}

#[derive(Clone)]
pub(crate) enum ScrollTarget {
    Editor(Entity<EditorState>),
    #[allow(dead_code)]
    Handle(u64, ScrollHandle),
}

impl ScrollTarget {
    fn key(&self) -> u64 {
        match self {
            ScrollTarget::Editor(e) => e.entity_id().as_u64(),
            ScrollTarget::Handle(k, _) => *k,
        }
    }

    fn offset(&self, cx: &App) -> Point<Pixels> {
        match self {
            ScrollTarget::Editor(e) => e.read(cx).scroll_offset(),
            ScrollTarget::Handle(_, h) => h.offset(),
        }
    }

    fn line_height(&self, cx: &App) -> Pixels {
        match self {
            ScrollTarget::Editor(e) => e.read(cx).line_height().unwrap_or(px(20.)),
            ScrollTarget::Handle(..) => px(22.),
        }
    }

    fn clamp(&self, p: Point<Pixels>) -> Point<Pixels> {
        match self {
            ScrollTarget::Editor(_) => point(p.x.min(px(0.)), p.y.min(px(0.))),
            ScrollTarget::Handle(_, h) => {
                let m = h.max_offset();
                point(p.x.clamp(-m.x, px(0.)), p.y.clamp(-m.y, px(0.)))
            }
        }
    }

    fn set(&self, p: Point<Pixels>, cx: &mut App) {
        match self {
            ScrollTarget::Editor(e) => e.update(cx, |e, cx| e.set_scroll_offset(p, cx)),
            ScrollTarget::Handle(_, h) => h.set_offset(p),
        }
    }
}

pub(crate) struct SmoothScroll {
    target: ScrollTarget,
    to: Point<Pixels>,
    prev: Option<Point<Pixels>>,
    stuck: u8,
    last: std::time::Instant,
    bottom: bool,
}

impl Workbench {
    pub(crate) fn smooth_scroll_layer(
        &self,
        target: ScrollTarget,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let weak = cx.entity().downgrade();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |ev: &ScrollEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture
                        || ev.delta.precise()
                        || ev.modifiers.control
                        || !hitbox.is_hovered(window)
                    {
                        return;
                    }
                    cx.stop_propagation();
                    let (t, delta) = (target.clone(), ev.delta.clone());
                    _ = weak.update(cx, |this, cx| this.smooth_scroll(t, delta, window, cx));
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn smooth_scroll(
        &mut self,
        target: ScrollTarget,
        delta: ScrollDelta,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let speed = self.settings.scroll_speed();
        let d = delta.pixel_delta(target.line_height(cx));
        let d = point(d.x * speed, d.y * speed);
        let key = target.key();
        let running = self.smooth.as_ref().is_some_and(|s| s.target.key() == key);
        let base = match self.smooth.as_ref().filter(|s| s.target.key() == key) {
            Some(s) => s.to,
            None => target.offset(cx),
        };
        let to = target.clamp(point(base.x + d.x, base.y + d.y));
        if cx.reduce_motion() {
            self.smooth = None;
            target.set(to, cx);
            cx.notify();
            return;
        }
        let bottom = match &target {
            ScrollTarget::Handle(_, h) => d.y < px(0.) && to.y <= -h.max_offset().y + px(1.),
            ScrollTarget::Editor(_) => false,
        };
        match self.smooth.as_mut().filter(|s| s.target.key() == key) {
            Some(s) => {
                s.to = to;
                s.stuck = 0;
                s.bottom = bottom;
            }
            None => {
                self.smooth = Some(SmoothScroll {
                    target,
                    to,
                    prev: None,
                    stuck: 0,
                    last: std::time::Instant::now(),
                    bottom,
                })
            }
        }
        if key == crate::agent::CHAT_SCROLL_KEY {
            self.agent.follow = bottom;
        }
        if !running {
            self.smooth_next_frame(window, cx);
        }
    }

    fn smooth_next_frame(&self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        window.on_next_frame(move |window, cx| {
            _ = weak.update(cx, |this, cx| this.smooth_step(window, cx));
        });
    }

    #[allow(dead_code)]
    pub(crate) fn smooth_running(&self, key: u64) -> bool {
        self.smooth.as_ref().is_some_and(|s| s.target.key() == key)
    }

    fn smooth_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.smooth.as_mut() else {
            return;
        };
        let target = s.target.clone();
        if let (true, ScrollTarget::Handle(_, h)) = (s.bottom, &target) {
            s.to.y = -h.max_offset().y;
        }
        let cur = target.offset(cx);
        let now = std::time::Instant::now();
        let dt = (now - s.last).as_secs_f32().min(0.05);
        s.last = now;
        let diff = point(s.to.x - cur.x, s.to.y - cur.y);
        if diff.x.abs() < px(0.5) && diff.y.abs() < px(0.5) {
            let to = s.to;
            self.smooth = None;
            target.set(to, cx);
            cx.notify();
            return;
        }
        if s.prev == Some(cur) {
            s.stuck += 1;
            if s.stuck > 6 {
                self.smooth = None;
                return;
            }
        } else {
            s.stuck = 0;
        }
        s.prev = Some(cur);
        let k = 1.0 - (-dt / 0.045).exp();
        target.set(point(cur.x + diff.x * k, cur.y + diff.y * k), cx);
        cx.notify();
        self.smooth_next_frame(window, cx);
    }
}

const AGENT_HINT_LAUNCHES: u8 = 3;
const AGENT_HINT_DONE: u8 = 100;

impl Workbench {
    fn render_agent_hint(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let open = self.view_shown(SideView::Agent);
        let teach = self.settings.agent_hint <= AGENT_HINT_LAUNCHES && !open;
        let chip = h_flex()
            .id("sb-agent")
            .flex_none()
            .whitespace_nowrap()
            .h_full()
            .px_2()
            .gap_1p5()
            .cursor_pointer()
            .when(open, |h| h.text_color(c(theme::FG)))
            .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
            .tooltip(|w, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tr(
                    "Open or close the AI agent (Ctrl+L)",
                ))
                .build(w, cx)
            })
            .on_click(cx.listener(|this, _, w, cx| this.on_toggle_agent(&ToggleAgent, w, cx)))
            .child(
                Icon::new(gpui_kit::assets::IconName::MessageSquareCode)
                    .flex_none()
                    .size(theme::u(13.)),
            )
            .child(tr("Agent"))
            .when(!compact, |h| {
                h.child(
                    div()
                        .px_1()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(c(theme::BORDER_STRONG))
                        .text_color(c(theme::FG_DIM))
                        .child(if cfg!(target_os = "macos") {
                            "Cmd+L"
                        } else {
                            "Ctrl+L"
                        }),
                )
            });
        if !teach || cx.reduce_motion() {
            return chip.into_any_element();
        }
        let accent = c(theme::ACCENT);
        chip.with_animation(
            "sb-agent-hint",
            Animation::new(std::time::Duration::from_millis(1600)).with_easing(ease_in_out),
            move |el, t| {
                let a = (t * std::f32::consts::PI).sin() * 0.35;
                el.bg(accent.opacity(a))
            },
        )
        .into_any_element()
    }

    fn render_copilot_hint(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::copilot::Status;
        let installing = self.copilot_installing;
        let label = match self.copilot.status() {
            _ if installing => tr("Copilot: installing…"),
            Status::NotInstalled if self.settings.copilot => tr("Copilot: install server"),
            Status::NotSignedIn(_) if self.settings.copilot => tr("Copilot: sign in"),
            _ => return div().into_any_element(),
        };
        h_flex()
            .id("sb-copilot")
            .h_full()
            .px_2()
            .gap_1p5()
            .cursor_pointer()
            .text_color(c(theme::FG_DIM))
            .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
            .tooltip(|w, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tr(
                    "Copilot suggestions are not set up yet. Click to open Settings.",
                ))
                .build(w, cx)
            })
            .on_click(cx.listener(|_, _, w, cx| w.dispatch_action(Box::new(ShowSettings), cx)))
            .child(if installing {
                gpui_kit::component::spinner::Spinner::new()
                    .icon(gpui_kit::assets::IconName::LoaderCircle)
                    .xsmall()
                    .into_any_element()
            } else {
                Icon::new(gpui_kit::assets::IconName::Bot)
                    .size(theme::u(13.))
                    .into_any_element()
            })
            .child(label)
            .into_any_element()
    }
}

#[cfg(test)]
mod fit_tests {
    use super::{
        compute_visible_regions, fit_columns, push_nav_stack, select_eviction_indices,
        tab_scroll_target, tab_width, visible_tab_window, visible_tab_window_from_offsets,
        NavTarget,
    };
    use std::path::PathBuf;

    #[test]
    fn columns_always_fit() {
        assert_eq!(fit_columns(1900., Some(260.), Some(380.)), (260., 380.));
        let (s, a) = fit_columns(1000., Some(300.), Some(380.));
        assert_eq!(a, 380.);
        assert!(s >= 170. && 48. + s + a + 320. <= 1000.01, "{s} {a}");
        for w in [500., 640., 800.] {
            let (s, a) = fit_columns(w, Some(260.), Some(380.));
            assert!(48. + s + a <= w, "{w}: {s} {a}");
        }
        assert_eq!(fit_columns(1200., None, None), (0., 0.));
    }

    #[test]
    fn virtual_tabs_render_only_visible_window_for_500_tabs() {
        let widths: Vec<f32> = (0..500)
            .map(|i| tab_width(&format!("file_{i}.json"), false, 1.0))
            .collect();
        let total: f32 = widths.iter().sum();
        let (range, left, right) = visible_tab_window(&widths, 12_000., 800.);
        assert!(
            range.len() < 16,
            "expected <16 rendered tabs out of 500, got {}",
            range.len()
        );
        assert!(left > 11_000. && right > 10_000.);
        let rendered_w: f32 = widths[range].iter().sum();
        assert!((left + rendered_w + right - total).abs() < 0.5);
    }

    #[test]
    fn cold_tab_eviction_keeps_active_dirty_and_most_recent() {
        // (index, pinned, last_used)
        let entries = vec![
            (0, false, 1),
            (1, true, 2), // dirty or active -> never evicted
            (2, false, 3),
            (3, false, 9),
            (4, false, 4),
            (5, false, 10),
        ];
        let evicted = select_eviction_indices(&entries, 4);
        assert_eq!(evicted, vec![0, 2]);
    }

    #[test]
    fn tab_scroll_target_brings_offscreen_tabs_into_view_with_margin() {
        let widths = vec![140.; 10]; // total 1400
        let vw = 500.;
        // Opening the last tab from scroll 0 must scroll all the way to max_x (900).
        assert_eq!(tab_scroll_target(&widths, 9, 0., vw, 1.0), 900.);
        // Switching back to tab 0 from scroll 900 must return to 0.
        assert_eq!(tab_scroll_target(&widths, 0, 900., vw, 1.0), 0.);
        // Switching to a tab off the right edge leaves breathing margin.
        let mid_right = tab_scroll_target(&widths, 5, 0., vw, 1.0); // right = 840
        assert!((mid_right - (840. + 32. - 500.)).abs() < 0.5, "{mid_right}");
        // Already well inside viewport stays put.
        assert_eq!(tab_scroll_target(&widths, 2, 100., vw, 1.0), 100.);
    }

    #[test]
    fn nav_history_stack_deduplicates_and_caps_entries() {
        let mut stack = Vec::new();
        push_nav_stack(&mut stack, NavTarget::WizTree);
        push_nav_stack(&mut stack, NavTarget::WizTree);
        assert_eq!(stack, vec![NavTarget::WizTree]);
        for i in 0..70 {
            push_nav_stack(
                &mut stack,
                NavTarget::File(PathBuf::from(format!("f{i}.rs"))),
            );
        }
        assert_eq!(stack.len(), 60);
        assert_eq!(
            stack.last(),
            Some(&NavTarget::File(PathBuf::from("f69.rs")))
        );
    }

    #[test]
    fn occlusion_culling_skips_hidden_subtrees() {
        let settings = compute_visible_regions(true, true, true, true, true, true, true);
        assert!(settings.settings);
        assert!(
            !settings.editor_area
                && !settings.panel
                && !settings.preview
                && !settings.sidebar
                && !settings.right_dock
                && !settings.agent_full
        );

        let full_agent = compute_visible_regions(false, true, true, true, true, true, false);
        assert!(full_agent.agent_full && !full_agent.sidebar);
        assert!(
            !full_agent.editor_area
                && !full_agent.panel
                && !full_agent.preview
                && !full_agent.right_dock
        );

        let normal = compute_visible_regions(false, false, true, true, true, true, false);
        assert!(
            normal.editor_area
                && normal.panel
                && normal.preview
                && normal.sidebar
                && normal.right_dock
        );

        let wiz = compute_visible_regions(false, false, true, false, false, true, true);
        assert!(wiz.editor_area && !wiz.preview && !wiz.panel);
    }

    #[test]
    fn binary_search_tab_window_handles_1000_tabs_in_microseconds() {
        let mut offsets = Vec::with_capacity(1001);
        offsets.push(0.0);
        for i in 0..1000 {
            let w = tab_width(&format!("module_{i}.ts"), (i % 7) == 0, 1.0);
            offsets.push(offsets.last().copied().unwrap() + w);
        }
        let t0 = std::time::Instant::now();
        let mut rendered = 0usize;
        for step in 0..1000usize {
            let scroll = (step as f32 * 97.0) % offsets[1000];
            let (r, l, rw) = visible_tab_window_from_offsets(&offsets, scroll, 900.);
            rendered += r.len();
            assert!((l + (offsets[r.end] - offsets[r.start]) + rw - offsets[1000]).abs() < 0.5);
        }
        let elapsed = t0.elapsed();
        eprintln!(
            "1,000 O(log N) tab window queries over 1,000 tabs: {:?} (avg rendered tabs={:.1})",
            elapsed,
            rendered as f64 / 1000.0
        );
        assert!(elapsed.as_millis() < 20);
    }

    #[test]
    fn macos_menu_bar_builds_with_standard_menus() {
        let menus = super::build_macos_menus();
        assert_eq!(menus.len(), 10);
        assert!(menus
            .iter()
            .all(|m| !m.name.is_empty() && !m.items.is_empty()));
    }

    #[test]
    fn next_active_after_close_handles_active_background_and_last_tab() {
        assert_eq!(super::next_active_after_close(Some(0), 0, 0), (None, true));
        assert_eq!(
            super::next_active_after_close(Some(2), 2, 3),
            (Some(2), true)
        );
        assert_eq!(
            super::next_active_after_close(Some(2), 2, 2),
            (Some(1), true)
        );
        assert_eq!(
            super::next_active_after_close(Some(3), 1, 4),
            (Some(2), false)
        );
        assert_eq!(
            super::next_active_after_close(Some(1), 3, 4),
            (Some(1), false)
        );
        assert_eq!(super::next_active_after_close(None, 0, 2), (None, false));
    }

    #[test]
    fn fast_switch_window_catches_rapid_ctrl_w_taps() {
        let t0 = std::time::Instant::now();
        assert!(!super::is_fast_switch(None, t0));
        assert!(super::is_fast_switch(
            Some(t0),
            t0 + std::time::Duration::from_millis(150)
        ));
        assert!(!super::is_fast_switch(
            Some(t0),
            t0 + std::time::Duration::from_millis(260)
        ));
    }
}

pub(crate) fn next_active_after_close(
    active: Option<usize>,
    closed_ix: usize,
    remaining_len: usize,
) -> (Option<usize>, bool) {
    if remaining_len == 0 {
        return (None, active.is_some());
    }
    match active {
        Some(a) if a == closed_ix => (Some(closed_ix.min(remaining_len - 1)), true),
        Some(a) if a > closed_ix => (Some(a - 1), false),
        Some(a) => (Some(a.min(remaining_len - 1)), false),
        None => (None, false),
    }
}

pub(crate) fn is_fast_switch(
    last_switch: Option<std::time::Instant>,
    now: std::time::Instant,
) -> bool {
    last_switch
        .is_some_and(|t| now.duration_since(t) < Duration::from_millis(FAST_SWITCH_WINDOW_MS))
}

fn apply_glass(window: &mut Window) {
    use std::sync::atomic::{AtomicU8, Ordering};
    static APPLIED: AtomicU8 = AtomicU8::new(0);
    let want = if theme::glass() && !crate::scene::active() && !theme::has_backdrop() {
        2
    } else {
        1
    };
    if APPLIED.swap(want, Ordering::Relaxed) != want {
        window.set_background_appearance(if want == 2 {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        });
    }
}

#[cfg(test)]
mod tty_tests {
    use super::{push_line, push_text_ansi, Line, LineKind};
    use crate::term::{AnsiColor, AnsiState};

    /// Feeds PTY output in the given reads, carrying cut-off escapes like `on_proc_event`.
    fn feed(lines: &mut Vec<Line>, chunks: &[&str]) {
        let mut ansi = AnsiState::default();
        let mut tail = String::new();
        for chunk in chunks {
            tail.push_str(chunk);
            let used = push_text_ansi(lines, &tail, false, &mut ansi);
            tail = tail.split_off(used);
        }
    }

    fn texts(chunks: &[&str]) -> Vec<String> {
        let mut lines = Vec::new();
        feed(&mut lines, chunks);
        lines.iter().map(|l| l.text.to_string()).collect()
    }

    #[test]
    fn sudo_su_prompt_has_no_stray_backslash_and_keeps_the_cursor() {
        // Bash on Arch sets the title with ST before `[\u@\h \W]\$ `.
        let mut lines = Vec::new();
        feed(
            &mut lines,
            &["\u{1b}]0;root@host:~/Projects/learningbos\u{1b}\\[root@host learningbos]# "],
        );
        let last = lines.last().unwrap();
        assert_eq!(last.text.as_ref(), "[root@host learningbos]# ");
        assert!(last.open);
        assert_eq!(last.cursor, None);
    }

    #[test]
    fn common_terminal_output_renders_like_a_terminal() {
        let cases: &[(&str, &[&str], &[&str])] = &[
            ("crlf endings", &["one\r\ntwo\r\n"], &["one", "two"]),
            ("progress bar", &["10%\r50%\r100%\r\n"], &["100%"]),
            ("progress split across reads", &["dl 10%", "\rdl 99%", "\rdone  \r\n"], &["done  "]),
            ("spinner erase line", &["\u{1b}[2K\r| build", "\u{1b}[2K\r/ build", "\u{1b}[2K\rok\n"], &["ok"]),
            ("readline backspace echo", &["$ lsx\u{8}\u{1b}[K\r\n"], &["$ ls"]),
            ("backspace space backspace", &["pwq\u{8} \u{8}d\n"], &["pwd"]),
            ("ls columns use tab stops", &["app\tbuild\tenv\n"], &["app     build   env"]),
            ("tput sgr0 charset", &["\u{1b}(B\u{1b}[mready\n"], &["ready"]),
            ("bell and prompt markers", &["\u{1}\u{1b}[32m\u{2}ok\u{1}\u{1b}[0m\u{2}\u{7}\n"], &["ok"]),
            ("bracketed paste toggle", &["\u{1b}[?2004hecho\u{1b}[?2004l\n"], &["echo"]),
            ("escape cut between reads", &["a\u{1b}]0;ti", "tle\u{1b}", "\\b\u{1b}[", "Kc\n"], &["abc"]),
            ("cursor jump is clamped", &["\u{1b}[999Cx\n"], &[&"                                                                               x"]),
            ("insert in the middle", &["$ ac\u{1b}[D\u{1b}[@b\n"], &["$ abc"]),
            ("delete in the middle", &["$ abxc\u{1b}[2D\u{1b}[P\n"], &["$ abc"]),
            ("erase to the left", &["secret\u{1b}[1K\n"], &["      "]),
            ("blank lines stay", &["a\n\nb\n"], &["a", "", "b"]),
            ("lone carriage return leaves no row", &["done\n", "\r"], &["done"]),
            ("utf-8 overwrite", &["héllo 🙂\rHé\n"], &["Héllo 🙂"]),
        ];
        assert!(cases.len() >= 10);
        for (name, chunks, want) in cases {
            assert_eq!(texts(chunks), *want, "{name}");
        }
    }

    #[test]
    fn colors_survive_overwrites() {
        let mut lines = Vec::new();
        feed(
            &mut lines,
            &["\u{1b}[31mFAIL\u{1b}[0m x\r\u{1b}[32mPASS\u{1b}[0m\n"],
        );
        let l = &lines[0];
        assert_eq!(l.text.as_ref(), "PASS x");
        let spans = l.spans.as_ref().unwrap();
        assert_eq!(spans.len(), 1);
        assert_eq!(
            (spans[0].start, spans[0].end, spans[0].color),
            (0, 4, AnsiColor::Green)
        );
    }

    #[test]
    fn cursor_follows_arrow_keys_on_the_prompt_line() {
        let mut lines = Vec::new();
        let mut ansi = AnsiState::default();
        push_text_ansi(&mut lines, "# abc", false, &mut ansi);
        push_text_ansi(&mut lines, "\u{8}\u{8}", false, &mut ansi);
        assert_eq!(lines[0].cursor, Some(3));
        push_text_ansi(&mut lines, "X", false, &mut ansi);
        assert_eq!(
            (lines[0].text.as_ref(), lines[0].cursor),
            ("# aXc", Some(4))
        );
        push_text_ansi(&mut lines, "\u{1b}[C", false, &mut ansi);
        assert_eq!(lines[0].cursor, None);
        push_text_ansi(&mut lines, "\r\n", false, &mut ansi);
        assert!(!lines[0].open && lines[0].cursor.is_none());
    }

    #[test]
    fn clear_only_wipes_the_running_command() {
        let mut lines = Vec::new();
        push_line(&mut lines, "old output", LineKind::Normal);
        push_line(&mut lines, "sudo su", LineKind::Cmd);
        feed(
            &mut lines,
            &[
                "[root@host ~]# clear\r\n",
                "\u{1b}[H\u{1b}[2J\u{1b}[3J[root@host ~]# ",
            ],
        );
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_ref()).collect();
        assert_eq!(texts, ["old output", "sudo su", "[root@host ~]# "]);
    }

    /// End to end on a real PTY: an interactive bash with the Arch root prompt.
    #[cfg(target_os = "linux")]
    #[test]
    fn interactive_bash_prompt_through_a_real_pty() {
        use crate::proc::{ProcEvent, Procs};
        use std::time::{Duration, Instant};
        if !crate::term::on_path("bash") {
            return;
        }
        let mut cmd = std::process::Command::new("bash");
        cmd.args(["--norc", "--noprofile", "-i"])
            .env("PS1", "[\\u@\\h \\W]\\$ ")
            .env("PROMPT_COMMAND", r#"printf '\033]0;title\033\\'"#);
        let (mut procs, mut rx) = Procs::new();
        let id = procs.spawn_terminal(cmd, None).unwrap();
        let mut lines = Vec::new();
        let mut ansi = AnsiState::default();
        let mut tail = String::new();
        let mut sent = 0;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            assert!(
                Instant::now() < deadline,
                "bash stalled: {:?}",
                lines
                    .iter()
                    .map(|l: &Line| l.text.to_string())
                    .collect::<Vec<_>>()
            );
            match rx.try_recv() {
                Ok(ProcEvent::Output { text, err, .. }) => {
                    tail.push_str(&text);
                    let used = push_text_ansi(&mut lines, &tail, err, &mut ansi);
                    tail = tail.split_off(used);
                }
                Ok(ProcEvent::Exit { .. }) => break,
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
            let prompt_waiting = lines
                .last()
                .is_some_and(|l| l.open && (l.text.ends_with("]$ ") || l.text.ends_with("]# ")));
            if prompt_waiting {
                let next = [
                    "printf 'a\\tb\\n'\r",
                    "typo\u{7f}\u{7f}\u{7f}\u{7f}echo ok\r",
                    "exit\r",
                ];
                if let Some(keys) = next.get(sent) {
                    assert!(procs.write_stdin(id, keys));
                    sent += 1;
                }
            }
        }
        procs.forget(id);
        let texts: Vec<String> = lines.iter().map(|l| l.text.to_string()).collect();
        assert!(
            texts
                .iter()
                .all(|t| !t.starts_with('\\') && !t.contains('\u{1b}')),
            "{texts:?}"
        );
        assert!(texts.iter().any(|t| t == "a       b"), "{texts:?}");
        assert!(texts.iter().any(|t| t.ends_with("echo ok")), "{texts:?}");
        assert!(texts.iter().any(|t| t == "ok"), "{texts:?}");
        assert!(texts[0].starts_with('['), "{texts:?}");
    }
}
