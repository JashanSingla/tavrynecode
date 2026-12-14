use super::{agent_glyph, agent_id, model_groups, ConfigOpt, Status};
use crate::i18n::tr;
use crate::theme::{self, c, GlassExt};
use crate::workbench::Workbench;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    h_flex,
    input::{InputEvent, InputState},
    v_flex, Icon,
};
use gpui_kit::{prelude::FluentBuilder, *};
use std::cell::Cell;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Menu {
    Agent,
    Model,
    Access,
}

pub struct MenuState {
    pub open: Option<Menu>,
    query: Entity<InputState>,
    focus: FocusHandle,
    effort_focus: FocusHandle,
    sel: usize,
    scroll: ScrollHandle,
    reveal: Cell<bool>,
    closed: Option<(Menu, Instant)>,
    _sub: Subscription,
}

impl MenuState {
    pub fn new(window: &mut Window, cx: &mut Context<Workbench>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx));
        let _sub = cx.subscribe(&query, |this: &mut Workbench, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                this.agent.menu.sel = 0;
                this.agent.menu.reveal.set(true);
                cx.notify();
            }
        });
        Self {
            open: None,
            query,
            focus: cx.focus_handle(),
            effort_focus: cx.focus_handle(),
            sel: 0,
            scroll: ScrollHandle::new(),
            reveal: Cell::new(false),
            closed: None,
            _sub,
        }
    }
}

#[derive(Clone)]
enum Act {
    Use(String),
    Install(String),
    Opt(String, String),
    Access(&'static str),
}

enum Lead {
    Agent(String),
    Icon(IconName, theme::Tok),
    None,
}

enum Trail {
    Download,
    Note(SharedString),
    State(theme::Tok, SharedString),
    Cols(SharedString, SharedString, bool),
    None,
}

struct Row {
    group: SharedString,
    lead: Lead,
    title: SharedString,
    sub: SharedString,
    wrap: bool,
    checked: bool,
    trail: Trail,
    act: Act,
}

impl Row {
    fn matches(&self, q: &str) -> bool {
        let hay = format!("{} {} {}", self.title, self.sub, self.group).to_lowercase();
        q.split_whitespace().all(|w| hay.contains(w))
    }
}

fn col_ctx() -> Pixels {
    theme::u(54.)
}

fn col_out() -> Pixels {
    theme::u(50.)
}

const SEARCH_FROM: usize = 9;

fn searchable(m: Menu, rows: usize) -> bool {
    matches!(m, Menu::Agent | Menu::Model) || rows >= SEARCH_FROM
}

fn placeholder(m: Menu) -> &'static str {
    match m {
        Menu::Agent => "Search agents",
        Menu::Model => "Search models",
        _ => "Search",
    }
}

