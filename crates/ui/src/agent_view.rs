//! AI agent workspace: chats, transcript, permissions and composer.
//!
//! Everything that touches disk or starts a process lives in the application
//! core ([`tavryne_app::AgentState`]). This module renders that projection and
//! returns [`AgentAction`] values; the shell forwards them to the core.

use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Key, Layout, Margin, Pos2, Rect, Response,
    RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2,
};
use tavryne_agent::{Chat, ChatView, Item, PermissionRequest, Status, UsageReport};
use tavryne_app::Application;
use tavryne_theme::Theme;

use crate::design;
use crate::util::{color32, color32_alpha, truncate_end};

const CHAT_COLUMN: f32 = 260.0;
const CHANGES_COLUMN: f32 = 300.0;
const MIN_COLUMN: f32 = 200.0;
const MAX_COLUMN: f32 = 520.0;
const MIN_CENTER: f32 = 420.0;
const BUBBLE_MAX: f32 = 720.0;
const CONTENT_MAX: f32 = 900.0;
const COLUMN_GAP: f32 = 10.0;
const HEADER_HEIGHT: f32 = 42.0;

const BODY: f32 = 14.0;
const SMALL: f32 = 12.0;
const TITLE: f32 = 13.0;

/// Transient state for the agent surfaces.
pub struct AgentUi {
    /// Whether the full-window agent workspace is open.
    pub full: bool,
    /// Whether the saved-chat column is shown in the full workspace.
    pub show_chats: bool,
    /// Whether the changes column is shown in the full workspace.
    pub show_changes: bool,
    /// Draft in the prompt box.
    pub draft: String,
    /// Ask the composer to take keyboard focus on its next frame.
    pub focus_composer: bool,
    /// Inline rename: `(chat id, draft title)`.
    pub rename: Option<(u64, String)>,
    /// The change whose diff is expanded in the changes column.
    pub changes_open: Option<String>,
    /// Width of the saved-chat column, dragged from its right edge.
    pub chats_width: f32,
    /// Width of the changes column, dragged from its left edge.
    pub changes_width: f32,
}

impl AgentUi {
    pub fn new() -> Self {
        Self {
            full: false,
            show_chats: true,
            show_changes: true,
            draft: String::new(),
            focus_composer: false,
            rename: None,
            changes_open: None,
            chats_width: CHAT_COLUMN,
            changes_width: CHANGES_COLUMN,
        }
    }
}

impl Default for AgentUi {
    fn default() -> Self {
        Self::new()
    }
}

/// A request produced by the agent UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentAction {
    OpenFull,
    CloseFull,
    CloseDock,
    NewChat,
    Settings,
    Select(u64),
    Send,
    Cancel,
    Permission(bool),
    Archive(u64, bool),
    Pin(u64, bool),
    Delete(u64),
    Rename(u64, String),
    SetView(ChatView),
    ToggleWorkspace,
}

/// Draw the agent view inside the primary sidebar.
pub fn show_sidebar(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
) -> Option<AgentAction> {
    let mut action = None;
    Frame::new()
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            sidebar_header(ui, app, state, theme, &mut action);
            ui.add_space(8.0);
            chat_list(ui, app, state, theme, &mut action);
        });
    action
}

/// Draw the compact agent chat docked on the right edge.
pub fn show_dock(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
) -> Option<AgentAction> {
    let mut action = None;
    Frame::new()
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            dock_header(ui, app, state, theme, &mut action);
            hairline(ui, theme);
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.add_space(8.0);
                composer(ui, app, state, theme, &mut action, false);
                ui.add_space(10.0);
                transcript(ui, app, state, theme, false, &mut action);
            });
        });
    action
}

/// Draw the full-window agent workspace with chat, transcript and changes.
pub fn show_full(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
) -> Option<AgentAction> {
    let mut action = None;
    Frame::new().inner_margin(Margin::same(10)).show(ui, |ui| {
        let height = ui.available_height();
        let total = ui.available_width();
        let viewport = ui.ctx().screen_rect().width();
        let show_chats = state.show_chats && viewport >= 860.0;
        let show_changes = state.show_changes && viewport >= 1180.0;
        let gaps = if show_chats && show_changes {
            COLUMN_GAP * 2.0
        } else if show_chats || show_changes {
            COLUMN_GAP
        } else {
            0.0
        };
        let max_right = if show_chats {
            (total - gaps - state.chats_width - MIN_CENTER).max(MIN_COLUMN)
        } else {
            MAX_COLUMN
        };
        state.changes_width = state
            .changes_width
            .clamp(MIN_COLUMN, MAX_COLUMN.min(max_right));
        let max_left = if show_changes {
            (total - gaps - state.changes_width - MIN_CENTER).max(MIN_COLUMN)
        } else {
            MAX_COLUMN
        };
        state.chats_width = state
            .chats_width
            .clamp(MIN_COLUMN, MAX_COLUMN.min(max_left));
        let rail = if show_chats {
            state.chats_width + COLUMN_GAP
        } else {
            0.0
        };
        let changes = if show_changes {
            state.changes_width + COLUMN_GAP
        } else {
            0.0
        };
        let center_w = (total - rail - changes).max(320.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if show_chats {
                rail_column(ui, app, state, theme, height, &mut action);
                column_edge(
                    ui,
                    theme,
                    height,
                    &mut state.chats_width,
                    MIN_COLUMN,
                    MAX_COLUMN.min(max_left),
                    false,
                );
            }
            center_column(ui, app, state, theme, height, center_w, &mut action);
            if show_changes {
                column_edge(
                    ui,
                    theme,
                    height,
                    &mut state.changes_width,
                    MIN_COLUMN,
                    MAX_COLUMN.min(max_right),
                    true,
                );
                changes_column(ui, app, state, theme, height, &mut action);
            }
        });
    });
    action
}

// Headers ------------------------------------------------------------------

