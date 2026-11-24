//! Extensions view: browse, install and remove Marketplace extensions.
//!
//! Network and archive work lives in `tavryne-ext` and runs on worker threads
//! owned by the application core. This surface draws that state and returns
//! small intent values. The sidebar lists results; the detail page fills the
//! editor area.

use egui::{
    Align, Align2, Button, Color32, CornerRadius, Frame, Layout, Margin, Pos2, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2,
};
use tavryne_app::{Application, ExtensionDetail};
use tavryne_ext::market::{format_count, format_thousands};
use tavryne_ext::{CATEGORIES, Item, NativeExt, Sort};
use tavryne_theme::Theme;

use crate::design;
use crate::util::{color32, color32_alpha};

/// Height of one Marketplace or installed row.
const ROW_HEIGHT: f32 = 64.0;
/// Padding between a row and the sidebar edges.
const ROW_INDENT: f32 = 10.0;

/// Which list the sidebar shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExtTab {
    #[default]
    Marketplace,
    Installed,
}

/// Transient state for the extensions view.
pub struct ExtensionsUi {
    pub query: String,
    pub tab: ExtTab,
    pub installed_filter: String,
    requested_initial: bool,
}

impl Default for ExtensionsUi {
    fn default() -> Self {
        Self {
            query: String::new(),
            tab: ExtTab::Marketplace,
            installed_filter: String::new(),
            requested_initial: false,
        }
    }
}

/// A request produced by the extensions UI.
#[derive(Debug, Clone, PartialEq)]
pub enum ExtensionsAction {
    Search(String),
    SetSort(Sort),
    SetCategory(Option<String>),
    Page(usize),
    Install(Item),
    Uninstall(String),
    Detail(Item),
    CloseDetail,
    OpenMarketplace(String),
    Refresh,
}

/// Draw the extensions view inside the primary sidebar.
pub fn show(
    ui: &mut Ui,
    app: &Application,
    state: &mut ExtensionsUi,
    theme: &Theme,
) -> Option<ExtensionsAction> {
    let mut action = None;
    let muted = color32(theme.colors.muted);

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tavryne_i18n::tr("Extensions").to_uppercase())
                .font(design::ui(11.0))
                .color(muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, "\u{21bb}", 13.0, theme)
                .on_hover_text("Refresh installed")
                .clicked()
            {
                action = Some(ExtensionsAction::Refresh);
            }
        });
    });
    ui.add_space(8.0);

    let tab = state.tab;
    let (hint, target) = match tab {
        ExtTab::Marketplace => ("Search the Marketplace", &mut state.query),
        ExtTab::Installed => ("Filter installed", &mut state.installed_filter),
    };
    let (response, cleared) = search_field(ui, target, hint, theme);
    if cleared && tab == ExtTab::Marketplace {
        action = Some(ExtensionsAction::Search(String::new()));
    }
    if tab == ExtTab::Marketplace
        && response.lost_focus()
        && ui.input(|input| input.key_pressed(egui::Key::Enter))
    {
        action = Some(ExtensionsAction::Search(state.query.clone()));
    }
    ui.add_space(8.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let installed = app.extensions().installed.len();
        if chip(
            ui,
            "Marketplace",
            state.tab == ExtTab::Marketplace,
            theme,
            24.0,
            12.0,
        )
        .clicked()
        {
            state.tab = ExtTab::Marketplace;
        }
        if chip(
            ui,
            &format!("Installed {installed}"),
            state.tab == ExtTab::Installed,
            theme,
            24.0,
            12.0,
        )
        .clicked()
        {
            state.tab = ExtTab::Installed;
        }
    });

    match state.tab {
        ExtTab::Marketplace => marketplace_list(ui, app, state, theme, &mut action),
        ExtTab::Installed => installed_list(ui, app, state, theme, &mut action),
    }

    action
}