impl Workbench {
    pub(crate) fn agent_menu_toggle(
        &mut self,
        m: Menu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let st = &mut self.agent.menu;
        if let Some((was, at)) = st.closed.take() {
            if was == m && at.elapsed().as_millis() < 300 {
                return cx.notify();
            }
        }
        if st.open == Some(m) {
            return self.agent_menu_close(true, window, cx);
        }
        st.open = Some(m);
        self.agent.effort_from.set(None);
        self.agent.effort_drag.set(None);
        if m == Menu::Model {
            self.agent_menu_load_catalog(cx);
        }
        if m == Menu::Agent {
            let scan = cx.background_spawn(async { crate::acp::rescan() });
            cx.spawn(async move |this, cx| {
                scan.await;
                _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        let st = &mut self.agent.menu;
        let q = st.query.clone();
        q.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.set_placeholder(tr(placeholder(m)), window, cx);
        });
        let rows = self.agent_menu_rows(m, cx);
        let st = &mut self.agent.menu;
        st.sel = rows.iter().position(|r| r.checked).unwrap_or(0);
        st.scroll.set_offset(point(px(0.), px(0.)));
        if searchable(m, rows.len()) {
            q.focus_handle(cx).focus(window, cx);
        } else {
            st.focus.focus(window, cx);
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(30))
                .await;
            _ = this.update(cx, |this, cx| {
                this.agent.menu.reveal.set(true);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn agent_menu_load_catalog(&mut self, cx: &mut Context<Self>) {
        let view = self.agent_config_view();
        let Some(o) = view.iter().find(|o| o.category == "model") else {
            return;
        };
        let mut ids: Vec<String> = o.choices.iter().map(|c| c.0.clone()).collect();
        ids.extend(o.choices.iter().filter_map(|(_, n, _)| {
            let (v, _) = claude_version(n)?;
            Some(super::catalog::claude_id(n.split_whitespace().next()?, v))
        }));
        let ids = super::catalog::missing(&ids);
        if ids.is_empty() {
            return;
        }
        let task = cx.background_spawn(async move { super::catalog::load(&ids) });
        cx.spawn(async move |this, cx| {
            task.await;
            _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn agent_menu_close(&mut self, quiet: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.agent.menu.open.take() else {
            return;
        };
        self.agent.effort_drag.set(None);
        if quiet {
            self.agent.menu.closed = Some((m, Instant::now()));
        } else {
            let h = self.agent.input.focus_handle(cx);
            h.focus(window, cx);
        }
        cx.notify();
    }

    fn agent_menu_filtered(&self, cx: &App) -> Vec<Row> {
        let Some(m) = self.agent.menu.open else {
            return Vec::new();
        };
        let rows = self.agent_menu_rows(m, cx);
        let q = self.agent.menu.query.read(cx).value().trim().to_lowercase();
        if q.is_empty() || !searchable(m, rows.len()) {
            return rows;
        }
        rows.into_iter().filter(|r| r.matches(&q)).collect()
    }

    pub(crate) fn on_agent_menu_up(
        &mut self,
        _: &crate::workbench::AgentMenuUp,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let n = self.agent_menu_filtered(cx).len();
        let st = &mut self.agent.menu;
        if n > 0 {
            st.sel = if st.sel == 0 {
                n - 1
            } else {
                st.sel.min(n) - 1
            };
            st.reveal.set(true);
        }
        cx.notify();
    }

    pub(crate) fn on_agent_menu_down(
        &mut self,
        _: &crate::workbench::AgentMenuDown,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let n = self.agent_menu_filtered(cx).len();
        let st = &mut self.agent.menu;
        if n > 0 {
            st.sel = (st.sel + 1) % n;
            st.reveal.set(true);
        }
        cx.notify();
    }

    pub(crate) fn on_agent_menu_pick(
        &mut self,
        _: &crate::workbench::AgentMenuPick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rows = self.agent_menu_filtered(cx);
        if let Some(r) = rows.get(self.agent.menu.sel.min(rows.len().saturating_sub(1))) {
            let act = r.act.clone();
            self.agent_menu_pick(act, window, cx);
        }
    }

    pub(crate) fn on_agent_menu_close(
        &mut self,
        _: &crate::workbench::AgentMenuClose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.agent_menu_close(false, window, cx);
    }

    fn agent_menu_pick(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.agent.menu.open = None;
        self.agent.effort_drag.set(None);
        match act {
            Act::Use(id) => self.agent_use(&id, window, cx),
            Act::Install(id) => self.agent_install(id, window, cx),
            Act::Opt(id, v) => self.agent_set_option(&id, v, true, cx),
            Act::Access(level) => self.agent_set_access(level, cx),
        }
        let h = self.agent.input.focus_handle(cx);
        h.focus(window, cx);
        cx.notify();
    }

    fn agent_menu_rows(&self, m: Menu, _cx: &App) -> Vec<Row> {
        match m {
            Menu::Agent => self.agent_rows(),
            Menu::Model => {
                let view = self.agent_config_view();
                let Some(o) = view.iter().find(|o| o.category == "model") else {
                    return Vec::new();
                };
                if let Some(rows) = claude_rows(o) {
                    return rows;
                }
                model_groups(&o.choices)
                    .into_iter()
                    .flat_map(|(group, models)| {
                        let title: SharedString = match group.as_str() {
                            "free" => tr("Free (OpenCode Zen)").into(),
                            g => g.to_string().into(),
                        };
                        let (id, cur, free_group) =
                            (o.id.clone(), o.current.clone(), group == "free");
                        models.into_iter().map(move |(v, n)| {
                            let meta = super::catalog::get(&v);
                            let (ctx, out) = meta
                                .map(|m| {
                                    (
                                        super::catalog::tokens(m.context),
                                        if m.output > 0 {
                                            super::catalog::tokens(m.output)
                                        } else {
                                            String::new()
                                        },
                                    )
                                })
                                .unwrap_or_default();
                            Row {
                                group: title.clone(),
                                lead: Lead::None,
                                title: n.into(),
                                sub: v.clone().into(),
                                wrap: false,
                                checked: v == cur,
                                trail: Trail::Cols(
                                    ctx.into(),
                                    out.into(),
                                    !free_group && meta.is_some_and(|m| m.free),
                                ),
                                act: Act::Opt(id.clone(), v),
                            }
                        })
                    })
                    .collect()
            }
            Menu::Access => {
                let level = self.settings.access().to_string();
                ACCESS
                    .iter()
                    .map(|&(id, icon, title, desc)| Row {
                        group: SharedString::default(),
                        lead: Lead::Icon(
                            icon,
                            if id == "full" {
                                theme::WARN
                            } else {
                                theme::FG_MUTED
                            },
                        ),
                        title: tr(title).into(),
                        sub: tr(desc).into(),
                        wrap: true,
                        checked: level == id,
                        trail: Trail::None,
                        act: Act::Access(id),
                    })
                    .collect()
            }
        }
    }

    fn agent_rows(&self) -> Vec<Row> {
        let installed = crate::acp::installed();
        let reg = crate::acp::registry();
        let current = agent_id();
        let busy = self.agent.installing.as_ref().map(|(id, _, _)| id.clone());
        let by_of = |id: &str| -> SharedString {
            crate::acp::known(id)
                .map(|k| k.by.to_string())
                .or_else(|| {
                    reg.iter()
                        .find(|e| e.id == id)
                        .map(|e| first_sentence(&e.description))
                })
                .unwrap_or_default()
                .into()
        };
        let mut rows = Vec::new();
        let here: SharedString = tr("On this PC").into();
        let mut installed = installed;
        installed.sort_by_key(|id| !crate::acp::recommended(id));
        for id in &installed {
            let on = *id == current;
            let trail = if on {
                match &self.agent.status {
                    Status::Ready => Trail::State(theme::GREEN, tr("On").into()),
                    Status::Busy => Trail::State(theme::BLUE, tr("Working").into()),
                    Status::Starting => Trail::State(theme::WARN, tr("Starting").into()),
                    Status::Error(_) => Trail::State(theme::DANGER, tr("Error").into()),
                    Status::Off => Trail::State(theme::FG_DIM, tr("Off").into()),
                }
            } else {
                Trail::State(theme::FG_DIM, tr("Off").into())
            };
            rows.push(Row {
                group: here.clone(),
                lead: Lead::Agent(id.clone()),
                title: crate::acp::display_name(id).into(),
                sub: by_of(id),
                wrap: false,
                checked: on,
                trail,
                act: Act::Use(id.clone()),
            });
        }
        let get = |id: String, name: String, sub: SharedString, group: &SharedString| {
            let trail = if busy.as_deref() == Some(id.as_str()) {
                Trail::Note(tr("Installing…").into())
            } else {
                Trail::Download
            };
            Row {
                group: group.clone(),
                lead: Lead::Agent(id.clone()),
                title: name.into(),
                sub,
                wrap: false,
                checked: false,
                trail,
                act: Act::Install(id),
            }
        };
        let avail: SharedString = tr("Available to download").into();
        let mut known: Vec<_> = crate::acp::KNOWN
            .iter()
            .filter(|k| !installed.iter().any(|i| i == k.id))
            .collect();
        known.sort_by_key(|k| {
            (
                crate::acp::cli_without_bridge(k.id).is_none(),
                !crate::acp::recommended(k.id),
            )
        });
        for k in known {
            let sub: SharedString = match crate::acp::cli_without_bridge(k.id) {
                Some(cli) => crate::trf!("{cli} found · adds its ACP bridge"; cli => cli).into(),
                None => k.by.into(),
            };
            rows.push(get(k.id.to_string(), k.name.to_string(), sub, &avail));
        }
        let more: SharedString = tr("More in the ACP registry").into();
        for e in reg.iter().filter(|e| {
            crate::acp::known(&e.id).is_none()
                && !crate::acp::hidden(&e.id)
                && !installed.iter().any(|i| *i == e.id)
                && e.method().is_some()
        }) {
            rows.push(get(
                e.id.clone(),
                e.name.clone(),
                first_sentence(&e.description).into(),
                &more,
            ));
        }
        rows
    }

    pub(crate) fn render_agent_menu(
        &self,
        top: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let m = self.agent.menu.open?;
        if (m == Menu::Agent) != top {
            return None;
        }
        let st = &self.agent.menu;
        let total = self.agent_menu_rows(m, cx).len();
        let search = searchable(m, total);
        let rows = self.agent_menu_filtered(cx);
        let sel = st.sel.min(rows.len().saturating_sub(1));
        let motion = crate::ui::liquid::motion(cx);
        let view_id = window.current_view();
        let liq = crate::ui::liquid::keyed_state("ag-menu-liq", window, cx);
        let row_cross = 280.0f32;
        let vh = window.viewport_size().height / px(1.);
        let u = |v: f32| f32::from(theme::u(v));
        let show_model_columns = self.agent_panel_width() >= u(370.)
            && rows.iter().any(|row| {
                matches!(&row.trail, Trail::Cols(ctx, out, _) if !ctx.is_empty() || !out.is_empty())
            });
        let has_effort = m == Menu::Model && self.agent_effort().is_some();
        let chrome = u(34.)
            + if search { u(38.) } else { 0. }
            + if m == Menu::Agent { u(38.) } else { 0. }
            + if has_effort { u(74.) } else { 0. }
            + 12.;
        let (panel_top, composer_top) = self.agent.geom.get();
        let room = if composer_top > panel_top + 40. {
            if top {
                composer_top - panel_top - u(40.)
            } else {
                composer_top - panel_top - u(10.)
            }
        } else if top {
            vh - 150.
        } else {
            vh - 300.
        };
        let max_list = (room - chrome).clamp(90., if top { 460. } else { 520. });

        let mut rows_box = v_flex().w_full().pb_1();
        let mut last: Option<SharedString> = None;
        let (mut child, mut sel_child) = (0usize, 0usize);
        for (i, r) in rows.iter().enumerate() {
            if !r.group.is_empty() && last.as_ref() != Some(&r.group) {
                let cols = show_model_columns && matches!(r.trail, Trail::Cols(..));
                rows_box = rows_box.child(
                    h_flex()
                        .flex_none()
                        .mx_1()
                        .px_2()
                        .pt_2()
                        .pb_0p5()
                        .gap_2()
                        .text_xs()
                        .text_color(c(theme::FG_DIM))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .line_clamp(2)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(r.group.clone()),
                        )
                        .when(cols, |h| {
                            h.child(
                                div()
                                    .flex_none()
                                    .w(col_ctx())
                                    .text_right()
                                    .whitespace_nowrap()
                                    .text_size(theme::u(11.))
                                    .child(tr("Context")),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .w(col_out())
                                    .text_right()
                                    .whitespace_nowrap()
                                    .text_size(theme::u(11.))
                                    .child(tr("Output")),
                            )
                            .child(div().flex_none().w(theme::u(14.)))
                        }),
                );
                child += 1;
            }
            last = Some(r.group.clone());
            if i == sel {
                sel_child = child;
            }
            rows_box = rows_box.child(self.render_menu_row(
                i,
                r,
                i == sel,
                show_model_columns,
                &liq,
                motion,
                row_cross,
                view_id,
                cx,
            ));
            child += 1;
        }
        if rows.is_empty() {
            let q = st.query.read(cx).value().trim().to_string();
            rows_box = rows_box.child(
                div()
                    .flex_none()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(if total == 0 {
                        tr("Nothing to choose yet: the agent lists these once it is on.")
                            .to_string()
                    } else {
                        crate::trf!("Nothing matches “{q}”"; q => q)
                    }),
            );
        }
        let active_ix = (!rows.is_empty()).then_some(sel);
        let (frame, _) = crate::ui::liquid::keyed_sync_and_sample(
            &liq,
            true,
            rows.len(),
            active_ix,
            row_cross,
            190,
            motion,
        );
        let layer = frame.map(|fr| {
            crate::ui::liquid::render_coalesced_layer(
                "ag-menu-liq-l",
                true,
                crate::ui::liquid::agent_liquid_style(row_cross, 6.0),
                fr,
            )
        });
        let rows_inner = v_flex()
            .id("ag-menu-inner")
            .relative()
            .w_full()
            .on_hover({
                let h = liq.clone();
                move |entered: &bool, _, cx| {
                    if !*entered && motion {
                        crate::ui::liquid::keyed_hover_leave(&h, view_id, cx);
                    }
                }
            })
            .child(crate::ui::liquid::keyed_origin_probe(liq, view_id))
            .children(layer)
            .child(rows_box);
        let list = v_flex()
            .id("ag-menu-list")
            .max_h(px(max_list))
            .overflow_y_scroll()
            .track_scroll(&st.scroll)
            .child(rows_inner);
        if st.reveal.replace(false) {
            st.scroll.scroll_to_item(sel_child);
        }

        let title: SharedString = match m {
            Menu::Agent => tr("Agents").into(),
            Menu::Model => tr("Model").into(),
            Menu::Access => tr("Permissions").into(),
        };
        let bg = gpui_kit::Hsla::from(rgb(theme::palette().swatches()[1]));
        let menu = v_flex()
            .id("ag-menu")
            .relative()
            .key_context("AgentMenu")
            .when(!search, |d| d.track_focus(&st.focus))
            .when(has_effort, |d| {
                d.on_action(cx.listener(
                    move |this, _: &crate::workbench::AgentMenuEffortFocus, w, cx| {
                        let st = &this.agent.menu;
                        if !st.effort_focus.is_focused(w) {
                            st.effort_focus.focus(w, cx);
                        } else if search {
                            st.query.focus_handle(cx).focus(w, cx);
                        } else {
                            st.focus.focus(w, cx);
                        }
                        cx.notify();
                    },
                ))
            })
            .occlude()
            .w_full()
            .glass_pop()
            .when(!theme::glass(), |d| d.bg(bg))
            .overflow_hidden()
            .child(crate::ui::liquid::fresnel_top_sheen())
            .on_mouse_down_out(cx.listener(|this, _, w, cx| this.agent_menu_close(true, w, cx)))
            .child(
                h_flex()
                    .h(theme::u(30.))
                    .px_3()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(theme::FG_MUTED))
                            .child(title),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(c(theme::FG_DIM))
                            .child(tr("↑↓ Enter · Esc")),
                    ),
            )
            .when(search, |v| {
                v.child(
                    div().px_2().pb_1().child(
                        crate::ui::McInput::new(&st.query)
                            .small()
                            .cleanable(true)
                            .prefix(
                                Icon::new(IconName::Search)
                                    .size(theme::u(13.))
                                    .text_color(c(theme::FG_DIM)),
                            ),
                    ),
                )
            })
            .when(has_effort, |v| {
                v.children(self.render_effort_strip(window, cx))
            })
            .child(div().h(px(1.)).bg(c(theme::BORDER)))
            .child(list)
            .when(m == Menu::Agent, |v| {
                v.child(self.render_agent_menu_footer(cx))
            });
        Some(if !motion {
            menu.into_any_element()
        } else {
            menu.with_animation(
                SharedString::from(format!("ag-menu-glass-in-{m:?}")),
                Animation::new(std::time::Duration::from_millis(160)),
                move |el, t| {
                    let pose = crate::ui::liquid::spring_glass_pose(t, 11.5, 6.0);
                    el.opacity(pose.opacity).mt(px(if top {
                        pose.offset_px
                    } else {
                        -pose.offset_px
                    }))
                },
            )
            .into_any_element()
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn render_menu_row(
        &self,
        i: usize,
        r: &Row,
        sel: bool,
        show_model_columns: bool,
        liq: &crate::ui::liquid::KeyedLiquidHandle,
        motion: bool,
        row_cross: f32,
        view_id: EntityId,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lead: Option<AnyElement> = match &r.lead {
            Lead::Agent(id) => Some(
                div()
                    .flex_none()
                    .size(theme::u(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(agent_glyph(id, 16.))
                    .into_any_element(),
            ),
            Lead::Icon(icon, tok) => Some(
                div()
                    .flex_none()
                    .pt(px(1.))
                    .child(Icon::new(*icon).size(theme::u(14.)).text_color(c(*tok)))
                    .into_any_element(),
            ),
            Lead::None => None,
        };
        let trail: Option<AnyElement> = match &r.trail {
            Trail::Download => Some(
                Icon::new(IconName::Download)
                    .size(theme::u(14.))
                    .text_color(c(theme::FG_MUTED))
                    .into_any_element(),
            ),
            Trail::Note(t) => Some(
                div()
                    .whitespace_nowrap()
                    .text_xs()
                    .text_color(c(theme::FG_DIM))
                    .child(t.clone())
                    .into_any_element(),
            ),
            Trail::State(tok, t) => Some(
                h_flex()
                    .gap_1()
                    .child(div().size(px(6.)).rounded_full().bg(c(*tok)))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_xs()
                            .text_color(c(if *tok == theme::FG_DIM {
                                theme::FG_DIM
                            } else {
                                theme::FG_MUTED
                            }))
                            .child(t.clone()),
                    )
                    .into_any_element(),
            ),
            Trail::Cols(ctx, out, free) if show_model_columns => Some(
                h_flex()
                    .gap_2()
                    .text_xs()
                    .text_color(c(theme::FG_MUTED))
                    .when(*free, |h| {
                        h.child(
                            div()
                                .text_size(theme::u(11.))
                                .text_color(c(theme::GREEN))
                                .child(tr("Free")),
                        )
                    })
                    .child(div().w(col_ctx()).text_right().child(ctx.clone()))
                    .child(
                        div()
                            .w(col_out())
                            .text_right()
                            .text_color(c(theme::FG_DIM))
                            .child(out.clone()),
                    )
                    .into_any_element(),
            ),
            Trail::Cols(..) | Trail::None => None,
        };
        let act = r.act.clone();
        let is_agent_row = matches!(&r.lead, Lead::Agent(_));
        let optimized = matches!((&r.lead, &r.act), (Lead::Agent(id), Act::Use(_)) if crate::agent::opt::is_optimized(id));
        let found = matches!((&r.lead, &r.act), (Lead::Agent(id), Act::Install(_)) if crate::acp::cli_without_bridge(id).is_some());
        let panel_width = self.agent_panel_width();
        let wide_row = agent_menu_wide_row(panel_width);
        let recommended = matches!(&r.lead, Lead::Agent(id) if crate::acp::recommended(id));
        let show_marker_text =
            agent_marker_text(panel_width / theme::scale(), optimized, recommended);
        let model = matches!(r.trail, Trail::Cols(..));
        let name = div()
            .text_sm()
            .text_color(c(if r.checked {
                theme::FG_STRONG
            } else {
                theme::FG
            }))
            .when(r.checked, |d| d.font_weight(FontWeight::MEDIUM))
            .child(r.title.clone());

        let probe = crate::ui::liquid::keyed_item_probe(liq.clone(), i, view_id);
        let liq_h = liq.clone();
        h_flex()
            .id(("ag-menu-row", i))
            .relative()
            .flex_none()
            .mx_1()
            .px_2()
            .py(px(if r.wrap { 5. } else { 3. }))
            .min_h(theme::u(28.))
            .gap_2p5()
            .when(is_agent_row, |row| row.gap_2())
            .when(r.wrap, |h| h.items_start())
            .rounded(px(5.))
            .cursor_pointer()
            .when(!motion && sel, |h| h.bg(c(theme::SELECT)))
            .when(!motion && !sel, |h| h.hover(|s| s.bg(c(theme::BG_HOVER))))
            .on_hover(move |entered: &bool, _, cx| {
                if *entered && motion {
                    crate::ui::liquid::keyed_hover_enter(
                        &liq_h, i, true, row_cross, 140, view_id, cx,
                    );
                }
            })
            .child(probe)
            .children(lead)
            .when(model, |d| {
                let title = r.title.clone();
                d.tooltip(move |w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(w, cx)
                })
            })
            .child(if r.wrap {
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(name.truncate())
                    .when(!r.sub.is_empty(), |v| {
                        v.child(
                            div()
                                .text_xs()
                                .text_color(c(theme::FG_DIM))
                                .line_clamp(2)
                                .child(r.sub.clone()),
                        )
                    })
            } else if let Trail::Cols(ctx, out, free) = &r.trail {
                let limits: SharedString = match (ctx.is_empty(), out.is_empty()) {
                    (false, false) => {
                        crate::trf!("{c} context · {o} out"; c => ctx, o => out).into()
                    }
                    (false, true) => crate::trf!("{c} context"; c => ctx).into(),
                    (true, false) => format!("{} {out}", tr("Output")).into(),
                    (true, true) => SharedString::default(),
                };
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(name.min_w_0().line_clamp(2))
                    .when(!show_model_columns && (*free || !limits.is_empty()), |v| {
                        v.child(
                            h_flex()
                                .min_w_0()
                                .gap_1()
                                .text_size(theme::u(10.))
                                .text_color(c(theme::FG_MUTED))
                                .when(*free, |h| {
                                    h.child(
                                        div()
                                            .flex_none()
                                            .text_color(c(theme::GREEN))
                                            .child(tr("Free")),
                                    )
                                })
                                .when(!limits.is_empty(), |h| {
                                    h.child(div().min_w_0().truncate().child(limits))
                                }),
                        )
                    })
            } else if found && !wide_row {
                v_flex().flex_1().min_w_0().child(name.truncate()).child(
                    div()
                        .text_xs()
                        .text_color(c(theme::FG_DIM))
                        .line_clamp(2)
                        .child(r.sub.clone()),
                )
            } else {
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(name.min_w_0().line_clamp(2))
                    .when(wide_row && !r.sub.is_empty(), |h| {
                        h.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(c(theme::FG_DIM))
                                .child(r.sub.clone()),
                        )
                    })
            })
            .when(optimized, |row| {
                row.child(agent_marker(
                    i,
                    "Optimized",
                    IconName::Gauge,
                    theme::GREEN,
                    show_marker_text,
                ))
            })
            .when(recommended, |row| {
                row.child(agent_marker(
                    i,
                    "Recommended",
                    IconName::Star,
                    theme::ACCENT_TEXT,
                    show_marker_text,
                ))
            })
            .children(trail.map(|t| div().flex_none().when(r.wrap, |d| d.pt(px(2.))).child(t)))
            .child(
                div()
                    .flex_none()
                    .w(theme::u(14.))
                    .when(r.wrap, |d| d.pt(px(2.)))
                    .when(r.checked, |d| {
                        d.child(
                            Icon::new(IconName::Check)
                                .size(theme::u(14.))
                                .text_color(c(theme::ACCENT_TEXT)),
                        )
                    }),
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                cx.stop_propagation();
                this.agent_menu_pick(act.clone(), w, cx)
            }))
            .into_any_element()
    }

    fn render_effort_strip(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let e = self.agent_effort()?;
        let has_default = e.choices.iter().any(|c| c.0 == "default");
        let levels: Vec<_> = e.choices.iter().filter(|c| c.0 != "default").collect();
        let count = levels.len();
        let narrow = self.agent_panel_width() < f32::from(theme::u(310.));
        let pos = move |i| effort_position(i, count);
        let at = levels.iter().position(|l| l.0 == e.current);
        let motion = !cx.reduce_motion();
        let drag = self.agent.effort_drag.get();
        let shown = drag.map(|f| effort_index(f, count)).or(at);
        let choice = shown.map(|i| levels[i]);
        let name = choice.map_or_else(|| e.current_name(), |l| l.1.as_str());
        let level = choice.map_or(e.current.as_str(), |l| l.0.as_str());
        let note = choice
            .map(|l| l.2.as_str())
            .filter(|desc| !desc.is_empty())
            .unwrap_or_else(|| tr(effort_note(level)));
        let to = at.map(pos);
        let from = self.agent.effort_from.get().or(to);
        let key: SharedString = format!(
            "ag-effort-{}-{}-{}",
            e.id,
            e.current,
            self.agent.effort_gen.get()
        )
        .into();

        let rail = move |p: Option<f32>, grip: f32| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .child(
                    div()
                        .absolute()
                        .left(relative(pos(0)))
                        .w(relative(pos(count - 1) - pos(0)))
                        .h(theme::u(3.))
                        .rounded_full()
                        .bg(c(theme::BORDER_STRONG)),
                )
                .when_some(p, |d, p| {
                    d.child(
                        div()
                            .absolute()
                            .left(relative(pos(0)))
                            .w(relative(p - pos(0)))
                            .h(theme::u(3.))
                            .rounded_full()
                            .bg(c(theme::ACCENT)),
                    )
                })
                .children((0..count).map(move |i| {
                    let x = pos(i);
                    let on = p.is_some_and(|p| x <= p);
                    div()
                        .absolute()
                        .left(relative(x))
                        .ml(theme::u(-1.5))
                        .w(theme::u(3.))
                        .h(theme::u(8.))
                        .rounded_full()
                        .bg(c(if on { theme::ACCENT } else { theme::FG_MUTED }))
                }))
                .when_some(p, |d, p| {
                    let width = theme::u(16. + 5. * grip);
                    d.child(
                        div()
                            .absolute()
                            .left(relative(p))
                            .ml(-width / 2.)
                            .w(width)
                            .h(theme::u(14. - 3. * grip))
                            .rounded_full()
                            .bg(c(theme::ACCENT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .w(theme::u(5.))
                                    .h(theme::u(2.))
                                    .rounded_full()
                                    .bg(c(theme::ON_ACCENT)),
                            ),
                    )
                })
        };
        let drawn = match (drag, from, to) {
            (Some(f), _, _) => {
                let stop = pos(effort_index(f, count));
                let p = if motion {
                    effort_magnet(f, stop, count)
                } else {
                    stop
                };
                rail(Some(p), if motion { 1. } else { 0. }).into_any_element()
            }
            (None, Some(from), Some(to)) if motion && from != to => div()
                .absolute()
                .inset_0()
                .with_animation(
                    key,
                    Animation::new(std::time::Duration::from_millis(190))
                        .with_easing(gpui_kit::ease_out_quint()),
                    move |el, t| el.child(rail(Some(from + (to - from) * t), 1. - t)),
                )
                .into_any_element(),
            _ => rail(to, 0.).into_any_element(),
        };

        let weak = cx.entity().downgrade();
        let values: Vec<_> = levels.iter().map(|l| l.0.clone()).collect();
        let keys = values.clone();
        let opt = e.id.clone();
        let focus = self.agent.menu.effort_focus.clone();
        let input = canvas(
            |bounds, window, _| (bounds, window.insert_hitbox(bounds, HitboxBehavior::Normal)),
            {
                let focus = focus.clone();
                move |_, (bounds, hitbox): (Bounds<Pixels>, Hitbox), window, _| {
                    window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
                    let frac = move |x: Pixels| {
                        ((x - bounds.left()) / bounds.size.width).clamp(pos(0), pos(count - 1))
                    };
                    let w = weak.clone();
                    let hb = hitbox.clone();
                    window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble
                            || ev.button != MouseButton::Left
                            || !hb.is_hovered(window)
                        {
                            return;
                        }
                        cx.stop_propagation();
                        focus.focus(window, cx);
                        _ = w.update(cx, |this, cx| {
                            this.agent.effort_drag.set(Some(frac(ev.position.x)));
                            cx.notify();
                        });
                    });
                    let w = weak.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        _ = w.update(cx, |this, cx| {
                            if this.agent.effort_drag.get().is_some() {
                                this.agent.effort_drag.set(Some(frac(ev.position.x)));
                                cx.notify();
                            }
                        });
                    });
                    window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                        if phase != DispatchPhase::Bubble || ev.button != MouseButton::Left {
                            return;
                        }
                        _ = weak.update(cx, |this, cx| {
                            if this.agent.effort_drag.take().is_none() {
                                return;
                            }
                            cx.stop_propagation();
                            let f = frac(ev.position.x);
                            let i = effort_index(f, count);
                            let from = effort_magnet(f, pos(i), count);
                            this.agent_choose_effort(&opt, &values[i], Some(from), cx);
                        });
                    });
                }
            },
        )
        .absolute()
        .inset_0();
        let id = e.id.clone();
        let focused = focus.is_focused(window);
        let track = div()
            .id("ag-effort-track")
            .relative()
            .h(theme::u(26.))
            .rounded(theme::u(5.))
            .border_1()
            .border_color(if focused {
                c(theme::ACCENT)
            } else {
                transparent_black()
            })
            .aria_label(format!("{}: {name}", tr("Effort")))
            .track_focus(&focus)
            .capture_key_down(cx.listener(move |this, ev: &KeyDownEvent, _, cx| {
                let i = match ev.keystroke.key.as_str() {
                    "left" => at.map_or(count - 1, |i| i.saturating_sub(1)),
                    "right" => at.map_or(0, |i| (i + 1).min(count - 1)),
                    "home" => 0,
                    "end" => count - 1,
                    "delete" | "backspace" if has_default => {
                        cx.stop_propagation();
                        this.agent_choose_effort(&id, "default", None, cx);
                        return;
                    }
                    _ => return,
                };
                cx.stop_propagation();
                this.agent_choose_effort(&id, &keys[i], to, cx);
            }))
            .child(drawn)
            .child(input);

        let endpoints_only = narrow && count >= 5;
        let labels = h_flex()
            .px(px(1.))
            .when(endpoints_only, |d| d.justify_between().px(theme::u(5.)))
            .children(
                levels
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !endpoints_only || *i == 0 || *i == count - 1)
                    .map(|(i, l)| {
                        let on = shown == Some(i);
                        let (id, v) = (e.id.clone(), l.0.clone());
                        let focus = focus.clone();
                        div()
                            .id(("ag-effort-l", i))
                            .when(!endpoints_only, |d| d.flex_1().flex_basis(px(0.)))
                            .min_w_0()
                            .px(theme::u(2.))
                            .py(theme::u(4.))
                            .rounded(theme::u(4.))
                            .text_size(theme::u(11.))
                            .text_center()
                            .truncate()
                            .cursor_pointer()
                            .text_color(c(if on {
                                theme::FG_STRONG
                            } else {
                                theme::FG_MUTED
                            }))
                            .when(on, |d| d.font_weight(FontWeight::MEDIUM))
                            .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
                            .child(l.1.clone())
                            .on_click(cx.listener(move |this, _, w, cx| {
                                cx.stop_propagation();
                                focus.focus(w, cx);
                                this.agent_choose_effort(&id, &v, to, cx);
                            }))
                    }),
            );

        let reset = (has_default && e.current != "default").then(|| {
            let id = e.id.clone();
            div()
                .id("ag-effort-reset")
                .flex_none()
                .px_1p5()
                .rounded(px(4.))
                .text_xs()
                .text_color(c(theme::FG_MUTED))
                .cursor_pointer()
                .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
                .child(tr("Reset"))
                .on_click(cx.listener(move |this, _, w, cx| {
                    cx.stop_propagation();
                    focus.focus(w, cx);
                    this.agent_choose_effort(&id, "default", None, cx);
                }))
        });
        Some(
            v_flex()
                .px_3()
                .pt_1()
                .pb_2()
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(c(theme::FG_MUTED))
                                .child(tr("Effort")),
                        )
                        .child(
                            div()
                                .max_w(relative(0.45))
                                .truncate()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(theme::FG_STRONG))
                                .child(name.to_owned()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(c(theme::FG_MUTED))
                                .when(!narrow && !note.is_empty(), |d| d.child(note.to_owned())),
                        )
                        .children(reset),
                )
                .child(track)
                .child(labels)
                .into_any_element(),
        )
    }

    fn agent_choose_effort(
        &mut self,
        id: &str,
        value: &str,
        from: Option<f32>,
        cx: &mut Context<Self>,
    ) {
        self.agent.effort_drag.set(None);
        self.agent.effort_from.set(from);
        self.agent
            .effort_gen
            .set(self.agent.effort_gen.get().wrapping_add(1));
        if self.agent_effort().is_some_and(|o| {
            o.id == id && o.current != value && o.choices.iter().any(|choice| choice.0 == value)
        }) {
            self.agent_set_option(id, value.to_owned(), true, cx);
        } else {
            cx.notify();
        }
    }

    fn render_agent_menu_footer(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = agent_id();
        let name = super::agent_name();
        let link = |id: &'static str, label: SharedString| {
            div()
                .id(id)
                .px_2()
                .py_1()
                .rounded(px(4.))
                .text_xs()
                .text_color(c(theme::FG_MUTED))
                .cursor_pointer()
                .hover(|s| s.bg(c(theme::BG_HOVER)).text_color(c(theme::FG_STRONG)))
                .child(label)
        };
        h_flex()
            .px_1()
            .py_1()
            .gap_1()
            .overflow_hidden()
            .border_t_1()
            .border_color(c(theme::BORDER))
            .child(
                link("ag-menu-settings", tr("Agent settings").into())
                    .flex_none()
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.agent_menu_close(false, w, cx);
                        this.agent_open_options(w, cx);
                    })),
            )
            .child(div().flex_1())
            .when(crate::acp::managed(&current), |h| {
                h.child(
                    link(
                        "ag-menu-remove",
                        crate::trf!("Remove {name}…"; name => name).into(),
                    )
                    .min_w_0()
                    .truncate()
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.agent_menu_close(false, w, cx);
                        this.agent_ask_uninstall(&current, w, cx);
                    })),
                )
            })
            .into_any_element()
    }

    fn agent_effort(&self) -> Option<&ConfigOpt> {
        self.agent.config.iter().find(|o| {
            o.category == "thought_level"
                && o.choices.len() > 1
                && o.choices.iter().any(|c| c.0 != "default")
        })
    }
}