fn sidebar_header(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
    action: &mut Option<AgentAction>,
) {
    let muted = color32(theme.colors.muted);
    ui.horizontal(|ui| {
        ui.label(micro("AGENT", theme));
        let (_, tint) = agent_status(app, theme);
        status_dot(ui, tint, agent_status(app, theme).0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, "\u{2715}", "Close the agent panel", theme, false).clicked() {
                *action = Some(if state.full {
                    AgentAction::CloseFull
                } else {
                    AgentAction::CloseDock
                });
            }
            if icon_button(
                ui,
                "\u{2922}",
                "Open the full agent workspace",
                theme,
                false,
            )
            .clicked()
            {
                *action = Some(AgentAction::OpenFull);
            }
            if icon_button(ui, "\u{2b}", "Start a new chat", theme, false).clicked() {
                state.draft.clear();
                *action = Some(AgentAction::NewChat);
            }
        });
    });
    ui.add_space(3.0);
    let (label, _) = agent_status(app, theme);
    ui.label(chrome(label, SMALL, muted));
}

fn rail_header(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
    action: &mut Option<AgentAction>,
) {
    let muted = color32(theme.colors.muted);
    if rail_new_chat(ui, theme) {
        state.draft.clear();
        *action = Some(AgentAction::NewChat);
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(chrome("Chats", 11.0, muted).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let view = app.agent().view;
            ui.menu_button(
                chrome(format!("{} \u{25be}", view.label()), SMALL, muted),
                |ui| {
                    for option in ChatView::ALL {
                        let selected = view == option;
                        if ui
                            .selectable_label(
                                selected,
                                chrome(option.label(), 12.5, color32(theme.colors.foreground)),
                            )
                            .clicked()
                        {
                            *action = Some(AgentAction::SetView(option));
                            ui.close();
                        }
                    }
                },
            );
        });
    });
    ui.add_space(6.0);
}

fn dock_header(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
    action: &mut Option<AgentAction>,
) {
    let foreground = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);
    let width = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(width, 40.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            agent_glyph(ui, theme, 18.0);
            ui.label(chrome(agent_name(app), 14.0, foreground));
            ui.label(chrome("\u{25be}", 10.0, muted));
            let (label, tint) = agent_status(app, theme);
            status_dot(ui, tint, label);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, "\u{2715}", "Close the agent panel", theme, false).clicked() {
                    *action = Some(if state.full {
                        AgentAction::CloseFull
                    } else {
                        AgentAction::CloseDock
                    });
                }
                if icon_button(ui, "\u{2699}", "Agent settings", theme, false).clicked() {
                    *action = Some(AgentAction::Settings);
                }
                if icon_button(
                    ui,
                    "\u{2922}",
                    "Open the full agent workspace",
                    theme,
                    false,
                )
                .clicked()
                {
                    *action = Some(AgentAction::OpenFull);
                }
                if icon_button(ui, "\u{2b}", "Start a new chat", theme, false).clicked() {
                    state.draft.clear();
                    *action = Some(AgentAction::NewChat);
                }
            });
        },
    );
}

fn workspace_header(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
    action: &mut Option<AgentAction>,
) {
    let foreground = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);
    Frame::new()
        .inner_margin(Margin::symmetric(12, 0))
        .show(ui, |ui| {
            ui.set_min_height(HEADER_HEIGHT - 1.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.horizontal_centered(|ui| {
                if icon_button(
                    ui,
                    "\u{25e7}",
                    if state.show_chats {
                        "Hide chats"
                    } else {
                        "Show chats"
                    },
                    theme,
                    state.show_chats,
                )
                .clicked()
                {
                    state.show_chats = !state.show_chats;
                }
                ui.add_space(2.0);
                ui.label(chrome(agent_name(app), 14.0, foreground));
                ui.label(chrome("\u{25be}", 10.0, muted));
                let (label, tint) = agent_status(app, theme);
                status_dot(ui, tint, label);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(
                        ui,
                        "\u{25e8}",
                        if state.show_changes {
                            "Hide changes"
                        } else {
                            "Show changes"
                        },
                        theme,
                        state.show_changes,
                    )
                    .clicked()
                    {
                        state.show_changes = !state.show_changes;
                    }
                    ui.menu_button(chrome("\u{22ef}", 16.0, muted), |ui| {
                        if ui.button(chrome("New chat", 12.5, foreground)).clicked() {
                            state.draft.clear();
                            *action = Some(AgentAction::NewChat);
                            ui.close();
                        }
                        if ui
                            .button(chrome("Agent settings\u{2026}", 12.5, foreground))
                            .clicked()
                        {
                            *action = Some(AgentAction::Settings);
                            ui.close();
                        }
                        let chats = if state.show_chats {
                            "Hide chats"
                        } else {
                            "Show chats"
                        };
                        if ui.button(chrome(chats, 12.5, foreground)).clicked() {
                            state.show_chats = !state.show_chats;
                            ui.close();
                        }
                        let changes = if state.show_changes {
                            "Hide changes"
                        } else {
                            "Show changes"
                        };
                        if ui.button(chrome(changes, 12.5, foreground)).clicked() {
                            state.show_changes = !state.show_changes;
                            ui.close();
                        }
                        if ui
                            .button(chrome("Close workspace", 12.5, foreground))
                            .clicked()
                        {
                            *action = Some(AgentAction::CloseFull);
                            ui.close();
                        }
                    });
                    if icon_button(ui, "\u{2699}", "Agent settings", theme, false).clicked() {
                        *action = Some(AgentAction::Settings);
                    }
                    if icon_button(
                        ui,
                        "\u{21ba}",
                        if state.show_chats {
                            "Hide chat history"
                        } else {
                            "Show chat history"
                        },
                        theme,
                        state.show_chats,
                    )
                    .clicked()
                    {
                        state.show_chats = !state.show_chats;
                    }
                });
            });
        });
    hairline(ui, theme);
}

// Columns ------------------------------------------------------------------

/// A ten-pixel draggable strip between two agent cards. The accent grip only
/// appears on hover or while dragging, matching the reference's column edges.
fn column_edge(
    ui: &mut Ui,
    theme: &Theme,
    height: f32,
    width: &mut f32,
    min: f32,
    max: f32,
    right_edge: bool,
) {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(COLUMN_GAP, height), Sense::click_and_drag());
    let response = response.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    let active = response.dragged();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        let delta = ui.input(|input| input.pointer.delta().x);
        let change = if right_edge { -delta } else { delta };
        *width = (*width + change).clamp(min, max.max(min));
    }
    if active || response.hovered() {
        let bar_height = (height * 0.12).max(24.0).min(height);
        let bar = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.center().y),
            Vec2::new(2.0, bar_height),
        );
        ui.painter().rect_filled(
            bar,
            CornerRadius::same(1),
            color32_alpha(theme.colors.accent, if active { 255 } else { 180 }),
        );
    }
}

