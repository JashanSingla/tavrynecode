//! Tavryne Code — hero editor reference for egui.
//!
//! This file is documentation, not part of the website build. It is a starting
//! point for recreating the editor window shown in the hero in the native
//! Rust/egui application. It intentionally contains sample data and simplified
//! icon drawing; replace both with the engine crates and the real icon path
//! renderer.
//!
//! Target: egui 0.31+ (`CornerRadius` is `u8`, `Margin` is `i8`, and
//! `rect_stroke` takes `StrokeKind`). On older versions use `Rounding`,
//! `Margin<f32>`, and the three-argument `rect_stroke`.
//!
//! Source of truth:
//! - structure: `src/components/EditorWindow.tsx`
//! - icons: `src/components/Icons.tsx` and `docs/hero-editor/icons.svg`
//! - colours: `THEMES[1]` (Obsidian) in `src/data.ts`
//! - metrics: `docs/hero-editor/tokens.json`
//! - full markup and CSS: `docs/hero-editor/hero-editor.html`
//!
//! The 8px marketing frame around the editor is page chrome. Do not recreate it
//! inside the desktop app; this file starts at the editor surface itself.

#![allow(dead_code)]

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, Direction, FontId, Frame, Id, Layout,
    Margin, Order, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, TextFormat,
};

// Layout metrics, in logical points. See tokens.json for the full table.
pub const TITLEBAR_HEIGHT: f32 = 36.0;
pub const RAIL_WIDTH: f32 = 42.0;
pub const RAIL_ITEM: f32 = 30.0;
pub const RAIL_ITEM_RADIUS: u8 = 4;
pub const EXPLORER_WIDTH: f32 = 172.0;
pub const EXPLORER_ROW_HEIGHT: f32 = 24.0;
pub const TABS_HEIGHT: f32 = 36.0;
pub const CRUMBS_HEIGHT: f32 = 29.0;
pub const STATUS_HEIGHT: f32 = 25.0;
pub const MINIMAP_WIDTH: f32 = 78.0;
pub const GUTTER_WIDTH: f32 = 45.0;
pub const GUTTER_PADDING_RIGHT: f32 = 12.0;
pub const CODE_PADDING_TOP: f32 = 12.0;
pub const CODE_FONT_SIZE: f32 = 11.5;
pub const CODE_LINE_HEIGHT: f32 = 19.55; // 11.5 * 1.7
pub const GUTTER_FONT_SIZE: f32 = 10.5;
pub const TREE_FONT_SIZE: f32 = 10.5;
pub const TAB_FONT_SIZE: f32 = 10.5;
pub const CRUMB_FONT_SIZE: f32 = 9.5;
pub const STATUS_FONT_SIZE: f32 = 8.5;
pub const FIND_RIGHT: f32 = 92.0;
pub const FIND_TOP: f32 = 10.0;

// Obsidian, from THEMES[1] in src/data.ts.
#[derive(Clone, Copy, Debug)]
pub struct EditorTheme {
    pub bg: Color32,
    pub panel: Color32,
    pub panel2: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub keyword: Color32,
    pub string: Color32,
    pub ty: Color32,
    pub number: Color32,
    pub comment: Color32,
    pub accent: Color32,
    pub selection: Color32,
    pub cursor: Color32,
    pub status: Color32,
    pub green: Color32,
    pub red: Color32,
}

