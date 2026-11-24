//! Git-specific widgets: status colours and the branch, history, blame and
//! diff surfaces.
//!
//! These surfaces are read-only projections of [`Application`] state. They
//! emit a [`GitUiAction`] and the shell applies it to the core, so the widgets
//! never run Git themselves.

use std::path::PathBuf;

use egui::{Align, Button, Context, Id, Layout, Modal, RichText, ScrollArea, TextEdit};
use tavryne_app::Application;
use tavryne_filesystem::{GitStatus, GitStatuses};
use tavryne_theme::Theme;

use crate::design;
use crate::util::{color32, relative_display};

/// A Git command the user asked for from a widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitUiAction {
    Stage(Vec<PathBuf>),
    Unstage(Vec<PathBuf>),
    StageAll,
    UnstageAll,
    Discard(Vec<PathBuf>),
    Commit,
    /// Amend the last commit.
    CommitAmend,
    /// Commit, then push or sync once the commit succeeds.
    CommitAfter(tavryne_filesystem::CommitAfter),
    SetAmend(bool),
    Init,
    Fetch,
    Pull,
    Push,
    Sync,
    /// Delete the `.git` directory. The shell confirms first.
    RemoveRepository,
    /// Add a workspace path to `.gitignore`.
    Ignore(PathBuf),
    OpenBranches,
    OpenHistory,
    ViewDiff {
        path: PathBuf,
        staged: bool,
    },
    ViewBlame(PathBuf),
    CheckoutBranch(String),
    CreateBranch {
        name: String,
        checkout: bool,
    },
    DeleteBranch(String),
    MergeBranch(String),
    Resolve {
        paths: Vec<PathBuf>,
        resolution: tavryne_filesystem::ConflictResolution,
    },
    RefreshBranches,
    RefreshHistory,
    SetHistoryAll(bool),
    SetHistoryIncoming(bool),
    CloseOverlay,
}

/// Persistent text fields for the Git surfaces.
#[derive(Debug, Default, Clone)]
pub struct GitUiState {
    pub branch_filter: String,
    pub new_branch: String,
    pub create_checkout: bool,
    /// Split/unified and wrapping choices for the repository diff.
    pub diff: crate::diff_view::DiffUiState,
}

/// The colour used for a file status.
///
/// The palette is semantic: green means new or safe, orange means changed,
/// red means lost or conflicting, and ignored files recede into the muted
/// chrome colour.
pub fn status_color(theme: &Theme, status: GitStatus) -> egui::Color32 {
    match status {
        GitStatus::Added | GitStatus::Untracked | GitStatus::Renamed | GitStatus::Copied => {
            color32(theme.colors.success)
        }
        GitStatus::Modified => color32(theme.colors.warning),
        GitStatus::Deleted | GitStatus::Conflicted => color32(theme.colors.error),
        GitStatus::Ignored => color32(theme.colors.muted),
    }
}

/// Number of conflicted paths, used by the status bar's error count.
pub fn conflict_count(statuses: &GitStatuses) -> usize {
    statuses
        .files
        .values()
        .filter(|status| status.is_conflicted())
        .count()
}

/// Number of paths with an unstaged change that is not a conflict, used as the
/// warning count. Conflicts are reported separately as errors.
pub fn warning_count(statuses: &GitStatuses) -> usize {
    statuses
        .files
        .values()
        .filter(|status| status.is_unstaged() && !status.is_conflicted())
        .count()
}