fn effort_position(index: usize, count: usize) -> f32 {
    (index as f32 + 0.5) / count as f32
}

fn effort_index(position: f32, count: usize) -> usize {
    ((position * count as f32) as usize).min(count - 1)
}

fn effort_magnet(position: f32, stop: f32, count: usize) -> f32 {
    let offset = position - stop;
    stop + offset * (offset.abs() * 2. * count as f32).min(1.)
}

pub(super) const ACCESS: [(&str, IconName, &str, &str); 3] = [
    (
        "read",
        IconName::Eye,
        "Read only",
        "Reads files and answers. Changes nothing.",
    ),
    (
        "write",
        IconName::PencilLine,
        "Edit files",
        "Edits files. Asks before running commands.",
    ),
    (
        "full",
        IconName::ShieldAlert,
        "Full access",
        "Edits files and runs commands without asking.",
    ),
];

pub(super) fn effort_note(level: &str) -> &'static str {
    match level {
        "minimal" | "low" => "fast and cheap, for small edits",
        "medium" => "good results with fewer tokens",
        "high" => "more thinking for harder problems",
        "xhigh" => "deep work on big changes, many tokens",
        "max" => "as much thinking as it takes, costs most",
        "default" => "the agent's own default",
        _ => "",
    }
}

pub(super) fn claude_price(name: &str) -> Option<(f32, f32)> {
    let n = name.to_lowercase();
    let table: [(&str, f32, f32); 15] = [
        ("fable 5.2", 8., 40.),
        ("fable 5.1", 10., 50.),
        ("fable 5", 10., 50.),
        ("opus 5.5", 4., 20.),
        ("opus 5", 5., 25.),
        ("opus 4.8", 5., 25.),
        ("opus 4.7", 5., 25.),
        ("opus 4.6", 5., 25.),
        ("opus 4.5", 5., 25.),
        ("sonnet 5.5", 2., 10.),
        ("sonnet 5", 2., 10.),
        ("sonnet 4.6", 3., 15.),
        ("sonnet 4.5", 3., 15.),
        ("haiku 5.5", 0.10, 0.50),
        ("haiku 4.5", 1., 5.),
    ];
    table
        .iter()
        .filter(|(k, _, _)| n == *k || n.starts_with(&format!("{k} ")) || n.ends_with(k))
        .max_by_key(|(k, _, _)| k.len())
        .map(|(_, i, o)| (*i, *o))
}

