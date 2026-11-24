//! Agent settings modal: the program, permissions, session and accounts.
//!
//! Every control writes through `Application::agent_settings_mut` and is saved
//! immediately, so the next chat picks the change up without a restart. The
//! modal is one card: a nav column on the left and a scrolling body on the
//! right. The selected tab is kept in egui's temporary data so the view stays
//! stateless.

use egui::{
    Align, Align2, Color32, Context, CornerRadius, Frame, Id, Layout, Margin, Order, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2,
};
use tavryne_agent::catalog::{self, KNOWN};
use tavryne_agent::saver;
use tavryne_agent::settings::Access;
use tavryne_agent::worktree::signed_in;
use tavryne_app::Application;
use tavryne_theme::Theme;

use crate::design;
use crate::util::{color32, color32_alpha};

const NAV_WIDTH: f32 = 184.0;
const HEADER_HEIGHT: f32 = 48.0;
const NAV_ROW_HEIGHT: f32 = 30.0;
const FOOTER_HEIGHT: f32 = 30.0;
const BODY_PADDING: i8 = 20;

/// What the modal was dismissed as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentSettingsAction {
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Model,
    Permissions,
    Session,
    Browser,
    Agent,
}

impl Tab {
    const ALL: [Tab; 5] = [
        Tab::Model,
        Tab::Permissions,
        Tab::Session,
        Tab::Browser,
        Tab::Agent,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::Model => "Model",
            Tab::Permissions => "Permissions",
            Tab::Session => "Session",
            Tab::Browser => "Browser",
            Tab::Agent => "Agent",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Tab::Model => "\u{25C7}",
            Tab::Permissions => "\u{25A3}",
            Tab::Session => "\u{25D4}",
            Tab::Browser => "\u{25CE}",
            Tab::Agent => "\u{25C6}",
        }
    }

    fn blurb(self) -> &'static str {
        match self {
            Tab::Model => "Which program answers, and how it is chosen.",
            Tab::Permissions => "What the agent may do on this PC without asking you first.",
            Tab::Session => "When the agent stops, and how much it keeps in each chat.",
            Tab::Browser => "The browser agents open pages in.",
            Tab::Agent => "The program behind the chat, and the accounts it uses.",
        }
    }
}

/// Draw the agent settings modal.
pub fn show(ctx: &Context, app: &mut Application, theme: &Theme) -> Option<AgentSettingsAction> {
    let screen = ctx.screen_rect();
    let card_w = (screen.width() * 0.90).min(780.0);
    let card_h = (screen.height() * 0.90).min(580.0);

    let mut close = false;

    // The workbench sits under a dimming layer. Clicking anywhere outside the
    // card lands on this scrim and closes the modal.
    let scrim = egui::Area::new(Id::new("agent-settings-scrim"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(97));
            response
        })
        .inner;
    if scrim.clicked() {
        close = true;
    }

    let tab_id = Id::new("agent-settings-tab");
    let mut tab = ctx
        .data(|data| data.get_temp::<Tab>(tab_id))
        .unwrap_or(Tab::Model);

    egui::Window::new("Agent settings")
        .id(Id::new("agent-settings-modal"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(card_w, card_h))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .order(Order::Foreground)
        .frame(
            Frame::new()
                .fill(color32(theme.colors.panel))
                .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::ZERO)
                .shadow(egui::epaint::Shadow {
                    offset: [0, 12],
                    blur: 32,
                    spread: 0,
                    color: Color32::from_black_alpha(120),
                }),
        )
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let size = ui.available_size();
            let body_height = (size.y - HEADER_HEIGHT).max(0.0);
            header(ui, theme, &mut close);
            ui.allocate_ui_with_layout(
                Vec2::new(size.x, body_height),
                Layout::left_to_right(Align::Min),
                |ui| {
                    nav_column(ui, theme, &mut tab, &mut close, body_height);
                    body_column(
                        ui,
                        app,
                        theme,
                        tab,
                        body_height,
                        (size.x - NAV_WIDTH).max(120.0),
                    );
                },
            );
        });

    ctx.data_mut(|data| data.insert_temp(tab_id, tab));

    if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    if close {
        Some(AgentSettingsAction::Close)
    } else {
        None
    }
}