fn rail_column(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
    height: f32,
    action: &mut Option<AgentAction>,
) {
    Frame::new()
        .fill(color32(theme.colors.editor))
        .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(CHAT_COLUMN - 16.0);
            ui.set_min_height((height - 16.0).max(200.0));
            ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
            rail_header(ui, app, state, theme, action);
            chat_list(ui, app, state, theme, action);
        });
}

fn center_column(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
    height: f32,
    width: f32,
    action: &mut Option<AgentAction>,
) {
    Frame::new()
        .fill(color32(theme.colors.editor))
        .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
        .corner_radius(CornerRadius::same(8))
        .show(ui, |ui| {
            ui.set_width(width.max(320.0));
            ui.set_min_height(height.max(240.0));
            ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
            workspace_header(ui, app, state, theme, action);
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(0, 12))
                    .show(ui, |ui| {
                        let avail = ui.available_width();
                        let pad = ((avail - CONTENT_MAX) * 0.5).max(16.0);
                        ui.horizontal_top(|ui| {
                            ui.add_space(pad);
                            ui.vertical(|ui| {
                                ui.set_width((avail - pad * 2.0).max(200.0));
                                composer(ui, app, state, theme, action, true);
                            });
                        });
                    });
                transcript(ui, app, state, theme, true, action);
            });
        });
}

fn changes_column(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
    height: f32,
    action: &mut Option<AgentAction>,
) {
    let _ = action;
    Frame::new()
        .fill(color32(theme.colors.editor))
        .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
        .corner_radius(CornerRadius::same(8))
        .show(ui, |ui| {
            ui.set_width(CHANGES_COLUMN);
            ui.set_min_height(height.max(200.0));
            ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
            changes_header(ui, app, state, theme);
            hairline(ui, theme);
            changes_body(ui, app, state, theme);
        });
}

// Chat list ----------------------------------------------------------------

fn rail_new_chat(ui: &mut Ui, theme: &Theme) -> bool {
    let foreground = color32(theme.colors.foreground);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
    let fill = if response.hovered() {
        color32_alpha(theme.colors.foreground, 12)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    ui.painter().text(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        "\u{2b}",
        design::ui(15.0),
        foreground,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        "New chat",
        design::ui(14.0),
        foreground,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn chat_list(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
    action: &mut Option<AgentAction>,
) {
    let muted = color32(theme.colors.muted);
    let view = app.agent().view;
    let busy = if app.agent().busy {
        app.agent().active.into_iter().collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let now = tavryne_agent::util::now_ms();
    let today = tavryne_agent::util::today_start_ms();
    let groups = tavryne_agent::chat::group_chats(app.agent().chats(), view, &busy, now, today);

    ScrollArea::vertical()
        .id_salt("agent-chat-list")
        .auto_shrink([false, false])
        .max_height((ui.available_height() - 4.0).max(80.0))
        .show(ui, |ui| {
            if groups.is_empty() {
                ui.add_space(12.0);
                ui.label(
                    chrome("No chats yet. Each answer is saved here.", SMALL, muted).italics(),
                );
                return;
            }
            for (heading, indices) in groups {
                if !heading.is_empty() {
                    ui.add_space(12.0);
                    micro_header(ui, &heading.to_uppercase(), theme);
                    ui.add_space(4.0);
                }
                for index in indices {
                    let Some(chat) = app.agent().chats().get(index) else {
                        continue;
                    };
                    if let Some((id, draft)) = state.rename.as_mut() {
                        if *id == chat.id {
                            ui.add_space(2.0);
                            let response = ui.add(
                                TextEdit::singleline(draft)
                                    .font(design::ui(13.0))
                                    .desired_width(ui.available_width()),
                            );
                            response.request_focus();
                            if ui.input(|input| input.key_pressed(Key::Enter)) {
                                *action = Some(AgentAction::Rename(chat.id, draft.clone()));
                                state.rename = None;
                            }
                            if response.lost_focus()
                                && ui.input(|input| input.key_pressed(Key::Escape))
                            {
                                state.rename = None;
                            }
                            ui.add_space(2.0);
                            continue;
                        }
                    }
                    chat_row(ui, app, chat, state, theme, now, &busy, action);
                }
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn chat_row(
    ui: &mut Ui,
    app: &Application,
    chat: &Chat,
    state: &mut AgentUi,
    theme: &Theme,
    now: u64,
    busy: &[u64],
    action: &mut Option<AgentAction>,
) {
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let accent = color32(theme.colors.accent);
    let selected = app.agent().active == Some(chat.id);
    let working = busy.contains(&chat.id);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.0), Sense::click());
    let fill = if selected {
        color32(theme.colors.panel2)
    } else if response.hovered() {
        color32_alpha(theme.colors.foreground, 7)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    if selected {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, color32(theme.colors.border)),
            egui::StrokeKind::Inside,
        );
    }
    let pad = 11.0;
    let mut x = rect.left() + pad;
    if chat.pinned {
        ui.painter().text(
            Pos2::new(x, rect.top() + 9.0),
            Align2::LEFT_TOP,
            "\u{1f4cc}",
            design::ui(11.0),
            muted,
        );
        x += 15.0;
    }
    let available = (rect.right() - pad - x).max(40.0);
    let title = truncate_end(&chat.title, chars_for(available, TITLE));
    ui.painter().text(
        Pos2::new(x, rect.top() + 8.0),
        Align2::LEFT_TOP,
        title,
        design::ui(TITLE),
        foreground,
    );
    let (age, age_color) = if working {
        ("Working now".to_string(), accent)
    } else {
        (ago(now, chat.updated), muted)
    };
    ui.painter().text(
        Pos2::new(x, rect.top() + 30.0),
        Align2::LEFT_TOP,
        age,
        design::ui(11.0),
        age_color,
    );
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        *action = Some(AgentAction::Select(chat.id));
    }
    response.context_menu(|ui| {
        if ui
            .button(chrome("Rename\u{2026}", 12.5, foreground))
            .clicked()
        {
            state.rename = Some((chat.id, chat.title.clone()));
            ui.close();
        }
        let pin = if chat.pinned { "Unpin" } else { "Pin" };
        if ui.button(chrome(pin, 12.5, foreground)).clicked() {
            *action = Some(AgentAction::Pin(chat.id, !chat.pinned));
            ui.close();
        }
        let archive = if chat.archived {
            "Unarchive"
        } else {
            "Archive"
        };
        if ui.button(chrome(archive, 12.5, foreground)).clicked() {
            *action = Some(AgentAction::Archive(chat.id, !chat.archived));
            ui.close();
        }
        if ui.button(chrome("Delete", 12.5, foreground)).clicked() {
            *action = Some(AgentAction::Delete(chat.id));
            ui.close();
        }
    });
}

fn ago(now: u64, updated: u64) -> String {
    let delta = now.saturating_sub(updated);
    let minutes = delta / 60_000;
    if minutes < 1 {
        "now".to_string()
    } else if minutes < 60 {
        format!("{minutes} min ago")
    } else if minutes < 24 * 60 {
        format!("{} h ago", minutes / 60)
    } else if minutes < 48 * 60 {
        "yesterday".to_string()
    } else {
        format!("{} days ago", minutes / (24 * 60))
    }
}

// Changes ------------------------------------------------------------------

struct Change {
    path: String,
    text: String,
    added: usize,
    removed: usize,
}

fn changes_header(ui: &mut Ui, app: &Application, state: &mut AgentUi, theme: &Theme) {
    let foreground = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);
    let count = changes_for(app).len();
    Frame::new()
        .inner_margin(Margin::symmetric(12, 0))
        .show(ui, |ui| {
            ui.set_min_height(HEADER_HEIGHT - 1.0);
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.horizontal_centered(|ui| {
                ui.label(chrome("\u{25e8}", 13.0, muted));
                ui.label(chrome("Changes", 14.0, foreground));
                ui.label(chrome(count.to_string(), 12.0, muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, "\u{26f6}", "Hide changes", theme, false).clicked() {
                        state.show_changes = false;
                    }
                });
            });
        });
}

fn changes_body(ui: &mut Ui, app: &Application, state: &mut AgentUi, theme: &Theme) {
    let muted = color32(theme.colors.muted);
    let changes = changes_for(app);
    if changes.is_empty() {
        Frame::new()
            .inner_margin(Margin::symmetric(12, 12))
            .show(ui, |ui| {
                ui.label(chrome(
                    "Files the agent edits show up here, with a diff a click away.",
                    12.5,
                    muted,
                ));
            });
        return;
    }
    ScrollArea::vertical()
        .id_salt("agent-changes-list")
        .auto_shrink([false, false])
        .max_height((ui.available_height() - 4.0).max(80.0))
        .show(ui, |ui| {
            Frame::new()
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    for change in &changes {
                        change_row(ui, change, state, theme);
                        ui.add_space(4.0);
                    }
                });
        });
}

