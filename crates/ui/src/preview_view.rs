//! Preview status modal.
//!
//! The HTTP server lives in the application core. This window shows the URL
//! and the few actions that control it.

use egui::{Context, RichText};
use tavryne_app::Application;
use tavryne_theme::Theme;

/// A request produced by the preview window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewAction {
    Close,
    Open,
    Reload,
    Copy(String),
    Stop,
}

/// Draw the preview window.
pub fn show(ctx: &Context, app: &Application, theme: &Theme) -> Option<PreviewAction> {
    let mut open = true;
    let mut action = None;
    egui::Window::new("Preview")
        .id(egui::Id::new("preview-modal"))
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(460.0);
            let muted = crate::util::color32(theme.colors.muted);
            let Some(url) = app.preview_url() else {
                ui.label(
                    RichText::new("The preview server is not running.")
                        .size(10.5)
                        .color(muted),
                );
                if ui.button("Start preview").clicked() {
                    action = Some(PreviewAction::Open);
                }
                return;
            };
            ui.label(
                RichText::new("The page reloads when you save a file in the workspace.")
                    .size(10.0)
                    .color(muted),
            );
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(url)
                        .size(10.5)
                        .monospace()
                        .color(crate::util::color32(theme.colors.accent)),
                )
                .selectable(true)
                .wrap(),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Open in Browser").clicked() {
                    action = Some(PreviewAction::Open);
                }
                if ui.button("Reload").clicked() {
                    action = Some(PreviewAction::Reload);
                }
                if ui.button("Copy URL").clicked() {
                    action = Some(PreviewAction::Copy(url.to_string()));
                }
                if ui.button("Stop").clicked() {
                    action = Some(PreviewAction::Stop);
                }
            });
        });
    if !open {
        action = Some(PreviewAction::Close);
    }
    action
}