// Chrome -------------------------------------------------------------------

fn header(ui: &mut Ui, theme: &Theme, close: &mut bool) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), HEADER_HEIGHT),
        Sense::hover(),
    );
    let foreground = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);

    ui.painter().text(
        Pos2::new(rect.left() + 20.0, rect.center().y),
        Align2::LEFT_CENTER,
        "Agent settings",
        design::ui(15.0),
        foreground,
    );

    let close_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 20.0, rect.center().y),
        Vec2::splat(24.0),
    );
    ui.painter().text(
        Pos2::new(close_rect.left() - 12.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "Esc closes",
        design::ui(12.0),
        muted,
    );

    let response = ui
        .interact(close_rect, ui.id().with("agent-settings-x"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter()
            .rect_filled(close_rect, CornerRadius::same(6), design::hover_overlay());
    }
    ui.painter().text(
        close_rect.center(),
        Align2::CENTER_CENTER,
        "\u{00D7}",
        design::ui(15.0),
        if response.hovered() {
            foreground
        } else {
            muted
        },
    );
    if response.clicked() {
        *close = true;
    }

    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0_f32, color32(theme.colors.border)),
    );
}

fn nav_column(ui: &mut Ui, theme: &Theme, tab: &mut Tab, close: &mut bool, height: f32) {
    ui.allocate_ui_with_layout(
        Vec2::new(NAV_WIDTH, height),
        Layout::top_down(Align::Min),
        |ui| {
            let rect = ui.max_rect();
            ui.painter().rect_filled(
                rect,
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 9,
                    se: 0,
                },
                color32(theme.colors.editor),
            );
            ui.painter().vline(
                rect.right() - 0.5,
                rect.y_range(),
                Stroke::new(1.0_f32, color32(theme.colors.border)),
            );

            let inner = rect.shrink2(Vec2::new(8.0, 8.0));
            let footer_top = (inner.bottom() - FOOTER_HEIGHT).max(inner.top());
            let tabs_rect = Rect::from_min_max(
                inner.min,
                Pos2::new(inner.right(), (footer_top - 6.0).max(inner.top())),
            );
            let footer_rect = Rect::from_min_max(Pos2::new(inner.left(), footer_top), inner.max);

            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(tabs_rect)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for candidate in Tab::ALL {
                        if nav_row(
                            ui,
                            theme,
                            candidate.glyph(),
                            candidate.label(),
                            *tab == candidate,
                        ) {
                            *tab = candidate;
                        }
                    }
                },
            );

            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(footer_rect)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    if nav_row(ui, theme, "\u{00D7}", "Close", false) {
                        *close = true;
                    }
                },
            );
        },
    );
}

fn nav_row(ui: &mut Ui, theme: &Theme, glyph: &str, label: &str, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), NAV_ROW_HEIGHT),
        Sense::click(),
    );
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = response.hovered();

    let fill = if selected {
        color32(theme.colors.selection)
    } else if hovered {
        design::hover_overlay()
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    }

    let glyph_color = if selected {
        color32(theme.colors.accent)
    } else {
        color32(theme.colors.muted)
    };
    let text_color = if selected || hovered {
        color32(theme.colors.foreground)
    } else {
        color32(theme.colors.muted)
    };

    ui.painter().text(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        glyph,
        design::ui(15.0),
        glyph_color,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 32.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        design::ui(13.0),
        text_color,
    );

    response.clicked()
}

// Body ---------------------------------------------------------------------

