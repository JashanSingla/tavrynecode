//! Run and Debug sidebar: CodeRun status, launch actions and installed tools.

use egui::{RichText, Ui};
use tavryne_app::{Application, CodeRunAvailability, SidebarView};
use tavryne_theme::Theme;

/// A request produced by the Run view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunAction {
    Run,
    Stop,
    Install,
    OpenOutput,
    OpenProblem(usize),
    ClearProblems,
}

/// Draw the Run and Debug view inside the primary sidebar.
pub fn show(ui: &mut Ui, app: &mut Application, theme: &Theme) -> Option<RunAction> {
    let muted = crate::util::color32(theme.colors.muted);
    let foreground = crate::util::color32(theme.colors.foreground);
    let accent = crate::util::color32(theme.colors.accent);
    let state = app.coderun_state().clone();
    let mut action = None;

    ui.add_space(8.0);
    ui.label(
        RichText::new(tavryne_i18n::tr("Run and Debug").to_uppercase())
            .size(9.5)
            .color(muted),
    );
    ui.add_space(8.0);
    ui.label(
        RichText::new("CodeRun")
            .size(13.0)
            .strong()
            .color(foreground),
    );
    ui.label(
        RichText::new(state.label())
            .size(9.5)
            .color(if state.running { accent } else { muted }),
    );

    ui.add_space(10.0);
    let can_run = app.can_run_active();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(can_run && !state.running, egui::Button::new("▶ Run"))
            .on_hover_text("Run the active file with CodeRun")
            .clicked()
        {
            action = Some(RunAction::Run);
        }
        if ui
            .add_enabled(state.running, egui::Button::new("■ Stop"))
            .on_hover_text("Stop the running process")
            .clicked()
        {
            action = Some(RunAction::Stop);
        }
    });

    ui.add_space(12.0);
    match state.availability {
        CodeRunAvailability::Disabled => {
            ui.label(
                RichText::new("CodeRun is disabled in Settings › Editor › CodeRun.")
                    .size(10.0)
                    .color(muted),
            );
        }
        CodeRunAvailability::Unknown | CodeRunAvailability::Unavailable(_) if !state.installing => {
            ui.label(
                RichText::new("CodeRun is not installed yet.")
                    .size(10.0)
                    .color(muted),
            );
            ui.add_space(4.0);
            if ui.button("Install CodeRun").clicked() {
                action = Some(RunAction::Install);
            }
        }
        CodeRunAvailability::Unknown
        | CodeRunAvailability::Unavailable(_)
        | CodeRunAvailability::Checking
        | CodeRunAvailability::Installing => {
            ui.label(RichText::new("Installing CodeRun…").size(10.0).color(muted));
        }
        CodeRunAvailability::Available => {
            if let Some(plan) = &state.last_plan {
                let command = format!(
                    "{} {}",
                    plan.executable().display(),
                    plan.arguments().join(" ")
                );
                ui.label(RichText::new("Last run").size(9.5).color(muted));
                ui.add_space(2.0);
                ui.label(
                    RichText::new(crate::util::truncate_middle(&command, 34))
                        .size(10.0)
                        .color(foreground),
                )
                .on_hover_text(&command);
            }
        }
    }

    if let Some(error) = &state.last_error {
        ui.add_space(8.0);
        ui.label(
            RichText::new(crate::util::truncate_end(error, 80))
                .size(9.5)
                .color(crate::util::color32(theme.colors.error)),
        );
    }

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(6.0);
    let (errors, warnings) = app.problem_counts();
    ui.horizontal(|ui| {
        ui.label(RichText::new("PROBLEMS").size(9.5).color(muted));
        if errors > 0 {
            ui.label(
                RichText::new(format!(
                    "{errors} error{}",
                    if errors == 1 { "" } else { "s" }
                ))
                .size(8.5)
                .color(crate::util::color32(theme.colors.error)),
            );
        }
        if warnings > 0 {
            ui.label(
                RichText::new(format!(
                    "{warnings} warning{}",
                    if warnings == 1 { "" } else { "s" }
                ))
                .size(8.5)
                .color(crate::util::color32(theme.colors.warning)),
            );
        }
        if errors + warnings > 0 {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("Clear")
                    .on_hover_text("Forget the collected diagnostics")
                    .clicked()
                {
                    action = Some(RunAction::ClearProblems);
                }
            });
        }
    });
    if app.problems().is_empty() {
        ui.label(
            RichText::new("No problems have been detected in the workspace.")
                .size(10.0)
                .color(muted),
        );
    } else {
        let root = app
            .workspace()
            .map(|workspace| workspace.root().to_path_buf());
        let items: Vec<_> = app
            .problems()
            .iter()
            .take(60)
            .enumerate()
            .map(|(index, problem)| (index, problem.clone()))
            .collect();
        for (index, problem) in items {
            let tint = match problem.severity {
                tavryne_app::ProblemSeverity::Error => crate::util::color32(theme.colors.error),
                tavryne_app::ProblemSeverity::Warning => crate::util::color32(theme.colors.warning),
            };
            let text = format!(
                "{}  {}",
                if problem.severity == tavryne_app::ProblemSeverity::Error {
                    "\u{2716}"
                } else {
                    "\u{25b2}"
                },
                crate::util::truncate_end(&problem.message, 54)
            );
            let response = ui.add(
                egui::Button::new(RichText::new(text).size(9.5).color(tint))
                    .frame(false)
                    .wrap(),
            );
            let location = problem.location(root.as_deref());
            ui.label(RichText::new(&location).size(8.5).monospace().color(muted));
            response
                .on_hover_text(format!("{}\n{}", problem.message, location))
                .clicked()
                .then(|| action = Some(RunAction::OpenProblem(index)));
            ui.add_space(2.0);
        }
        if app.problems().len() > 60 {
            ui.label(
                RichText::new(format!("… and {} more", app.problems().len() - 60))
                    .size(8.5)
                    .color(muted),
            );
        }
    }

    // Clicking the rail's Run icon while this view is active jumps to the
    // output terminal, mirroring VS Code's Run view affordance.
    if app.sidebar() == SidebarView::Run && app.terminal_visible() {
        ui.add_space(8.0);
        if ui.button("Show output").clicked() {
            action = Some(RunAction::OpenOutput);
        }
    }

    action
}