impl EditorTheme {
    pub const OBSIDIAN: Self = Self {
        bg: Color32::from_rgb(0x0b, 0x0b, 0x0c),
        panel: Color32::from_rgb(0x11, 0x11, 0x13),
        panel2: Color32::from_rgb(0x17, 0x17, 0x1a),
        line: Color32::from_rgb(0x26, 0x26, 0x2b),
        text: Color32::from_rgb(0xec, 0xe9, 0xe2),
        muted: Color32::from_rgb(0x85, 0x82, 0x7a),
        keyword: Color32::from_rgb(0xff, 0xb8, 0x6b),
        string: Color32::from_rgb(0xa8, 0xd0, 0x8d),
        ty: Color32::from_rgb(0xd8, 0xc3, 0xa5),
        number: Color32::from_rgb(0xff, 0x9f, 0x6b),
        comment: Color32::from_rgb(0x66, 0x63, 0x5c),
        accent: Color32::from_rgb(0xff, 0xb8, 0x6b),
        // rgba(255, 184, 107, 0.16), premultiplied.
        selection: Color32::from_rgba_premultiplied(41, 29, 17, 41),
        cursor: Color32::from_rgb(0xff, 0xb8, 0x6b),
        status: Color32::from_rgb(0x09, 0x09, 0x09),
        green: Color32::from_rgb(0xa8, 0xd0, 0x8d),
        red: Color32::from_rgb(0xff, 0x7a, 0x7a),
    };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ActivityView {
    Files,
    Search,
    Git,
    Run,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    Rail(ActivityView),
    Tree(usize),
    Tab(usize),
    Find,
    Terminal,
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub title: &'static str,
    pub dirty: bool,
}

#[derive(Clone, Debug)]
pub struct EditorState {
    pub active_view: ActivityView,
    pub explorer_open: bool,
    pub explorer_width: f32,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    pub selected_tree: Option<usize>,
    pub code_scroll: egui::Vec2,
    pub terminal_open: bool,
    pub terminal_height: f32,
    pub find_open: bool,
    pub minimap: bool,
    pub cursors: usize,
    pub line: usize,
    pub column: usize,
    pub focus: Option<Focus>,
    pub hover: Option<Focus>,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            active_view: ActivityView::Files,
            explorer_open: true,
            explorer_width: EXPLORER_WIDTH,
            tabs: vec![
                Tab {
                    title: "main.rs",
                    dirty: true,
                },
                Tab {
                    title: "buffer.rs",
                    dirty: false,
                },
                Tab {
                    title: "theme.rs",
                    dirty: false,
                },
            ],
            active_tab: 0,
            selected_tree: Some(10),
            code_scroll: egui::Vec2::ZERO,
            terminal_open: false,
            terminal_height: 160.0,
            find_open: false,
            minimap: true,
            cursors: 2,
            line: 7,
            column: 31,
            focus: None,
            hover: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Draw the editor. Call this from an `eframe::App::update` implementation.
///
/// Panel order is deliberate. Full-width panels are added first, then the side
/// rail and explorer, then the main-column top panels, the terminal, and the
/// minimap. The minimap is added after the terminal so it covers the code area
/// only, and the central panel receives whatever is left.
pub fn show(ctx: &egui::Context, state: &mut EditorState, theme: &EditorTheme) {
    install_style(ctx, theme);

    egui::TopBottomPanel::top("titlebar")
        .exact_height(TITLEBAR_HEIGHT)
        .frame(
            Frame::default()
                .fill(theme.panel)
                .inner_margin(Margin::symmetric(14, 0)),
        )
        .show(ctx, |ui| titlebar(ui, theme));

    egui::TopBottomPanel::bottom("statusbar")
        .exact_height(STATUS_HEIGHT)
        .frame(
            Frame::default()
                .fill(theme.status)
                .inner_margin(Margin::symmetric(12, 0)),
        )
        .show(ctx, |ui| statusbar(ui, state, theme));

    egui::SidePanel::left("activity_rail")
        .exact_width(RAIL_WIDTH)
        .resizable(false)
        .frame(Frame::default().fill(theme.panel))
        .show(ctx, |ui| activity_rail(ui, state, theme));

    if state.explorer_open {
        egui::SidePanel::left("explorer")
            .exact_width(state.explorer_width)
            .resizable(true)
            .frame(Frame::default().fill(theme.panel))
            .show(ctx, |ui| explorer(ui, state, theme));
    }

    egui::TopBottomPanel::top("tabs")
        .exact_height(TABS_HEIGHT)
        .frame(Frame::default().fill(theme.panel))
        .show(ctx, |ui| tabs(ui, state, theme));

    egui::TopBottomPanel::top("breadcrumbs")
        .exact_height(CRUMBS_HEIGHT)
        .frame(
            Frame::default()
                .fill(theme.bg)
                .inner_margin(Margin::symmetric(14, 0)),
        )
        .show(ctx, |ui| crumbs(ui, state, theme));

    if state.terminal_open {
        let response = egui::TopBottomPanel::bottom("terminal")
            .resizable(true)
            .default_height(state.terminal_height)
            .min_height(80.0)
            .frame(Frame::default().fill(theme.panel))
            .show(ctx, |ui| terminal(ui, theme));
        state.terminal_height = response.response.rect.height();
    }

    if state.minimap {
        egui::SidePanel::right("minimap")
            .exact_width(MINIMAP_WIDTH)
            .resizable(false)
            .frame(Frame::default().fill(theme.bg))
            .show(ctx, |ui| minimap(ui, theme));
    }

    egui::CentralPanel::default()
        .frame(Frame::default().fill(theme.bg))
        .show(ctx, |ui| code_area(ui, state, theme));
}

fn install_style(ctx: &egui::Context, theme: &EditorTheme) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = theme.bg;
    visuals.window_fill = theme.panel;
    visuals.extreme_bg_color = theme.bg;
    visuals.faint_bg_color = theme.panel2;
    visuals.override_text_color = Some(theme.text);
    visuals.selection.bg_fill = theme.selection;
    visuals.selection.stroke = Stroke::new(1.0_f32, theme.cursor);
    visuals.widgets.noninteractive.bg_fill = theme.panel;
    visuals.widgets.inactive.bg_fill = theme.panel;
    visuals.widgets.hovered.bg_fill = theme.panel2;
    visuals.widgets.active.bg_fill = theme.panel2;
    ctx.set_visuals(visuals);
}

/// egui's font loader takes TTF/OTF, not WOFF2. Use the upstream JetBrains Mono
/// TTF, or convert the WOFF2 used by the website before calling this.
pub fn install_mono_font(ctx: &egui::Context, jetbrains_mono_ttf: &'static [u8]) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "jetbrains_mono".to_owned(),
        egui::FontData::from_static(jetbrains_mono_ttf).into(),
    );
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .insert(0, "jetbrains_mono".to_owned());
    ctx.set_fonts(fonts);
}