fn limits_line(m: super::catalog::Meta) -> String {
    let ctx = super::catalog::tokens(m.context);
    if m.output > 0 {
        crate::trf!("{c} context · {o} out"; c => ctx, o => super::catalog::tokens(m.output))
    } else {
        crate::trf!("{c} context"; c => ctx)
    }
}

fn money(v: f32) -> String {
    if v < 1. {
        format!("${v:.2}")
    } else if v.fract() == 0. {
        format!("${v:.0}")
    } else {
        format!("${v:.1}")
    }
}

fn claude_version(name: &str) -> Option<(f32, u8)> {
    let mut it = name.split_whitespace();
    let fam = it.next()?.to_lowercase();
    let rank = match fam.as_str() {
        "fable" | "mythos" => 0,
        "opus" => 1,
        "sonnet" => 2,
        "haiku" => 3,
        _ => return None,
    };
    let v: f32 = it.next()?.parse().ok()?;
    Some((v, rank))
}

fn claude_rows(o: &super::ConfigOpt) -> Option<Vec<Row>> {
    let named: Vec<(&String, &String, &String, Option<(f32, u8)>)> = o
        .choices
        .iter()
        .map(|(v, n, d)| (v, n, d, claude_version(n)))
        .collect();
    if named.iter().filter(|x| x.3.is_some()).count() < 3 {
        return None;
    }
    let price_line = |name: &str| {
        let price = claude_price(name)
            .map(|(i, out)| crate::trf!("{i} / {o} per 1M"; i => money(i), o => money(out)));
        let fam = name.split_whitespace().next().unwrap_or("");
        let limits = claude_version(name)
            .and_then(|(v, _)| super::catalog::get(&super::catalog::claude_id(fam, v)))
            .map(limits_line);
        [price, limits]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let row = |group: SharedString, v: &String, title: &String, sub: String| Row {
        group,
        lead: Lead::None,
        title: title.clone().into(),
        sub: sub.into(),
        wrap: true,
        checked: *v == o.current,
        trail: Trail::None,
        act: Act::Opt(o.id.clone(), v.clone()),
    };
    let mut rows = Vec::new();
    for (v, n, d, ver) in &named {
        if ver.is_none() {
            let sub = if d.is_empty() {
                String::new()
            } else {
                format!("{} · {}", d, price_line(d))
            };
            rows.push(row(
                SharedString::default(),
                v,
                n,
                sub.trim_end_matches(" · ").to_string(),
            ));
        }
    }
    let gens: [(&str, fn(f32) -> bool); 4] = [
        ("Claude 5.5 · newest, the most for each token", |v| {
            v >= 5.5
        }),
        ("Claude 5", |v| (5.0..5.5).contains(&v)),
        ("Claude 4 · older: more tokens for the same work", |v| {
            (4.0..5.0).contains(&v)
        }),
        ("Older", |v| v < 4.0),
    ];
    for (label, keep) in gens {
        let mut g: Vec<_> = named
            .iter()
            .filter(|x| x.3.is_some_and(|(v, _)| keep(v)))
            .collect();
        g.sort_by(|a, b| {
            let (va, ra) = a.3.unwrap();
            let (vb, rb) = b.3.unwrap();
            ra.cmp(&rb)
                .then(vb.partial_cmp(&va).unwrap_or(std::cmp::Ordering::Equal))
        });
        let group: SharedString = tr(label).into();
        for (v, n, d, _) in g {
            let price = price_line(n);
            let sub = match (price.is_empty(), d.is_empty()) {
                (false, false) => format!("{price} · {d}"),
                (false, true) => price,
                (true, _) => d.to_string(),
            };
            rows.push(row(group.clone(), v, n, sub));
        }
    }
    Some(rows)
}

fn agent_menu_wide_row(panel_w: f32) -> bool {
    panel_w >= 460.
}

fn agent_marker_text(width: f32, optimized: bool, recommended: bool) -> bool {
    let minimum = match (optimized, recommended) {
        (true, true) => 405.,
        (true, false) => 300.,
        _ => 270.,
    };
    width >= minimum
}

pub(crate) fn optimized_badge() -> Div {
    h_flex()
        .flex_none()
        .h(theme::u(18.))
        .px_1p5()
        .rounded(px(4.))
        .border_1()
        .border_color(c(theme::GREEN).opacity(0.45))
        .bg(c(theme::BG_ELEVATED))
        .whitespace_nowrap()
        .text_size(theme::u(10.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(theme::GREEN))
        .child(tr("Optimized"))
}

fn agent_marker(
    row: usize,
    label: &'static str,
    icon: IconName,
    color: theme::Tok,
    show_text: bool,
) -> Stateful<Div> {
    h_flex()
        .id((label, row))
        .flex_none()
        .gap_1()
        .whitespace_nowrap()
        .text_size(theme::u(10.))
        .text_color(c(color))
        .child(Icon::new(icon).size(theme::u(12.)))
        .when(show_text, |d| d.child(tr(label)))
        .when(!show_text, |d| {
            d.aria_label(tr(label)).tooltip(move |w, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tr(label)).build(w, cx)
            })
        })
}