fn body_column(
    ui: &mut Ui,
    app: &mut Application,
    theme: &Theme,
    tab: Tab,
    height: f32,
    width: f32,
) {
    ui.allocate_ui_with_layout(
        Vec2::new(width, height),
        Layout::top_down(Align::Min),
        |ui| {
            Frame::new()
                .inner_margin(Margin::same(BODY_PADDING))
                .show(ui, |ui| {
                    ui.set_width(
                        (width - f32::from(BODY_PADDING) * 2.0).max(120.0),
                    );
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                    ScrollArea::vertical()
                        .id_salt("agent-settings-scroll")
                        .auto_shrink([false, false])
                        .max_height((height - f32::from(BODY_PADDING) * 2.0).max(80.0))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                            body_header(ui, theme, tab);
                            match tab {
                                Tab::Model => model_body(ui, app, theme),
                                Tab::Permissions => permissions_body(ui, app, theme),
                                Tab::Session => session_body(ui, app, theme),
                                Tab::Browser => browser_body(ui, theme),
                                Tab::Agent => agent_body(ui, app, theme),
                            }
                        });
                });
        },
    );
}

fn body_header(ui: &mut Ui, theme: &Theme, tab: Tab) {
    ui.add_space(2.0);
    ui.label(
        RichText::new(tab.label())
            .font(design::ui(15.0))
            .strong()
            .color(color32(theme.colors.foreground)),
    );
    ui.add_space(2.0);
    ui.add(
        egui::Label::new(
            RichText::new(tab.blurb())
                .font(design::ui(12.0))
                .color(color32(theme.colors.muted)),
        )
        .wrap(),
    );
    ui.add_space(6.0);
    divider(ui, theme);
}

fn model_body(ui: &mut Ui, app: &mut Application, theme: &Theme) {
    cli_row(ui, app, theme);

    let installed = catalog::installed();
    ui.add_space(6.0);
    if installed.is_empty() {
        banner(
            ui,
            color32(theme.colors.error),
            "No ACP agent was found on PATH. Install one to start chatting.",
        );
    } else {
        muted(
            ui,
            theme,
            format!("Detected: {}", names(&installed)),
        );
    }
    ui.add_space(8.0);
    muted(
        ui,
        theme,
        "Model and effort choices come from the agent's own configuration once it starts.",
    );
}

fn permissions_body(ui: &mut Ui, app: &mut Application, theme: &Theme) {
    for access in Access::ALL {
        let selected = app.agent().settings.access() == access;
        let description = match access {
            Access::Read => "Reads and searches run; anything that changes the machine is refused.",
            Access::Write => "Reads and edits run freely; commands and other tools ask first.",
            Access::Full => "Every tool runs without a prompt. Use this with care.",
        };
        row(ui, theme, access.label(), Some(description), |ui| {
            if radio(ui, theme, selected).clicked() {
                app.set_agent_access(access);
            }
        });
    }

    if app.agent().settings.access() == Access::Full {
        ui.add_space(8.0);
        banner(
            ui,
            color32(theme.colors.warning),
            "Full access is on. Turn it off before letting the agent work in a folder you do not trust.",
        );
    }
}

