//! GitHub account modal.
//!
//! Sign-in verifies a personal access token or reuses `gh auth login`. The
//! token is stored by the application core and handed to Git.

use egui::{Align, Context, Layout, RichText, TextEdit, Ui};
use tavryne_app::Application;
use tavryne_theme::Theme;

use crate::util::color32;

/// A request produced by the GitHub modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GithubAction {
    Close,
    SignInToken(String),
    SignInCli,
    SignOut,
    CreatePullRequest,
    OpenPullRequest,
    RefreshActions,
    RunWorkflow(String),
    OpenRun(String),
}

/// Draw the GitHub account window.
pub fn show(ctx: &Context, app: &Application, theme: &Theme) -> Option<GithubAction> {
    let mut open = true;
    let mut action = None;
    let mut token = app.github().token_input.clone();
    egui::Window::new("GitHub")
        .id(egui::Id::new("github-modal"))
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(520.0);
            account_section(ui, app, theme, &mut action);
            ui.add_space(10.0);
            if app.github().account.is_none() {
                sign_in_section(ui, app, theme, &mut token, &mut action);
            } else {
                pull_request_section(ui, app, theme, &mut action);
            }
            ui.add_space(10.0);
            actions_section(ui, app, theme, &mut action);
            if let Some(error) = &app.github().error {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(error)
                        .size(9.5)
                        .color(color32(theme.colors.error)),
                );
            }
            if let Some(notice) = &app.github().notice {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(notice)
                        .size(9.5)
                        .color(color32(theme.colors.success)),
                );
            }
        });
    if !open {
        action = Some(GithubAction::Close);
    }
    action
}

fn account_section(
    ui: &mut Ui,
    app: &Application,
    theme: &Theme,
    action: &mut Option<GithubAction>,
) {
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    ui.horizontal(|ui| {
        ui.label(RichText::new("ACCOUNT").size(9.0).strong().color(muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if app.github().account.is_some() && ui.small_button("Sign out").clicked() {
                *action = Some(GithubAction::SignOut);
            }
        });
    });
    ui.add_space(3.0);
    match &app.github().account {
        Some(account) => {
            ui.label(
                RichText::new(if account.name.is_empty() {
                    account.login.clone()
                } else {
                    format!("{} ({})", account.name, account.login)
                })
                .size(11.0)
                .strong()
                .color(foreground),
            );
            ui.label(
                RichText::new(format!("Signed in through {}", account.source))
                    .size(9.0)
                    .color(muted),
            );
        }
        None => {
            ui.label(
                RichText::new("Not signed in. Git uses the token for HTTPS remotes.")
                    .size(10.0)
                    .color(muted),
            );
        }
    }
}

fn sign_in_section(
    ui: &mut Ui,
    app: &Application,
    theme: &Theme,
    token: &mut String,
    action: &mut Option<GithubAction>,
) {
    let muted = color32(theme.colors.muted);
    ui.label(
        RichText::new("PERSONAL ACCESS TOKEN")
            .size(9.0)
            .strong()
            .color(muted),
    );
    ui.add_space(3.0);
    let response = ui.add(
        TextEdit::singleline(token)
            .password(true)
            .hint_text("ghp_\u{2026} or github_pat_\u{2026}")
            .desired_width(f32::INFINITY),
    );
    let submit = response.lost_focus()
        && ui.input(|input| input.key_pressed(egui::Key::Enter))
        && !token.trim().is_empty();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!token.trim().is_empty(), egui::Button::new("Sign in"))
            .clicked()
            || submit
        {
            *action = Some(GithubAction::SignInToken(token.trim().to_string()));
        }
        if ui
            .button("Use GitHub CLI")
            .on_hover_text("Reads the token from `gh auth token`")
            .clicked()
        {
            *action = Some(GithubAction::SignInCli);
        }
    });
    ui.add_space(2.0);
    ui.label(
        RichText::new("Create a token at github.com/settings/tokens with the repo scope.")
            .size(8.5)
            .color(muted),
    );
    let _ = app;
}

fn actions_section(
    ui: &mut Ui,
    app: &Application,
    theme: &Theme,
    action: &mut Option<GithubAction>,
) {
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let error = color32(theme.colors.error);
    let success = color32(theme.colors.success);
    let warning = color32(theme.colors.warning);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("GITHUB ACTIONS")
                .size(9.0)
                .strong()
                .color(muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(
                    !app.github().actions_busy,
                    egui::Button::new(if app.github().actions_loaded {
                        "Refresh"
                    } else {
                        "Load runs"
                    }),
                )
                .clicked()
            {
                *action = Some(GithubAction::RefreshActions);
            }
        });
    });
    if app.github().actions_busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(
                RichText::new("Reading workflows\u{2026}")
                    .size(9.5)
                    .color(muted),
            );
        });
    }
    if let Some(message) = &app.github().actions_error {
        ui.label(RichText::new(message).size(9.5).color(error));
    }
    if !app.github().workflows.is_empty() {
        ui.add_space(3.0);
        for workflow in &app.github().workflows {
            ui.horizontal(|ui| {
                let disabled = workflow.state != "active";
                ui.label(RichText::new(&workflow.name).size(10.0).color(if disabled {
                    muted
                } else {
                    foreground
                }));
                if disabled {
                    ui.label(RichText::new(&workflow.state).size(8.5).color(muted));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(!disabled, egui::Button::new("Run").small())
                        .on_hover_text("Start this workflow on the current branch")
                        .clicked()
                    {
                        *action = Some(GithubAction::RunWorkflow(workflow.id.clone()));
                    }
                });
            });
        }
    }
    if !app.github().runs.is_empty() {
        ui.add_space(4.0);
        for run in &app.github().runs {
            ui.horizontal(|ui| {
                let tint = if run.active() {
                    warning
                } else if run.failed() {
                    error
                } else {
                    success
                };
                ui.label(RichText::new("\u{25cf}").size(8.0).color(tint));
                ui.label(
                    RichText::new(if run.title.is_empty() {
                        &run.workflow
                    } else {
                        &run.title
                    })
                    .size(10.0)
                    .color(foreground),
                );
                ui.label(
                    RichText::new(format!("{} \u{00b7} {}", run.workflow, run.branch))
                        .size(8.5)
                        .color(muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !run.url.is_empty() && ui.small_button("Open").clicked() {
                        *action = Some(GithubAction::OpenRun(run.url.clone()));
                    }
                });
            });
        }
    } else if app.github().actions_loaded && app.github().actions_error.is_none() {
        ui.label(
            RichText::new("No workflow runs in this repository.")
                .size(9.5)
                .italics()
                .color(muted),
        );
    }
}

fn pull_request_section(
    ui: &mut Ui,
    app: &Application,
    theme: &Theme,
    action: &mut Option<GithubAction>,
) {
    let muted = color32(theme.colors.muted);
    ui.label(
        RichText::new("PULL REQUESTS")
            .size(9.0)
            .strong()
            .color(muted),
    );
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        let busy = app.github().pr_busy;
        if ui
            .add_enabled(!busy, egui::Button::new("Create Pull Request"))
            .clicked()
        {
            *action = Some(GithubAction::CreatePullRequest);
        }
        if ui
            .add_enabled(!busy, egui::Button::new("Open in Browser"))
            .clicked()
        {
            *action = Some(GithubAction::OpenPullRequest);
        }
        if busy {
            ui.spinner();
        }
    });
    ui.label(
        RichText::new("Both actions use the GitHub CLI in the current repository.")
            .size(8.5)
            .color(muted),
    );
}