fn changes_for(app: &Application) -> Vec<Change> {
    let mut changes: Vec<Change> = Vec::new();
    let Some(chat) = app.agent().active_chat() else {
        return changes;
    };
    for item in &chat.messages {
        let Item::Diff { path, text } = item else {
            continue;
        };
        let (added, removed) = diff_counts(text);
        if let Some(existing) = changes.iter_mut().find(|change| change.path == *path) {
            existing.text = text.clone();
            existing.added = added;
            existing.removed = removed;
        } else {
            changes.push(Change {
                path: path.clone(),
                text: text.clone(),
                added,
                removed,
            });
        }
    }
    changes
}

fn change_row(ui: &mut Ui, change: &Change, state: &mut AgentUi, theme: &Theme) {
    let foreground = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);
    let open = state.changes_open.as_deref() == Some(change.path.as_str());
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 44.0), Sense::click());
    let fill = if open {
        color32_alpha(theme.colors.accent, 14)
    } else if response.hovered() {
        color32_alpha(theme.colors.foreground, 7)
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    painter.text(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        "\u{25a4}",
        design::ui(13.0),
        color32(theme.colors.accent_secondary),
    );
    let name = change
        .path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(change.path.as_str());
    let dir = change
        .path
        .rsplit_once(['/', '\\'])
        .map(|(dir, _)| dir)
        .unwrap_or("");
    let text_x = rect.left() + 29.0;
    let text_w = (rect.width() - 29.0 - 66.0).max(60.0);
    painter.text(
        Pos2::new(text_x, rect.top() + 7.0),
        Align2::LEFT_TOP,
        truncate_end(name, chars_for(text_w, TITLE)),
        design::ui(TITLE),
        foreground,
    );
    painter.text(
        Pos2::new(text_x, rect.top() + 25.0),
        Align2::LEFT_TOP,
        truncate_end(dir, chars_for(text_w, SMALL)),
        design::ui(SMALL),
        muted,
    );
    let mut x = rect.right() - 10.0;
    if change.removed > 0 {
        let label = format!("\u{2212}{}", change.removed);
        let w = design::text_width(painter, &design::ui(SMALL), &label);
        painter.text(
            Pos2::new(x, rect.top() + 7.0),
            Align2::RIGHT_TOP,
            label,
            design::ui(SMALL),
            color32(theme.colors.error),
        );
        x -= w + 6.0;
    }
    if change.added > 0 {
        let label = format!("+{}", change.added);
        painter.text(
            Pos2::new(x, rect.top() + 7.0),
            Align2::RIGHT_TOP,
            label,
            design::ui(SMALL),
            color32(theme.colors.success),
        );
    }
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(change.path.as_str());
    if response.clicked() {
        state.changes_open = if open {
            None
        } else {
            Some(change.path.clone())
        };
    }
    if open {
        ui.add_space(2.0);
        Frame::new()
            .fill(color32(theme.colors.background))
            .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(9))
            .show(ui, |ui| {
                ScrollArea::both()
                    .id_salt(("agent-change-diff", &change.path))
                    .auto_shrink([false, false])
                    .max_height(320.0)
                    .show(ui, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        for line in change.text.lines().take(900) {
                            let color = diff_line_color(line, theme);
                            ui.label(RichText::new(line).font(design::mono(11.0)).color(color));
                        }
                    });
            });
    }
}