fn session_body(ui: &mut Ui, app: &mut Application, theme: &Theme) {
    let mut idle = app.agent().settings.idle_min;
    row(
        ui,
        theme,
        "Keep sessions warm",
        Some("Stop the agent after this many quiet minutes. 0 keeps it running until you leave."),
        |ui| {
            if ui
                .add(
                    egui::DragValue::new(&mut idle)
                        .range(0..=240)
                        .suffix(" min"),
                )
                .changed()
            {
                app.agent_settings_mut().idle_min = idle;
                app.save_agent_settings();
            }
        },
    );

    let current_level = app.agent().settings.saver_level.clone();
    row(
        ui,
        theme,
        "Token saver",
        Some("How tersely the agent answers. The level sets the style instruction sent with each prompt."),
        |ui| {
            segmented(ui, theme, &saver::LEVELS, &current_level, |id| {
                app.agent_settings_mut().saver_level = id.to_string();
                app.save_agent_settings();
            });
        },
    );

    stacked_row(
        ui,
        theme,
        "Style packs",
        Some("Each pack adds one instruction to every prompt."),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(14.0, 6.0);
                for (id, label) in saver::pack_labels().iter().copied() {
                    let mut active = app
                        .agent()
                        .settings
                        .saver_packs
                        .contains(&id.to_string());
                    if ui
                        .checkbox(&mut active, RichText::new(label).font(design::ui(12.0)))
                        .changed()
                    {
                        let settings = app.agent_settings_mut();
                        if active {
                            if !settings.saver_packs.iter().any(|pack| pack == id) {
                                settings.saver_packs.push(id.to_string());
                            }
                        } else {
                            settings.saver_packs.retain(|pack| pack != id);
                        }
                        app.save_agent_settings();
                    }
                }
            });
        },
    );

    let mut compact = app.agent().settings.saver_compact;
    row(
        ui,
        theme,
        "Compact long chats",
        Some("Summarise older turns before the context window fills."),
        |ui| {
            if switch(ui, theme, &mut compact).changed() {
                app.agent_settings_mut().saver_compact = compact;
                app.save_agent_settings();
            }
        },
    );

    if compact {
        let mut at = app.agent().settings.saver_compact_at;
        row(
            ui,
            theme,
            "Compact at",
            Some("How full the context may get before older turns are summarised."),
            |ui| {
                if ui
                    .add(
                        egui::DragValue::new(&mut at)
                            .range(30..=95)
                            .suffix("% context"),
                    )
                    .changed()
                {
                    app.agent_settings_mut().saver_compact_at = at;
                    app.save_agent_settings();
                }
            },
        );
    }

    let estimate = saver::estimate(
        &app.agent().settings.saver_packs,
        &app.agent().settings.saver_level,
    );
    ui.add_space(6.0);
    muted(
        ui,
        theme,
        format!("Estimated saving: {:.0}%", estimate * 100.0),
    );

    let mut resume = app.agent().settings.resume_at_reset;
    row(
        ui,
        theme,
        "Resume after the limit resets",
        Some("Continue the chat automatically when the usage limit is lifted."),
        |ui| {
            if switch(ui, theme, &mut resume).changed() {
                app.agent_settings_mut().resume_at_reset = resume;
                app.save_agent_settings();
            }
        },
    );

    let mut notify = app.agent().settings.notify;
    row(
        ui,
        theme,
        "Notify when a turn finishes",
        Some("Show a notification when the agent stops working in the background."),
        |ui| {
            if switch(ui, theme, &mut notify).changed() {
                app.agent_settings_mut().notify = notify;
                app.save_agent_settings();
            }
        },
    );

    let mut follow = app.agent().settings.follow_edits;
    row(
        ui,
        theme,
        "Reveal files the agent edits",
        Some("Open the editor on a file as soon as the agent changes it."),
        |ui| {
            if switch(ui, theme, &mut follow).changed() {
                app.agent_settings_mut().follow_edits = follow;
                app.save_agent_settings();
            }
        },
    );
}

fn browser_body(ui: &mut Ui, theme: &Theme) {
    ui.add_space(8.0);
    muted(
        ui,
        theme,
        "The agent's browser uses the system default.",
    );
    ui.add_space(4.0);
    muted(
        ui,
        theme,
        "Tavryne does not keep a separate browser choice for the agent yet.",
    );
}

