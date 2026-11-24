//! Remote workspace browser.
//!
//! The connection, staging cache and save-back live in `tavryne-remote` and
//! the application core. This modal only draws the listing and returns
//! intents.

use egui::{
    Align, Context, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Stroke, TextEdit, Ui,
};
use tavryne_app::Application;
use tavryne_remote::DirEntry;
use tavryne_theme::Theme;

use crate::util::{color32, color32_alpha};

/// A request produced by the remote workspace modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteAction {
    Close,
    Connect(String),
    ConnectLocal,
    Disconnect,
    List(String),
    Up,
    Open(String),
}

/// Draw the remote workspace window.
pub fn show(ctx: &Context, app: &Application, theme: &Theme) -> Option<RemoteAction> {
    let mut open = true;
    let mut action = None;
    let mut address = app.remote().address.clone();
    let mut typed_path = app.remote().path.clone();
    egui::Window::new("Remote workspace")
        .id(egui::Id::new("remote-modal"))
        .collapsible(false)
        .resizable(true)
        .default_size([620.0, 520.0])
        .min_size([380.0, 320.0])
        .open(&mut open)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            let muted = color32(theme.colors.muted);
            ui.label(
                RichText::new("Open and edit files through a Tavryne helper.")
                    .size(10.5)
                    .color(muted),
            );
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut address)
                        .hint_text("host:port")
                        .desired_width(240.0),
                );
                let enabled = !address.trim().is_empty() && !app.remote().busy;
                if ui
                    .add_enabled(enabled, egui::Button::new("Connect"))
                    .clicked()
                {
                    action = Some(RemoteAction::Connect(address.trim().to_string()));
                }
                if ui
                    .add_enabled(!app.remote().busy, egui::Button::new("Local helper"))
                    .on_hover_text("Start the bundled helper on loopback")
                    .clicked()
                {
                    action = Some(RemoteAction::ConnectLocal);
                }
                if app.remote().is_connected() && ui.button("Disconnect").clicked() {
                    action = Some(RemoteAction::Disconnect);
                }
            });

            if app.remote().busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Connecting\u{2026}").size(10.0).color(muted));
                });
            }

            if let Some(hello) = &app.remote().hello {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} \u{00b7} protocol {}",
                            hello.platform, hello.protocol
                        ))
                        .size(9.0)
                        .color(muted),
                    );
                    if app.remote().local {
                        ui.label(
                            RichText::new("local helper")
                                .size(9.0)
                                .color(color32(theme.colors.success)),
                        );
                    }
                });
            }

            if let Some(error) = &app.remote().error {
                ui.add_space(4.0);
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

            ui.add_space(6.0);
            if !app.remote().is_connected() {
                ui.label(
                    RichText::new("Connect to a helper to browse its files.")
                        .size(10.0)
                        .italics()
                        .color(muted),
                );
            } else {
                path_bar(ui, app, &mut typed_path, theme, &mut action);
                ui.add_space(4.0);
                listing(ui, app, theme, &mut action);
            }
        });
    if !open {
        action = Some(RemoteAction::Close);
    }
    action
}

fn path_bar(
    ui: &mut Ui,
    app: &Application,
    typed: &mut String,
    theme: &Theme,
    action: &mut Option<RemoteAction>,
) {
    let muted = color32(theme.colors.muted);
    ui.horizontal(|ui| {
        if ui
            .small_button("\u{2191}")
            .on_hover_text("Parent directory")
            .clicked()
        {
            *action = Some(RemoteAction::Up);
        }
        let response = ui.add(
            TextEdit::singleline(typed)
                .font(egui::FontId::monospace(10.5))
                .desired_width(f32::INFINITY),
        );
        if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            *action = Some(RemoteAction::List(typed.trim().to_string()));
        }
    });
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("Root {}", app.remote().root))
                .size(8.5)
                .color(muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{} entries", app.remote().entries.len()))
                    .size(8.5)
                    .color(muted),
            );
        });
    });
}

fn listing(ui: &mut Ui, app: &Application, theme: &Theme, action: &mut Option<RemoteAction>) {
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    ScrollArea::vertical()
        .id_salt("remote-listing")
        .auto_shrink([false, false])
        .max_height(330.0)
        .show(ui, |ui| {
            if app.remote().entries.is_empty() {
                ui.label(
                    RichText::new("This folder is empty.")
                        .size(10.0)
                        .italics()
                        .color(muted),
                );
            }
            for entry in &app.remote().entries {
                row(ui, entry, app, theme, foreground, muted, action);
            }
        });
}

fn row(
    ui: &mut Ui,
    entry: &DirEntry,
    app: &Application,
    theme: &Theme,
    foreground: egui::Color32,
    muted: egui::Color32,
    action: &mut Option<RemoteAction>,
) {
    let full = app.remote_child(&entry.name);
    let response = Frame::new()
        .fill(egui::Color32::TRANSPARENT)
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if entry.is_dir {
                        "\u{1f4c1}"
                    } else {
                        "\u{1f4c4}"
                    })
                    .size(10.0)
                    .color(color32(if entry.is_dir {
                        theme.colors.accent_secondary
                    } else {
                        theme.colors.muted
                    })),
                );
                ui.label(RichText::new(&entry.name).size(10.5).color(foreground));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !entry.is_dir {
                        ui.label(RichText::new(human_size(entry.len)).size(8.5).color(muted));
                        if ui.small_button("Open").clicked() {
                            *action = Some(RemoteAction::Open(full.clone()));
                        }
                    }
                });
            });
        })
        .response
        .interact(egui::Sense::click());
    if response.double_clicked() {
        if entry.is_dir {
            *action = Some(RemoteAction::List(full.clone()));
        } else {
            *action = Some(RemoteAction::Open(full.clone()));
        }
    } else if response.clicked() && entry.is_dir {
        *action = Some(RemoteAction::List(full.clone()));
    }
    response.on_hover_text(if entry.is_dir {
        "Click to open this folder"
    } else {
        "Click Open to stage and edit this file"
    });
    let _ = Stroke::NONE;
}

fn human_size(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    let value = bytes as f64;
    if value < KIB {
        format!("{bytes} B")
    } else if value < KIB * KIB {
        format!("{:.1} KiB", value / KIB)
    } else if value < KIB * KIB * KIB {
        format!("{:.1} MiB", value / (KIB * KIB))
    } else {
        format!("{:.1} GiB", value / (KIB * KIB * KIB))
    }
}