/// The Marketplace tab: sort/category chips, a status line and the result rows.
fn marketplace_list(
    ui: &mut Ui,
    app: &Application,
    state: &mut ExtensionsUi,
    theme: &Theme,
    action: &mut Option<ExtensionsAction>,
) {
    let muted = color32(theme.colors.muted);
    let error = color32(theme.colors.error);
    let state_ = app.extensions();

    if !state.requested_initial {
        state.requested_initial = true;
        if state_.results.is_empty() && !state_.searching {
            *action = Some(ExtensionsAction::Search(String::new()));
        }
    }

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(2.0, 4.0);
        for option in Sort::ALL {
            if chip(ui, option.label(), state_.sort == option, theme, 22.0, 12.0).clicked()
                && state_.sort != option
            {
                *action = Some(ExtensionsAction::SetSort(option));
            }
        }
    });
    ui.add_space(4.0);

    let category = state_.category.clone();
    let label = format!(
        "{} \u{2039}",
        category
            .clone()
            .unwrap_or_else(|| "All categories".to_string())
    );
    let mut chosen: Option<Option<String>> = None;
    let category_response = chip(ui, &label, category.is_some(), theme, 22.0, 12.0);
    egui::Popup::menu(&category_response)
        .id(egui::Id::new("ext-category-popup"))
        .width(220.0)
        .show(|ui| {
            ui.set_min_width(200.0);
            if ui
                .selectable_label(category.is_none(), "All categories")
                .clicked()
            {
                chosen = Some(None);
                ui.close();
            }
            for option in CATEGORIES {
                if ui
                    .selectable_label(category.as_deref() == Some(*option), *option)
                    .clicked()
                {
                    chosen = Some(Some((*option).to_string()));
                    ui.close();
                }
            }
        });
    if let Some(next) = chosen {
        if next != category {
            *action = Some(ExtensionsAction::SetCategory(next));
        }
    }

    ui.add_space(4.0);
    let count = if state_.total > 0 {
        state_.total
    } else {
        state_.results.len()
    };
    ui.horizontal(|ui| {
        ui.set_height(20.0);
        let (text, color) = match &state_.error {
            Some(_) => (
                "Couldn't reach the Marketplace".to_string(),
                error,
            ),
            None => (
                format!("{} results", format_thousands(count as u64)),
                color32_alpha(theme.colors.muted, 220),
            ),
        };
        ui.label(RichText::new(text).font(design::ui(11.5)).color(color));
        if state_.searching {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(egui::Spinner::new().size(12.0));
            });
        }
    });
    hairline(ui, theme);

    ScrollArea::vertical()
        .id_salt("ext-results")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for item in &state_.results {
                result_row(ui, app, item, theme, action);
            }
            if state_.results.is_empty() && !state_.searching {
                ui.add_space(12.0);
                let (text, color) = match &state_.error {
                    Some(message) => (format!("Couldn't reach the Marketplace: {message}"), error),
                    None => (
                        "No Marketplace extension matches.".to_string(),
                        muted,
                    ),
                };
                ui.label(RichText::new(text).font(design::ui(11.5)).color(color));
            }
        });
}

/// The Installed tab: the same row language, filtered by the shared search field.
fn installed_list(
    ui: &mut Ui,
    app: &Application,
    state: &mut ExtensionsUi,
    theme: &Theme,
    action: &mut Option<ExtensionsAction>,
) {
    let muted = color32(theme.colors.muted);
    let installed = &app.extensions().installed;
    let filter = state.installed_filter.to_lowercase();
    let shown = installed
        .iter()
        .filter(|extension| installed_matches(extension, &filter))
        .count();

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.set_height(20.0);
        ui.label(
            RichText::new(format!(
                "{} installed",
                format_thousands(shown as u64)
            ))
            .font(design::ui(11.5))
            .color(color32_alpha(theme.colors.muted, 220)),
        );
    });
    hairline(ui, theme);

    ScrollArea::vertical()
        .id_salt("ext-installed")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for extension in installed {
                if !installed_matches(extension, &filter) {
                    continue;
                }
                let item = item_from_native(extension);
                result_row(ui, app, &item, theme, action);
            }
            if shown == 0 {
                ui.add_space(12.0);
                let text = if installed.is_empty() {
                    "No extensions installed yet."
                } else {
                    "Nothing matches the filter."
                };
                ui.label(RichText::new(text).font(design::ui(11.5)).color(muted));
            }
        });
}