// ---------------------------------------------------------------------------
// Title bar
// ---------------------------------------------------------------------------

fn titlebar(ui: &mut egui::Ui, theme: &EditorTheme) {
    ui.spacing_mut().item_spacing.x = 0.0;
    ui.columns(3, |cols| {
        cols[0].with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            for _ in 0..3 {
                let (rect, _) = ui.allocate_exact_size(vec2(9.0, 9.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 4.5, theme.line);
            }
        });

        cols[1].with_layout(
            Layout::centered_and_justified(Direction::LeftToRight),
            |ui| {
                ui.label(
                    RichText::new("main.rs — Tavryne Code")
                        .font(FontId::monospace(10.5))
                        .color(theme.muted),
                );
            },
        );

        cols[2].with_layout(Layout::right_to_left(Align::Center), |ui| {
            Frame::default()
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.0_f32, theme.line))
                .corner_radius(255)
                .inner_margin(Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("NATIVE")
                            .font(FontId::monospace(8.0))
                            .color(theme.muted),
                    );
                });
        });
    });

    ui.painter().hline(
        ui.clip_rect().x_range(),
        ui.clip_rect().bottom() - 0.5,
        Stroke::new(1.0_f32, theme.line),
    );
}

// ---------------------------------------------------------------------------
// Activity rail
// ---------------------------------------------------------------------------

fn activity_rail(ui: &mut egui::Ui, state: &mut EditorState, theme: &EditorTheme) {
    ui.vertical_centered(|ui| {
        ui.add_space(9.0);
        rail_item(ui, state, theme, Some(ActivityView::Files), icon_files);
        rail_item(ui, state, theme, Some(ActivityView::Search), icon_search);
        rail_item(ui, state, theme, Some(ActivityView::Git), icon_git);
        rail_item(ui, state, theme, Some(ActivityView::Run), icon_play);
        ui.add_space((ui.available_height() - RAIL_ITEM - 9.0).max(0.0));
        rail_item(ui, state, theme, None, icon_settings);
        ui.add_space(9.0);
    });

    ui.painter().vline(
        ui.clip_rect().right() - 0.5,
        ui.clip_rect().y_range(),
        Stroke::new(1.0_f32, theme.line),
    );
}

fn rail_item(
    ui: &mut egui::Ui,
    state: &mut EditorState,
    theme: &EditorTheme,
    view: Option<ActivityView>,
    draw: fn(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(RAIL_ITEM, RAIL_ITEM), Sense::click());
    let active = view == Some(state.active_view);
    let hovered = response.hovered();

    if active || hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RAIL_ITEM_RADIUS), theme.panel2);
    }
    if active {
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, vec2(2.0, rect.height())),
            CornerRadius::ZERO,
            theme.accent,
        );
    }

    let color = if active || hovered {
        theme.text
    } else {
        theme.muted
    };
    draw(ui.painter(), rect.shrink(7.0), color);

    if let Some(view) = view {
        if response.clicked() {
            state.active_view = view;
            state.focus = Some(Focus::Rail(view));
        }
        if response.hovered() {
            state.hover = Some(Focus::Rail(view));
        }
    }

    response
}

// ---------------------------------------------------------------------------
// Explorer
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum TreeKind {
    Root,
    Folder,
    File,
}

#[derive(Clone, Copy)]
struct TreeItem {
    depth: u8,
    kind: TreeKind,
    name: &'static str,
    open: bool,
    modified: bool,
}

const TREE: &[TreeItem] = &[
    TreeItem {
        depth: 0,
        kind: TreeKind::Root,
        name: "TAVRYNE",
        open: true,
        modified: false,
    },
    TreeItem {
        depth: 1,
        kind: TreeKind::Folder,
        name: "crates",
        open: true,
        modified: false,
    },
    TreeItem {
        depth: 2,
        kind: TreeKind::Folder,
        name: "app",
        open: false,
        modified: false,
    },
    TreeItem {
        depth: 2,
        kind: TreeKind::Folder,
        name: "buffer",
        open: false,
        modified: false,
    },
    TreeItem {
        depth: 2,
        kind: TreeKind::Folder,
        name: "editor",
        open: false,
        modified: false,
    },
    TreeItem {
        depth: 2,
        kind: TreeKind::Folder,
        name: "syntax",
        open: false,
        modified: false,
    },
    TreeItem {
        depth: 2,
        kind: TreeKind::Folder,
        name: "terminal",
        open: false,
        modified: false,
    },
    TreeItem {
        depth: 2,
        kind: TreeKind::Folder,
        name: "theme",
        open: false,
        modified: false,
    },
    TreeItem {
        depth: 2,
        kind: TreeKind::Folder,
        name: "ui",
        open: false,
        modified: false,
    },
    TreeItem {
        depth: 1,
        kind: TreeKind::Folder,
        name: "assets",
        open: false,
        modified: false,
    },
    TreeItem {
        depth: 1,
        kind: TreeKind::File,
        name: "main.rs",
        open: false,
        modified: true,
    },
    TreeItem {
        depth: 1,
        kind: TreeKind::File,
        name: "Cargo.toml",
        open: false,
        modified: false,
    },
];