fn diff_counts(text: &str) -> (usize, usize) {
    let mut added = 0;
    let mut removed = 0;
    for line in text.lines() {
        if line.starts_with("+++") || line.starts_with("---") {
            continue;
        }
        if line.starts_with('+') {
            added += 1;
        } else if line.starts_with('-') {
            removed += 1;
        }
    }
    (added, removed)
}

fn diff_line_color(line: &str, theme: &Theme) -> Color32 {
    if line.starts_with("+++") || line.starts_with("---") {
        color32(theme.colors.muted)
    } else if line.starts_with("@@") {
        color32(theme.colors.accent_secondary)
    } else if line.starts_with('+') {
        color32(theme.colors.success)
    } else if line.starts_with('-') {
        color32(theme.colors.error)
    } else {
        color32(theme.colors.foreground)
    }
}

// Transcript ---------------------------------------------------------------

fn transcript(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
    full: bool,
    action: &mut Option<AgentAction>,
) {
    let Some(chat) = app.agent().active_chat() else {
        empty_state(ui, app, theme, full);
        return;
    };
    let muted = color32(theme.colors.muted);
    if let Some(request) = &app.agent().permission {
        permission_card(ui, request, theme, action);
    }
    if let Some(usage) = &app.agent().usage {
        usage_row(ui, usage, theme);
    }
    if app.agent().limit_hit {
        Frame::new()
            .fill(color32_alpha(theme.colors.warning, 24))
            .inner_margin(Margin::symmetric(12, 8))
            .corner_radius(CornerRadius::same(8))
            .show(ui, |ui| {
                ui.label(chrome(
                    "The agent hit a usage limit. Try again when it resets.",
                    12.0,
                    color32(theme.colors.warning),
                ));
            });
    }
    let sticky = app.agent().busy;
    ScrollArea::vertical()
        .id_salt("agent-transcript")
        .stick_to_bottom(sticky)
        .auto_shrink([false, false])
        .max_height(ui.available_height().max(120.0))
        .show(ui, |ui| {
            if chat.messages.is_empty() {
                ui.add_space(18.0);
                ui.label(chrome("Send a message to start.", BODY, muted).italics());
            }
            let name = agent_name(app);
            let width = ui.available_width();
            let pad = if full {
                ((width - CONTENT_MAX) * 0.5).max(16.0)
            } else {
                10.0
            };
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width((width - pad * 2.0).max(180.0));
                    for (index, item) in chat.messages.iter().enumerate() {
                        let prev = index.checked_sub(1).and_then(|j| chat.messages.get(j));
                        let speaker = matches!(item, Item::Text(_))
                            && matches!(
                                prev,
                                None | Some(Item::User(_))
                                    | Some(Item::Note(..))
                                    | Some(Item::Branch(_))
                            );
                        if index > 0 {
                            let gap = match item {
                                Item::User(_) => 24.0,
                                Item::Tool { .. } | Item::Thought(_) => 8.0,
                                _ => 17.0,
                            };
                            ui.add_space(gap);
                        }
                        transcript_item(ui, item, state, theme, index, speaker, &name);
                    }
                });
            });
            if app.agent().busy {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(chrome("Working\u{2026}", 12.5, muted));
                    if ui
                        .add(egui::Button::new(chrome("Stop", 12.0, muted)).small())
                        .clicked()
                    {
                        *action = Some(AgentAction::Cancel);
                    }
                });
            }
        });
}

fn empty_state(ui: &mut Ui, app: &Application, theme: &Theme, full: bool) {
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    ui.vertical_centered(|ui| {
        ui.add_space(if full { 90.0 } else { 24.0 });
        ui.label(chrome("\u{2726}", 30.0, color32(theme.colors.accent)));
        ui.add_space(8.0);
        ui.label(chrome(
            "Ask the agent to change this workspace",
            15.0,
            foreground,
        ));
        ui.add_space(6.0);
        let installed = tavryne_agent::catalog::installed();
        if installed.is_empty() {
            ui.label(chrome("No ACP agent was found on PATH.", 12.5, muted));
            ui.label(chrome(
                "Install OpenCode, Claude Agent or Codex to begin.",
                12.0,
                muted,
            ));
        } else {
            ui.label(chrome(format!("Using {}", agent_name(app)), 12.5, muted));
        }
        if !app.agent().busy {
            ui.add_space(10.0);
            ui.label(chrome(
                "Ctrl+Shift+A focuses this panel; Ctrl+Shift+L docks it.",
                12.0,
                muted,
            ));
        }
    });
}

fn agent_name(app: &Application) -> String {
    let id = if app.agent().settings.cli == "auto" {
        tavryne_agent::catalog::installed()
            .first()
            .cloned()
            .unwrap_or_default()
    } else {
        app.agent().settings.cli.clone()
    };
    if id.is_empty() {
        "no agent".to_string()
    } else {
        tavryne_agent::catalog::display_name(&id)
    }
}