/// One full-width row: icon tile, text column, and an install/remove control.
fn result_row(
    ui: &mut Ui,
    app: &Application,
    item: &Item,
    theme: &Theme,
    action: &mut Option<ExtensionsAction>,
) {
    let muted = color32(theme.colors.muted);
    let dim = color32_alpha(theme.colors.muted, 200);
    let foreground = color32(theme.colors.foreground);
    let id = item.id();
    let installed = is_installed(app, &id);
    let selected = app
        .extensions()
        .detail
        .as_ref()
        .is_some_and(|detail| detail.id == id);

    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), Sense::click());
    if response.hovered() || selected {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(4),
            if selected {
                color32_alpha(theme.colors.selection, 150)
            } else {
                design::hover_overlay()
            },
        );
    }

    let mut control_clicked = false;
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(("ext-row", id.as_str()))
            .max_rect(rect.shrink2(Vec2::new(ROW_INDENT, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if installed {
            if ghost_button(ui, "Remove", 24.0, theme).clicked() {
                *action = Some(ExtensionsAction::Uninstall(id.clone()));
                control_clicked = true;
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new("Installed")
                    .font(design::ui(11.5))
                    .color(color32(theme.colors.success)),
            );
        } else if app.extensions().installing.as_deref() == Some(id.as_str()) {
            ui.add(egui::Spinner::new().size(14.0));
        } else if install_button(ui, "Install", theme).clicked() {
            *action = Some(ExtensionsAction::Install(item.clone()));
            control_clicked = true;
        }
        ui.add_space(8.0);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            letter_tile(ui, 34.0, 6, &item.display, 15.0, theme);
            ui.add_space(9.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(
                        RichText::new(&item.display)
                            .font(design::ui(13.0))
                            .strong()
                            .color(foreground),
                    )
                    .truncate(),
                );
                if !item.short.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&item.short)
                                .font(design::ui(11.5))
                                .color(muted),
                        )
                        .truncate(),
                    );
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if item.verified {
                        ui.label(
                            RichText::new("\u{2713}")
                                .font(design::ui(11.0))
                                .color(color32(theme.colors.info)),
                        );
                    }
                    let mut meta = if item.publisher_display.is_empty() {
                        item.publisher.clone()
                    } else {
                        item.publisher_display.clone()
                    };
                    meta.push_str("  \u{00b7}  ");
                    if item.installs > 0 {
                        meta.push_str(&format_count(item.installs));
                    } else if !item.version.is_empty() {
                        meta.push_str(&item.version);
                    } else {
                        meta.push('0');
                    }
                    if let Some(rating) = item.rating {
                        meta.push_str(&format!("  \u{00b7}  \u{2605} {rating:.1}"));
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(meta).font(design::ui(11.0)).color(dim),
                        )
                        .truncate(),
                    );
                });
            });
        });
    });

    if !control_clicked && response.clicked() {
        *action = Some(ExtensionsAction::Detail(item.clone()));
    }
}

/// Full-page detail view for one extension.
///
/// Replaces the old floating window: it fills the editor area and is closed by
/// the × button or Escape.
pub fn detail(ui: &mut Ui, app: &Application, theme: &Theme) -> Option<ExtensionsAction> {
    let loading = app.extensions().detail_loading;
    let Some(detail) = app.extensions().detail.as_ref() else {
        if !loading {
            return None;
        }
        return loading_page(ui, theme);
    };
    let mut action = None;
    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        return Some(ExtensionsAction::CloseDetail);
    }

    let item = detail.item.clone();
    let installed = item
        .as_ref()
        .map(|item| is_installed(app, &item.id()))
        .unwrap_or_else(|| is_installed(app, &detail.id));

    Frame::new()
        .fill(color32(theme.colors.editor))
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ScrollArea::vertical()
                .id_salt("ext-detail-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let full = ui.available_width();
                    let pad = if full > 420.0 { 40.0 } else { 16.0 };
                    let inner = (full - pad * 2.0).clamp(120.0, 780.0);
                    let side = ((full - inner) * 0.5).max(0.0);
                    ui.add_space(28.0);
                    ui.horizontal(|ui| {
                        ui.add_space(side);
                        ui.vertical(|ui| {
                            ui.set_width(inner);
                            detail_header(
                                ui,
                                app,
                                theme,
                                detail,
                                item.as_ref(),
                                installed,
                                &mut action,
                            );
                            detail_sections(ui, theme, detail, item.as_ref(), loading);
                            ui.add_space(40.0);
                        });
                    });
                });
        });

    action
}