/// Draw the branch picker.
pub fn branches_modal(
    ctx: &Context,
    app: &Application,
    theme: &Theme,
    state: &mut GitUiState,
) -> Option<GitUiAction> {
    let mut action = None;
    let mut close = false;
    let branches = app.git_branches().to_vec();
    let loading = app.git_branches_loading();
    let error = app.git_branches_error().map(str::to_string);
    let current = app.git_statuses().branch.clone();
    let busy = app.git_busy();

    let modal = Modal::new(Id::new("git-branches")).show(ctx, |ui| {
        ui.set_width(520.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Branches")
                    .strong()
                    .size(14.0)
                    .color(color32(theme.colors.foreground)),
            );
            if let Some(current) = &current {
                ui.label(
                    RichText::new(current)
                        .monospace()
                        .size(10.5)
                        .color(color32(theme.colors.accent)),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    close = true;
                }
                if ui.add_enabled(!loading, Button::new("Refresh")).clicked() {
                    action = Some(GitUiAction::RefreshBranches);
                }
            });
        });
        ui.separator();

        ui.add(
            TextEdit::singleline(&mut state.branch_filter)
                .hint_text("Filter branches")
                .desired_width(f32::INFINITY)
                .font(design::ui(10.5)),
        );
        ui.add_space(4.0);

        if loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new("Reading branches\u{2026}")
                        .size(10.5)
                        .color(color32(theme.colors.muted)),
                );
            });
        }
        if let Some(error) = &error {
            ui.label(
                RichText::new(error)
                    .size(10.5)
                    .color(color32(theme.colors.error)),
            );
        }

        let filter = state.branch_filter.to_lowercase();
        ScrollArea::vertical()
            .id_salt("git-branches-scroll")
            .max_height(320.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut shown = 0;
                for branch in &branches {
                    if !filter.is_empty() && !branch.name.to_lowercase().contains(&filter) {
                        continue;
                    }
                    shown += 1;
                    ui.horizontal(|ui| {
                        let marker = if branch.current {
                            "\u{25CF}"
                        } else {
                            "\u{25CB}"
                        };
                        ui.label(RichText::new(marker).size(9.0).color(if branch.current {
                            color32(theme.colors.accent)
                        } else {
                            color32(theme.colors.muted)
                        }));
                        ui.label(RichText::new(&branch.name).monospace().size(10.5).color(
                            if branch.current {
                                color32(theme.colors.foreground)
                            } else {
                                color32(theme.colors.muted)
                            },
                        ));
                        if let Some(upstream) = &branch.upstream {
                            ui.label(
                                RichText::new(upstream)
                                    .monospace()
                                    .size(9.5)
                                    .color(color32(theme.colors.muted)),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !branch.current {
                                if ui
                                    .add_enabled(!busy, Button::new("Delete").small())
                                    .on_hover_text("Delete this branch")
                                    .clicked()
                                {
                                    action = Some(GitUiAction::DeleteBranch(branch.name.clone()));
                                }
                                if ui
                                    .add_enabled(!busy, Button::new("Merge").small())
                                    .on_hover_text("Merge into the current branch")
                                    .clicked()
                                {
                                    action = Some(GitUiAction::MergeBranch(branch.name.clone()));
                                }
                                if ui
                                    .add_enabled(!busy, Button::new("Checkout").small())
                                    .clicked()
                                {
                                    action = Some(GitUiAction::CheckoutBranch(branch.name.clone()));
                                }
                            }
                        });
                    });
                }
                if shown == 0 && !loading {
                    ui.label(
                        RichText::new("No branches match the filter.")
                            .size(10.5)
                            .color(color32(theme.colors.muted)),
                    );
                }
            });

        ui.add_space(8.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("New branch")
                    .size(10.5)
                    .color(color32(theme.colors.muted)),
            );
            let response = ui.add(
                TextEdit::singleline(&mut state.new_branch)
                    .hint_text("feature/name")
                    .desired_width(220.0)
                    .font(design::ui(10.5)),
            );
            let submitted =
                response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            ui.checkbox(&mut state.create_checkout, "Checkout");
            let can_create = !busy && !state.new_branch.trim().is_empty();
            let clicked = ui.add_enabled(can_create, Button::new("Create")).clicked();
            if (clicked || submitted) && can_create {
                action = Some(GitUiAction::CreateBranch {
                    name: state.new_branch.trim().to_string(),
                    checkout: state.create_checkout,
                });
                state.new_branch.clear();
            }
        });
    });

    if modal.backdrop_response.clicked() {
        close = true;
    }
    if close {
        return Some(GitUiAction::CloseOverlay);
    }
    action
}

