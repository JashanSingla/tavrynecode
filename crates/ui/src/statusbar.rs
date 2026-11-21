//! The status bar.

use egui::{Align, Layout, RichText, Ui};
use tavryne_app::Application;
use tavryne_theme::Theme;

use crate::util::{color32, git_status_color, truncate_middle};

/// A clickable status-bar affordance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusAction {
    GoToLine,
    ToggleTerminal,
    CycleTheme,
    RefreshCodeRun,
}

/// Draw the status bar.
pub fn show(ui: &mut Ui, app: &Application, theme: &Theme) -> Option<StatusAction> {
    let status = app.status();
    let mut action = None;
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if let Some(workspace) = &status.workspace {
            let name = workspace
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| workspace.display().to_string());
            ui.label(
                RichText::new(truncate_middle(&name, 28))
                    .size(11.5)
                    .color(muted),
            )
            .on_hover_text(workspace.display().to_string());
            ui.separator();
        }
        if let Some(path) = &status.path {
            let label = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            ui.label(RichText::new(label).size(11.5).color(foreground))
                .on_hover_text(path.display().to_string());
            if status.dirty {
                ui.label(
                    RichText::new("\u{25CF}")
                        .size(10.0)
                        .color(color32(theme.colors.warning)),
                );
            }
            if let Some(git) = status.git {
                ui.label(
                    RichText::new(format!("{} {}", git.letter(), git.label()))
                        .size(10.5)
                        .color(git_status_color(git, theme)),
                );
            }
        } else if status.dirty {
            ui.label(
                RichText::new("Unsaved")
                    .size(11.5)
                    .color(color32(theme.colors.warning)),
            );
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let theme_button = ui.add(
                egui::Button::new(
                    RichText::new(truncate_middle(&status.theme, 26))
                        .size(11.0)
                        .color(muted),
                )
                .frame(false),
            );
            if theme_button.on_hover_text("Next theme").clicked() {
                action = Some(StatusAction::CycleTheme);
            }

            let terminal = ui.add(
                egui::Button::new(
                    RichText::new(format!("\u{25A2} {}", status.terminal_sessions))
                        .size(11.0)
                        .color(muted),
                )
                .frame(false),
            );
            if terminal.on_hover_text("Toggle terminal").clicked() {
                action = Some(StatusAction::ToggleTerminal);
            }

            let code_run_color = if status.code_run_ready {
                color32(theme.colors.success)
            } else {
                muted
            };
            let code_run = ui.add(
                egui::Button::new(
                    RichText::new(&status.code_run)
                        .size(11.0)
                        .color(code_run_color),
                )
                .frame(false),
            );
            if code_run
                .on_hover_text(status.code_run_detail.as_str())
                .clicked()
            {
                action = Some(StatusAction::RefreshCodeRun);
            }

            if !status.language.is_empty() {
                ui.label(RichText::new(&status.language).size(11.0).color(muted));
            }
            if !status.line_ending.is_empty() {
                ui.label(RichText::new(&status.line_ending).size(11.0).color(muted));
            }
            if status.cursors > 1 {
                ui.label(
                    RichText::new(format!("{} cursors", status.cursors))
                        .size(11.0)
                        .color(color32(theme.colors.accent)),
                );
            }
            if status.selected > 0 {
                ui.label(
                    RichText::new(format!("{} selected", status.selected))
                        .size(11.0)
                        .color(muted),
                );
            }

            let position = ui.add(
                egui::Button::new(
                    RichText::new(format!("Ln {}, Col {}", status.line, status.column))
                        .size(11.0)
                        .color(foreground),
                )
                .frame(false),
            );
            if position.on_hover_text("Go to line").clicked() {
                action = Some(StatusAction::GoToLine);
            }
        });
    });

    action
}