fn explorer(ui: &mut egui::Ui, state: &mut EditorState, theme: &EditorTheme) {
    ui.add_space(9.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.label(
            RichText::new("EXPLORER")
                .font(FontId::monospace(8.5))
                .color(theme.muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(12.0);
            ui.label(
                RichText::new("···")
                    .font(FontId::monospace(10.0))
                    .color(theme.muted),
            );
        });
    });
    ui.add_space(8.0);

    for (index, item) in TREE.iter().enumerate() {
        let (rect, response) = ui.allocate_exact_size(
            vec2(ui.available_width(), EXPLORER_ROW_HEIGHT),
            Sense::click(),
        );
        let selected = state.selected_tree == Some(index);
        let hovered = response.hovered();

        if selected || hovered {
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                if selected {
                    theme.panel2
                } else {
                    Color32::from_rgba_premultiplied(9, 9, 9, 10)
                },
            );
        }
        if selected {
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min, vec2(2.0, rect.height())),
                CornerRadius::ZERO,
                theme.accent,
            );
        }

        let x = rect.left() + 10.0 + item.depth as f32 * 12.0;
        let center = rect.center().y;
        let color = match item.kind {
            TreeKind::Root | TreeKind::File => theme.text,
            TreeKind::Folder => theme.muted,
        };

        if item.kind == TreeKind::Folder || item.kind == TreeKind::Root {
            icon_chevron(
                ui.painter(),
                Rect::from_min_size(pos2(x, center - 5.5), vec2(11.0, 11.0)),
                theme.muted,
                item.open,
            );
        } else {
            ui.painter().rect_stroke(
                Rect::from_min_size(pos2(x + 1.5, center - 4.5), vec2(7.0, 9.0)),
                CornerRadius::same(1),
                Stroke::new(1.0_f32, theme.muted),
                StrokeKind::Inside,
            );
        }

        let font = if item.kind == TreeKind::Root {
            FontId::monospace(9.0)
        } else {
            FontId::monospace(TREE_FONT_SIZE)
        };
        ui.painter().text(
            pos2(x + 16.0, center),
            Align2::LEFT_CENTER,
            item.name,
            font,
            color,
        );

        if item.modified {
            ui.painter().text(
                pos2(rect.right() - 10.0, center),
                Align2::RIGHT_CENTER,
                "M",
                FontId::monospace(9.0),
                theme.accent,
            );
        }

        if response.clicked() {
            state.selected_tree = Some(index);
            state.focus = Some(Focus::Tree(index));
        }
        if response.hovered() {
            state.hover = Some(Focus::Tree(index));
        }
    }

    ui.painter().vline(
        ui.clip_rect().right() - 0.5,
        ui.clip_rect().y_range(),
        Stroke::new(1.0_f32, theme.line),
    );
}

// ---------------------------------------------------------------------------
// Tabs
// ---------------------------------------------------------------------------

fn tabs(ui: &mut egui::Ui, state: &mut EditorState, theme: &EditorTheme) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let mut clicked = None;

        for (index, tab) in state.tabs.iter().enumerate() {
            let active = index == state.active_tab;
            let font = FontId::monospace(TAB_FONT_SIZE);
            let text_width = ui
                .fonts(|fonts| fonts.layout_no_wrap(tab.title.to_owned(), font.clone(), theme.text))
                .size()
                .x;
            let width = 12.0
                + if tab.dirty { 11.0 } else { 0.0 }
                + text_width
                + if active { 13.0 } else { 0.0 }
                + 12.0;

            let (rect, response) = ui.allocate_exact_size(vec2(width, TABS_HEIGHT), Sense::click());

            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                if active { theme.bg } else { theme.panel },
            );
            if active {
                ui.painter().rect_filled(
                    Rect::from_min_size(rect.min, vec2(rect.width(), 2.0)),
                    CornerRadius::ZERO,
                    theme.accent,
                );
            }
            ui.painter().vline(
                rect.right() - 0.5,
                rect.y_range(),
                Stroke::new(1.0_f32, theme.line),
            );

            let mut text_x = rect.left() + 12.0;
            if tab.dirty {
                ui.painter()
                    .circle_filled(pos2(text_x + 2.5, rect.center().y), 2.5, theme.accent);
                text_x += 11.0;
            }

            ui.painter().text(
                pos2(text_x, rect.center().y),
                Align2::LEFT_CENTER,
                tab.title,
                font,
                if active { theme.text } else { theme.muted },
            );

            if active {
                ui.painter().text(
                    pos2(rect.right() - 12.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    "×",
                    FontId::monospace(10.5),
                    theme.muted.gamma_multiply(0.5),
                );
            }

            if response.clicked() {
                clicked = Some(index);
            }
        }

        let (add_rect, _) = ui.allocate_exact_size(vec2(34.0, TABS_HEIGHT), Sense::click());
        ui.painter().text(
            add_rect.center(),
            Align2::CENTER_CENTER,
            "+",
            FontId::monospace(15.0),
            theme.muted,
        );

        if let Some(index) = clicked {
            state.active_tab = index;
            state.focus = Some(Focus::Tab(index));
        }
    });

    ui.painter().hline(
        ui.clip_rect().x_range(),
        ui.clip_rect().bottom() - 0.5,
        Stroke::new(1.0_f32, theme.line),
    );
}

