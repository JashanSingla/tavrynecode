//! The native Walkthroughs virtual tab.
//!
//! Walkthroughs are ordinary tabs that show five short guides. Every action in
//! a guide is an ordinary [`tavryne_app::WalkthroughAction`], so the shell runs
//! it through the same command path as the menu and command palette.

use egui::{
    Align, Button, ComboBox, CornerRadius, CursorIcon, Frame, Layout, Margin, RichText, ScrollArea,
    Sense, Stroke, Ui, Vec2,
};
use tavryne_app::{Application, WalkthroughAction, WalkthroughId, WalkthroughState};
use tavryne_theme::Theme;

use crate::util::{color32, color32_alpha};

/// A request produced by the Walkthroughs tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WalkthroughUiAction {
    SelectGuide(WalkthroughId),
    Previous,
    Next,
    ToggleStep,
    Reset,
    Run(WalkthroughAction),
    Close,
}

const MAX_CONTENT_WIDTH: f32 = 1040.0;
const TWO_COLUMN_WIDTH: f32 = 760.0;
const PICKER_WIDTH: f32 = 258.0;

/// Draw the Walkthroughs page and return the action the user requested.
pub fn show(ui: &mut Ui, app: &Application, theme: &Theme) -> Option<WalkthroughUiAction> {
    let state = app.walkthrough_state();
    let mut action = None;

    ScrollArea::vertical()
        .id_salt("walkthrough-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let full = ui.available_width();
            let content = (full - 36.0).clamp(1.0, MAX_CONTENT_WIDTH);
            let side = ((full - content) * 0.5).max(0.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(content);
                    ui.add_space(18.0);
                    header(ui, theme, &mut action);
                    ui.add_space(16.0);

                    if content >= TWO_COLUMN_WIDTH {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let gap = 24.0;
                            let left = PICKER_WIDTH.min((content - gap) * 0.4);
                            let right = (content - gap - left).max(1.0);
                            ui.vertical(|ui| {
                                ui.set_width(left);
                                guide_list(ui, state, theme, &mut action);
                            });
                            ui.add_space(gap);
                            ui.vertical(|ui| {
                                ui.set_width(right);
                                detail(ui, state, theme, &mut action);
                            });
                        });
                    } else {
                        compact_picker(ui, state, theme, &mut action);
                        ui.add_space(16.0);
                        detail(ui, state, theme, &mut action);
                    }
                    ui.add_space(24.0);
                });
            });
        });

    action
}

fn header(ui: &mut Ui, theme: &Theme, action: &mut Option<WalkthroughUiAction>) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new("Walkthroughs")
                    .size(22.0)
                    .strong()
                    .color(color32(theme.colors.foreground)),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new("Interactive guides with real editor actions")
                    .size(10.5)
                    .color(color32(theme.colors.muted)),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let response = ui.add(
                Button::new(
                    RichText::new("Close")
                        .size(10.5)
                        .color(color32(theme.colors.muted)),
                )
                .frame(false),
            );
            if response.clicked() {
                *action = Some(WalkthroughUiAction::Close);
            }
        });
    });
}

fn guide_list(
    ui: &mut Ui,
    state: &WalkthroughState,
    theme: &Theme,
    action: &mut Option<WalkthroughUiAction>,
) {
    ui.label(
        RichText::new("GUIDES")
            .size(8.0)
            .strong()
            .color(color32(theme.colors.muted)),
    );
    ui.add_space(7.0);
    for guide in WalkthroughId::ALL {
        guide_card(ui, state, theme, guide, action);
        ui.add_space(7.0);
    }
}

fn guide_card(
    ui: &mut Ui,
    state: &WalkthroughState,
    theme: &Theme,
    guide: WalkthroughId,
    action: &mut Option<WalkthroughUiAction>,
) {
    let selected = state.guide() == guide;
    let (done, total) = state.progress(guide);
    let response = Frame::new()
        .fill(if selected {
            color32_alpha(theme.colors.accent, 22)
        } else {
            color32(theme.colors.panel)
        })
        .stroke(Stroke::new(
            1.0_f32,
            color32(if selected {
                theme.colors.accent
            } else {
                theme.colors.border
            }),
        ))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(11, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(guide.title())
                    .size(10.5)
                    .strong()
                    .color(color32(theme.colors.foreground)),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(guide.description())
                    .size(8.5)
                    .color(color32(theme.colors.muted)),
            );
            ui.add_space(7.0);
            progress_row(ui, done, total, theme, 74.0);
        })
        .response;
    let response = ui
        .interact(
            response.rect,
            ui.id().with(("walkthrough-guide", guide.index())),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        *action = Some(WalkthroughUiAction::SelectGuide(guide));
    }
}

fn compact_picker(
    ui: &mut Ui,
    state: &WalkthroughState,
    theme: &Theme,
    action: &mut Option<WalkthroughUiAction>,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Guide")
                .size(9.0)
                .color(color32(theme.colors.muted)),
        );
        let width = ui.available_width();
        ComboBox::from_id_salt("walkthrough-guide-picker")
            .selected_text(
                RichText::new(state.guide().title())
                    .size(10.5)
                    .color(color32(theme.colors.foreground)),
            )
            .width(width)
            .show_ui(ui, |ui| {
                for guide in WalkthroughId::ALL {
                    let (done, total) = state.progress(guide);
                    let label = format!("{}  ({done}/{total})", guide.title());
                    if ui.selectable_label(guide == state.guide(), label).clicked() {
                        *action = Some(WalkthroughUiAction::SelectGuide(guide));
                    }
                }
            });
    });
}