/// Draw the repository history.
pub fn history_modal(ctx: &Context, app: &Application, theme: &Theme) -> Option<GitUiAction> {
    let mut action = None;
    let mut close = false;
    let incoming = app.git_history_incoming();
    let commits = if incoming {
        app.git_incoming()
    } else {
        app.git_history()
    };
    let loading = if incoming {
        app.git_incoming_loading()
    } else {
        app.git_history_loading()
    };
    let error = if incoming {
        app.git_incoming_error()
    } else {
        app.git_history_error()
    }
    .map(str::to_string);
    let branch = app.git_statuses().branch.clone();
    let upstream = app.git_statuses().upstream.clone();
    let behind = app.git_statuses().behind;

    let modal = Modal::new(Id::new("git-history")).show(ctx, |ui| {
        ui.set_width(760.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("History")
                    .strong()
                    .size(14.0)
                    .color(color32(theme.colors.foreground)),
            );
            if let Some(branch) = &branch {
                ui.label(
                    RichText::new(branch)
                        .monospace()
                        .size(10.5)
                        .color(color32(theme.colors.accent)),
                );
            }
            if incoming {
                if let Some(upstream) = &upstream {
                    ui.label(
                        RichText::new(format!("from {upstream}"))
                            .size(9.5)
                            .color(color32(theme.colors.muted)),
                    );
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    close = true;
                }
                if ui.add_enabled(!loading, Button::new("Refresh")).clicked() {
                    action = Some(GitUiAction::RefreshHistory);
                }
            });
        });
        ui.horizontal(|ui| {
            if ui
                .selectable_label(!incoming, "Local")
                .on_hover_text("Commits already on this branch")
                .clicked()
            {
                action = Some(GitUiAction::SetHistoryIncoming(false));
            }
            let incoming_label = if behind > 0 {
                format!("Incoming ({behind})")
            } else {
                "Incoming".to_string()
            };
            if ui
                .selectable_label(incoming, incoming_label)
                .on_hover_text("Commits the upstream branch has and this one does not")
                .clicked()
            {
                action = Some(GitUiAction::SetHistoryIncoming(true));
            }
        });
        ui.separator();

        if loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(if incoming {
                        "Reading incoming commits\u{2026}"
                    } else {
                        "Reading commits\u{2026}"
                    })
                    .size(10.5)
                    .color(color32(theme.colors.muted)),
                );
            });
        }
        if let Some(error) = &error {
            ui.label(
                RichText::new(error)
                    .size(10.5)
                    .color(color32(theme.colors.error)),
            );
        }
        if !loading && error.is_none() && commits.is_empty() {
            ui.label(
                RichText::new(if incoming {
                    if upstream.is_some() {
                        "This branch is up to date with its upstream."
                    } else {
                        "This branch has no upstream."
                    }
                } else {
                    "No commits yet."
                })
                .size(10.5)
                .color(color32(theme.colors.muted)),
            );
        }

        ScrollArea::vertical()
            .id_salt("git-history-scroll")
            .max_height(440.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for commit in commits {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&commit.short)
                                .monospace()
                                .size(10.0)
                                .color(color32(theme.colors.accent)),
                        );
                        ui.label(
                            RichText::new(&commit.subject)
                                .size(11.0)
                                .color(color32(theme.colors.foreground)),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(&commit.date)
                                    .size(9.5)
                                    .color(color32(theme.colors.muted)),
                            );
                            ui.label(
                                RichText::new(&commit.author)
                                    .size(9.5)
                                    .color(color32(theme.colors.muted)),
                            );
                        });
                    });
                    ui.separator();
                }
            });
    });

    if modal.backdrop_response.clicked() {
        close = true;
    }
    if close {
        return Some(GitUiAction::CloseOverlay);
    }
    action
}