// ---------------------------------------------------------------------------
// Breadcrumbs
// ---------------------------------------------------------------------------

fn crumbs(ui: &mut egui::Ui, _state: &mut EditorState, theme: &EditorTheme) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let font = FontId::monospace(CRUMB_FONT_SIZE);
        for (index, part) in ["crates", " / ", "tavryne", " / ", "src", " / ", "main.rs"]
            .iter()
            .enumerate()
        {
            let (color, strong) = if part.trim() == "/" {
                (theme.comment, false)
            } else if index == 6 {
                (theme.text, true)
            } else {
                (theme.muted, false)
            };
            let mut rich = RichText::new(*part).font(font.clone()).color(color);
            if strong {
                rich = rich.strong();
            }
            ui.label(rich);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                RichText::new("Run")
                    .font(FontId::monospace(CRUMB_FONT_SIZE))
                    .color(theme.accent),
            );
            let (icon_rect, _) = ui.allocate_exact_size(vec2(11.0, 11.0), Sense::hover());
            icon_play(ui.painter(), icon_rect, theme.accent);
        });
    });

    ui.painter().hline(
        ui.clip_rect().x_range(),
        ui.clip_rect().bottom() - 0.5,
        Stroke::new(1.0_f32, theme.line),
    );
}

// ---------------------------------------------------------------------------
// Code area
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Tok {
    Key,
    Type,
    Str,
    Num,
    Fn,
    Dim,
    Plain,
}

#[derive(Clone, Copy)]
struct Token {
    text: &'static str,
    kind: Tok,
    cursor: bool,
}

const fn t(text: &'static str, kind: Tok) -> Token {
    Token {
        text,
        kind,
        cursor: false,
    }
}

const fn c(text: &'static str) -> Token {
    Token {
        text,
        kind: Tok::Plain,
        cursor: true,
    }
}

// A short excerpt of the 33-line mock. The full sample is in
// src/components/EditorWindow.tsx and docs/hero-editor/hero-editor.html.
const SAMPLE_CODE: &[&[Token]] = &[
    &[
        t("use ", Tok::Key),
        t("tavryne_buffer", Tok::Type),
        t("::", Tok::Dim),
        t("Buffer", Tok::Type),
        t(";", Tok::Dim),
    ],
    &[],
    &[
        t("fn ", Tok::Key),
        t("main", Tok::Fn),
        t("() -> ", Tok::Dim),
        t("Result", Tok::Type),
        t("<(), ", Tok::Dim),
        t("Error", Tok::Type),
        t("> {", Tok::Dim),
    ],
    &[
        t("    ", Tok::Plain),
        t("let ", Tok::Key),
        t("mut ", Tok::Key),
        c("buf"),
        t(" = ", Tok::Dim),
        t("Buffer", Tok::Type),
        t("::", Tok::Dim),
        t("open", Tok::Fn),
        t("(", Tok::Dim),
        t("\"main.rs\"", Tok::Str),
        t(")?;", Tok::Dim),
    ],
    &[
        t("    ", Tok::Plain),
        t("let ", Tok::Key),
        c("lang"),
        t(" = ", Tok::Dim),
        t("Language", Tok::Type),
        t("::", Tok::Dim),
        t("from_path", Tok::Fn),
        t("(", Tok::Dim),
        c("buf"),
        t(".", Tok::Dim),
        t("path", Tok::Fn),
        t("());", Tok::Dim),
    ],
    &[
        t("    ", Tok::Plain),
        c("buf"),
        t(".", Tok::Dim),
        t("edit", Tok::Fn),
        t("(", Tok::Dim),
        t("Edit", Tok::Type),
        t("::", Tok::Dim),
        t("insert", Tok::Fn),
        t("(", Tok::Dim),
        t("12", Tok::Num),
        t(", ", Tok::Dim),
        t("\"// native\"", Tok::Str),
        t("));", Tok::Dim),
    ],
    &[
        t("    ", Tok::Plain),
        t("println!", Tok::Fn),
        t("(", Tok::Dim),
        t("\"{}\"", Tok::Str),
        t(", ", Tok::Dim),
        c("lang"),
        t(".", Tok::Dim),
        t("highlight", Tok::Fn),
        t("(&", Tok::Dim),
        c("buf"),
        t("));", Tok::Dim),
    ],
    &[
        t("    ", Tok::Plain),
        t("Ok", Tok::Type),
        t("(())", Tok::Dim),
    ],
    &[t("}", Tok::Dim)],
    &[],
    &[
        t("fn ", Tok::Key),
        t("open", Tok::Fn),
        t("(", Tok::Dim),
        c("path"),
        t(": &", Tok::Dim),
        t("Path", Tok::Type),
        t(") -> ", Tok::Dim),
        t("Result", Tok::Type),
        t("<", Tok::Dim),
        t("Buffer", Tok::Type),
        t(", ", Tok::Dim),
        t("Error", Tok::Type),
        t("> {", Tok::Dim),
    ],
    &[
        t("    ", Tok::Plain),
        t("let ", Tok::Key),
        c("text"),
        t(" = ", Tok::Dim),
        t("fs", Tok::Type),
        t("::", Tok::Dim),
        t("read_to_string", Tok::Fn),
        t("(", Tok::Dim),
        c("path"),
        t(")?;", Tok::Dim),
    ],
    &[
        t("    ", Tok::Plain),
        t("let ", Tok::Key),
        t("mut ", Tok::Key),
        c("buf"),
        t(" = ", Tok::Dim),
        t("Buffer", Tok::Type),
        t("::", Tok::Dim),
        t("from", Tok::Fn),
        t("(", Tok::Dim),
        c("text"),
        t(");", Tok::Dim),
    ],
    &[
        t("    ", Tok::Plain),
        t("Ok", Tok::Type),
        t("(", Tok::Dim),
        c("buf"),
        t(")", Tok::Dim),
    ],
    &[t("}", Tok::Dim)],
];