/// Full-page state shown between clicking a row and the README arriving.
fn loading_page(ui: &mut Ui, theme: &Theme) -> Option<ExtensionsAction> {
    let mut action = None;
    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
        return Some(ExtensionsAction::CloseDetail);
    }
    Frame::new()
        .fill(color32(theme.colors.editor))
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    if icon_button(ui, "\u{00d7}", 16.0, theme)
                        .on_hover_text("Close")
                        .clicked()
                    {
                        action = Some(ExtensionsAction::CloseDetail);
                    }
                });
            });
            ui.add_space(96.0);
            ui.vertical_centered(|ui| {
                ui.add(egui::Spinner::new().size(18.0));
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Loading the README\u{2026}")
                        .font(design::ui(12.5))
                        .color(color32(theme.colors.muted)),
                );
            });
        });
    action
}

fn detail_header(
    ui: &mut Ui,
    app: &Application,
    theme: &Theme,
    detail: &ExtensionDetail,
    item: Option<&Item>,
    installed: bool,
    action: &mut Option<ExtensionsAction>,
) {
    let foreground = color32(theme.colors.foreground);
    let title = if detail.title.is_empty() {
        item.map(|item| item.display.clone())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| detail.id.clone())
    } else {
        detail.title.clone()
    };

    ui.horizontal_top(|ui| {
        letter_tile(ui, 72.0, 10, &title, 30.0, theme);
        ui.add_space(16.0);
        let reserve = 190.0;
        let text_width = (ui.available_width() - reserve).max(140.0);
        ui.vertical(|ui| {
            ui.set_width(text_width);
            ui.add(
                egui::Label::new(
                    RichText::new(&title)
                        .font(design::ui(22.0))
                        .strong()
                        .color(foreground),
                )
                .truncate(),
            );
            ui.add_space(4.0);
            detail_meta(ui, item, theme);
            if let Some(short) = item.map(|item| item.short.as_str()).filter(|short| !short.is_empty())
            {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(short)
                        .font(design::ui(13.5))
                        .color(foreground),
                );
            }
        });

        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
            if icon_button(ui, "\u{00d7}", 16.0, theme)
                .on_hover_text("Close")
                .clicked()
            {
                *action = Some(ExtensionsAction::CloseDetail);
            }
            ui.add_space(2.0);
            if icon_button(ui, "\u{2197}", 15.0, theme)
                .on_hover_text("Open on the Marketplace")
                .clicked()
            {
                if let Some(item) = item {
                    *action = Some(ExtensionsAction::OpenMarketplace(format!(
                        "https://marketplace.visualstudio.com/items?itemName={}.{}",
                        item.publisher, item.name
                    )));
                }
            }
            ui.add_space(4.0);

            if installed {
                let id = item
                    .map(|item| item.id())
                    .unwrap_or_else(|| detail.id.clone());
                if detail_button(ui, "Remove", false, true, theme).clicked() {
                    *action = Some(ExtensionsAction::Uninstall(id));
                }
            } else {
                let item_id = item.map(|item| item.id());
                let installing = item_id.as_deref().is_some_and(|id| {
                    app.extensions().installing.as_deref() == Some(id)
                });
                if installing {
                    ui.add(egui::Spinner::new().size(16.0));
                } else if let Some(item) = item {
                    if detail_button(ui, "Install", true, true, theme).clicked() {
                        *action = Some(ExtensionsAction::Install(item.clone()));
                    }
                } else {
                    let _ = detail_button(ui, "Install", true, false, theme);
                }
            }
        });
    });
}

