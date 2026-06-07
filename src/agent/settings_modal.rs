use super::{
    agent_glyph, agent_id, agent_name, menu::effort_note, model_groups, opencode_config_file,
    opencode_project_config, ConfigOpt, Status,
};
use crate::i18n::tr;
use crate::theme::{self, c, GlassExt};
use crate::workbench::Workbench;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex, v_flex, Disableable, Icon, IconName, Sizable,
};
use gpui_kit::{prelude::FluentBuilder, *};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Tab {
    #[default]
    Model,
    Permissions,
    Session,
    Browser,
    Agent,
    Config,
}

impl Tab {
    const ALL: [Tab; 6] = [
        Tab::Model,
        Tab::Permissions,
        Tab::Session,
        Tab::Browser,
        Tab::Agent,
        Tab::Config,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::Model => "Model",
            Tab::Permissions => "Permissions",
            Tab::Session => "Session",
            Tab::Browser => "Browser",
            Tab::Agent => "Agent",
            Tab::Config => "Config file",
        }
    }

    fn icon(self) -> Lucide {
        match self {
            Tab::Model => Lucide::Cpu,
            Tab::Permissions => Lucide::ShieldCheck,
            Tab::Session => Lucide::Timer,
            Tab::Browser => Lucide::Globe,
            Tab::Agent => Lucide::Bot,
            Tab::Config => Lucide::Settings,
        }
    }

    fn blurb(self) -> &'static str {
        match self {
            Tab::Model => "Which model answers, how hard it thinks, and how it works.",
            Tab::Permissions => "What the agent may do on this PC without asking you first.",
            Tab::Session => "When the agent stops on its own, and your saved chats.",
            Tab::Browser => "The browser agents open pages in.",
            Tab::Agent => "The program behind the chat.",
            Tab::Config => "Edit the agent's saved configuration without editing source text.",
        }
    }
}

const COMPACT: f32 = 600.;

impl Workbench {
    pub(crate) fn render_provider_settings_button(&self, cx: &mut Context<Self>) -> Button {
        let label = crate::trf!("{name} settings"; name => agent_name());
        Button::new("ag-provider-settings")
            .icon(Lucide::Settings)
            .xsmall()
            .ghost()
            .cursor_pointer()
            .accessibility_label(label.clone())
            .tooltip(label)
            .on_click(cx.listener(|this, _, w, cx| {
                this.agent.settings_tab = if this.provider_config_paths().iter().any(|(_, path)| {
                    matches!(
                        path.extension().and_then(|ext| ext.to_str()),
                        Some("json" | "jsonc")
                    )
                }) {
                    Tab::Config
                } else {
                    Tab::Model
                };
                this.agent_open_options(w, cx);
            }))
    }

    pub(super) fn provider_config_paths(&self) -> Vec<(&'static str, PathBuf)> {
        let id = agent_id();
        if crate::acp::is_opencode(&id) {
            let project = opencode_project_config(&self.agent_cwd());
            let user = opencode_config_file().filter(|path| Some(path) != project.as_ref());
            project
                .into_iter()
                .map(|p| ("Workspace", p))
                .chain(user.into_iter().map(|p| ("User", p)))
                .collect()
        } else {
            self.provider_user_config(&id)
                .filter(|p| p.is_file())
                .into_iter()
                .map(|p| ("User", p))
                .collect()
        }
    }

    fn provider_user_config(&self, id: &str) -> Option<PathBuf> {
        let env_path = |key| {
            std::env::var_os(key)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
        };
        let home = || env_path("USERPROFILE").or_else(|| env_path("HOME"));
        let path = match id {
            "claude-acp" => self
                .agent_account()
                .filter(|account| account.family == "claude")
                .map(|account| account.dir)
                .or_else(|| env_path("CLAUDE_CONFIG_DIR"))
                .or_else(|| home().map(|home| home.join(".claude")))?
                .join("settings.json"),
            "codex-acp" => env_path("CODEX_HOME")
                .or_else(|| home().map(|home| home.join(".codex")))?
                .join("config.toml"),
            "gemini" => env_path("GEMINI_CLI_HOME")
                .or_else(home)?
                .join(".gemini")
                .join("settings.json"),
            _ => return None,
        };
        Some(path)
    }

    pub(super) fn is_provider_config_path(&self, path: &Path) -> bool {
        let user_config = |id| self.provider_user_config(id).as_deref() == Some(path);
        match path.file_name().and_then(|name| name.to_str()) {
            Some("opencode.json" | "opencode.jsonc") => true,
            Some("config.toml") => path.ends_with(".codex/config.toml") || user_config("codex-acp"),
            Some("settings.json") => {
                path.ends_with(".claude/settings.json")
                    || path.ends_with(".gemini/settings.json")
                    || user_config("claude-acp")
                    || user_config("gemini")
                    || self.settings.agent_accounts.iter().any(|account| {
                        account.family == "claude" && path.parent() == Some(account.dir.as_path())
                    })
            }
            _ => false,
        }
    }

