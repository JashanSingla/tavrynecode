//! The global tab strip.
//!
//! Tabs are global; each pane shows one of them. The strip therefore lists
//! every open document and marks which pane currently owns the tab.

use egui::{Align, Color32, Layout, RichText, Stroke, Ui};
use tavryne_app::{Application, TabId};
use tavryne_theme::Theme;

use crate::util::{color32, color32_alpha, truncate_middle};

/// A tab-strip action for the application shell to apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabAction {
    Select(TabId),
    Close(TabId),
    CloseOthers(TabId),
    OpenInOtherPane(TabId),
    NewFile,
    CloseSplit,
}

/// Draw the tab strip.
pub fn show(ui: &mut Ui, app: &Application, theme: &Theme) -> Option<TabAction> {
    let tabs = app.tabs();
    let active = app.active_tab_id();
    let primary = app.primary_tab_id();
    let secondary = app.secondary_tab_id();
    let mut action = None;
    let height = 32.0;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let available = (ui.available_width() - 70.0).max(80.0);
        ui.allocate_ui_with_layout(
            egui::vec2(available, height),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                egui::ScrollArea::horizontal()
                    .id_salt("tab-strip")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for tab in tabs {
                                let id = tab.id();
                                let selected = Some(id) == active;
                                let in_secondary = Some(id) == secondary;
                                let in_primary = Some(id) == primary;
                                let fill = if selected {
                                    color32(theme.colors.tab_active)
                                } else {
                                    color32(theme.colors.tab_inactive)
                                };
                                let stroke = if selected {
                                    Stroke::new(1.0_f32, color32_alpha(theme.colors.accent, 160))
                                } else {
                                    Stroke::new(1.0_f32, color32(theme.colors.border))
                                };
                                let mut title = tab.title();
                                if tab.is_dirty() {
                                    title.insert_str(0, "\u{25CF} ");
                                }
                                if in_secondary {
                                    title.push_str("  \u{25E7}");
                                } else if in_primary && app.is_split() {
                                    title.push_str("  \u{25E8}");
                                }
                                let label = truncate_middle(&title, 28);
                                let response = ui.add(
                                    egui::Button::new(RichText::new(label).size(12.5).color(
                                        if selected {
                                            color32(theme.colors.foreground)
                                        } else {
                                            color32(theme.colors.muted)
                                        },
                                    ))
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(4.0)
                                    .min_size(egui::vec2(0.0, 26.0)),
                                );
                                let response = response.on_hover_text(tab.display_path());
                                if response.clicked() {
                                    action = Some(TabAction::Select(id));
                                }
                                if response.middle_clicked() {
                                    action = Some(TabAction::Close(id));
                                }
                                response.context_menu(|ui| {
                                    if ui.button("Close").clicked() {
                                        action = Some(TabAction::Close(id));
                                        ui.close();
                                    }
                                    if ui.button("Close Other Tabs").clicked() {
                                        action = Some(TabAction::CloseOthers(id));
                                        ui.close();
                                    }
                                    if ui.button("Open in Other Pane").clicked() {
                                        action = Some(TabAction::OpenInOtherPane(id));
                                        ui.close();
                                    }
                                    if let Some(path) = tab.path() {
                                        if ui.button("Copy Path").clicked() {
                                            ui.ctx().copy_text(path.display().to_string());
                                            ui.close();
                                        }
                                    }
                                });

                                let close = ui.add(
                                    egui::Button::new(
                                        RichText::new("\u{00D7}")
                                            .size(12.0)
                                            .color(color32(theme.colors.muted)),
                                    )
                                    .frame(false)
                                    .fill(Color32::TRANSPARENT)
                                    .min_size(egui::vec2(16.0, 20.0)),
                                );
                                if close.clicked() {
                                    action = Some(TabAction::Close(id));
                                }
                                ui.add_space(2.0);
                            }
                        });
                    });
            },
        );

        if ui
            .add(
                egui::Button::new(RichText::new("+").size(15.0))
                    .frame(false)
                    .min_size(egui::vec2(22.0, 22.0)),
            )
            .on_hover_text("New file")
            .clicked()
        {
            action = Some(TabAction::NewFile);
        }
        if app.is_split()
            && ui
                .add(
                    egui::Button::new(RichText::new("\u{25EB}").size(14.0))
                        .frame(false)
                        .min_size(egui::vec2(22.0, 22.0)),
                )
                .on_hover_text("Close split")
                .clicked()
        {
            action = Some(TabAction::CloseSplit);
        }
    });

    action
}