fn detail_meta(ui: &mut Ui, item: Option<&Item>, theme: &Theme) {
    let muted = color32(theme.colors.muted);
    let mut parts: Vec<String> = Vec::new();
    if let Some(item) = item {
        parts.push(format!("{} downloads", format_count(item.installs)));
        if let Some(rating) = item.rating {
            parts.push(format!(
                "{rating:.1} ({})",
                format_thousands(item.rating_count)
            ));
        }
        if !item.version.is_empty() {
            parts.push(item.version.clone());
        }
        if !item.updated.is_empty() {
            parts.push(format!("Updated {}", item.updated));
        }
    }

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if item.is_some_and(|item| item.verified) {
            ui.label(
                RichText::new("\u{2713}")
                    .font(design::ui(11.0))
                    .color(color32(theme.colors.info)),
            );
        }
        let publisher = item
            .map(|item| item.publisher_display.as_str())
            .filter(|publisher| !publisher.is_empty());
        if let Some(publisher) = publisher {
            ui.label(
                RichText::new(publisher)
                    .font(design::ui(12.0))
                    .color(muted),
            );
            if !parts.is_empty() {
                ui.label(RichText::new("\u{00b7}").font(design::ui(12.0)).color(muted));
            }
        }
        if !parts.is_empty() {
            ui.add(
                egui::Label::new(
                    RichText::new(parts.join("  \u{00b7}  "))
                        .font(design::ui(12.0))
                        .color(muted),
                )
                .truncate(),
            );
        }
    });
}

fn detail_sections(
    ui: &mut Ui,
    theme: &Theme,
    detail: &ExtensionDetail,
    item: Option<&Item>,
    loading: bool,
) {
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let dash = "\u{2014}".to_string();

    ui.add_space(24.0);
    ui.label(
        RichText::new("Details")
            .font(design::ui(16.0))
            .strong()
            .color(foreground),
    );
    ui.add_space(10.0);

    let version = item
        .map(|item| item.version.clone())
        .filter(|version| !version.is_empty())
        .unwrap_or_else(|| dash.clone());
    let updated = item
        .map(|item| item.updated.clone())
        .filter(|updated| !updated.is_empty())
        .unwrap_or_else(|| dash.clone());
    let categories = item
        .map(|item| item.categories.join(", "))
        .filter(|categories| !categories.is_empty())
        .unwrap_or_else(|| dash.clone());
    let installs = item
        .map(|item| format_thousands(item.installs))
        .unwrap_or_else(|| dash.clone());
    let rating = match item.and_then(|item| item.rating.map(|rating| (rating, item.rating_count))) {
        Some((rating, count)) => format!(
            "{rating:.1} / 5 \u{00b7} {} ratings",
            format_thousands(count)
        ),
        None => dash.clone(),
    };

    let rows: [(&str, String); 6] = [
        ("Identifier", detail.id.clone()),
        ("Version", version),
        ("Last updated", updated),
        ("Categories", categories),
        ("Installs", installs),
        ("Rating", rating),
    ];

    Frame::new()
        .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (index, (label, value)) in rows.iter().enumerate() {
                detail_row(ui, label, value, index + 1 == rows.len(), theme);
            }
        });

    ui.add_space(24.0);
    ui.label(
        RichText::new("In Tavryne Code")
            .font(design::ui(16.0))
            .strong()
            .color(foreground),
    );
    ui.add_space(8.0);
    ui.label(
        RichText::new("Install it to see what it declares (themes, languages, snippets).")
            .font(design::ui(12.5))
            .color(muted),
    );
    ui.add_space(6.0);
    ui.label(
        RichText::new(
            "VS Code's JavaScript extension host is not available in Tavryne Code, so code that runs inside VS Code does not run here.",
        )
        .font(design::ui(12.5))
        .color(muted),
    );

    ui.add_space(24.0);
    if loading {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(14.0));
            ui.label(
                RichText::new("Loading the README\u{2026}")
                    .font(design::ui(12.5))
                    .color(muted),
            );
        });
    } else if !detail.body.is_empty() {
        ui.label(
            RichText::new("README")
                .font(design::ui(11.0))
                .strong()
                .color(muted),
        );
        ui.add_space(8.0);
        markdown_preview(ui, &detail.body, theme);
    }
}

fn detail_row(ui: &mut Ui, label: &str, value: &str, last: bool, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 34.0),
        Sense::hover(),
    );
    let painter = ui.painter();
    let label_font = design::ui(12.5);
    let value_font = design::ui(12.5);
    painter.text(
        Pos2::new(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        label_font,
        color32(theme.colors.muted),
    );
    let value_max = (rect.width() - 188.0).max(24.0);
    let shown = fit_text(painter, &value_font, value, value_max);
    painter.text(
        Pos2::new(rect.left() + 174.0, rect.center().y),
        Align2::LEFT_CENTER,
        shown,
        value_font,
        color32(theme.colors.foreground),
    );
    if !last {
        painter.hline(
            egui::Rangef::new(rect.left() + 1.0, rect.right() - 1.0),
            rect.bottom() - 0.5,
            Stroke::new(1.0_f32, color32(theme.colors.border)),
        );
    }
}