fn code_area(ui: &mut egui::Ui, state: &mut EditorState, theme: &EditorTheme) {
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let gutter_rect = Rect::from_min_size(rect.min, vec2(GUTTER_WIDTH, rect.height()));
    let code_rect = Rect::from_min_max(pos2(gutter_rect.right(), rect.top()), rect.max);

    if response.hovered() {
        let delta = ui.input(|i| i.smooth_scroll_delta);
        state.code_scroll.x = (state.code_scroll.x - delta.x).max(0.0);
        state.code_scroll.y = (state.code_scroll.y - delta.y).max(0.0);
    }

    let content_height = SAMPLE_CODE.len() as f32 * CODE_LINE_HEIGHT + CODE_PADDING_TOP * 2.0;
    let max_y = (content_height - rect.height()).max(0.0);
    state.code_scroll.y = state.code_scroll.y.min(max_y);
    state.code_scroll.x = state.code_scroll.x.min(600.0); // Replace with the longest line.

    let painter = ui.painter().with_clip_rect(rect);
    let code_painter = ui.painter().with_clip_rect(code_rect);

    for index in 0..SAMPLE_CODE.len() {
        let y =
            rect.top() + CODE_PADDING_TOP + index as f32 * CODE_LINE_HEIGHT - state.code_scroll.y;
        if y + CODE_LINE_HEIGHT < rect.top() || y > rect.bottom() {
            continue;
        }

        painter.text(
            pos2(gutter_rect.right() - GUTTER_PADDING_RIGHT, y),
            Align2::RIGHT_TOP,
            (index + 1).to_string(),
            FontId::monospace(GUTTER_FONT_SIZE),
            theme.comment,
        );

        let galley = layout_line(ui, SAMPLE_CODE[index], theme);
        code_painter.galley(
            pos2(code_rect.left() - state.code_scroll.x, y),
            galley,
            theme.text,
        );
    }

    // A real implementation draws a 2px caret and a selection rectangle from
    // the engine's cursor/selection model. The token backgrounds above are only
    // a visual hint of multi-cursor support.
    let _ = state.cursors;
    let _ = state.line;
    let _ = state.column;

    if state.find_open {
        find_bar(ui, theme);
    }
}

fn layout_line(
    ui: &egui::Ui,
    tokens: &[Token],
    theme: &EditorTheme,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    job.wrap = TextWrapping {
        max_width: f32::INFINITY,
        ..Default::default()
    };

    for token in tokens {
        let color = match token.kind {
            Tok::Key => theme.keyword,
            Tok::Type => theme.ty,
            Tok::Str => theme.string,
            Tok::Num => theme.number,
            Tok::Fn => theme.text,
            Tok::Dim => theme.muted,
            Tok::Plain => theme.text,
        };
        job.append(
            token.text,
            0.0,
            TextFormat {
                font_id: FontId::monospace(CODE_FONT_SIZE),
                color,
                background: if token.cursor {
                    theme.selection
                } else {
                    Color32::TRANSPARENT
                },
                line_height: Some(CODE_LINE_HEIGHT),
                ..Default::default()
            },
        );
    }

    ui.fonts(|fonts| fonts.layout_job(job))
}

fn find_bar(ui: &mut egui::Ui, theme: &EditorTheme) {
    let pos = pos2(
        ui.max_rect().right() - FIND_RIGHT - 220.0,
        ui.max_rect().top() + FIND_TOP,
    );

    egui::Area::new(Id::new("editor_find"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ui.ctx(), |ui| {
            Frame::default()
                .fill(theme.panel2)
                .stroke(Stroke::new(1.0_f32, theme.line))
                .corner_radius(3)
                .inner_margin(Margin::symmetric(7, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        icon_search(ui.painter(), icon_rect, theme.text);
                        ui.label(
                            RichText::new("buf")
                                .font(FontId::monospace(9.5))
                                .color(theme.text),
                        );
                        ui.label(
                            RichText::new("2 of 4")
                                .font(FontId::monospace(9.5))
                                .color(theme.muted),
                        );
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (label, on) in [("Aa", true), (".*", false), ("ab", false)] {
                            let rich = RichText::new(label)
                                .font(FontId::monospace(9.5))
                                .color(if on { theme.text } else { theme.muted })
                                .background_color(if on {
                                    theme.selection
                                } else {
                                    Color32::TRANSPARENT
                                });
                            ui.label(rich);
                        }
                    });
                });
        });
}

