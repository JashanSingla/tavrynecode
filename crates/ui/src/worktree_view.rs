//! Worktree manager modal.
//!
//! The list, creation and removal run in the application core. This surface
//! draws the checkouts, the create row and the small toggles around them.

use std::path::PathBuf;

use egui::{Align, Button, Context, Id, Layout, Modal, RichText, ScrollArea, TextEdit, Ui};
use tavryne_agent::worktree::WorktreeEntry;
use tavryne_app::Application;
use tavryne_theme::Theme;

use crate::util::color32;

/// A request produced by the worktree modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorktreeAction {
    Close,
    Refresh,
    Prune,
    Create,
    SetBranch(String),
    SetPath(String),
    NewBranchChanged,
    SetCreateBranch(bool),
    SetForceRemove(bool),
    Open(PathBuf),
    Remove(PathBuf),
}

/// Draw the worktree manager.
pub fn show(ctx: &Context, app: &Application, theme: &Theme) -> Option<WorktreeAction> {
    let state = app.worktrees();
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let accent = color32(theme.colors.accent);
    let mut action = None;
    let mut close = false;
    let mut branch = state.new_branch.clone();
    let mut path = state.new_path.clone();

    let modal = Modal::new(Id::new("worktrees")).show(ctx, |ui| {
        ui.set_width(720.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Worktrees")
                    .strong()
                    .size(14.0)
                    .color(foreground),
            );
            if let Some(root) = &state.root {
                ui.label(
                    RichText::new(
                        root.file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| root.display().to_string()),
                    )
                    .size(10.0)
                    .monospace()
                    .color(accent),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    close = true;
                }
                if ui.add(Button::new("Refresh")).clicked() {
                    action = Some(WorktreeAction::Refresh);
                }
                if ui
                    .add_enabled(!state.entries.is_empty(), Button::new("Prune"))
                    .on_hover_text("Drop entries whose folders were deleted")
                    .clicked()
                {
                    action = Some(WorktreeAction::Prune);
                }
            });
        });
        ui.separator();

        if let Some(error) = &state.error {
            ui.label(
                RichText::new(error)
                    .size(10.5)
                    .color(color32(theme.colors.error)),
            );
        }
        if let Some(notice) = &state.notice {
            ui.label(
                RichText::new(notice)
                    .size(10.5)
                    .color(color32(theme.colors.success)),
            );
        }

        ScrollArea::vertical()
            .id_salt("worktree-list")
            .max_height(300.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if state.entries.is_empty() {
                    ui.label(
                        RichText::new("No worktrees yet. Create one below.")
                            .size(10.5)
                            .italics()
                            .color(muted),
                    );
                }
                for (index, entry) in state.entries.iter().enumerate() {
                    row(ui, entry, index == 0, app, theme, &mut action);
                    ui.separator();
                }
            });

        ui.add_space(8.0);
        ui.label(
            RichText::new("NEW WORKTREE")
                .size(9.0)
                .strong()
                .color(muted),
        );
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Branch").size(9.5).color(muted));
            let response = ui.add(
                TextEdit::singleline(&mut branch)
                    .hint_text("feature/name")
                    .desired_width(200.0),
            );
            if response.changed() {
                action = Some(WorktreeAction::SetBranch(branch.clone()));
            }
            ui.label(RichText::new("Folder").size(9.5).color(muted));
            let response = ui.add(
                TextEdit::singleline(&mut path)
                    .hint_text("Default under .tavryne/worktrees")
                    .desired_width(f32::INFINITY),
            );
            if response.changed() {
                action = Some(WorktreeAction::SetPath(path.clone()));
            }
        });
        ui.horizontal(|ui| {
            let mut create_branch = state.create_branch;
            if ui
                .checkbox(
                    &mut create_branch,
                    RichText::new("Create the branch").size(9.5),
                )
                .changed()
            {
                action = Some(WorktreeAction::SetCreateBranch(create_branch));
            }
            if ui
                .add_enabled(
                    !state.new_branch.trim().is_empty(),
                    egui::Button::new("Create worktree"),
                )
                .clicked()
            {
                action = Some(WorktreeAction::Create);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut force = state.force_remove;
                if ui
                    .checkbox(&mut force, RichText::new("Force remove").size(9.5))
                    .on_hover_text("Discard uncommitted changes inside the checkout")
                    .changed()
                {
                    action = Some(WorktreeAction::SetForceRemove(force));
                }
            });
        });
    });

    if modal.backdrop_response.clicked() {
        close = true;
    }
    if close {
        return Some(WorktreeAction::Close);
    }
    action
}

fn row(
    ui: &mut Ui,
    entry: &WorktreeEntry,
    main: bool,
    app: &Application,
    theme: &Theme,
    action: &mut Option<WorktreeAction>,
) {
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let accent = color32(theme.colors.accent);
    ui.horizontal(|ui| {
        let branch = entry.branch.clone().unwrap_or_else(|| {
            if entry.detached {
                "detached HEAD".to_string()
            } else {
                "bare".to_string()
            }
        });
        let tint = if main { accent } else { foreground };
        ui.label(RichText::new(branch).monospace().size(10.5).color(tint));
        if main {
            ui.label(RichText::new("main").size(8.5).color(muted));
        }
        if entry.locked {
            ui.label(RichText::new("locked").size(8.5).color(muted));
        }
        if entry.prunable {
            ui.label(
                RichText::new("missing")
                    .size(8.5)
                    .color(color32(theme.colors.warning)),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !main && ui.small_button("Remove").clicked() {
                *action = Some(WorktreeAction::Remove(entry.path.clone()));
            }
            let current = app
                .workspace()
                .is_some_and(|workspace| workspace.root() == entry.path.as_path());
            if !main && !current && ui.small_button("Open").clicked() {
                *action = Some(WorktreeAction::Open(entry.path.clone()));
            }
        });
    });
    ui.label(
        RichText::new(entry.path.display().to_string())
            .size(9.0)
            .monospace()
            .color(muted),
    );
}