    pub(crate) fn render_agent_settings(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.agent.show_options {
            return None;
        }
        let vp = window.viewport_size();
        let card_w = (f32::from(vp.width) - 32.).clamp(300., 780.);
        let card_h = (f32::from(vp.height) - 72.).clamp(320., 580.);
        let compact = card_w < COMPACT;
        let tab = self.agent.settings_tab;
        let motion = crate::ui::liquid::motion(cx);
        let view_id = window.current_view();
        let vertical_nav = !compact;
        let nav_liq = crate::ui::liquid::keyed_state("ag-set-nav-liq", window, cx);
        let nav_cross = if vertical_nav { 168.0f32 } else { 30.0f32 };
        let active_tab_ix = Tab::ALL.iter().position(|t| *t == tab);

        let nav_items = Tab::ALL.into_iter().enumerate().map(|(ix, t)| {
            let on = t == tab;
            let probe = crate::ui::liquid::keyed_item_probe(nav_liq.clone(), ix, view_id);
            let liq_h = nav_liq.clone();
            h_flex()
                .id(SharedString::from(format!("ag-set-tab-{t:?}")))
                .relative()
                .flex_none()
                .h(theme::u(30.))
                .px_2p5()
                .gap_2()
                .rounded(px(6.))
                .cursor_pointer()
                .text_sm()
                .when(on, |d| {
                    d.when(!motion, |d| d.bg(c(theme::SELECT)))
                        .text_color(c(theme::FG_STRONG))
                })
                .when(!on, |d| {
                    d.text_color(c(theme::FG_MUTED)).when(!motion, |d| {
                        d.hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG)))
                    })
                })
                .on_hover(move |entered: &bool, _, cx| {
                    if *entered && motion {
                        crate::ui::liquid::keyed_hover_enter(
                            &liq_h,
                            ix,
                            vertical_nav,
                            nav_cross,
                            155,
                            view_id,
                            cx,
                        );
                    }
                })
                .child(probe)
                .child(
                    Icon::new(t.icon())
                        .size(theme::u(15.))
                        .flex_none()
                        .text_color(c(if on {
                            theme::ACCENT_TEXT
                        } else {
                            theme::FG_DIM
                        })),
                )
                .child(div().whitespace_nowrap().child(tr(t.label())))
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.agent.settings_tab = t;
                    if t == Tab::Config {
                        this.open_provider_form(w, cx);
                    }
                    cx.notify();
                }))
        });
        let (nav_frame, _) = crate::ui::liquid::keyed_sync_and_sample(
            &nav_liq,
            vertical_nav,
            Tab::ALL.len(),
            active_tab_ix,
            nav_cross,
            200,
            motion,
        );
        let nav_layer = nav_frame.map(|fr| {
            crate::ui::liquid::render_coalesced_layer(
                "ag-set-nav-liq-l",
                vertical_nav,
                crate::ui::liquid::agent_liquid_style(nav_cross, 6.0),
                fr,
            )
        });
        let nav_origin = crate::ui::liquid::keyed_origin_probe(nav_liq.clone(), view_id);
        let nav = if compact {
            h_flex()
                .id("ag-set-nav")
                .flex_none()
                .px_3()
                .py_2()
                .overflow_x_scroll()
                .border_b_1()
                .border_color(if theme::glass() {
                    theme::glass_edge()
                } else {
                    c(theme::BORDER)
                })
                .child(
                    h_flex()
                        .id("ag-set-nav-inner")
                        .relative()
                        .gap_1()
                        .on_hover({
                            let h = nav_liq.clone();
                            move |entered: &bool, _, cx| {
                                if !*entered && motion {
                                    crate::ui::liquid::keyed_hover_leave(&h, view_id, cx);
                                }
                            }
                        })
                        .child(nav_origin)
                        .children(nav_layer)
                        .children(nav_items),
                )
                .into_any_element()
        } else {
            v_flex()
                .flex_none()
                .w(theme::u(184.))
                .p_2()
                .border_r_1()
                .border_color(if theme::glass() {
                    theme::glass_edge()
                } else {
                    c(theme::BORDER)
                })
                .bg(c(theme::BG_EDITOR).opacity(if theme::glass() { 0.45 } else { 1.0 }))
                .child(
                    v_flex()
                        .id("ag-set-nav-inner")
                        .relative()
                        .w_full()
                        .gap_0p5()
                        .on_hover({
                            let h = nav_liq.clone();
                            move |entered: &bool, _, cx| {
                                if !*entered && motion {
                                    crate::ui::liquid::keyed_hover_leave(&h, view_id, cx);
                                }
                            }
                        })
                        .child(nav_origin)
                        .children(nav_layer)
                        .children(nav_items),
                )
                .into_any_element()
        };

        let body = match tab {
            Tab::Model => self.settings_model(compact, cx),
            Tab::Permissions => self.settings_permissions(compact, cx),
            Tab::Session => self.settings_session(compact, cx),
            Tab::Browser => v_flex()
                .child(row(
                    tr("Browser for agents").into(),
                    None,
                    self.render_browser_setting(cx),
                    true,
                ))
                .into_any_element(),
            Tab::Agent => self.settings_agent(compact, window, cx),
            Tab::Config => self.render_provider_form(cx),
        };
        let content = v_flex()
            .id("ag-set-content")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .px_4()
            .pt_3()
            .pb_4()
            .gap_1()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(theme::FG_STRONG))
                    .child(tr(tab.label())),
            )
            .child(
                div()
                    .pb_1p5()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(tr(tab.blurb())),
            )
            .child(body);

        let name = agent_name();
        let (dot, state) = match &self.agent.status {
            Status::Ready => (theme::GREEN, tr("On")),
            Status::Busy => (theme::BLUE, tr("Working")),
            Status::Starting => (theme::WARN, tr("Starting")),
            Status::Error(_) => (theme::DANGER, tr("Error")),
            Status::Off => (theme::FG_DIM, tr("Off")),
        };
        let header = h_flex()
            .flex_none()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h(theme::u(44.))
            .px_3p5()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(c(theme::BORDER))
            .child(div().flex_none().child(agent_glyph(&agent_id(), 18.)))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(theme::FG_STRONG))
                    .child(crate::trf!("{name} settings"; name => name)),
            )
            .child(
                h_flex()
                    .flex_none()
                    .px_2()
                    .h(theme::u(20.))
                    .gap_1p5()
                    .items_center()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(c(theme::BORDER))
                    .whitespace_nowrap()
                    .text_xs()
                    .text_color(c(theme::FG_MUTED))
                    .child(div().flex_none().size(px(6.)).rounded_full().bg(c(dot)))
                    .child(state),
            )
            .when(!compact && crate::acp::locate(&agent_id()).is_some(), |h| {
                h.child(super::menu::optimized_badge())
            })
            .child(div().flex_1())
            .when(!compact, |h| {
                h.child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_xs()
                        .text_color(c(theme::FG_DIM))
                        .child(tr("Esc closes")),
                )
            })
            .child(
                Button::new("ag-set-close")
                    .icon(IconName::Close)
                    .ghost()
                    .small()
                    .tooltip(tr("Close (Esc)"))
                    .accessibility_label(tr("Close (Esc)"))
                    .on_click(
                        cx.listener(|this, _, w, cx| this.request_close_provider_settings(w, cx)),
                    ),
            );

        let card = v_flex()
            .id("ag-settings")
            .relative()
            .key_context("AgentSettings")
            .track_focus(&self.agent.settings_focus)
            .occlude()
            .w(px(card_w))
            .h(px(card_h))
            .when(theme::glass(), |d| d.glass_pop())
            .when(!theme::glass(), |d| {
                d.rounded(px(6.))
                    .border_1()
                    .border_color(c(theme::BORDER_STRONG))
                    .bg(c(theme::BG_SIDE))
                    .shadow_lg()
            })
            .overflow_hidden()
            .child(crate::ui::liquid::fresnel_top_sheen())
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.request_close_provider_settings(w, cx);
                }
            }))
            .on_mouse_down_out(
                cx.listener(|this, _, w, cx| this.request_close_provider_settings(w, cx)),
            )
            .child(header)
            .child(if compact {
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .child(nav)
                    .child(content)
                    .into_any_element()
            } else {
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(nav)
                    .child(content)
                    .into_any_element()
            });

        let modal_card: AnyElement = if !motion {
            card.into_any_element()
        } else {
            card.with_animation(
                "ag-settings-in",
                Animation::new(std::time::Duration::from_millis(175)),
                |el, t| {
                    let pose = crate::ui::liquid::spring_glass_pose(t, 10.5, 8.0);
                    el.opacity(pose.opacity).mt(px(pose.offset_px))
                },
            )
            .into_any_element()
        };

        Some(
            div()
                .absolute()
                .inset_0()
                .bg(gpui_kit::black().opacity(0.36))
                .flex()
                .items_center()
                .justify_center()
                .child(modal_card)
                .into_any_element(),
        )
    }

    fn settings_model(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let view = self.agent_config_view();
        let name = agent_name();
        if view.is_empty() {
            let starting = self.agent.status == Status::Starting;
            let on = starting || matches!(self.agent.status, Status::Ready | Status::Busy);
            return v_flex()
                .gap_2()
                .pt_1()
                .child(div().text_sm().text_color(c(theme::FG_MUTED)).child(if starting {
                    crate::trf!("{name} is starting. Its models and settings show here in a moment."; name => name)
                } else if on {
                    crate::trf!("{name} does not expose any settings for this session."; name => name)
                } else {
                    crate::trf!("{name} lists its models and settings once it is on."; name => name)
                }))
                .when(!on, |v| v.child(h_flex().child(Button::new("ag-set-on").label(crate::trf!("Turn {name} on"; name => name)).small().primary().on_click(cx.listener(|this, _, _, cx| this.agent_set_on(true, cx))))))
                .into_any_element();
        }
        let mut col = v_flex();
        let model = view.iter().find(|o| o.category == "model" && !o.boolean);
        let effort = view
            .iter()
            .find(|o| o.category == "thought_level" && !o.boolean);
        let mode = view.iter().find(|o| o.category == "mode" && !o.boolean);
        if let Some(m) = model {
            col = col.child(row(tr("Model").into(), Some(crate::trf!("{n} models. Free ones first, then by provider."; n => m.choices.len()).into()), self.settings_model_list(m, cx), true));
        }
        if let Some(e) = effort {
            let note: SharedString = tr(effort_note(&e.current)).into();
            col = col.child(divider()).child(row(
                tr("Effort").into(),
                Some(note),
                segmented(e, cx),
                compact,
            ));
        }
        if let Some(m) = mode.filter(|o| o.choices.len() > 1) {
            let desc: SharedString = m
                .choices
                .iter()
                .find(|c| c.0 == m.current)
                .map(|c| c.2.clone())
                .unwrap_or_default()
                .into();
            col = col.child(divider()).child(row(
                tr("Mode").into(),
                (!desc.is_empty()).then_some(desc),
                segmented(m, cx),
                compact,
            ));
        }
        for o in view.iter().filter(|o| {
            ![model, effort, mode]
                .into_iter()
                .flatten()
                .any(|primary| primary.id == o.id)
        }) {
            col = col.child(divider()).child(row(
                o.name.clone().into(),
                None,
                segmented(o, cx),
                compact,
            ));
        }
        col.into_any_element()
    }

    fn settings_model_list(&self, m: &ConfigOpt, cx: &mut Context<Self>) -> AnyElement {
        let mut list = v_flex()
            .id("ag-set-models")
            .max_h(theme::u(248.))
            .overflow_y_scroll()
            .py_1()
            .rounded(px(6.))
            .border_1()
            .border_color(c(theme::BORDER))
            .bg(c(theme::BG_EDITOR));
        for (gi, (group, models)) in model_groups(&m.choices).into_iter().enumerate() {
            let title = match group.as_str() {
                "free" => tr("Free (OpenCode Zen)").to_string(),
                "" => tr("Models").to_string(),
                g => g.to_string(),
            };
            list = list.child(
                h_flex()
                    .px_3()
                    .pt(px(if gi == 0 { 4. } else { 10. }))
                    .pb_1()
                    .gap_2()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(theme::u(52.))
                            .text_right()
                            .child(tr("Context")),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(theme::u(48.))
                            .text_right()
                            .child(tr("Output")),
                    )
                    .child(div().flex_none().w(theme::u(16.))),
            );
            for (i, (v, n)) in models.into_iter().enumerate() {
                let on = v == m.current;
                let meta = super::catalog::get(&v);
                let ctx = meta
                    .map(|x| super::catalog::tokens(x.context))
                    .unwrap_or_default();
                let out = meta
                    .filter(|x| x.output > 0)
                    .map(|x| super::catalog::tokens(x.output))
                    .unwrap_or_default();
                let (id, val) = (m.id.clone(), v.clone());
                list = list.child(
                    h_flex()
                        .id(SharedString::from(format!("ag-set-model-{gi}-{i}")))
                        .mx_1()
                        .px_2()
                        .h(theme::u(28.))
                        .gap_2()
                        .rounded(px(5.))
                        .cursor_pointer()
                        .text_sm()
                        .when(on, |d| d.bg(c(theme::SELECT)))
                        .when(!on, |d| d.hover(|s| s.bg(c(theme::BG_HOVER))))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(c(if on { theme::FG_STRONG } else { theme::FG }))
                                .when(on, |d| d.font_weight(FontWeight::MEDIUM))
                                .child(n),
                        )
                        .child(
                            div()
                                .flex_none()
                                .w(theme::u(52.))
                                .text_right()
                                .text_xs()
                                .text_color(c(theme::FG_MUTED))
                                .child(ctx),
                        )
                        .child(
                            div()
                                .flex_none()
                                .w(theme::u(48.))
                                .text_right()
                                .text_xs()
                                .text_color(c(theme::FG_DIM))
                                .child(out),
                        )
                        .child(div().flex_none().w(theme::u(16.)).when(on, |d| {
                            d.child(
                                Icon::new(IconName::Check)
                                    .size(theme::u(14.))
                                    .text_color(c(theme::ACCENT_TEXT)),
                            )
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.agent_set_option(&id, val.clone(), true, cx)
                        })),
                );
            }
        }
        list.into_any_element()
    }

    fn settings_permissions(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.settings;
        let full = s.access() == "full";
        let off = s.access_off();
        let weak = cx.entity().downgrade();
        let full_switch = crate::ui::McToggle::new("ag-set-full")
            .checked(full)
            .on_click({
                let weak = weak.clone();
                move |on: &bool, _, cx| {
                    let on = *on;
                    _ = weak.update(cx, |this, cx| this.agent_toggle_full(on, cx));
                }
            });
        let full_desc: SharedString = if full {
            tr("On: whenever the agent asks to run a command or use a file anywhere on this PC, the answer is yes. Nothing waits for you.").into()
        } else {
            tr("Off: when the agent asks to run a command, change a file or open a folder outside the project, the request shows in the chat and it waits for your answer.").into()
        };
        let levels = h_flex().gap_1().flex_wrap().children(
            [
                ("write", tr("Edit files, ask for commands")),
                ("read", tr("Read only")),
            ]
            .into_iter()
            .map(|(id, label)| {
                Button::new(SharedString::from(format!("ag-set-off-{id}")))
                    .label(label)
                    .small()
                    .when(off == id, |b| b.primary())
                    .when(off != id, |b| b.ghost())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.settings.access() == "full" {
                            this.settings.agent_access_off = id.into();
                            this.settings.save();
                            cx.notify();
                        } else {
                            this.agent_set_access(id, cx);
                        }
                    }))
            }),
        );
        let notify = crate::ui::McToggle::new("ag-set-notify")
            .checked(s.agent_notify)
            .on_click(move |on: &bool, _, cx| {
                let on = *on;
                _ = weak.update(cx, |this, cx| {
                    this.settings.agent_notify = on;
                    this.settings.save();
                    cx.notify();
                });
            });
        let warn = full.then(|| {
            h_flex()
                .mt_1()
                .px_3()
                .py_2()
                .gap_2()
                .items_start()
                .rounded(px(6.))
                .bg(c(theme::WARN).opacity(0.10))
                .text_xs()
                .text_color(c(theme::FG))
                .child(div().flex_none().pt(px(1.)).child(Icon::new(Lucide::TriangleAlert).size(theme::u(13.)).text_color(c(theme::WARN))))
                .child(div().flex_1().min_w_0().child(tr("Full access is on. Turn it off before you let the agent work in a folder you don't trust.")))
        });
        v_flex()
            .child(row(tr("Full access to this PC").into(), Some(full_desc), full_switch.into_any_element(), false))
            .children(warn)
            .child(divider())
            .child(
                row(
                    tr("Without full access").into(),
                    Some(if full { tr("Used again when you switch full access off.").into() } else { tr("Reads always go through. Choose whether edits ask too.").into() }),
                    levels.into_any_element(),
                    compact,
                )
                .when(full, |d| d.opacity(0.6)),
            )
            .child(divider())
            .child(row(tr("Tell me when it waits").into(), Some(tr("The request shows in the chat and the taskbar button flashes while Tavryne Code is in the background.").into()), notify.into_any_element(), false))
            .child(div().pt_3().text_xs().text_color(c(theme::FG_DIM)).child(tr("The agent's own rules still come first: what its config denies stays denied, even with full access, and what it allows never reaches you.")))
            .into_any_element()
    }

    fn settings_session(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.settings;
        let weak = cx.entity().downgrade();
        let idle = crate::ui::McToggle::new("ag-set-idle")
            .checked(s.agent_idle_min > 0)
            .on_click(move |on: &bool, _, cx| {
                let on = *on;
                _ = weak.update(cx, |this, cx| {
                    this.settings.agent_idle_min = if on { 10 } else { 0 };
                    this.settings.save();
                    cx.notify();
                });
            });
        let chats = self.agent.history.len();
        let worktree_on = self.agent.worktree.is_some();
        let other_folder = self.agent_other_folder();
        v_flex()
            .child(row(
                tr("Folder").into(),
                Some(self.agent_cwd().display().to_string().into()),
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        Button::new("ag-set-folder")
                            .label(tr("Another folder…"))
                            .small()
                            .disabled(worktree_on)
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.agent_close_options(w, cx);
                                this.agent_pick_folder(w, cx);
                            })),
                    )
                    .when(other_folder.is_some() && self.root.is_some(), |h| {
                        h.child(
                            Button::new("ag-set-workspace-folder")
                                .label(tr("Use the open folder"))
                                .small()
                                .ghost()
                                .on_click(cx.listener(|this, _, _, cx| this.agent_use_folder(None, cx))),
                        )
                    })
                    .into_any_element(),
                compact,
            ))
            .child(divider())
            .child(row(
                tr("Worktree").into(),
                None,
                Button::new("ag-set-worktree")
                    .label(if worktree_on {
                        tr("Own worktree (on): remove it")
                    } else {
                        tr("Work in its own git worktree")
                    })
                    .small()
                    .loading(self.agent.worktree_busy)
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.agent_close_options(w, cx);
                        this.agent_worktree_toggle(cx);
                    }))
                    .into_any_element(),
                compact,
            ))
            .child(divider())
            .child(row(
                tr("Agent panel").into(),
                None,
                Button::new("ag-set-dock")
                    .label(if self.settings.agent_right {
                        tr("Move to the left side bar")
                    } else {
                        tr("Move to the right side")
                    })
                    .small()
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.agent_close_options(w, cx);
                        this.agent_move_dock(w, cx);
                    }))
                    .into_any_element(),
                compact,
            ))
            .child(divider())
            .child(row(tr("Stop when idle").into(), Some(tr("Tavryne Code already trims idle RAM and CPU automatically while keeping the agent live. Turn this on only if you want it fully stopped after 10 quiet minutes.").into()), idle.into_any_element(), false))
            .child(divider())
            .child(row(
                tr("Saved chats").into(),
                Some(if chats == 1 { tr("1 chat saved on this PC.").into() } else { crate::trf!("{n} chats saved on this PC."; n => chats).into() }),
                h_flex()
                    .gap_1()
                    .child(Button::new("ag-set-history").label(tr("Open")).small().on_click(cx.listener(|this, _, w, cx| {
                        this.agent.show_history = true;
                        this.agent_load_remote_list(cx);
                        this.agent_close_options(w, cx);
                    })))
                    .child(Button::new("ag-set-new").label(tr("New chat")).small().ghost().on_click(cx.listener(|this, _, w, cx| {
                        this.agent_new_chat(cx);
                        this.agent_close_options(w, cx);
                    })))
                    .into_any_element(),
                compact,
            ))
            .into_any_element()
    }

    fn settings_agent(
        &self,
        compact: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = agent_id();
        let name = agent_name();
        let by: SharedString = crate::acp::known(&id)
            .map(|k| k.by.to_string())
            .unwrap_or_default()
            .into();
        let path: SharedString = crate::acp::locate(&id)
            .map(|l| l.cmd.display().to_string())
            .unwrap_or_else(|| tr("Not installed").to_string())
            .into();
        let mut col = v_flex()
            .child(row(
                name.to_string().into(),
                (!by.is_empty()).then_some(by),
                Button::new("ag-set-switch")
                    .label(tr("Switch agent"))
                    .small()
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.agent_close_options(w, cx);
                        this.agent_menu_toggle(super::Menu::Agent, w, cx);
                    }))
                    .into_any_element(),
                compact,
            ))
            .child(divider())
            .child(row(
                tr("Program").into(),
                None,
                {
                    let tip = path.clone();
                    div()
                        .id("ag-set-program-path")
                        .w_full()
                        .min_w_0()
                        .px_2()
                        .py_1()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(c(theme::BORDER))
                        .bg(c(theme::BG_EDITOR).opacity(0.65))
                        .truncate()
                        .text_xs()
                        .font_family("Cascadia Code")
                        .text_color(c(theme::FG_MUTED))
                        .tooltip(move |w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                        })
                        .child(path)
                        .into_any_element()
                },
                true,
            ));
        if crate::acp::locate(&id).is_some() {
            let mut stats = Vec::new();
            if self.agent.thermal.last_filtered_ws_mb > 0.1 {
                stats.push(crate::trf!(
                    "RAM {ws} MB / target {eq} MB";
                    ws => self.agent.thermal.last_filtered_ws_mb.round() as u64,
                    eq => self.agent.thermal.eq_mb.round() as u64
                ));
            }
            if self.agent.thermal.eco_active {
                stats.push(tr("EcoQoS idle").to_string());
            }
            let delta_hits = self.agent.ctx_cache.hits_unchanged + self.agent.ctx_cache.hits_delta;
            if delta_hits > 0 && self.agent.ctx_cache.bytes_saved > 0 {
                stats.push(crate::trf!(
                    "Delta saved {kb} KB";
                    kb => (self.agent.ctx_cache.bytes_saved / 1024).max(1)
                ));
            }
            let opt_ctrl = v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(super::menu::optimized_badge())
                        .child(
                            div().text_xs().text_color(c(theme::FG_MUTED)).child(tr(self
                                .agent
                                .thermal
                                .profile
                                .label())),
                        ),
                )
                .when(!stats.is_empty(), |v| {
                    v.child(
                        div()
                            .text_xs()
                            .text_color(c(theme::FG_DIM))
                            .child(stats.join(" · ")),
                    )
                });
            col = col.child(divider()).child(row(
                tr("Optimization").into(),
                None,
                opt_ctrl.into_any_element(),
                true,
            ));
        }
        let (fam, accounts) = self.agent_accounts();
        if let Some(f) = fam {
            let current = self.agent_account().map(|a| a.name);
            let waiting = self.agent.account_wait.as_ref().map(|a| a.name.clone());
            let mut acc_col = v_flex().w_full().gap_1p5();

            let profile_card = |card_id: String,
                                id_info: crate::agent::worktree::ProfileIdentity,
                                is_active: bool,
                                actions: AnyElement| {
                let status_label = if let Some(mask) = id_info.key_mask.clone() {
                    mask
                } else if id_info.synced {
                    tr("Ready").to_string()
                } else if f == "opencode" {
                    tr("No key").to_string()
                } else {
                    tr("Sign in required").to_string()
                };
                let status_col = if id_info.synced {
                    theme::GREEN
                } else if f == "opencode" {
                    theme::FG_DIM
                } else {
                    theme::WARN
                };
                let detail = id_info.email.clone();
                let is_free_tier = id_info
                    .tier
                    .as_deref()
                    .is_some_and(|t| t.eq_ignore_ascii_case("Free Plan"));
                let meta_row = h_flex()
                    .w_full()
                    .min_w_0()
                    .flex_wrap()
                    .gap_1p5()
                    .items_center()
                    .child(
                        div()
                            .flex_none()
                            .size(px(6.))
                            .rounded_full()
                            .bg(c(status_col)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(theme::FG_STRONG))
                            .child(id_info.name),
                    )
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .px_1p5()
                            .py(px(1.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(c(status_col).opacity(0.42))
                            .bg(c(status_col).opacity(0.10))
                            .text_size(theme::u(10.))
                            .text_color(c(status_col))
                            .child(status_label),
                    )
                    .when_some(id_info.tier, |h, tier| {
                        h.child(
                            div()
                                .flex_none()
                                .whitespace_nowrap()
                                .px_1p5()
                                .py(px(1.))
                                .rounded(px(4.))
                                .when(is_free_tier, |d| {
                                    d.border_1()
                                        .border_color(c(theme::BORDER_STRONG))
                                        .bg(c(theme::BG_EDITOR).opacity(0.7))
                                        .text_color(c(theme::FG_MUTED))
                                })
                                .when(!is_free_tier, |d| {
                                    d.bg(c(theme::ACCENT).opacity(0.16))
                                        .text_color(c(theme::ACCENT_TEXT))
                                })
                                .text_size(theme::u(10.))
                                .child(tier),
                        )
                    })
                    .when_some(id_info.flow_profile, |h, fp| {
                        h.child(
                            div()
                                .flex_none()
                                .whitespace_nowrap()
                                .px_1p5()
                                .py(px(1.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(c(theme::BORDER))
                                .text_size(theme::u(10.))
                                .text_color(c(theme::FG_MUTED))
                                .child(format!("Flow: {fp}")),
                        )
                    });

                let bottom_row = h_flex()
                    .w_full()
                    .min_w_0()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(match detail {
                        Some(em) => {
                            let tip: SharedString = em.clone().into();
                            let email_id = SharedString::from(format!("{card_id}-em"));
                            div()
                                .id(email_id)
                                .flex_1()
                                .min_w(theme::u(110.))
                                .truncate()
                                .text_xs()
                                .text_color(c(theme::FG_MUTED))
                                .tooltip(move |w, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(tip.clone())
                                        .build(w, cx)
                                })
                                .child(em)
                                .into_any_element()
                        }
                        None => div().flex_1().into_any_element(),
                    })
                    .child(actions);

                v_flex()
                    .id(SharedString::from(card_id))
                    .relative()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .px_2p5()
                    .py_2()
                    .gap_1p5()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if is_active {
                        c(theme::ACCENT).opacity(0.50)
                    } else if theme::glass() {
                        theme::glass_edge()
                    } else {
                        c(theme::BORDER)
                    })
                    .bg(if theme::glass() {
                        theme::glass_fill()
                    } else {
                        c(theme::BG_ELEVATED).into()
                    })
                    .child(meta_row)
                    .child(bottom_row)
            };

            let def_id = crate::agent::worktree::profile_identity(
                f,
                None,
                if current.is_none() {
                    self.agent.active_email.as_deref()
                } else {
                    None
                },
                if current.is_none() {
                    self.agent.active_tier.as_deref()
                } else {
                    None
                },
            );
            let def_actions = h_flex()
                .flex_none()
                .flex_wrap()
                .gap_1()
                .child(
                    Button::new("ag-set-acc-def")
                        .label(tr(if current.is_none() { "Active" } else { "Use" }))
                        .xsmall()
                        .disabled(current.is_none())
                        .when(current.is_none(), |b| b.primary())
                        .when(current.is_some(), |b| b.ghost())
                        .on_click(cx.listener(|this, _, _, cx| this.agent_use_account(None, cx))),
                )
                .when(matches!(f, "antigravity" | "opencode"), |h| {
                    h.child(
                        Button::new("ag-set-acc-def-login")
                            .label(if f == "opencode" {
                                tr("API key…")
                            } else {
                                tr("Sign in…")
                            })
                            .xsmall()
                            .ghost()
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.agent_use_account(None, cx);
                                this.agent_close_options(w, cx);
                                this.agent_open_auth_picker(cx);
                            })),
                    )
                })
                .into_any_element();
            acc_col = acc_col.child(profile_card(
                "ag-set-card-def".into(),
                def_id,
                current.is_none(),
                def_actions,
            ));

            for a in &accounts {
                let on = current.as_deref() == Some(a.name.as_str());
                let name = a.name.clone();
                let login_name = a.name.clone();
                let signout_name = a.name.clone();
                let id_info = crate::agent::worktree::profile_identity(
                    f,
                    Some(a),
                    if on {
                        self.agent.active_email.as_deref()
                    } else {
                        None
                    },
                    if on {
                        self.agent.active_tier.as_deref()
                    } else {
                        None
                    },
                );
                let card_actions = h_flex()
                    .flex_none()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        Button::new(SharedString::from(format!("ag-set-acc-{name}")))
                            .label(tr(if on { "Active" } else { "Use" }))
                            .xsmall()
                            .disabled(on)
                            .when(on, |b| b.primary())
                            .when(!on, |b| b.ghost())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.agent_use_account(Some(name.clone()), cx);
                            })),
                    )
                    .when(matches!(f, "antigravity" | "opencode"), |h| {
                        h.child(
                            Button::new(SharedString::from(format!(
                                "ag-set-acc-login-{login_name}"
                            )))
                            .label(if f == "opencode" {
                                tr("API key…")
                            } else {
                                tr("Sign in…")
                            })
                            .xsmall()
                            .ghost()
                            .on_click(cx.listener(
                                move |this, _, w, cx| {
                                    this.agent_use_account(Some(login_name.clone()), cx);
                                    this.agent_close_options(w, cx);
                                    this.agent_open_auth_picker(cx);
                                },
                            )),
                        )
                    })
                    .child(
                        Button::new(SharedString::from(format!("ag-set-acc-out-{signout_name}")))
                            .label(tr("Remove"))
                            .xsmall()
                            .ghost()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.agent_sign_out(signout_name.clone(), cx);
                            })),
                    )
                    .into_any_element();
                acc_col = acc_col.child(profile_card(
                    format!("ag-set-card-{}", a.name),
                    id_info,
                    on,
                    card_actions,
                ));
            }

            acc_col = acc_col.child(
                h_flex().flex_wrap().gap_1p5().child(match waiting {
                    Some(w_name) => Button::new("ag-set-acc-wait")
                        .label(crate::trf!(
                            "Waiting for {name} to sign in… (cancel)";
                            name => w_name
                        ))
                        .xsmall()
                        .on_click(cx.listener(|this, _, _, cx| this.agent_cancel_account(cx))),
                    None => Button::new("ag-set-acc-add")
                        .label(if f == "opencode" {
                            tr("Add API key profile…")
                        } else {
                            tr("Add account and sign in…")
                        })
                        .xsmall()
                        .primary()
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.agent_add_account(cx);
                            if matches!(f, "antigravity" | "opencode") {
                                this.agent_close_options(w, cx);
                            }
                        })),
                }),
            );
            let acc_desc = match f {
                "opencode" => Some(tr("OpenCode API key profiles.").into()),
                "antigravity" => Some(tr("Synced Antigravity profiles.").into()),
                _ => None,
            };
            col = col.child(divider()).child(row(
                tr("Account").into(),
                acc_desc,
                acc_col.into_any_element(),
                true,
            ));
        }
        if fam == Some("antigravity") {
            col = col.child(divider()).child(row(
                tr("Antigravity & Google Flow").into(),
                Some(tr("Multi-account Flow sessions and credits.").into()),
                self.render_gflow_panel(cx),
                true,
            ));
        } else {
            let weak_gf = cx.entity().downgrade();
            col = col.child(divider()).child(row(
                tr("Google Flow MCP").into(),
                None,
                crate::ui::McToggle::new("ag-set-gf-mcp")
                    .checked(self.settings.agent_gflow_mcp)
                    .on_click(move |on: &bool, _, cx| {
                        let on = *on;
                        _ = weak_gf.update(cx, |this, cx| {
                            this.settings.agent_gflow_mcp = on;
                            this.settings.save();
                            cx.notify();
                        });
                    })
                    .into_any_element(),
                false,
            ));
        }
        if crate::acp::managed(&id) {
            let id2 = id.clone();
            col = col.child(divider()).child(row(
                crate::trf!("Remove {name}"; name => name).into(),
                Some(tr("Deletes the program Tavryne Code downloaded. Your chats stay.").into()),
                Button::new("ag-set-remove")
                    .label(tr("Remove…"))
                    .small()
                    .danger()
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.agent_close_options(w, cx);
                        this.agent_ask_uninstall(&id2, w, cx);
                    }))
                    .into_any_element(),
                compact,
            ));
        }
        col.into_any_element()
    }

    pub(crate) fn render_gflow_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = crate::gflow::load_state();
        let profiles = crate::gflow::discover_profiles();
        let cli_ready = crate::gflow::gflow_cli_bin().is_some();
        let chrome_info = crate::gflow::chrome_binary();
        let has_google_chrome = chrome_info.as_ref().is_some_and(|(k, _)| *k == "chrome");
        let login_browser = crate::gflow::LoginBrowser::from_setting(&self.settings.agent_gflow_browser);
        let weak = cx.entity().downgrade();
        let weak2 = weak.clone();

        let runtime_strip = h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .child(
                h_flex()
                    .flex_none()
                    .px_1p5()
                    .py(px(1.))
                    .gap_1()
                    .items_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(c(if cli_ready { theme::GREEN } else { theme::WARN }).opacity(0.42))
                    .bg(c(if cli_ready { theme::GREEN } else { theme::WARN }).opacity(0.10))
                    .whitespace_nowrap()
                    .text_size(theme::u(10.5))
                    .text_color(c(if cli_ready { theme::GREEN } else { theme::WARN }))
                    .child(
                        div()
                            .flex_none()
                            .size(px(5.))
                            .rounded_full()
                            .bg(c(if cli_ready { theme::GREEN } else { theme::WARN })),
                    )
                    .child(if cli_ready {
                        tr("gflow CLI ready")
                    } else {
                        tr("gflow CLI not found")
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .px_1p5()
                    .py(px(1.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(c(theme::BORDER))
                    .whitespace_nowrap()
                    .text_size(theme::u(10.5))
                    .text_color(c(theme::FG_MUTED))
                    .child(if has_google_chrome {
                        tr("Google Chrome detected")
                    } else if cli_ready {
                        tr("Built-in Chromium ready")
                    } else {
                        tr("Fallback browser")
                    }),
            )
            .when(!profiles.is_empty(), |h| {
                let ready_n = profiles.iter().filter(|p| p.ready).count();
                h.child(
                    div()
                        .flex_none()
                        .px_1p5()
                        .py(px(1.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(c(theme::BORDER))
                        .whitespace_nowrap()
                        .text_size(theme::u(10.5))
                        .text_color(c(theme::FG_MUTED))
                        .child(crate::trf!("{ready}/{total} ready"; ready => ready_n, total => profiles.len())),
                )
            });

        let mcp_toggle = h_flex()
            .items_center()
            .gap_1p5()
            .child(
                crate::ui::McToggle::new("ag-gf-mcp")
                    .small()
                    .checked(self.settings.agent_gflow_mcp)
                    .on_click(move |on: &bool, _, cx| {
                        let on = *on;
                        _ = weak.update(cx, |this, cx| {
                            this.settings.agent_gflow_mcp = on;
                            this.settings.save();
                            cx.notify();
                        });
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(c(theme::FG))
                    .child(tr("Connect Flow MCP to agents")),
            );

        let sync_toggle = h_flex()
            .items_center()
            .gap_1p5()
            .child(
                crate::ui::McToggle::new("ag-gf-sync")
                    .small()
                    .checked(self.settings.agent_gflow_sync)
                    .on_click(move |on: &bool, _, cx| {
                        let on = *on;
                        _ = weak2.update(cx, |this, cx| {
                            this.settings.agent_gflow_sync = on;
                            this.settings.save();
                            cx.notify();
                        });
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(c(theme::FG))
                    .child(tr("Sync with Antigravity account")),
            );

        let mode_bar = crate::ui::SegmentedControl::new(
            "ag-gf-mode",
            crate::gflow::RoutingMode::ALL.into_iter().map(|m| {
                let on = state.mode == m;
                crate::ui::SegItem::new(
                    SharedString::from(format!("ag-gf-mode-{}", m.as_str())),
                    tr(m.label()),
                    on,
                    cx.listener(move |this, _, _, cx| {
                        let _ = crate::gflow::set_mode(m, None, None, None);
                        this.agent.gflow_note = Some((tr(m.blurb()).to_string(), false));
                        cx.notify();
                    }),
                )
            }),
        );

        let browser_bar = crate::ui::SegmentedControl::new(
            "ag-gf-browser",
            crate::gflow::LoginBrowser::ALL.into_iter().map(|b| {
                let on = login_browser == b;
                crate::ui::SegItem::new(
                    SharedString::from(format!("ag-gf-br-{}", b.as_str())),
                    tr(b.label()),
                    on,
                    cx.listener(move |this, _, _, cx| {
                        this.settings.agent_gflow_browser = b.as_str().into();
                        this.settings.save();
                        cx.notify();
                    }),
                )
            }),
        );

        let next_name = crate::gflow::next_profile_name(&profiles);
        let out_dir = crate::gflow::output_dir();
        let has_profiles = !profiles.is_empty();
        let actions = h_flex()
            .w_full()
            .flex_wrap()
            .gap_1p5()
            .child(
                Button::new("ag-gf-add")
                    .label(tr("Add Flow account"))
                    .xsmall()
                    .primary()
                    .loading(self.agent.gflow_busy)
                    .disabled(self.agent.gflow_busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.agent.gflow_busy {
                            return;
                        }
                        let name = next_name.clone();
                        let browser = crate::gflow::LoginBrowser::from_setting(
                            &this.settings.agent_gflow_browser,
                        );
                        this.agent.gflow_busy = true;
                        this.agent.gflow_note = Some((
                            crate::trf!(
                                "Opening Flow sign-in window for {name}… Complete login in the browser.";
                                name => name
                            ),
                            false,
                        ));
                        cx.notify();
                        cx.spawn(async move |this, cx| {
                            let res = cx
                                .background_spawn(async move {
                                    crate::gflow::login_profile(&name, browser)
                                })
                                .await;
                            _ = this.update(cx, |this, cx| {
                                this.agent.gflow_busy = false;
                                this.agent.gflow_note = Some(match res {
                                    Ok(msg) => (msg, false),
                                    Err(e) => (e, true),
                                });
                                cx.notify();
                            });
                        })
                        .detach();
                    })),
            )
            .child(
                Button::new("ag-gf-credits")
                    .label(tr("Check credits"))
                    .xsmall()
                    .loading(self.agent.gflow_busy)
                    .disabled(self.agent.gflow_busy || !has_profiles)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.agent.gflow_busy {
                            return;
                        }
                        this.agent.gflow_busy = true;
                        this.agent.gflow_note = Some((tr("Checking Flow credits…").into(), false));
                        cx.notify();
                        cx.spawn(async move |this, cx| {
                            let res = cx
                                .background_spawn(async move { crate::gflow::check_credits(false) })
                                .await;
                            _ = this.update(cx, |this, cx| {
                                this.agent.gflow_busy = false;
                                this.agent.gflow_note = Some(match res {
                                    Ok(rep) => {
                                        let mut msg = crate::trf!(
                                            "Total Flow credits: {total}";
                                            total => rep.total_credits
                                        );
                                        if let Some(note) = rep.note {
                                            msg = format!("{msg} · {note}");
                                        }
                                        (msg, false)
                                    }
                                    Err(e) => (e, true),
                                });
                                cx.notify();
                            });
                        })
                        .detach();
                    })),
            )
            .child(
                Button::new("ag-gf-refresh")
                    .label(tr("Refresh"))
                    .xsmall()
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.agent.gflow_note = None;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("ag-gf-out")
                    .label(tr("Output folder"))
                    .xsmall()
                    .ghost()
                    .on_click(move |_, _, cx| {
                        let _ = std::fs::create_dir_all(&out_dir);
                        cx.reveal_path(&out_dir);
                    }),
            )
            .child(
                Button::new("ag-gf-web")
                    .label(tr("Open Flow web"))
                    .xsmall()
                    .ghost()
                    .on_click(|_, _, cx| {
                        cx.open_url(crate::gflow::FLOW_URL);
                    }),
            );

        let mut col = v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .child(runtime_strip)
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap_x_4()
                    .gap_y_1p5()
                    .child(mcp_toggle)
                    .child(sync_toggle),
            )
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(c(theme::FG_MUTED))
                                    .child(tr("Flow routing mode")),
                            )
                            .child(mode_bar),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::FG_DIM))
                            .child(tr(state.mode.blurb())),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(c(theme::FG_MUTED))
                                    .child(tr("Flow login browser")),
                            )
                            .child(browser_bar),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c(theme::FG_DIM))
                            .child(tr(login_browser.blurb())),
                    ),
            )
            .when(
                login_browser == crate::gflow::LoginBrowser::Chrome && !has_google_chrome,
                |v| {
                    v.child(
                        div()
                            .p_2()
                            .rounded(px(6.))
                            .bg(c(theme::WARN).opacity(0.10))
                            .text_xs()
                            .text_color(c(theme::FG))
                            .child(tr(
                                "Google Chrome is not installed on this PC. Switch to Auto or Built-in to sign in with gflow's bundled Chromium.",
                            )),
                    )
                },
            )
            .child(actions);

        if profiles.is_empty() {
            col = col.child(
                div()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(if cli_ready {
                        tr("No saved Flow profiles yet. Click Add Flow account to sign in and verify a session on flow.google.com.")
                    } else {
                        tr("No saved Flow profiles yet. Install gflow-cli and click Add Flow account to sign in.")
                    }),
            );
        } else {
            for p in profiles {
                let p_pin = p.name.clone();
                let p_login = p.name.clone();
                let p_verify = p.name.clone();
                let p_rm = p.name.clone();
                let is_pinned = state.sticky_profile.as_deref() == Some(p.name.as_str())
                    || (state.sticky_profile.is_none() && p.is_default);
                let initial: String = p
                    .email
                    .as_deref()
                    .and_then(|e| e.chars().find(|c| c.is_ascii_alphanumeric()))
                    .or_else(|| p.name.chars().find(|c| c.is_ascii_alphanumeric()))
                    .map(|c| c.to_ascii_uppercase().to_string())
                    .unwrap_or_else(|| "F".into());
                let email = p.email.unwrap_or_else(|| tr("Not signed in").to_string());
                let email_tip: SharedString = email.clone().into();
                let strat_label: SharedString = if p.chrome_strategy {
                    tr("Chrome").into()
                } else if p.strategy == "internal" {
                    tr("Built-in").into()
                } else {
                    p.strategy.clone().into()
                };
                let (st_label, st_col) = if p.in_cooldown {
                    (tr("Cooldown"), theme::WARN)
                } else if p.auth_expired {
                    (tr("Expired"), theme::DANGER)
                } else if p.ready {
                    (tr("Ready"), theme::GREEN)
                } else {
                    (tr("Sign in required"), theme::WARN)
                };
                col = col.child(
                    v_flex()
                        .relative()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .px_2p5()
                        .py_2()
                        .gap_1p5()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(if is_pinned {
                            c(theme::ACCENT).opacity(0.45)
                        } else if theme::glass() {
                            theme::glass_edge()
                        } else {
                            c(theme::BORDER)
                        })
                        .bg(if theme::glass() {
                            theme::glass_fill()
                        } else {
                            c(theme::BG_ELEVATED).into()
                        })
                        .child(
                            h_flex()
                                .w_full()
                                .min_w_0()
                                .flex_wrap()
                                .gap_1p5()
                                .items_center()
                                .child(
                                    div()
                                        .flex_none()
                                        .size(theme::u(18.))
                                        .rounded_full()
                                        .bg(c(theme::ACCENT).opacity(0.12))
                                        .border_1()
                                        .border_color(c(theme::ACCENT).opacity(0.40))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(theme::u(9.5))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(c(theme::ACCENT_TEXT))
                                        .child(initial),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .whitespace_nowrap()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(theme::FG_STRONG))
                                        .child(p.name.clone()),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .whitespace_nowrap()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(c(st_col).opacity(0.42))
                                        .bg(c(st_col).opacity(0.10))
                                        .text_size(theme::u(10.))
                                        .text_color(c(st_col))
                                        .child(st_label),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .whitespace_nowrap()
                                        .px_1p5()
                                        .py(px(1.))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(c(theme::BORDER))
                                        .text_size(theme::u(10.))
                                        .text_color(c(theme::FG_MUTED))
                                        .child(strat_label),
                                )
                                .when_some(p.cached_credits, |h, cred| {
                                    h.child(
                                        div()
                                            .flex_none()
                                            .whitespace_nowrap()
                                            .px_1p5()
                                            .py(px(1.))
                                            .rounded(px(4.))
                                            .bg(c(theme::ACCENT).opacity(0.14))
                                            .text_size(theme::u(10.))
                                            .text_color(c(theme::ACCENT_TEXT))
                                            .child(crate::trf!("{n} credits"; n => cred)),
                                    )
                                }),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .min_w_0()
                                .flex_wrap()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .id(SharedString::from(format!("ag-gf-em-{}", p.name)))
                                        .flex_1()
                                        .min_w(theme::u(110.))
                                        .truncate()
                                        .text_xs()
                                        .text_color(c(theme::FG_MUTED))
                                        .tooltip(move |w, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                email_tip.clone(),
                                            )
                                            .build(w, cx)
                                        })
                                        .child(email),
                                )
                                .child(
                                    h_flex()
                                        .flex_none()
                                        .flex_wrap()
                                        .gap_1()
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "ag-gf-pin-{}",
                                                p.name
                                            )))
                                            .label(tr(if is_pinned { "Pinned" } else { "Pin" }))
                                            .xsmall()
                                            .when(is_pinned, |b| b.primary())
                                            .when(!is_pinned, |b| b.ghost())
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let _ = crate::gflow::set_mode(
                                                    crate::gflow::RoutingMode::Sticky,
                                                    Some(p_pin.clone()),
                                                    None,
                                                    None,
                                                );
                                                this.agent.gflow_note = None;
                                                cx.notify();
                                            })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "ag-gf-in-{}",
                                                p.name
                                            )))
                                            .label(tr("Sign in"))
                                            .xsmall()
                                            .ghost()
                                            .disabled(self.agent.gflow_busy)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if this.agent.gflow_busy {
                                                    return;
                                                }
                                                let name = p_login.clone();
                                                let browser =
                                                    crate::gflow::LoginBrowser::from_setting(
                                                        &this.settings.agent_gflow_browser,
                                                    );
                                                this.agent.gflow_busy = true;
                                                this.agent.gflow_note = Some((
                                                    crate::trf!(
                                                        "Opening Flow sign-in window for {name}… Complete login in the browser.";
                                                        name => name
                                                    ),
                                                    false,
                                                ));
                                                cx.notify();
                                                cx.spawn(async move |this, cx| {
                                                    let res = cx
                                                        .background_spawn(async move {
                                                            crate::gflow::login_profile(
                                                                &name, browser,
                                                            )
                                                        })
                                                        .await;
                                                    _ = this.update(cx, |this, cx| {
                                                        this.agent.gflow_busy = false;
                                                        this.agent.gflow_note = Some(match res {
                                                            Ok(msg) => (msg, false),
                                                            Err(e) => (e, true),
                                                        });
                                                        cx.notify();
                                                    });
                                                })
                                                .detach();
                                            })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "ag-gf-ver-{}",
                                                p.name
                                            )))
                                            .label(tr("Verify"))
                                            .xsmall()
                                            .ghost()
                                            .disabled(self.agent.gflow_busy)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if this.agent.gflow_busy {
                                                    return;
                                                }
                                                let name = p_verify.clone();
                                                this.agent.gflow_busy = true;
                                                this.agent.gflow_note = Some((
                                                    crate::trf!(
                                                        "Verifying Flow session for {name}…";
                                                        name => name
                                                    ),
                                                    false,
                                                ));
                                                cx.notify();
                                                cx.spawn(async move |this, cx| {
                                                    let res = cx
                                                        .background_spawn(async move {
                                                            crate::gflow::verify_profile(&name)
                                                        })
                                                        .await;
                                                    _ = this.update(cx, |this, cx| {
                                                        this.agent.gflow_busy = false;
                                                        this.agent.gflow_note = Some(match res {
                                                            Ok(v) => {
                                                                let ok = v
                                                                    .get("authenticated")
                                                                    .and_then(|b| b.as_bool())
                                                                    .unwrap_or(false);
                                                                let detail = v
                                                                    .get("detail")
                                                                    .and_then(|s| s.as_str())
                                                                    .filter(|s| !s.is_empty());
                                                                if ok {
                                                                    (
                                                                        tr("Flow session verified.")
                                                                            .into(),
                                                                        false,
                                                                    )
                                                                } else {
                                                                    (
                                                                        detail
                                                                            .unwrap_or(tr(
                                                                                "Flow session is not authenticated. Click Sign in.",
                                                                            ))
                                                                            .to_string(),
                                                                        true,
                                                                    )
                                                                }
                                                            }
                                                            Err(e) => (e, true),
                                                        });
                                                        cx.notify();
                                                    });
                                                })
                                                .detach();
                                            })),
                                        )
                                        .child(
                                            Button::new(SharedString::from(format!(
                                                "ag-gf-rm-{}",
                                                p.name
                                            )))
                                            .label(tr("Remove"))
                                            .xsmall()
                                            .ghost()
                                            .disabled(self.agent.gflow_busy)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Err(e) = crate::gflow::remove_profile(&p_rm) {
                                                    this.agent.gflow_note = Some((e, true));
                                                } else {
                                                    this.agent.gflow_note = None;
                                                }
                                                cx.notify();
                                            })),
                                        ),
                                ),
                        ),
                );
            }
        }

        if let Some((note, is_err)) = &self.agent.gflow_note {
            col = col.child(
                div()
                    .w_full()
                    .text_xs()
                    .text_color(c(if *is_err {
                        theme::DANGER
                    } else {
                        theme::FG_MUTED
                    }))
                    .child(note.clone()),
            );
        }

        col.into_any_element()
    }
}