// ---------------------------------------------------------------------------
// Minimap
// ---------------------------------------------------------------------------

fn minimap(ui: &mut egui::Ui, theme: &EditorTheme) {
    ui.painter().vline(
        ui.clip_rect().left() + 0.5,
        ui.clip_rect().y_range(),
        Stroke::new(1.0_f32, theme.line),
    );

    let inner = ui.clip_rect().shrink2(vec2(9.0, 13.0));
    for index in 0..26usize {
        let width_pct = 28.0 + ((index * 37) % 62) as f32;
        let offset_pct = ((index * 13) % 18) as f32;
        let tone = if index % 7 == 0 {
            theme.keyword
        } else if index % 5 == 0 {
            theme.string
        } else if index % 3 == 0 {
            theme.muted
        } else {
            theme.line
        };
        let bar = Rect::from_min_size(
            pos2(
                inner.left() + inner.width() * offset_pct / 100.0,
                inner.top() + index as f32 * 5.0,
            ),
            vec2(inner.width() * width_pct / 100.0, 2.0),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(1), tone.gamma_multiply(0.55));
    }

    // A real minimap derives widths and tones from the document and draws the
    // viewport rectangle. This sample mirrors the marketing preview.
}

// ---------------------------------------------------------------------------
// Terminal
// ---------------------------------------------------------------------------

const TERMINAL_LINES: &[(&str, bool)] = &[
    ("cargo run --release", true),
    ("   Compiling tavryne v1.1.1", false),
    ("    Finished release [optimized]", false),
    ("     Running target/release/tavryne", false),
];

fn terminal(ui: &mut egui::Ui, theme: &EditorTheme) {
    ui.painter().hline(
        ui.clip_rect().x_range(),
        ui.clip_rect().top() + 0.5,
        Stroke::new(1.0_f32, theme.line),
    );

    Frame::default()
        .inner_margin(Margin::symmetric(12, 0))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 29.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for (index, name) in ["terminal", "problems", "output"].iter().enumerate() {
                        let active = index == 0;
                        if index == 0 {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(vec2(11.0, 11.0), Sense::hover());
                            icon_terminal(ui.painter(), icon_rect, theme.muted);
                        }
                        let response = ui.add(
                            egui::Label::new(
                                RichText::new(*name)
                                    .font(FontId::monospace(9.0))
                                    .color(if active { theme.text } else { theme.muted }),
                            )
                            .sense(Sense::click()),
                        );
                        if active {
                            ui.painter().hline(
                                response.rect.x_range(),
                                response.rect.bottom() - 0.5,
                                Stroke::new(1.0_f32, theme.accent),
                            );
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("⌃J")
                                .font(FontId::monospace(8.5))
                                .color(theme.muted),
                        );
                    });
                },
            );
        });

    ui.painter().hline(
        ui.clip_rect().x_range(),
        ui.clip_rect().top() + 29.0,
        Stroke::new(1.0_f32, theme.line),
    );

    Frame::default()
        .inner_margin(Margin {
            left: 12,
            right: 12,
            top: 8,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (text, prompt) in TERMINAL_LINES {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if *prompt {
                        ui.label(
                            RichText::new("$ ")
                                .font(FontId::monospace(10.0))
                                .color(theme.accent),
                        );
                    }
                    ui.label(
                        RichText::new(*text)
                            .font(FontId::monospace(10.0))
                            .color(theme.text),
                    );
                });
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(
                    RichText::new("$ ")
                        .font(FontId::monospace(10.0))
                        .color(theme.accent),
                );
                // The site uses a 6x12 blinking block. In egui, animate this
                // with ctx.input(|i| i.time) and request_repaint.
                let (caret, _) = ui.allocate_exact_size(vec2(6.0, 12.0), Sense::hover());
                ui.painter()
                    .rect_filled(caret, CornerRadius::ZERO, theme.cursor);
            });
        });
}

// ---------------------------------------------------------------------------
// Status bar
// ---------------------------------------------------------------------------

fn statusbar(ui: &mut egui::Ui, state: &EditorState, theme: &EditorTheme) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.label(
            RichText::new("main*")
                .font(FontId::monospace(STATUS_FONT_SIZE))
                .color(theme.accent),
        );

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let (icon_rect, _) = ui.allocate_exact_size(vec2(11.0, 11.0), Sense::hover());
            icon_git(ui.painter(), icon_rect, theme.muted);
            ui.label(
                RichText::new("main")
                    .font(FontId::monospace(STATUS_FONT_SIZE))
                    .color(theme.muted),
            );
        });

        ui.label(
            RichText::new("0 problems")
                .font(FontId::monospace(STATUS_FONT_SIZE))
                .color(theme.green),
        );

        let position = format!("Ln {}, Col {}", state.line, state.column);
        let cursors = format!("{} cursors", state.cursors);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for text in ["Rust", "UTF-8", position.as_str(), cursors.as_str()] {
                ui.label(
                    RichText::new(text)
                        .font(FontId::monospace(STATUS_FONT_SIZE))
                        .color(theme.muted),
                );
            }
        });
    });

    ui.painter().hline(
        ui.clip_rect().x_range(),
        ui.clip_rect().top() + 0.5,
        Stroke::new(1.0_f32, theme.line),
    );
}

