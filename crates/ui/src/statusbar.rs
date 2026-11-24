//! The status bar.
//!
//! The reference keeps the bar deliberately sparse and quiet: a 24px strip in
//! the title-bar colour with a hairline top border. The left side carries the
//! workspace, git state, any running process, diagnostics and the transient
//! status message; the right side carries the agent shortcut, cursor position,
//! line ending, encoding, language and the active theme.

use std::path::Path;

use egui::{
    Align2, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use tavryne_app::Application;
use tavryne_theme::Theme;

use crate::design;
use crate::icons;
use crate::util::{color32, color32_alpha};

/// A clickable status-bar affordance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusAction {
    GoToLine,
    GoToProblem,
    OpenBranches,
    ShowGit,
    Sync,
    CopilotSettings,
    /// Toggle the docked agent chat (Ctrl+L).
    Agent,
    /// Open the theme picker.
    OpenTheme,
}

const PAD_X: f32 = 8.0;
const FIRST_PAD: f32 = 12.0;
const RIGHT_PAD: f32 = 4.0;
const ICON: f32 = 13.0;
const DOT: f32 = 6.0;
const CHIP_FONT: f32 = 10.0;
const CHIP_HEIGHT: f32 = 15.0;
const THEME_DOT: f32 = 8.0;

/// Draw the status bar.
pub fn show(ui: &mut Ui, app: &Application, theme: &Theme) -> Option<StatusAction> {
    let status = app.status();
    let git = app.git_statuses();
    let rect = ui.max_rect();
    let painter = ui.painter_at(rect);
    let font = design::ui(design::STATUS_FONT);
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let accent = color32(theme.colors.accent);
    let success = color32(theme.colors.success);
    let warning = color32(theme.colors.warning);
    let error = color32(theme.colors.error);
    let border = color32(theme.colors.border);
    let border_strong = color32_alpha(theme.colors.foreground, 60);
    let y = rect.center().y;

    painter.rect_filled(rect, 0.0, color32(theme.colors.panel));
    design::panel_line(&painter, rect, design::Edge::Top, border);

    let active = app.active_tab();
    let is_image = active
        .map(|tab| tab.path().map(is_image_path).unwrap_or(false))
        .unwrap_or(false);
    let has_editor = active.is_some() && !is_image;

    // Build the right-hand readouts first so the flexible message knows where
    // it has to stop.
    let mut right: Vec<RightItem> = Vec::new();
    let chip_font = design::ui(CHIP_FONT);
    let chip_label = "Ctrl+L";
    let chip_width = design::text_width(&painter, &chip_font, chip_label) + 10.0;
    let agent_width = PAD_X
        + ICON
        + 4.0
        + design::text_width(&painter, &font, "Agent")
        + 6.0
        + chip_width
        + PAD_X;
    right.push(RightItem {
        id: "agent",
        width: agent_width,
        kind: RightKind::Agent,
        action: Some(StatusAction::Agent),
        label: "Agent".to_string(),
    });

    if has_editor {
        let position = format!("Ln {}, Col {}", status.line, status.column);
        right.push(RightItem {
            id: "position",
            width: PAD_X * 2.0 + design::text_width(&painter, &font, &position),
            kind: RightKind::Position,
            action: Some(StatusAction::GoToLine),
            label: position,
        });
        if !status.line_ending.is_empty() {
            right.push(RightItem {
                id: "line-ending",
                width: PAD_X * 2.0 + design::text_width(&painter, &font, &status.line_ending),
                kind: RightKind::LineEnding,
                action: None,
                label: status.line_ending.clone(),
            });
        }
    }

    right.push(RightItem {
        id: "encoding",
        width: PAD_X * 2.0 + design::text_width(&painter, &font, "UTF-8"),
        kind: RightKind::Encoding,
        action: None,
        label: "UTF-8".to_string(),
    });

    if !status.language.is_empty() {
        right.push(RightItem {
            id: "language",
            width: PAD_X * 2.0 + design::text_width(&painter, &font, &status.language),
            kind: RightKind::Language,
            action: None,
            label: status.language.clone(),
        });
    }

    let theme_name = theme.meta.name.as_str();
    right.push(RightItem {
        id: "theme",
        width: PAD_X * 2.0
            + THEME_DOT
            + 5.0
            + design::text_width(&painter, &font, theme_name),
        kind: RightKind::Theme,
        action: Some(StatusAction::OpenTheme),
        label: theme_name.to_string(),
    });

    let right_total: f32 = right.iter().map(|item| item.width).sum();
    let right_start = rect.right() - RIGHT_PAD - right_total;
    let left_limit = right_start.max(rect.left() + 120.0);

    let mut action = None;
    let mut x = rect.left();

    // Workspace folder.
    if let Some(workspace) = app.workspace() {
        if let Some(name) = workspace.root().file_name() {
            let label = name.to_string_lossy();
            let width = FIRST_PAD + design::text_width(&painter, &font, &label) + PAD_X;
            painter.text(
                Pos2::new(x + FIRST_PAD, y),
                Align2::LEFT_CENTER,
                label.as_ref(),
                font.clone(),
                foreground,
            );
            x += width;
        }
    }

    // Git branch, dirty marker and upstream divergence.
    if git.is_repository() {
        if let Some(branch) = &git.branch {
            let label = if git.is_empty() {
                branch.to_string()
            } else {
                format!("{branch}*")
            };
            let width = PAD_X + ICON + 4.0 + design::text_width(&painter, &font, &label) + PAD_X;
            let segment = seg_rect(x, rect, width);
            let response = segment_response(
                ui,
                &painter,
                segment,
                ui.id().with("status-branch"),
                Some(StatusAction::ShowGit),
                theme,
            );
            if response.on_hover_text("Show source control").clicked() {
                action = Some(StatusAction::ShowGit);
            }
            icons::git(
                &painter,
                Rect::from_center_size(
                    Pos2::new(x + PAD_X + ICON * 0.5, y),
                    Vec2::splat(ICON),
                ),
                muted,
            );
            painter.text(
                Pos2::new(x + PAD_X + ICON + 4.0, y),
                Align2::LEFT_CENTER,
                &label,
                font.clone(),
                muted,
            );
            x += width;

            let sync = if status.git_task.is_some() {
                "…".to_string()
            } else if git.upstream.is_none() {
                "Publish".to_string()
            } else {
                format!("▲ {} ▼ {}", git.ahead, git.behind)
            };
            let width = PAD_X + ICON + 4.0 + design::text_width(&painter, &font, &sync) + PAD_X;
            let segment = seg_rect(x, rect, width);
            let response = segment_response(
                ui,
                &painter,
                segment,
                ui.id().with("status-sync"),
                Some(StatusAction::Sync),
                theme,
            );
            if response.on_hover_text("Synchronize changes").clicked() {
                action = Some(StatusAction::Sync);
            }
            icons::refresh(
                &painter,
                Rect::from_center_size(
                    Pos2::new(x + PAD_X + ICON * 0.5, y),
                    Vec2::splat(ICON),
                ),
                muted,
            );
            painter.text(
                Pos2::new(x + PAD_X + ICON + 4.0, y),
                Align2::LEFT_CENTER,
                &sync,
                font.clone(),
                accent,
            );
            x += width;
        } else if git.detached {
            let label = "detached";
            let width = PAD_X + ICON + 4.0 + design::text_width(&painter, &font, label) + PAD_X;
            let segment = seg_rect(x, rect, width);
            let response = segment_response(
                ui,
                &painter,
                segment,
                ui.id().with("status-detached"),
                Some(StatusAction::ShowGit),
                theme,
            );
            if response.on_hover_text("Show source control").clicked() {
                action = Some(StatusAction::ShowGit);
            }
            icons::git(
                &painter,
                Rect::from_center_size(
                    Pos2::new(x + PAD_X + ICON * 0.5, y),
                    Vec2::splat(ICON),
                ),
                warning,
            );
            painter.text(
                Pos2::new(x + PAD_X + ICON + 4.0, y),
                Align2::LEFT_CENTER,
                label,
                font.clone(),
                warning,
            );
            x += width;
        }
    }

    // A running CodeRun process.
    if app.coderun_state().running {
        let label = "Running";
        let width = PAD_X + DOT + 4.0 + design::text_width(&painter, &font, label) + PAD_X;
        painter.circle_filled(
            Pos2::new(x + PAD_X + DOT * 0.5, y),
            DOT * 0.5,
            success,
        );
        painter.text(
            Pos2::new(x + PAD_X + DOT + 4.0, y),
            Align2::LEFT_CENTER,
            label,
            font.clone(),
            success,
        );
        x += width;
    }

    // Diagnostics collected from terminal output.
    let (error_count, warning_count) = app.problem_counts();
    let problem_count = error_count + warning_count;
    if problem_count > 0 {
        let label = problem_count.to_string();
        let width = PAD_X + ICON + 4.0 + design::text_width(&painter, &font, &label) + PAD_X;
        let segment = seg_rect(x, rect, width);
        let response = segment_response(
            ui,
            &painter,
            segment,
            ui.id().with("status-problems"),
            Some(StatusAction::GoToProblem),
            theme,
        );
        if response.on_hover_text("Go to the first problem").clicked() {
            action = Some(StatusAction::GoToProblem);
        }
        draw_circle_x(
            &painter,
            Rect::from_center_size(
                Pos2::new(x + PAD_X + ICON * 0.5, y),
                Vec2::splat(ICON),
            ),
            error,
        );
        painter.text(
            Pos2::new(x + PAD_X + ICON + 4.0, y),
            Align2::LEFT_CENTER,
            &label,
            font.clone(),
            if error_count > 0 { error } else { warning },
        );
        x += width;
    }

    // The flexible transient message fills whatever space remains.
    if let Some(notification) = app.notifications().last() {
        let start = x + PAD_X;
        let end = left_limit - PAD_X;
        if end > start {
            let clip = Rect::from_min_max(Pos2::new(start, rect.top()), Pos2::new(end, rect.bottom()));
            painter.with_clip_rect(clip).text(
                Pos2::new(start, y),
                Align2::LEFT_CENTER,
                &notification.message,
                font.clone(),
                foreground,
            );
        }
    }

    // Right-hand readouts.
    let mut item_x = right_start;
    for item in &right {
        let segment = seg_rect(item_x, rect, item.width);
        let response = segment_response(
            ui,
            &painter,
            segment,
            ui.id().with(("status-right", item.id)),
            item.action,
            theme,
        );
        match item.kind {
            RightKind::Agent => {
                let color = if app.agent_is_busy() {
                    success
                } else if app.agent_docked() {
                    foreground
                } else {
                    muted
                };
                icons::agent(
                    &painter,
                    Rect::from_center_size(
                        Pos2::new(item_x + PAD_X + ICON * 0.5, y),
                        Vec2::splat(ICON),
                    ),
                    color,
                );
                let text_x = item_x + PAD_X + ICON + 4.0;
                painter.text(
                    Pos2::new(text_x, y),
                    Align2::LEFT_CENTER,
                    "Agent",
                    font.clone(),
                    color,
                );
                let chip_x = text_x + design::text_width(&painter, &font, "Agent") + 6.0;
                let chip = Rect::from_center_size(
                    Pos2::new(chip_x + chip_width * 0.5, y),
                    Vec2::new(chip_width, CHIP_HEIGHT),
                );
                painter.rect(
                    chip,
                    CornerRadius::same(3),
                    Color32::TRANSPARENT,
                    Stroke::new(1.0_f32, border_strong),
                    StrokeKind::Inside,
                );
                painter.text(
                    chip.center(),
                    Align2::CENTER_CENTER,
                    chip_label,
                    chip_font.clone(),
                    muted,
                );
            }
            RightKind::Theme => {
                let dot = Rect::from_center_size(
                    Pos2::new(item_x + PAD_X + THEME_DOT * 0.5, y),
                    Vec2::splat(THEME_DOT),
                );
                painter.circle(
                    dot.center(),
                    THEME_DOT * 0.5,
                    accent,
                    Stroke::new(1.0_f32, border_strong),
                );
                painter.text(
                    Pos2::new(item_x + PAD_X + THEME_DOT + 5.0, y),
                    Align2::LEFT_CENTER,
                    &item.label,
                    font.clone(),
                    muted,
                );
            }
            RightKind::Position
            | RightKind::LineEnding
            | RightKind::Encoding
            | RightKind::Language => {
                painter.text(
                    Pos2::new(item_x + PAD_X, y),
                    Align2::LEFT_CENTER,
                    &item.label,
                    font.clone(),
                    muted,
                );
            }
        }
        if item.action.is_some() {
            let response = match item.kind {
                RightKind::Agent => response.on_hover_text("Open or close the AI agent (Ctrl+L)"),
                RightKind::Theme => response.on_hover_text("Color theme"),
                RightKind::Position => response.on_hover_text("Go to line"),
                _ => response,
            };
            if response.clicked() {
                action = item.action;
            }
        }
        item_x += item.width;
    }

    action
}