fn transcript_item(
    ui: &mut Ui,
    item: &Item,
    state: &mut AgentUi,
    theme: &Theme,
    index: usize,
    speaker: bool,
    name: &str,
) {
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    match item {
        Item::User(text) => {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(chrome("You", 12.0, muted));
                        ui.label(chrome("\u{25cb}", 12.0, muted));
                    });
                    ui.add_space(5.0);
                    Frame::new()
                        .fill(color32_alpha(theme.colors.foreground, 8))
                        .stroke(Stroke::new(
                            1.0_f32,
                            color32_alpha(theme.colors.border, 200),
                        ))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            let max = (BUBBLE_MAX * 0.7).max(180.0);
                            let measured = text
                                .lines()
                                .map(|line| {
                                    design::text_width(ui.painter(), &design::ui(BODY), line)
                                })
                                .fold(0.0_f32, f32::max);
                            ui.set_max_width(max);
                            ui.set_width((measured + 2.0).clamp(96.0, max));
                            rich_body(ui, text, theme);
                        });
                });
                ui.add_space(8.0);
                if edit_button(ui, theme).clicked() {
                    state.draft = text.clone();
                    state.focus_composer = true;
                }
            });
        }
        Item::Text(text) => {
            if speaker {
                ui.horizontal(|ui| {
                    agent_glyph(ui, theme, 16.0);
                    ui.label(chrome(name, 12.0, muted));
                });
                ui.add_space(7.0);
            }
            rich_body(ui, text, theme);
        }
        Item::Thought(text) => {
            egui::CollapsingHeader::new(chrome("Thinking", 12.0, muted).italics())
                .id_salt(("agent-thought", index, text.len()))
                .show(ui, |ui| {
                    ui.label(chrome(text, 12.5, muted).italics());
                });
        }
        Item::Tool {
            title,
            status,
            kind,
            ..
        } => {
            let tint = tool_tint(status, theme);
            Frame::new()
                .fill(color32_alpha(theme.colors.foreground, 4))
                .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(chrome(tool_icon(kind), 12.5, tint));
                        ui.label(chrome(title, 12.5, foreground));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(chrome(status, 12.0, tint));
                        });
                    });
                });
        }
        Item::Plan(steps) => {
            Frame::new()
                .fill(color32_alpha(theme.colors.foreground, 5))
                .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(11, 8))
                .show(ui, |ui| {
                    micro_header(ui, "PLAN", theme);
                    ui.add_space(4.0);
                    for (step, status) in steps {
                        let icon = match status.as_str() {
                            "completed" => "\u{2713}",
                            "in_progress" => "\u{25b6}",
                            _ => "\u{25cb}",
                        };
                        ui.label(chrome(format!("{icon} {step}"), 12.5, foreground));
                    }
                });
        }
        Item::Note(text, error) => {
            let tint = if *error {
                theme.colors.error
            } else {
                theme.colors.info
            };
            Frame::new()
                .fill(color32_alpha(tint, 22))
                .stroke(Stroke::new(1.0_f32, color32_alpha(tint, 70)))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.label(chrome(text, 12.0, color32(tint)));
                });
        }
        Item::Branch(name) => {
            ui.label(chrome(format!("\u{2387} {name}"), 12.0, muted));
        }
        Item::Usage(report) => {
            if !report.is_empty() {
                ui.label(chrome(
                    format!("{} {}", report.plan, report.cost),
                    12.0,
                    muted,
                ));
            }
        }
        Item::Image { name, .. } => {
            ui.label(chrome(format!("\u{1f5bc} {name}"), 12.0, muted));
        }
        Item::Diff { path, text } => {
            egui::CollapsingHeader::new(chrome(
                format!("Diff \u{2014} {path}"),
                12.0,
                color32(theme.colors.accent_secondary),
            ))
            .id_salt(("agent-diff", index, path.len(), text.len()))
            .show(ui, |ui| {
                ScrollArea::both()
                    .id_salt(("agent-diff-body", index))
                    .max_height(240.0)
                    .show(ui, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        ui.label(
                            RichText::new(text)
                                .font(design::mono(11.0))
                                .color(foreground),
                        );
                    });
            });
        }
    }
}

/// Lightweight markdown for transcript bodies: numbered rows, wrapped
/// paragraphs and inline `**bold**` / `` `code` `` spans.
fn rich_body(ui: &mut Ui, text: &str, theme: &Theme) -> Response {
    let mut last: Option<Response> = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut first = true;
        for raw in text.split('\n') {
            let line = raw.trim_end();
            if line.trim().is_empty() {
                continue;
            }
            if !first {
                ui.add_space(7.0);
            }
            first = false;
            if let Some((marker, body)) = list_marker(line) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(20.0, BODY * 1.35), Sense::hover());
                    ui.painter().text(
                        Pos2::new(rect.right(), rect.top()),
                        Align2::RIGHT_TOP,
                        marker,
                        design::ui(BODY),
                        color32(theme.colors.muted),
                    );
                    last = Some(
                        ui.add(
                            egui::Label::new(body_job(body, theme))
                                .selectable(true)
                                .wrap(),
                        ),
                    );
                });
            } else {
                last = Some(
                    ui.add(
                        egui::Label::new(body_job(line, theme))
                            .selectable(true)
                            .wrap(),
                    ),
                );
            }
        }
    });
    last.unwrap_or_else(|| ui.allocate_response(Vec2::ZERO, Sense::hover()))
}

