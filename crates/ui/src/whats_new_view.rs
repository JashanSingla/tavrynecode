//! What's New modal.
//!
//! Release notes come from the embedded `CHANGELOG.md`; the newest release is
//! expanded and older ones collapse so the page opens on what changed.

use egui::{Align, Button, Context, Id, Layout, Modal, RichText, ScrollArea, Ui};
use tavryne_app::{Application, ChangeRelease};
use tavryne_theme::Theme;

use crate::util::color32;

/// A request produced by the What's New modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhatsNewAction {
    Close,
}

/// Draw the release notes.
pub fn show(ctx: &Context, app: &Application, theme: &Theme) -> Option<WhatsNewAction> {
    let releases = app.whats_new();
    let mut close = false;
    let version = tavryne_app::CURRENT_VERSION;
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);

    let modal = Modal::new(Id::new("whats-new")).show(ctx, |ui| {
        ui.set_width(720.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("What's New")
                    .strong()
                    .size(14.0)
                    .color(foreground),
            );
            ui.label(
                RichText::new(format!("v{version}"))
                    .monospace()
                    .size(10.5)
                    .color(color32(theme.colors.accent)),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(Button::new("Close")).clicked() {
                    close = true;
                }
            });
        });
        ui.separator();
        ScrollArea::vertical()
            .id_salt("whats-new-scroll")
            .max_height(520.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if releases.is_empty() {
                    ui.label(
                        RichText::new("The changelog is empty.")
                            .size(10.5)
                            .color(muted),
                    );
                }
                for (index, release) in releases.iter().enumerate() {
                    release_block(ui, release, index == 0, theme);
                }
            });
    });

    if modal.backdrop_response.clicked() {
        close = true;
    }
    close.then_some(WhatsNewAction::Close)
}

fn release_block(ui: &mut Ui, release: &ChangeRelease, expanded: bool, theme: &Theme) {
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let heading = if release.date.is_empty() {
        format!("v{}", release.version)
    } else {
        format!("v{}  ·  {}", release.version, release.date)
    };
    egui::CollapsingHeader::new(
        RichText::new(heading)
            .strong()
            .size(11.5)
            .color(if expanded {
                color32(theme.colors.accent)
            } else {
                foreground
            }),
    )
    .id_salt(format!("release-{}", release.version))
    .default_open(expanded)
    .show(ui, |ui| {
        ui.add_space(2.0);
        for paragraph in &release.summary {
            ui.label(
                RichText::new(strip_marks(paragraph))
                    .size(10.5)
                    .color(foreground),
            );
            ui.add_space(3.0);
        }
        for section in &release.sections {
            if section.title.is_empty() {
                continue;
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(section.title.to_uppercase())
                    .size(8.5)
                    .strong()
                    .color(muted),
            );
            for item in &section.items {
                ui.horizontal_top(|ui| {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("\u{2022}")
                            .size(10.5)
                            .color(color32(theme.colors.accent)),
                    );
                    ui.label(
                        RichText::new(strip_marks(item))
                            .size(10.5)
                            .color(foreground),
                    );
                });
            }
        }
        ui.add_space(6.0);
    });
    ui.separator();
}

/// Drop the Markdown emphasis the changelog uses, keeping the words.
fn strip_marks(text: &str) -> String {
    text.replace('`', "").replace("**", "")
}