/// Minimal Markdown preview: headings, bullets, fenced code and paragraphs.
fn markdown_preview(ui: &mut Ui, body: &str, theme: &Theme) {
    let muted = color32(theme.colors.muted);
    let foreground = color32(theme.colors.foreground);
    let lines: Vec<&str> = body.lines().collect();
    let mut index = 0;

    while index < lines.len() {
        let line = lines[index].trim_end();
        let trimmed = line.trim_start();

        if trimmed.starts_with("```") {
            let mut code: Vec<&str> = Vec::new();
            index += 1;
            while index < lines.len() && !lines[index].trim_start().starts_with("```") {
                code.push(lines[index]);
                index += 1;
            }
            if index < lines.len() {
                index += 1;
            }
            Frame::new()
                .fill(color32(theme.colors.panel2))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(10, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for code_line in &code {
                        ui.add(
                            egui::Label::new(
                                RichText::new(*code_line)
                                    .font(design::mono(11.0))
                                    .color(foreground),
                            )
                            .truncate(),
                        );
                    }
                });
            ui.add_space(8.0);
            continue;
        }

        if trimmed.is_empty() {
            ui.add_space(6.0);
            index += 1;
            continue;
        }

        if let Some(text) = trimmed.strip_prefix("### ") {
            ui.label(
                RichText::new(strip_inline(text))
                    .font(design::ui(14.0))
                    .strong()
                    .color(foreground),
            );
        } else if let Some(text) = trimmed.strip_prefix("## ") {
            ui.label(
                RichText::new(strip_inline(text))
                    .font(design::ui(16.0))
                    .strong()
                    .color(foreground),
            );
        } else if let Some(text) = trimmed.strip_prefix("# ") {
            ui.label(
                RichText::new(strip_inline(text))
                    .font(design::ui(20.0))
                    .strong()
                    .color(foreground),
            );
        } else if let Some(text) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("\u{2022}").font(design::ui(12.5)).color(muted));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(strip_inline(text))
                        .font(design::ui(12.5))
                        .color(foreground),
                );
            });
        } else {
            ui.label(
                RichText::new(strip_inline(trimmed))
                    .font(design::ui(12.5))
                    .color(foreground),
            );
        }
        index += 1;
    }
}

fn strip_inline(text: &str) -> String {
    text.replace('`', "").replace("**", "")
}

fn installed_matches(extension: &NativeExt, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    let hay = format!(
        "{} {} {}",
        extension.name, extension.id, extension.description
    )
    .to_lowercase();
    filter.split_whitespace().all(|word| hay.contains(word))
}

fn item_from_native(extension: &NativeExt) -> Item {
    Item {
        publisher: extension.publisher.clone(),
        publisher_display: extension.publisher.clone(),
        name: extension.name.clone(),
        display: if extension.name.is_empty() {
            extension.id.clone()
        } else {
            extension.name.clone()
        },
        short: extension.description.clone(),
        version: extension.version.clone(),
        ..Item::default()
    }
}

fn is_installed(app: &Application, id: &str) -> bool {
    app.extensions()
        .installed
        .iter()
        .any(|extension| extension.id == id)
}

/// A borderless-looking rounded search field with an inline clear button.
fn search_field(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    theme: &Theme,
) -> (egui::Response, bool) {
    let muted = color32(theme.colors.muted);
    let mut cleared = false;
    let mut response = None;

    Frame::new()
        .fill(color32(theme.colors.input_background))
        .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let reserve = if text.is_empty() { 0.0 } else { 20.0 };
                let edit = ui.add(
                    TextEdit::singleline(text)
                        .frame(false)
                        .font(design::ui(13.0))
                        .hint_text(RichText::new(hint).font(design::ui(13.0)).color(muted))
                        .desired_width((ui.available_width() - reserve).max(40.0))
                        .vertical_align(Align::Center),
                );
                response = Some(edit);
                if !text.is_empty() {
                    let clear = ui.add(
                        Button::new(
                            RichText::new("\u{00d7}")
                                .font(design::ui(13.0))
                                .color(muted),
                        )
                        .frame(false)
                        .min_size(Vec2::new(16.0, 16.0)),
                    );
                    if clear.clicked() {
                        text.clear();
                        cleared = true;
                    }
                }
            });
        });

    (response.expect("search field always adds a text edit"), cleared)
}