fn body_job(text: &str, theme: &Theme) -> egui::text::LayoutJob {
    let foreground = color32(theme.colors.foreground);
    let base = egui::text::TextFormat {
        font_id: design::ui(BODY),
        color: foreground,
        ..Default::default()
    };
    let strong = egui::text::TextFormat {
        font_id: design::ui(BODY),
        color: foreground,
        ..Default::default()
    };
    let code = egui::text::TextFormat {
        font_id: design::mono(BODY - 2.0),
        color: foreground,
        background: color32_alpha(theme.colors.foreground, 18),
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::default();
    push_inline(&mut job, text, &base, &strong, &code);
    job
}

fn push_inline(
    job: &mut egui::text::LayoutJob,
    text: &str,
    base: &egui::text::TextFormat,
    strong: &egui::text::TextFormat,
    code: &egui::text::TextFormat,
) {
    let mut rest = text;
    loop {
        let bold = rest.find("**");
        let tick = rest.find('`');
        let next = match (bold, tick) {
            (Some(bold), Some(tick)) => Some((bold.min(tick), bold <= tick)),
            (Some(bold), None) => Some((bold, true)),
            (None, Some(tick)) => Some((tick, false)),
            (None, None) => None,
        };
        let Some((start, is_bold)) = next else {
            if !rest.is_empty() {
                job.append(rest, 0.0, base.clone());
            }
            break;
        };
        if start > 0 {
            job.append(&rest[..start], 0.0, base.clone());
        }
        if is_bold {
            if let Some(end) = rest[start + 2..].find("**") {
                let inner = &rest[start + 2..start + 2 + end];
                if !inner.is_empty() {
                    job.append(inner, 0.0, strong.clone());
                }
                rest = &rest[start + 2 + end + 2..];
                continue;
            }
        } else if let Some(end) = rest[start + 1..].find('`') {
            let inner = &rest[start + 1..start + 1 + end];
            if !inner.is_empty() {
                job.append(inner, 0.0, code.clone());
            }
            rest = &rest[start + 1 + end + 1..];
            continue;
        }
        job.append(rest, 0.0, base.clone());
        break;
    }
}

fn list_marker(line: &str) -> Option<(&str, &str)> {
    let bytes = line.as_bytes();
    let digits = bytes
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if digits == 0 || digits > 2 {
        return None;
    }
    if bytes.get(digits) != Some(&b'.') || bytes.get(digits + 1) != Some(&b' ') {
        return None;
    }
    Some((&line[..digits], &line[digits + 2..]))
}

fn edit_button(ui: &mut Ui, theme: &Theme) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    let fill = if response.hovered() {
        color32_alpha(theme.colors.foreground, 12)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
    let color = if response.hovered() {
        color32(theme.colors.foreground)
    } else {
        color32(theme.colors.muted)
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        "\u{270e}",
        design::ui(13.0),
        color,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Edit message")
}

fn tool_tint(status: &str, theme: &Theme) -> Color32 {
    match status {
        "completed" | "success" => color32(theme.colors.success),
        "failed" | "error" => color32(theme.colors.error),
        "in_progress" | "running" => color32(theme.colors.warning),
        _ => color32(theme.colors.muted),
    }
}

fn tool_icon(kind: &str) -> &'static str {
    match kind {
        "read" => "\u{25a4}",
        "edit" | "delete" | "move" => "\u{270e}",
        "execute" => "\u{25b6}",
        "search" => "\u{2315}",
        "fetch" => "\u{21c4}",
        "think" => "\u{2726}",
        _ => "\u{2699}",
    }
}

fn permission_card(
    ui: &mut Ui,
    request: &PermissionRequest,
    theme: &Theme,
    action: &mut Option<AgentAction>,
) {
    Frame::new()
        .fill(color32_alpha(theme.colors.warning, 20))
        .stroke(Stroke::new(
            1.0_f32,
            color32_alpha(theme.colors.warning, 90),
        ))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.label(chrome(
                &request.title,
                13.0,
                color32(theme.colors.foreground),
            ));
            if let Some(detail) = &request.detail {
                ui.label(
                    RichText::new(detail)
                        .font(design::ui(12.5))
                        .color(color32(theme.colors.muted)),
                );
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let allow = request
                    .option(true)
                    .map(|option| option.name.as_str())
                    .unwrap_or("Allow");
                if ui
                    .add(
                        egui::Button::new(chrome(allow, 12.0, color32(theme.colors.foreground)))
                            .small(),
                    )
                    .clicked()
                {
                    *action = Some(AgentAction::Permission(true));
                }
                let reject = request
                    .option(false)
                    .map(|option| option.name.as_str())
                    .unwrap_or("Reject");
                if ui
                    .add(
                        egui::Button::new(chrome(reject, 12.0, color32(theme.colors.muted)))
                            .small(),
                    )
                    .clicked()
                {
                    *action = Some(AgentAction::Permission(false));
                }
            });
        });
}

fn usage_row(ui: &mut Ui, report: &UsageReport, theme: &Theme) {
    let muted = color32(theme.colors.muted);
    ui.horizontal_wrapped(|ui| {
        if !report.plan.is_empty() {
            ui.label(chrome(&report.plan, 12.0, muted));
        }
        if !report.cost.is_empty() {
            ui.label(chrome(&report.cost, 12.0, muted));
        }
        for limit in &report.limits {
            let tint = if limit.pct >= 90 {
                theme.colors.error
            } else if limit.pct >= 70 {
                theme.colors.warning
            } else {
                theme.colors.success
            };
            ui.label(chrome(
                format!("{} {}%", limit.name, limit.pct),
                12.0,
                color32(tint),
            ));
        }
    });
}

// Composer -----------------------------------------------------------------

fn composer(
    ui: &mut Ui,
    app: &Application,
    state: &mut AgentUi,
    theme: &Theme,
    action: &mut Option<AgentAction>,
    full: bool,
) {
    let muted = color32(theme.colors.muted);
    Frame::new()
        .fill(color32(theme.colors.panel2))
        .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            if let Some(chat) = app.agent().active_chat() {
                if let Some(folder) = &chat.folder {
                    let name = folder
                        .rsplit(['/', '\\'])
                        .next()
                        .filter(|name| !name.is_empty())
                        .unwrap_or(folder.as_str());
                    Frame::new()
                        .fill(color32_alpha(theme.colors.foreground, 8))
                        .stroke(Stroke::new(
                            1.0_f32,
                            color32_alpha(theme.colors.border, 200),
                        ))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                ui.label(chrome("\u{1f4c1}", 12.0, muted));
                                ui.label(chrome(
                                    truncate_end(name, 38),
                                    12.0,
                                    color32(theme.colors.foreground),
                                ));
                                ui.label(chrome("\u{2715}", 9.0, muted))
                                    .on_hover_text("The workspace stays attached to this chat");
                            });
                        })
                        .response
                        .on_hover_text(folder.as_str());
                    ui.add_space(8.0);
                }
            }
            let response = ui.add(
                TextEdit::multiline(&mut state.draft)
                    .font(design::ui(BODY))
                    .desired_rows(if full { 2 } else { 1 })
                    .desired_width(f32::INFINITY)
                    .hint_text(format!("Ask {}\u{2026}", agent_name(app))),
            );
            if state.focus_composer {
                response.request_focus();
                state.focus_composer = false;
            }
            let enter = response.has_focus()
                && ui.input(|input| input.key_pressed(Key::Enter) && !input.modifiers.shift);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(chrome("\u{1f4ce}", 14.0, muted))
                    .on_hover_text("Attachments are not available yet");
                ui.label(chrome("@", 14.0, muted))
                    .on_hover_text("File mentions are not available yet");
                workspace_chip(ui, app, theme, action);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let busy = app.agent().busy;
                    let can_send = !state.draft.trim().is_empty();
                    if send_button(ui, can_send, busy, theme).clicked() {
                        if busy {
                            *action = Some(AgentAction::Cancel);
                        } else if can_send {
                            *action = Some(AgentAction::Send);
                        }
                    }
                    if !busy {
                        if let Some(usage) = &app.agent().usage {
                            if let Some(total) = token_total(usage) {
                                Frame::new()
                                    .fill(color32_alpha(theme.colors.foreground, 12))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(7, 3))
                                    .show(ui, |ui| {
                                        ui.label(chrome(compact_count(total), SMALL, muted));
                                    })
                                    .response
                                    .on_hover_text("Tokens reported by the agent");
                            }
                        }
                    }
                    let (glyph, label, tint) = access_badge(app, theme);
                    ui.label(chrome(format!("{glyph} {label}"), SMALL, tint))
                        .on_hover_text(format!("Permissions: {}", label));
                });
            });
            if enter && !app.agent().busy && !state.draft.trim().is_empty() {
                *action = Some(AgentAction::Send);
            }
        });
}