fn agent_body(ui: &mut Ui, app: &mut Application, theme: &Theme) {
    cli_row(ui, app, theme);

    let Some(family) = app.agent_account_family() else {
        ui.add_space(8.0);
        muted(
            ui,
            theme,
            "Accounts appear once an agent that supports sign-in is selected.",
        );
        return;
    };

    let selected = app.agent_account_name();
    let accounts: Vec<(String, bool)> = app
        .agent_accounts()
        .iter()
        .map(|account| (account.name.clone(), signed_in(account)))
        .collect();

    row(
        ui,
        theme,
        "Default account",
        Some("Use the credentials the agent already stores on this PC."),
        |ui| {
            if selected.is_none() {
                selected_label(ui, theme);
            } else if ui
                .add(egui::Button::new(RichText::new("Use").font(design::ui(12.0))).small())
                .clicked()
            {
                app.agent_use_account(None);
            }
        },
    );

    for (name, signed) in &accounts {
        let is_selected = selected.as_deref() == Some(name.as_str());
        row(
            ui,
            theme,
            name,
            Some(if *signed { "Signed in" } else { "Signed out" }),
            |ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Remove").font(design::ui(12.0))).small(),
                    )
                    .clicked()
                {
                    app.agent_remove_account(name);
                }
                if is_selected {
                    selected_label(ui, theme);
                } else if ui
                    .add(egui::Button::new(RichText::new("Use").font(design::ui(12.0))).small())
                    .clicked()
                {
                    app.agent_use_account(Some(name.clone()));
                }
            },
        );
    }

    ui.add_space(8.0);
    let waiting = app
        .agent_account_waiting()
        .map(|account| account.name.clone());
    if let Some(name) = waiting {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(
                RichText::new(format!("Waiting for {name} to sign in\u{2026}"))
                    .font(design::ui(12.0))
                    .color(color32(theme.colors.accent)),
            );
            if ui
                .add(egui::Button::new(RichText::new("Cancel").font(design::ui(12.0))).small())
                .clicked()
            {
                app.agent_cancel_account();
            }
        });
    } else if ui
        .add(
            egui::Button::new(
                RichText::new("Add account\u{2026}").font(design::ui(12.0)),
            )
            .small(),
        )
        .clicked()
    {
        app.agent_add_account();
    }

    ui.add_space(6.0);
    muted(
        ui,
        theme,
        format!(
            "Each account keeps its own {family} credentials. A new chat uses the selected account."
        ),
    );
}

// Controls -----------------------------------------------------------------

fn cli_row(ui: &mut Ui, app: &mut Application, theme: &Theme) {
    let installed = catalog::installed();
    let current = app.agent().settings.cli.clone();
    let selected = if current == "auto" {
        installed
            .first()
            .map(|id| format!("Auto ({})", catalog::display_name(id)))
            .unwrap_or_else(|| "Auto (none installed)".to_string())
    } else {
        catalog::display_name(&current)
    };

    row(
        ui,
        theme,
        "Agent program",
        Some("Which ACP program answers your chats. Auto uses the first one installed."),
        |ui| {
            egui::ComboBox::from_id_salt("agent-settings-cli")
                .selected_text(RichText::new(selected).font(design::ui(12.0)))
                .width(200.0)
                .show_ui(ui, |ui| {
                    let auto = format!(
                        "Auto ({})",
                        installed
                            .first()
                            .map(|id| catalog::display_name(id))
                            .unwrap_or_else(|| "none installed".to_string())
                    );
                    if ui
                        .selectable_label(
                            current == "auto",
                            RichText::new(auto).font(design::ui(12.0)),
                        )
                        .clicked()
                    {
                        app.agent_settings_mut().cli = "auto".to_string();
                        app.save_agent_settings();
                    }
                    for known in KNOWN {
                        let is_installed = installed.iter().any(|id| id == known.id);
                        let label = if is_installed {
                            format!("{} \u{2014} {}", known.name, known.vendor)
                        } else {
                            format!("{} \u{2014} {} (not installed)", known.name, known.vendor)
                        };
                        if ui
                            .selectable_label(
                                current == known.id,
                                RichText::new(label).font(design::ui(12.0)),
                            )
                            .clicked()
                        {
                            app.agent_settings_mut().cli = known.id.to_string();
                            app.save_agent_settings();
                        }
                    }
                });
        },
    );
}

fn segmented(
    ui: &mut Ui,
    theme: &Theme,
    options: &[(&str, &str)],
    current: &str,
    mut on_pick: impl FnMut(&str),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (id, label) in options.iter().copied() {
            let selected = id == current;
            let text = RichText::new(label)
                .font(design::ui(12.0))
                .color(color32(if selected {
                    theme.colors.foreground
                } else {
                    theme.colors.muted
                }));
            let button = egui::Button::new(text)
                .fill(if selected {
                    color32_alpha(theme.colors.accent, 28)
                } else {
                    Color32::TRANSPARENT
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if selected {
                        color32(theme.colors.accent)
                    } else {
                        color32(theme.colors.border)
                    },
                ))
                .min_size(Vec2::new(0.0, 24.0));
            if ui.add(button).clicked() {
                on_pick(id);
            }
        }
    });
}

