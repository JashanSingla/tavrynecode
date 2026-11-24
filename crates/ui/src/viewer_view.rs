//! Read-only window for binary files, archives and documents.
//!
//! `tavryne-viewer` turns the file into a text projection (hex dump, archive
//! listing, extracted Office text) and the application core owns that
//! projection. This module only paints it: no file is ever opened or written
//! here, and the text cannot be edited.

use egui::{Align, Layout, RichText, ScrollArea, TextWrapMode, Ui};
use tavryne_app::Application;
use tavryne_theme::Theme;

use crate::util::color32;

const VIEWER_WIDTH: f32 = 980.0;
const VIEWER_HEIGHT: f32 = 700.0;

/// Transient presentation choices for the viewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerUi {
    /// Wrap long projection lines instead of scrolling sideways.
    pub wrap: bool,
}

impl Default for ViewerUi {
    fn default() -> Self {
        Self { wrap: false }
    }
}

/// Draw the viewer window. Returns true when it should close.
pub fn show(ctx: &egui::Context, app: &Application, state: &mut ViewerUi, theme: &Theme) -> bool {
    let Some(view) = app.viewer() else {
        return true;
    };
    let mut open = true;
    let file_name = view
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| view.path.display().to_string());
    let title = format!("{} \u{2014} {file_name}", view.label);

    egui::Window::new(title)
        .id(egui::Id::new("binary-viewer"))
        .collapsible(false)
        .resizable(true)
        .default_size([VIEWER_WIDTH, VIEWER_HEIGHT])
        .min_size([420.0, 260.0])
        .open(&mut open)
        .show(ctx, |ui| {
            toolbar(ui, app, state, theme);
            ui.add_space(4.0);
            ui.label(
                RichText::new(&view.banner)
                    .size(10.5)
                    .color(color32(theme.colors.muted)),
            );
            ui.separator();
            ScrollArea::both()
                .id_salt("binary-viewer-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let label = egui::Label::new(
                        RichText::new(&view.text)
                            .monospace()
                            .size(11.0)
                            .color(color32(theme.colors.foreground)),
                    )
                    .selectable(true)
                    .wrap_mode(if state.wrap {
                        TextWrapMode::Wrap
                    } else {
                        TextWrapMode::Extend
                    });
                    ui.add(label);
                });
        });

    if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
        open = false;
    }
    !open
}

fn toolbar(ui: &mut Ui, app: &Application, state: &mut ViewerUi, theme: &Theme) {
    ui.horizontal(|ui| {
        let lang = app.viewer().map(|view| view.lang).unwrap_or("text");
        ui.label(
            RichText::new(lang.to_uppercase())
                .size(9.5)
                .monospace()
                .color(color32(theme.colors.accent)),
        );
        if let Some(view) = app.viewer() {
            ui.label(
                RichText::new(format!("{} bytes shown", view.text.len()))
                    .size(9.5)
                    .color(color32(theme.colors.muted)),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.checkbox(&mut state.wrap, "Wrap")
                .on_hover_text("Wrap long lines instead of scrolling sideways");
        });
    });
}