// ---------------------------------------------------------------------------
// Icons
//
// These are shape-drawn approximations of the exact SVG paths in icons.svg.
// Keep the 24-unit coordinate system and the 1.7-unit stroke. For the gear and
// the file outline, the SVG has rounded joins that egui's Shape::line does not
// reproduce; use the exact path if pixel fidelity matters, or rasterise the
// sprite at 2x-3x and upload it as a texture.
// ---------------------------------------------------------------------------

fn p(rect: Rect, x: f32, y: f32) -> Pos2 {
    pos2(
        rect.min.x + rect.width() * x / 24.0,
        rect.min.y + rect.height() * y / 24.0,
    )
}

fn stroke_for(rect: Rect, color: Color32) -> Stroke {
    Stroke::new(1.7 * rect.width() / 24.0, color)
}

fn polyline(painter: &egui::Painter, rect: Rect, points: &[(f32, f32)], color: Color32) {
    let points: Vec<Pos2> = points.iter().map(|&(x, y)| p(rect, x, y)).collect();
    painter.add(Shape::line(points, stroke_for(rect, color)));
}

fn icon_files(painter: &egui::Painter, rect: Rect, color: Color32) {
    polyline(
        painter,
        rect,
        &[
            (14.0, 3.0),
            (7.0, 3.0),
            (5.0, 5.0),
            (5.0, 19.0),
            (7.0, 21.0),
            (17.0, 21.0),
            (19.0, 19.0),
            (19.0, 8.0),
            (14.0, 3.0),
        ],
        color,
    );
    polyline(
        painter,
        rect,
        &[(14.0, 3.0), (14.0, 8.0), (19.0, 8.0)],
        color,
    );
    polyline(painter, rect, &[(9.0, 13.0), (15.0, 13.0)], color);
    polyline(painter, rect, &[(9.0, 17.0), (13.0, 17.0)], color);
}

fn icon_search(painter: &egui::Painter, rect: Rect, color: Color32) {
    painter.circle_stroke(
        p(rect, 11.0, 11.0),
        rect.width() * 6.5 / 24.0,
        stroke_for(rect, color),
    );
    polyline(painter, rect, &[(16.0, 16.0), (20.5, 20.5)], color);
}

fn icon_git(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = stroke_for(rect, color);
    let radius = rect.width() * 2.5 / 24.0;
    for (x, y) in [(6.0, 6.0), (6.0, 18.0), (18.0, 8.0)] {
        painter.circle_stroke(p(rect, x, y), radius, stroke);
    }
    polyline(painter, rect, &[(6.0, 8.5), (6.0, 15.5)], color);
    polyline(
        painter,
        rect,
        &[(8.5, 6.0), (13.0, 6.0), (16.0, 9.0), (16.0, 9.5)],
        color,
    );
}

fn icon_play(painter: &egui::Painter, rect: Rect, color: Color32) {
    painter.add(Shape::convex_polygon(
        vec![p(rect, 7.0, 4.5), p(rect, 7.0, 19.5), p(rect, 19.0, 12.0)],
        color,
        Stroke::NONE,
    ));
}

fn icon_settings(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = stroke_for(rect, color);
    let center = p(rect, 12.0, 12.0);
    painter.circle_stroke(center, rect.width() * 3.0 / 24.0, stroke);
    // Eight teeth stand in for the SVG gear path. A real port should use the
    // exact path or a rasterised sprite.
    for step in 0..8 {
        let angle = step as f32 * std::f32::consts::TAU / 8.0;
        let inner = rect.width() * 4.6 / 24.0;
        let outer = rect.width() * 6.4 / 24.0;
        painter.line_segment(
            [
                pos2(
                    center.x + angle.cos() * inner,
                    center.y + angle.sin() * inner,
                ),
                pos2(
                    center.x + angle.cos() * outer,
                    center.y + angle.sin() * outer,
                ),
            ],
            stroke,
        );
    }
}

fn icon_chevron(painter: &egui::Painter, rect: Rect, color: Color32, open: bool) {
    if open {
        polyline(
            painter,
            rect,
            &[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)],
            color,
        );
    } else {
        polyline(
            painter,
            rect,
            &[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)],
            color,
        );
    }
}

fn icon_terminal(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = stroke_for(rect, color);
    painter.rect_stroke(
        Rect::from_min_max(p(rect, 3.0, 4.0), p(rect, 21.0, 20.0)),
        CornerRadius::same(2),
        stroke,
        StrokeKind::Inside,
    );
    polyline(
        painter,
        rect,
        &[(7.0, 9.0), (10.0, 12.0), (7.0, 15.0)],
        color,
    );
    polyline(painter, rect, &[(13.0, 15.0), (17.0, 15.0)], color);
}