fn row(title: SharedString, desc: Option<SharedString>, control: AnyElement, stacked: bool) -> Div {
    let text = v_flex()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .child(div().text_sm().text_color(c(theme::FG_STRONG)).child(title))
        .when_some(desc, |v, d| {
            v.child(div().text_xs().text_color(c(theme::FG_DIM)).child(d))
        });
    if stacked {
        v_flex()
            .w_full()
            .min_w_0()
            .py_2p5()
            .gap_1p5()
            .child(text)
            .child(div().w_full().min_w_0().child(control))
    } else {
        h_flex()
            .w_full()
            .min_w_0()
            .py_2p5()
            .gap_3()
            .items_start()
            .child(text)
            .child(div().flex_none().pt(px(2.)).child(control))
    }
}

fn divider() -> Div {
    div().h(px(1.)).bg(c(theme::BORDER))
}

fn segmented(o: &ConfigOpt, cx: &mut Context<Workbench>) -> AnyElement {
    if o.boolean {
        let id = o.id.clone();
        let label = o.name.clone();
        let weak = cx.entity().downgrade();
        return crate::ui::McToggle::new(SharedString::from(format!("ag-set-bool-{id}")))
            .checked(o.current == "true")
            .accessibility_label(label)
            .on_click(move |checked, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.agent_set_option(&id, checked.to_string(), true, cx);
                });
            })
            .into_any_element();
    }
    let mut choices = o.choices.clone();
    if o.category == "thought_level" {
        choices.sort_by_key(|c| if c.0 == "default" { 0 } else { 1 });
    }
    let group_id = SharedString::from(format!("ag-set-seg-{}", o.id));
    crate::ui::SegmentedControl::new(
        group_id,
        choices.into_iter().map(|(v, n, _)| {
            let id = o.id.clone();
            let on = o.current == v;
            crate::ui::SegItem::new(
                SharedString::from(format!("ag-set-{id}-{v}")),
                n,
                on,
                cx.listener(move |this, _, _, cx| this.agent_set_option(&id, v.clone(), true, cx)),
            )
        }),
    )
    .into_any_element()
}