/// A fixed-width item on the right side of the bar.
struct RightItem {
    id: &'static str,
    width: f32,
    kind: RightKind,
    action: Option<StatusAction>,
    label: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RightKind {
    Agent,
    Position,
    LineEnding,
    Encoding,
    Language,
    Theme,
}

fn seg_rect(x: f32, bar: Rect, width: f32) -> Rect {
    Rect::from_min_size(Pos2::new(x, bar.top()), Vec2::new(width, bar.height()))
}

fn segment_response(
    ui: &mut Ui,
    painter: &egui::Painter,
    rect: Rect,
    id: egui::Id,
    action: Option<StatusAction>,
    theme: &Theme,
) -> Response {
    let sense = if action.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    if action.is_some() && response.hovered() {
        painter.rect_filled(rect, 0.0, color32(theme.colors.panel2));
    }
    if action.is_some() {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

fn draw_circle_x(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.2_f32, color);
    painter.circle_stroke(rect.center(), rect.width() * 0.42, stroke);
    let delta = rect.width() * 0.18;
    painter.line_segment(
        [
            Pos2::new(rect.center().x - delta, rect.center().y - delta),
            Pos2::new(rect.center().x + delta, rect.center().y + delta),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(rect.center().x + delta, rect.center().y - delta),
            Pos2::new(rect.center().x - delta, rect.center().y + delta),
        ],
        stroke,
    );
}

fn is_image_path(path: &Path) -> bool {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    matches!(
        extension.as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tif" | "tiff" | "avif" | "svg")
    )
}