/// A compact chip; the selected state uses the theme selection fill.
fn chip(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    theme: &Theme,
    height: f32,
    font_size: f32,
) -> egui::Response {
    let font = design::ui(font_size);
    let width = design::text_width(ui.painter(), &font, label) + 16.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let fill = if selected {
        color32(theme.colors.selection)
    } else if response.hovered() {
        design::hover_overlay()
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), fill);
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        color32(if selected {
            theme.colors.foreground
        } else {
            theme.colors.muted
        }),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn icon_button(ui: &mut Ui, glyph: &str, size: f32, theme: &Theme) -> egui::Response {
    ui.add(
        Button::new(
            RichText::new(glyph)
                .font(design::ui(size))
                .color(color32(theme.colors.muted)),
        )
        .frame(false)
        .min_size(Vec2::splat(24.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn ghost_button(ui: &mut Ui, label: &str, height: f32, theme: &Theme) -> egui::Response {
    let font = design::ui(11.5);
    let width = design::text_width(ui.painter(), &font, label) + 16.0;
    ui.add(
        Button::new(RichText::new(label).font(font).color(color32(theme.colors.muted)))
            .frame(false)
            .min_size(Vec2::new(width, height)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn install_button(ui: &mut Ui, label: &str, theme: &Theme) -> egui::Response {
    let font = design::ui(11.5);
    let width = design::text_width(ui.painter(), &font, label) + 20.0;
    ui.add(
        Button::new(
            RichText::new(label)
                .font(font)
                .color(color32(theme.colors.foreground)),
        )
        .fill(color32(theme.colors.panel2))
        .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
        .corner_radius(CornerRadius::same(4))
        .min_size(Vec2::new(width, 24.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn detail_button(
    ui: &mut Ui,
    label: &str,
    primary: bool,
    enabled: bool,
    theme: &Theme,
) -> egui::Response {
    let font = design::ui(12.5);
    let width = design::text_width(ui.painter(), &font, label) + 28.0;
    let text = RichText::new(label)
        .font(font)
        .strong()
        .color(if primary {
            color32(theme.colors.background)
        } else {
            color32(theme.colors.foreground)
        });
    let button = if primary {
        Button::new(text)
            .fill(color32(theme.colors.accent))
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(6))
    } else {
        Button::new(text)
            .fill(color32(theme.colors.panel2))
            .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
            .corner_radius(CornerRadius::same(6))
    };
    ui.add_enabled(enabled, button.min_size(Vec2::new(width, 30.0)))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn letter_tile(
    ui: &mut Ui,
    size: f32,
    radius: u8,
    name: &str,
    font_size: f32,
    theme: &Theme,
) -> egui::Response {
    let letter = name
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .unwrap_or('\u{25a1}')
        .to_uppercase()
        .to_string();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(radius),
        color32_alpha(theme.colors.accent, 30),
        Stroke::new(1.0_f32, color32_alpha(theme.colors.accent, 70)),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        letter,
        design::ui(font_size),
        color32(theme.colors.accent),
    );
    response
}

fn hairline(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 1.0),
        Sense::hover(),
    );
    ui.painter()
        .rect_filled(rect, 0.0, color32(theme.colors.border));
}

/// Truncate with an ellipsis so painted table values never leave their column.
fn fit_text(
    painter: &egui::Painter,
    font: &egui::FontId,
    text: &str,
    max_width: f32,
) -> String {
    if max_width <= 0.0 || design::text_width(painter, font, text) <= max_width {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut probe = out.clone();
        probe.push(ch);
        probe.push('\u{2026}');
        if design::text_width(painter, font, &probe) > max_width {
            break;
        }
        out.push(ch);
    }
    out.push('\u{2026}');
    out
}