fn first_sentence(s: &str) -> String {
    let s = s.trim();
    s.split(". ")
        .next()
        .unwrap_or(s)
        .trim_end_matches('.')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::{
        effort_index, effort_magnet, effort_position, first_sentence, searchable, Act, Lead, Menu,
        Row, Trail,
    };

    #[test]
    fn effort_stops_pull_the_thumb_without_changing_the_selected_level() {
        for count in [1, 2, 3, 6] {
            assert_eq!(effort_index(0., count), 0);
            assert_eq!(effort_index(1., count), count - 1);
            for i in 0..count {
                let stop = effort_position(i, count);
                assert_eq!(effort_index(stop, count), i);
                for direction in [-1., 1.] {
                    let raw = stop + direction * 0.25 / count as f32;
                    let pulled = effort_magnet(raw, stop, count);
                    assert_eq!(effort_index(pulled, count), i);
                    assert!((pulled - stop).abs() < (raw - stop).abs());
                }
            }
        }
    }

    fn row(title: &str, sub: &str, group: &str) -> Row {
        Row {
            group: group.to_string().into(),
            lead: Lead::None,
            title: title.to_string().into(),
            sub: sub.to_string().into(),
            wrap: false,
            checked: false,
            trail: Trail::None,
            act: Act::Access("read"),
        }
    }

    #[test]
    fn search_matches_every_word_anywhere() {
        let r = row("Claude Sonnet 5.5", "", "Anthropic");
        assert!(r.matches("sonnet"));
        assert!(r.matches("anthropic 5.5"));
        assert!(!r.matches("gpt"));
        assert!(row("Nova", "Nova by Compass AI", "More").matches("compass"));
    }

    #[test]
    fn claude_models_by_generation_with_prices() {
        use super::{claude_price, claude_rows};
        let o = crate::agent::ConfigOpt {
            id: "model".into(),
            name: "Model".into(),
            category: "model".into(),
            current: "haiku".into(),
            boolean: false,
            choices: vec![
                (
                    "default".into(),
                    "Default (recommended)".into(),
                    "Opus 5.5".into(),
                ),
                ("opus".into(), "Opus 5.5".into(), "For complex work".into()),
                ("claude-opus-5".into(), "Opus 5".into(), "".into()),
                ("sonnet".into(), "Sonnet 5.5".into(), "".into()),
                ("claude-fable-5-1".into(), "Fable 5.1".into(), "".into()),
                ("haiku".into(), "Haiku 5.5".into(), "".into()),
                ("claude-opus-4-8".into(), "Opus 4.8".into(), "".into()),
                ("claude-sonnet-4-6".into(), "Sonnet 4.6".into(), "".into()),
            ],
        };
        let rows = claude_rows(&o).unwrap();
        let order: Vec<&str> = rows.iter().map(|r| r.title.as_ref()).collect();
        assert_eq!(
            order,
            [
                "Default (recommended)",
                "Opus 5.5",
                "Sonnet 5.5",
                "Haiku 5.5",
                "Fable 5.1",
                "Opus 5",
                "Opus 4.8",
                "Sonnet 4.6"
            ]
        );
        assert!(rows[0].sub.contains("$4 / $20"), "{}", rows[0].sub);
        assert!(
            rows[3].checked && rows[3].sub.starts_with("$0.10 / $0.50 per 1M"),
            "{}",
            rows[3].sub
        );
        assert_eq!(claude_price("Opus 5"), Some((5., 25.)));
        assert_eq!(claude_price("Opus 5.5"), Some((4., 20.)));
        assert_eq!(claude_price("GPT-6"), None);
    }

    #[test]
    fn short_lists_have_no_search_box() {
        assert!(searchable(Menu::Model, 2));
        assert!(searchable(Menu::Agent, 1));
        assert!(!searchable(Menu::Access, 3));
        assert_eq!(first_sentence("An agent. It codes."), "An agent");
    }

    #[test]
    fn sidebar_widths_reflow_agent_rows_to_prevent_badge_clipping() {
        assert!(!super::agent_menu_wide_row(160.));
        assert!(!super::agent_menu_wide_row(260.));
        assert!(!super::agent_menu_wide_row(380.));
        assert!(super::agent_menu_wide_row(460.));
        assert!(super::agent_menu_wide_row(900.));
        assert!(!super::agent_marker_text(250., false, true));
        assert!(super::agent_marker_text(290., false, true));
        assert!(!super::agent_marker_text(290., true, true));
        assert!(super::agent_marker_text(420., true, true));
    }
}
