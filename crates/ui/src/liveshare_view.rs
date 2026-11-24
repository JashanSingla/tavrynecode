//! Live Share: host or join an encrypted collaborative session.
//!
//! The transport and operational transform live in `tavryne-collab` and are
//! owned by the application core. This modal only draws the session status and
//! returns intents.

use egui::{
    Align, Context, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Stroke, TextEdit, Ui,
};
use tavryne_app::Application;
use tavryne_theme::Theme;

use crate::util::{color32, color32_alpha};

/// Which half of the start screen is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShareMode {
    #[default]
    Host,
    Join,
}

/// Transient state for the Live Share dialog.
#[derive(Default)]
pub struct LiveShareUi {
    pub invite: String,
    pub name: String,
    pub mode: ShareMode,
}

/// What the dialog was dismissed as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveShareAction {
    Close,
    Host(String),
    Join { code: String, name: String },
    Leave,
    Copy(String),
}

/// Draw the Live Share modal. Returns an action when the user commits.
pub fn show(
    ctx: &Context,
    app: &Application,
    state: &mut LiveShareUi,
    theme: &Theme,
) -> Option<LiveShareAction> {
    let mut open = true;
    let mut action = None;
    egui::Window::new("Live Share")
        .id(egui::Id::new("liveshare-modal"))
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(460.0);
            if app.liveshare().is_active() {
                session_page(ui, app, theme, &mut action);
            } else {
                start_page(ui, app, state, theme, &mut action);
            }
        });
    if !open {
        action = Some(LiveShareAction::Close);
    }
    action
}

fn start_page(
    ui: &mut Ui,
    app: &Application,
    state: &mut LiveShareUi,
    theme: &Theme,
    action: &mut Option<LiveShareAction>,
) {
    let muted = color32(theme.colors.muted);
    ui.label(
        RichText::new("Share this workspace or join someone else's.")
            .size(11.0)
            .color(muted),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        mode_button(ui, state, ShareMode::Host, "Host", theme);
        mode_button(ui, state, ShareMode::Join, "Join", theme);
    });
    ui.add_space(8.0);
    ui.label(RichText::new("Your name").size(10.0).color(muted));
    ui.add(
        TextEdit::singleline(&mut state.name)
            .hint_text(&app.liveshare().name)
            .desired_width(f32::INFINITY),
    );
    let name = if state.name.trim().is_empty() {
        app.liveshare().name.clone()
    } else {
        state.name.trim().to_string()
    };

    if let Some(error) = &app.liveshare().error {
        ui.add_space(6.0);
        error_banner(ui, error, theme);
    }

    ui.add_space(10.0);
    if state.mode == ShareMode::Host {
        let folder = app
            .workspace()
            .and_then(|workspace| workspace.root().file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "No folder open".to_string());
        ui.label(
            RichText::new(format!("Folder: {folder}"))
                .size(10.0)
                .color(muted),
        );
        ui.label(
            RichText::new(
                "Guests can open shared files and edit them together. Traffic is encrypted.",
            )
            .size(9.5)
            .color(muted),
        );
        ui.add_space(8.0);
        let button = egui::Button::new(
            RichText::new("Start hosting")
                .size(10.5)
                .color(color32(theme.colors.background)),
        )
        .fill(color32(theme.colors.accent))
        .stroke(Stroke::NONE);
        if ui
            .add_enabled(app.workspace().is_some(), button)
            .on_disabled_hover_text("Open a folder first")
            .clicked()
        {
            *action = Some(LiveShareAction::Host(name));
        }
    } else {
        ui.label(RichText::new("Invite code").size(10.0).color(muted));
        let response = ui.add(
            TextEdit::singleline(&mut state.invite)
                .hint_text("tavryne://share/\u{2026}")
                .desired_width(f32::INFINITY),
        );
        let submit = response.lost_focus()
            && ui.input(|input| input.key_pressed(egui::Key::Enter))
            && !state.invite.trim().is_empty();
        ui.add_space(8.0);
        if ui
            .add_enabled(
                !state.invite.trim().is_empty(),
                egui::Button::new("Join session"),
            )
            .clicked()
            || submit
        {
            *action = Some(LiveShareAction::Join {
                code: state.invite.trim().to_string(),
                name,
            });
        }
        if app.liveshare().busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Connecting\u{2026}").size(10.0).color(muted));
            });
        }
    }
}

