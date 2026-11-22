//! The status bar.
//!
//! The reference keeps the bar deliberately sparse: the dirty document name,
//! the git branch, a problem count on the left, and cursor/position/encoding
//! readouts on the right. Everything is 8.5px monospace on a 25px strip.

use egui::{Align2, Pos2, Rect, Sense, Ui, Vec2};
use tavryne_app::Application;
use tavryne_theme::Theme;

use crate::design;
use crate::file_icons;
use crate::git;
use crate::icons;
use crate::util::color32;

/// A clickable status-bar affordance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusAction {
    GoToLine,
    OpenBranches,
    ShowGit,
    Sync,
}

/// Draw the status bar.
pub fn show(ui: &mut Ui, app: &Application, theme: &Theme) -> Option<StatusAction> {
    let status = app.status();
    let statuses = app.git_statuses();
    let conflicts = git::conflict_count(statuses);
    let warning_count = git::warning_count(statuses);
    let rect = ui.max_rect();
    let painter = ui.painter_at(rect);
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let accent = color32(theme.colors.accent);
    let success = color32(theme.colors.success);
    let warning = color32(theme.colors.warning);
    let error = color32(theme.colors.error);

    painter.rect_filled(rect, 0.0, color32(theme.colors.background));
    design::panel_line(
        &painter,
        rect,
        design::Edge::Top,
        color32(theme.colors.border),
    );

    let font = design::mono(design::STATUS_FONT);
    let y = rect.center().y;
    let left = rect.left() + design::STATUS_PADDING;
    let right = rect.right() - design::STATUS_PADDING;
    let gap = 12.0;
    let mut x = left;
    let mut action = None;

    // Dirty document name.
    if let Some(tab) = app.active_tab() {
        let name = status
            .path
            .as_ref()
            .and_then(|path| path.file_stem())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| tab.title());
        let label = if status.dirty {
            format!("{name}*")
        } else {
            name
        };
        let label = crate::util::truncate_middle(&label, 28);
        let icon = status
            .path
            .as_deref()
            .map(file_icons::for_path)
            .unwrap_or_else(|| file_icons::for_name(&tab.title()));
        file_icons::draw(
            &painter,
            Rect::from_center_size(
                Pos2::new(x + design::CRUMB_ICON * 0.5, y),
                Vec2::splat(design::CRUMB_ICON),
            ),
            icon,
        );
        x += design::CRUMB_ICON + 4.0;
        let name_color = status
            .git
            .map(|file_status| git::status_color(theme, file_status))
            .unwrap_or(if status.dirty { accent } else { muted });
        painter.text(
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            &label,
            font.clone(),
            name_color,
        );
        x += design::text_width(&painter, &font, &label) + gap;
        if let Some(file_status) = status.git {
            if let Some(badge) = file_status.badge() {
                let letter = badge.to_string();
                painter.text(
                    Pos2::new(x, y),
                    Align2::LEFT_CENTER,
                    &letter,
                    font.clone(),
                    git::status_color(theme, file_status),
                );
                x += design::text_width(&painter, &font, &letter) + gap;
            }
        }
    }

    // Git branch and upstream divergence. Clicking the branch opens the picker.
    if let Some(branch) = &status.branch {
        let branch = crate::util::truncate_middle(branch, 24);
        icons::git(
            &painter,
            Rect::from_center_size(Pos2::new(x + 5.5, y), Vec2::splat(design::CRUMB_ICON)),
            muted,
        );
        x += design::CRUMB_ICON + 4.0;
        painter.text(
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            &branch,
            font.clone(),
            foreground,
        );
        let branch_width = design::text_width(&painter, &font, &branch);
        let hit = Rect::from_min_max(
            Pos2::new(x - 2.0, rect.top()),
            Pos2::new(x + branch_width + 2.0, rect.bottom()),
        );
        if ui
            .interact(hit, ui.id().with("status-branch"), Sense::click())
            .on_hover_text("Switch branch")
            .clicked()
        {
            action = Some(StatusAction::OpenBranches);
        }
        x += branch_width + 6.0;

        if status.git_ahead > 0 || status.git_behind > 0 {
            let divergence = format!("\u{2191}{} \u{2193}{}", status.git_ahead, status.git_behind);
            let width = design::text_width(&painter, &font, &divergence);
            painter.text(
                Pos2::new(x, y),
                Align2::LEFT_CENTER,
                &divergence,
                font.clone(),
                accent,
            );
            let hit = Rect::from_min_max(
                Pos2::new(x - 2.0, rect.top()),
                Pos2::new(x + width + 2.0, rect.bottom()),
            );
            if ui
                .interact(hit, ui.id().with("status-sync"), Sense::click())
                .on_hover_text("Synchronize changes")
                .clicked()
            {
                action = Some(StatusAction::Sync);
            }
            x += width + gap;
        } else {
            x += gap;
        }
    } else if status.git_detached {
        painter.text(
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            "detached",
            font.clone(),
            warning,
        );
        x += design::text_width(&painter, &font, "detached") + gap;
    }

    // A running Git command or a multi-step operation takes precedence over
    // the problem counters: it is the most useful state while it lasts.
    if let Some(task) = &status.git_task {
        painter.text(
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            task,
            font.clone(),
            accent,
        );
        x += design::text_width(&painter, &font, task) + gap;
    } else if let Some(operation) = &status.git_operation {
        painter.text(
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            operation,
            font.clone(),
            warning,
        );
        x += design::text_width(&painter, &font, operation) + gap;
    }

    // Error and warning counts. Until diagnostics exist, conflicts are errors
    // and unstaged changes are warnings.
    let errors = format!("{conflicts} error{}", if conflicts == 1 { "" } else { "s" });
    let warnings = format!(
        "{warning_count} warning{}",
        if warning_count == 1 { "" } else { "s" }
    );
    let errors_width = design::text_width(&painter, &font, &errors);
    painter.text(
        Pos2::new(x, y),
        Align2::LEFT_CENTER,
        &errors,
        font.clone(),
        if conflicts > 0 { error } else { success },
    );
    x += errors_width + 8.0;
    let warnings_width = design::text_width(&painter, &font, &warnings);
    painter.text(
        Pos2::new(x, y),
        Align2::LEFT_CENTER,
        &warnings,
        font.clone(),
        if warning_count > 0 { warning } else { muted },
    );
    x += warnings_width + gap;

    if status.git_staged > 0 || status.git_changed > 0 {
        let changes = format!(
            "{} staged  {} changes",
            status.git_staged, status.git_changed
        );
        let width = design::text_width(&painter, &font, &changes);
        painter.text(
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            &changes,
            font.clone(),
            muted,
        );
        let hit = Rect::from_min_max(
            Pos2::new(x - 2.0, rect.top()),
            Pos2::new(x + width + 2.0, rect.bottom()),
        );
        if ui
            .interact(hit, ui.id().with("status-git-changes"), Sense::click())
            .on_hover_text("Show source control")
            .clicked()
        {
            action = Some(StatusAction::ShowGit);
        }
    }

    // Right-aligned readouts.
    let mut items: Vec<(String, egui::Color32)> = Vec::new();
    if status.cursors > 1 {
        items.push((format!("{} cursors", status.cursors), muted));
    }
    let position = format!("Ln {}, Col {}", status.line, status.column);
    items.push((position.clone(), muted));
    items.push(("UTF-8".to_string(), muted));
    if !status.language.is_empty() {
        items.push((status.language.clone(), muted));
    }

    let widths: Vec<f32> = items
        .iter()
        .map(|(text, _)| design::text_width(&painter, &font, text))
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + gap * items.len().saturating_sub(1) as f32;
    let mut item_x = right - total;
    for ((text, color), width) in items.iter().zip(&widths) {
        painter.text(
            Pos2::new(item_x, y),
            Align2::LEFT_CENTER,
            text,
            font.clone(),
            *color,
        );
        if text == &position {
            let hit = Rect::from_min_max(
                Pos2::new(item_x - 2.0, rect.top()),
                Pos2::new(item_x + width + 2.0, rect.bottom()),
            );
            let response = ui.interact(hit, ui.id().with("status-position"), Sense::click());
            if response.on_hover_text("Go to line").clicked() {
                action = Some(StatusAction::GoToLine);
            }
        }
        item_x += width + gap;
    }

    action
}