fn detail(
    ui: &mut Ui,
    state: &WalkthroughState,
    theme: &Theme,
    action: &mut Option<WalkthroughUiAction>,
) {
    let guide = state.guide();
    let (done, total) = state.progress(guide);
    Frame::new()
        .fill(color32(theme.colors.panel))
        .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(20, 18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(guide.title())
                    .size(18.0)
                    .strong()
                    .color(color32(theme.colors.foreground)),
            );
            ui.add_space(3.0);
            ui.label(
                RichText::new(guide.description())
                    .size(10.0)
                    .color(color32(theme.colors.muted)),
            );
            ui.add_space(12.0);
            progress_row(ui, done, total, theme, 150.0);
            ui.add_space(14.0);
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
            ui.painter().hline(
                rect.x_range(),
                rect.center().y,
                Stroke::new(1.0_f32, color32(theme.colors.border)),
            );
            ui.add_space(14.0);

            let Some(step) = state.current_step() else {
                ui.label(
                    RichText::new("This guide has no steps.")
                        .size(11.0)
                        .color(color32(theme.colors.muted)),
                );
                return;
            };

            ui.label(
                RichText::new(format!(
                    "STEP {} OF {}",
                    state.step() + 1,
                    state.step_count()
                ))
                .size(8.0)
                .strong()
                .color(color32(theme.colors.accent)),
            );
            ui.add_space(5.0);
            ui.label(
                RichText::new(step.title)
                    .size(13.5)
                    .strong()
                    .color(color32(theme.colors.foreground)),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(step.body)
                    .size(10.5)
                    .color(color32(theme.colors.muted)),
            );
            ui.add_space(16.0);

            if !step.actions.is_empty() {
                ui.label(
                    RichText::new("TRY IT")
                        .size(8.0)
                        .strong()
                        .color(color32(theme.colors.muted)),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for command in step.actions {
                        let response = ui.add(
                            Button::new(
                                RichText::new(command.label())
                                    .size(10.0)
                                    .color(color32(theme.colors.foreground)),
                            )
                            .fill(color32(theme.colors.panel2))
                            .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                            .corner_radius(CornerRadius::same(4))
                            .min_size(Vec2::new(0.0, 22.0)),
                        );
                        if response.clicked() {
                            *action = Some(WalkthroughUiAction::Run(*command));
                        }
                    }
                });
                ui.add_space(16.0);
            }

            let complete = state.current_step_complete();
            let (fill, border, label, text_color) = if complete {
                (
                    color32_alpha(theme.colors.success, 34),
                    color32(theme.colors.success),
                    "\u{2713}  Completed",
                    color32(theme.colors.success),
                )
            } else {
                (
                    color32(theme.colors.panel2),
                    color32(theme.colors.border),
                    "Mark Step Complete",
                    color32(theme.colors.foreground),
                )
            };
            let response = ui.add(
                Button::new(RichText::new(label).size(10.0).color(text_color))
                    .fill(fill)
                    .stroke(Stroke::new(1.0_f32, border))
                    .corner_radius(CornerRadius::same(4))
                    .min_size(Vec2::new(0.0, 24.0)),
            );
            if response.clicked() {
                *action = Some(WalkthroughUiAction::ToggleStep);
            }

            ui.add_space(16.0);
            ui.separator();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let previous = ui.add_enabled(
                    state.step() > 0,
                    Button::new(RichText::new("Previous").size(10.0)),
                );
                if previous.clicked() {
                    *action = Some(WalkthroughUiAction::Previous);
                }
                let next = ui.add_enabled(
                    state.step() + 1 < state.step_count(),
                    Button::new(RichText::new("Next").size(10.0)),
                );
                if next.clicked() {
                    *action = Some(WalkthroughUiAction::Next);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(Button::new(RichText::new("Reset Guide").size(9.5)).frame(false))
                        .on_hover_text("Clear this guide's completed steps")
                        .clicked()
                    {
                        *action = Some(WalkthroughUiAction::Reset);
                    }
                });
            });
        });
}

fn progress_row(ui: &mut Ui, done: usize, total: usize, theme: &Theme, width: f32) {
    ui.horizontal(|ui| {
        let fraction = if total == 0 {
            0.0
        } else {
            done as f32 / total as f32
        };
        let width = width.min(ui.available_width().max(24.0));
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 4.0), Sense::hover());
        let radius = CornerRadius::same(2);
        ui.painter()
            .rect_filled(rect, radius, color32(theme.colors.border));
        if fraction > 0.0 {
            let filled = egui::Rect::from_min_size(
                rect.min,
                Vec2::new((rect.width() * fraction).max(2.0), rect.height()),
            );
            ui.painter()
                .rect_filled(filled, radius, color32(theme.colors.accent));
        }
        let color = if total > 0 && done == total {
            theme.colors.success
        } else {
            theme.colors.muted
        };
        ui.label(
            RichText::new(format!("{done} of {total} steps"))
                .size(8.5)
                .color(color32(color)),
        );
    });
}