fn mode_button(ui: &mut Ui, state: &mut LiveShareUi, mode: ShareMode, label: &str, theme: &Theme) {
    let selected = state.mode == mode;
    if ui
        .add(
            egui::Button::new(RichText::new(label).size(10.0).color(color32(if selected {
                theme.colors.foreground
            } else {
                theme.colors.muted
            })))
            .fill(if selected {
                color32_alpha(theme.colors.accent, 24)
            } else {
                egui::Color32::TRANSPARENT
            })
            .stroke(Stroke::NONE)
            .small(),
        )
        .clicked()
    {
        state.mode = mode;
    }
}

fn session_page(
    ui: &mut Ui,
    app: &Application,
    theme: &Theme,
    action: &mut Option<LiveShareAction>,
) {
    let Some(status) = app.liveshare().status.as_ref() else {
        return;
    };
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let hosting = status.is_host();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(if hosting { "HOSTING" } else { "CONNECTED" })
                .size(9.0)
                .strong()
                .color(color32(if status.connected {
                    theme.colors.success
                } else {
                    theme.colors.warning
                })),
        );
        ui.label(
            RichText::new(format!("{} \u{00b7} {}", status.host_name, status.folder))
                .size(10.5)
                .color(foreground),
        );
    });
    ui.add_space(6.0);

    if hosting {
        if let Some(code) = app.liveshare().invite() {
            Frame::new()
                .fill(color32(theme.colors.panel))
                .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("INVITE").size(8.5).color(muted));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Copy").clicked() {
                                *action = Some(LiveShareAction::Copy(code.clone()));
                            }
                        });
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(&code)
                                .size(9.5)
                                .monospace()
                                .color(color32(theme.colors.accent)),
                        )
                        .selectable(true)
                        .wrap(),
                    );
                });
            ui.add_space(6.0);
        }
    }

    ui.label(
        RichText::new(format!(
            "{} people \u{00b7} {} files shared",
            status.peers.len().max(1),
            status.files.len()
        ))
        .size(9.5)
        .color(muted),
    );
    ui.add_space(4.0);
    for peer in &status.peers {
        Frame::new()
            .fill(color32(theme.colors.panel))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(7, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    avatar(ui, &peer.name, theme);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(if peer.name.is_empty() {
                                "Guest"
                            } else {
                                &peer.name
                            })
                            .size(10.5)
                            .color(foreground),
                        );
                        ui.label(RichText::new(&peer.file).size(8.5).color(muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(if peer.host { "Host" } else { "Guest" })
                                .size(8.5)
                                .color(muted),
                        );
                    });
                });
            });
        ui.add_space(2.0);
    }

    if status.files.is_empty() {
        ui.add_space(4.0);
        ui.label(
            RichText::new("No files have been opened yet.")
                .size(9.5)
                .italics()
                .color(muted),
        );
    }

    if !app.liveshare().activity.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new("Activity").size(9.0).color(muted));
        ScrollArea::vertical()
            .id_salt("liveshare-log")
            .max_height(110.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for line in app.liveshare().activity.iter().rev().take(20) {
                    ui.label(RichText::new(line).size(9.0).monospace().color(muted));
                }
            });
    }

    if let Some(error) = &app.liveshare().error {
        ui.add_space(4.0);
        error_banner(ui, error, theme);
    }

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Leave session").clicked() {
            *action = Some(LiveShareAction::Leave);
        }
        if ui.button("Close").clicked() {
            *action = Some(LiveShareAction::Close);
        }
    });
}

fn avatar(ui: &mut Ui, name: &str, theme: &Theme) {
    let initial = name
        .chars()
        .next()
        .map(|ch| ch.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string());
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(22.0), egui::Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 10.0, color32_alpha(theme.colors.accent, 40));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initial,
        egui::FontId::proportional(10.0),
        color32(theme.colors.accent),
    );
}

fn error_banner(ui: &mut Ui, error: &str, theme: &Theme) {
    Frame::new()
        .fill(color32_alpha(theme.colors.error, 22))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.label(
                RichText::new(error)
                    .size(9.5)
                    .color(color32(theme.colors.error)),
            );
        });
}