/// Draw blame for one file.
pub fn blame_modal(ctx: &Context, app: &Application, theme: &Theme) -> Option<GitUiAction> {
    let Some(view) = app.git_blame() else {
        return Some(GitUiAction::CloseOverlay);
    };
    let mut close = false;
    let title = view
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| view.path.display().to_string());

    let modal = Modal::new(Id::new("git-blame")).show(ctx, |ui| {
        ui.set_width(940.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Blame \u{2014} {title}"))
                    .strong()
                    .size(14.0)
                    .color(color32(theme.colors.foreground)),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
        ui.separator();

        if view.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new("Reading blame\u{2026}")
                        .size(10.5)
                        .color(color32(theme.colors.muted)),
                );
            });
        }
        if let Some(error) = &view.error {
            ui.label(
                RichText::new(error)
                    .size(10.5)
                    .color(color32(theme.colors.error)),
            );
        }

        ScrollArea::vertical()
            .id_salt("git-blame-scroll")
            .max_height(480.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for line in &view.lines {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{:>5}", line.line))
                                .monospace()
                                .size(9.5)
                                .color(color32(theme.colors.muted)),
                        );
                        ui.label(
                            RichText::new(short_hash(&line.hash))
                                .monospace()
                                .size(9.5)
                                .color(color32(theme.colors.accent)),
                        );
                        ui.label(
                            RichText::new(format!("{:<18}", truncate(&line.author, 18)))
                                .monospace()
                                .size(9.5)
                                .color(color32(theme.colors.muted)),
                        );
                        ui.label(
                            RichText::new(format!("{:<10}", line.date))
                                .monospace()
                                .size(9.5)
                                .color(color32(theme.colors.muted)),
                        );
                        ui.label(
                            RichText::new(&line.content)
                                .monospace()
                                .size(10.0)
                                .color(color32(theme.colors.foreground)),
                        );
                    });
                }
            });
    });

    if modal.backdrop_response.clicked() {
        close = true;
    }
    if close {
        return Some(GitUiAction::CloseOverlay);
    }
    None
}

/// Draw the side-by-side diff.
pub fn diff_modal(
    ctx: &Context,
    app: &Application,
    theme: &Theme,
    state: &mut GitUiState,
) -> Option<GitUiAction> {
    let Some(view) = app.git_diff() else {
        return Some(GitUiAction::CloseOverlay);
    };
    let mut close = false;
    let root = app.git_statuses().root.as_deref();
    let title = root
        .map(|root| relative_display(root, &view.path))
        .unwrap_or_else(|| view.path.display().to_string());
    let status = app
        .git_statuses()
        .file_status_for(&view.path)
        .and_then(|status| status.decoration());

    let modal = Modal::new(Id::new("git-diff")).show(ctx, |ui| {
        ui.set_width(1000.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Diff \u{2014} {title}"))
                    .strong()
                    .size(14.0)
                    .color(
                        status
                            .map(|status| status_color(theme, status))
                            .unwrap_or_else(|| color32(theme.colors.foreground)),
                    ),
            );
            if let Some(status) = status {
                if let Some(badge) = status.badge() {
                    ui.label(
                        RichText::new(badge.to_string())
                            .monospace()
                            .size(11.0)
                            .color(status_color(theme, status)),
                    )
                    .on_hover_text(status.label());
                }
            }
            ui.label(
                RichText::new(if view.staged {
                    "Staged"
                } else {
                    "Working Tree"
                })
                .size(10.0)
                .color(color32(theme.colors.muted)),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
        ui.separator();

        if view.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new("Reading diff\u{2026}")
                        .size(10.5)
                        .color(color32(theme.colors.muted)),
                );
            });
            return;
        }
        if let Some(error) = &view.error {
            ui.label(
                RichText::new(error)
                    .size(10.5)
                    .color(color32(theme.colors.error)),
            );
            return;
        }
        if view.binary {
            ui.label(
                RichText::new("This is a binary file. A text diff is not available.")
                    .size(11.0)
                    .color(color32(theme.colors.muted)),
            );
            return;
        }

        state.diff.editable = false;
        let action = crate::diff_view::show(
            ui,
            &view.original,
            &view.modified,
            "",
            theme,
            &mut state.diff,
        );
        if action == crate::diff_view::DiffAction::Close {
            close = true;
        }
    });

    if modal.backdrop_response.clicked() {
        close = true;
    }
    if close {
        return Some(GitUiAction::CloseOverlay);
    }
    None
}

fn short_hash(hash: &str) -> String {
    hash.chars().take(8).collect()
}

fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        text.to_string()
    } else {
        let mut result: String = text.chars().take(limit.saturating_sub(1)).collect();
        result.push('\u{2026}');
        result
    }
}