fn switch(ui: &mut Ui, theme: &Theme, value: &mut bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(34.0, 20.0), Sense::click());
    let mut response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }

    let on = *value;
    let track = if on {
        color32(theme.colors.accent)
    } else {
        color32(theme.colors.scrollbar)
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(10), track);
    let knob_x = if on {
        rect.right() - 10.0
    } else {
        rect.left() + 10.0
    };
    ui.painter()
        .circle_filled(Pos2::new(knob_x, rect.center().y), 7.0, Color32::WHITE);
    response
}

fn radio(ui: &mut Ui, theme: &Theme, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let center = rect.center();
    let ring = if selected || response.hovered() {
        color32(theme.colors.accent)
    } else {
        color32(theme.colors.scrollbar)
    };
    ui.painter()
        .circle_stroke(center, 7.0, Stroke::new(1.5_f32, ring));
    if selected {
        ui.painter()
            .circle_filled(center, 3.5, color32(theme.colors.accent));
    }
    response
}

// Small pieces -------------------------------------------------------------

fn row(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    desc: Option<&str>,
    add: impl FnOnce(&mut Ui),
) {
    ui.add_space(8.0);
    let full = ui.available_width();
    if full < 380.0 {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            row_text(ui, theme, title, desc);
            ui.add_space(4.0);
            ui.with_layout(Layout::right_to_left(Align::Min), add);
        });
    } else {
        ui.horizontal_top(|ui| {
            let text_width = (full - 220.0).max(120.0);
            ui.vertical(|ui| {
                ui.set_width(text_width);
                ui.spacing_mut().item_spacing.y = 2.0;
                row_text(ui, theme, title, desc);
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                add(ui);
            });
        });
    }
    ui.add_space(8.0);
    divider(ui, theme);
}

fn stacked_row(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    desc: Option<&str>,
    add: impl FnOnce(&mut Ui),
) {
    ui.add_space(8.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        row_text(ui, theme, title, desc);
        ui.add_space(4.0);
        add(ui);
    });
    ui.add_space(8.0);
    divider(ui, theme);
}

fn row_text(ui: &mut Ui, theme: &Theme, title: &str, desc: Option<&str>) {
    ui.label(
        RichText::new(title)
            .font(design::ui(13.0))
            .color(color32(theme.colors.foreground)),
    );
    if let Some(desc) = desc {
        ui.add(
            egui::Label::new(
                RichText::new(desc)
                    .font(design::ui(12.0))
                    .color(color32(theme.colors.muted)),
            )
            .wrap(),
        );
    }
}

fn divider(ui: &mut Ui, theme: &Theme) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, color32(theme.colors.border));
}

fn selected_label(ui: &mut Ui, theme: &Theme) {
    ui.label(
        RichText::new("Selected")
            .font(design::ui(12.0))
            .color(color32(theme.colors.accent)),
    );
}

fn muted(ui: &mut Ui, theme: &Theme, text: impl Into<String>) {
    ui.add(
        egui::Label::new(
            RichText::new(text.into())
                .font(design::ui(12.0))
                .color(color32(theme.colors.muted)),
        )
        .wrap(),
    );
}

fn banner(ui: &mut Ui, tint: Color32, text: &str) {
    Frame::new()
        .fill(tint.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0_f32, tint.gamma_multiply(0.35)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .font(design::ui(12.0))
                        .color(tint),
                )
                .wrap(),
            );
        });
}

fn names(ids: &[String]) -> String {
    ids.iter()
        .map(|id| catalog::display_name(id))
        .collect::<Vec<_>>()
        .join(", ")
}