/// Toggle whether the next message carries the workspace overview.
///
/// The chip is only shown when a folder is open; without one there is nothing
/// to describe. The accent fill mirrors the reference's workspace button.
fn workspace_chip(ui: &mut Ui, app: &Application, theme: &Theme, action: &mut Option<AgentAction>) {
    if app.workspace().is_none() {
        return;
    }
    let on = app.agent().workspace_context;
    let tint = if on {
        color32(theme.colors.accent)
    } else {
        color32(theme.colors.muted)
    };
    let text = if on {
        color32(theme.colors.foreground)
    } else {
        color32(theme.colors.muted)
    };
    let response = Frame::new()
        .fill(if on {
            color32_alpha(theme.colors.accent, 26)
        } else {
            Color32::TRANSPARENT
        })
        .stroke(Stroke::new(
            1.0_f32,
            color32_alpha(theme.colors.border, 200),
        ))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(chrome(if on { "\u{2713}" } else { "\u{25cb}" }, 9.0, tint));
                ui.label(chrome("Workspace", SMALL, text));
            });
        })
        .response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if on {
            "Workspace overview: on. The agent receives the folders and open files with your message. Click to leave it out."
        } else {
            "Workspace overview: off. Click to send the folders and open files with your message."
        });
    if response.clicked() {
        *action = Some(AgentAction::ToggleWorkspace);
    }
}

fn send_button(ui: &mut Ui, enabled: bool, busy: bool, theme: &Theme) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let fill = if busy {
        color32_alpha(theme.colors.error, 40)
    } else if enabled {
        color32(theme.colors.accent)
    } else {
        color32_alpha(theme.colors.foreground, 18)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(15), fill);
    let (glyph, color) = if busy {
        ("\u{25a0}", color32(theme.colors.error))
    } else if enabled {
        ("\u{2191}", color32(theme.colors.background))
    } else {
        ("\u{2191}", color32(theme.colors.muted))
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        design::ui(15.0),
        color,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if busy { "Stop" } else { "Send" })
}

fn access_badge(app: &Application, theme: &Theme) -> (&'static str, &'static str, Color32) {
    match app.agent().settings.access() {
        tavryne_agent::settings::Access::Read => {
            ("\u{25cb}", "Read only", color32(theme.colors.muted))
        }
        tavryne_agent::settings::Access::Write => {
            ("\u{270e}", "Asks first", color32(theme.colors.muted))
        }
        tavryne_agent::settings::Access::Full => {
            ("\u{26a0}", "Full access", color32(theme.colors.warning))
        }
    }
}

fn token_total(report: &UsageReport) -> Option<u64> {
    let mut total = 0u64;
    let mut any = false;
    for (_, value) in &report.tokens {
        if let Some(count) = parse_count(value) {
            total = total.saturating_add(count);
            any = true;
        }
    }
    any.then_some(total)
}

fn parse_count(value: &str) -> Option<u64> {
    let text = value.trim().to_lowercase();
    let (number, scale) = if let Some(rest) = text.strip_suffix('k') {
        (rest, 1_000.0)
    } else if let Some(rest) = text.strip_suffix('m') {
        (rest, 1_000_000.0)
    } else {
        (text.as_str(), 1.0)
    };
    let digits: String = number
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .filter(|c| *c != ',')
        .collect();
    digits
        .parse::<f64>()
        .ok()
        .map(|value| (value * scale) as u64)
}

fn compact_count(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}m", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}k", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

// Small helpers ------------------------------------------------------------

fn agent_status(app: &Application, theme: &Theme) -> (&'static str, Color32) {
    match &app.agent().status {
        Status::Ready | Status::Busy => ("Ready", color32(theme.colors.success)),
        Status::Starting => ("Starting\u{2026}", color32(theme.colors.warning)),
        Status::Error(_) => ("Error", color32(theme.colors.error)),
        Status::Off => {
            let installed = tavryne_agent::catalog::installed();
            if installed.is_empty() {
                ("No agent installed", color32(theme.colors.muted))
            } else {
                ("Idle", color32(theme.colors.muted))
            }
        }
    }
}

fn chrome(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(design::ui(size)).color(color)
}

fn micro(text: &str, theme: &Theme) -> RichText {
    RichText::new(text)
        .font(design::ui(10.5))
        .strong()
        .color(color32(theme.colors.muted))
}

fn micro_header(ui: &mut Ui, text: &str, theme: &Theme) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 14.0), Sense::hover());
    design::tracked_text(
        ui.painter(),
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        text,
        &design::ui(10.5),
        color32(theme.colors.muted),
        0.8,
    );
}

fn hairline(ui: &mut Ui, theme: &Theme) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0_f32, color32(theme.colors.border)),
    );
}

fn agent_glyph(ui: &mut Ui, theme: &Theme, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let radius = CornerRadius::same((size * 0.28).round() as u8);
    ui.painter()
        .rect_filled(rect, radius, color32_alpha(theme.colors.accent, 34));
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        "\u{2726}",
        design::ui(size * 0.62),
        color32(theme.colors.accent_secondary),
    );
    response
}

fn status_dot(ui: &mut Ui, tint: Color32, label: &str) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.0, tint);
    response.on_hover_text(label);
}

fn icon_button(ui: &mut Ui, glyph: &str, tip: &str, theme: &Theme, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    let fill = if response.hovered() {
        color32_alpha(theme.colors.foreground, 14)
    } else if active {
        color32_alpha(theme.colors.accent, 22)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
    let color = if active {
        color32(theme.colors.accent)
    } else if response.hovered() {
        color32(theme.colors.foreground)
    } else {
        color32(theme.colors.muted)
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        design::ui(13.5),
        color,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

fn chars_for(width: f32, size: f32) -> usize {
    ((width / (size * 0.56)).floor() as usize).max(6)
}
