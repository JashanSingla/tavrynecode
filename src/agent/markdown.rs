use super::table;
use crate::fluxdoc::{flow::Flow, mermaid, view::{flow_stage, nudge_scroll_x}};
use crate::i18n::tr;
use crate::theme::{self, c};
use crate::workbench::Workbench;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    scroll::{ScrollableMask, Scrollbar},
    text::{
        markdown_ast as ast, FrontmatterPlugin, MarkdownExtensions, MarkdownNode,
        MarkdownParseContext, TextView,
    },
    v_flex, Disableable, IconName, Sizable,
};
use gpui_kit::{prelude::FluentBuilder, *};
use std::path::PathBuf;

const DIAGRAM: &str = "agent-diagram";

pub(super) fn view(
    id: SharedString,
    body: String,
    root: Option<PathBuf>,
    workbench: WeakEntity<Workbench>,
    sorts: table::Sorts,
) -> TextView {
    let table_id = id.clone();
    let diagram_id = id.clone();
    TextView::markdown(id, body).markdown_extensions(
        MarkdownExtensions::default()
            .frontmatter()
            .plugin(FrontmatterPlugin::new())
            .block_parser(|node, cx| {
                table::parse_node(node, cx).or_else(|| parse_diagram(node, cx))
            })
            .block_renderer(table::NODE_NAME, move |node, window, cx| {
                table::render(
                    node,
                    &table_id,
                    root.as_deref(),
                    &workbench,
                    &sorts,
                    window,
                    cx,
                )
            })
            .block_renderer(DIAGRAM, move |node, window, cx| {
                render_diagram(node, &diagram_id, window, cx)
            }),
    )
}

fn closed_fence(source: &str) -> bool {
    let Some((opening, rest)) = source.split_once('\n') else {
        return false;
    };
    let Some(mark @ ('`' | '~')) = opening.trim_start().chars().next() else {
        return false;
    };
    let length = opening
        .trim_start()
        .chars()
        .take_while(|&ch| ch == mark)
        .count();
    let closing = rest
        .lines()
        .last()
        .unwrap_or_default()
        .trim_start_matches(|ch: char| ch.is_whitespace() || ch == '>')
        .trim_end();
    length >= 3 && closing.len() >= length && closing.chars().all(|ch| ch == mark)
}

fn parse_diagram(node: &ast::Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
    let ast::Node::Code(code) = node else {
        return None;
    };
    if !code.lang.as_deref()?.eq_ignore_ascii_case("mermaid") {
        return None;
    }
    let source = cx.node_source(node)?;
    if !closed_fence(source) {
        return None;
    }
    let diagram = mermaid::parse(&code.value)?;
    Some(
        MarkdownNode::new(DIAGRAM, diagram)
            .markdown(source.to_owned())
            .text(code.value.clone())
            .accessibility_label(tr("Flowchart")),
    )
}

struct DiagramUi {
    show_source: bool,
    zoom: u16,
    scroll: ScrollHandle,
}

fn render_diagram(
    node: &MarkdownNode,
    message: &SharedString,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Some(flow) = node.data::<Flow>() else {
        return div().into_any_element();
    };
    let key = SharedString::from(format!(
        "{message}-diagram-{}",
        node.source_range().map_or(0, |r| r.start)
    ));
    let state = window.use_keyed_state(key.clone(), cx, |_, _| DiagramUi {
        show_source: false,
        zoom: 100,
        scroll: ScrollHandle::new(),
    });
    let ui = state.read(cx);
    let show_source = ui.show_source;
    let zoom = ui.zoom;
    let scroll = ui.scroll.clone();
    let toggle = state.clone();
    let zoom_out = state.clone();
    let zoom_in = state.clone();
    let reset = state.clone();
    let pan_left = scroll.clone();
    let pan_right = scroll.clone();
    let source = node.as_markdown().to_owned();
    let toolbar = h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .gap_1()
        .px_2()
        .py_1()
        .border_b_1()
        .border_color(c(theme::BORDER))
        .bg(c(theme::BG_ELEVATED))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(c(theme::FG_MUTED))
                .child(tr("Flowchart")),
        )
        .when(!show_source, |toolbar| {
            toolbar
                .child(
                    Button::new("flow-pan-left")
                        .icon(IconName::ChevronLeft)
                        .ghost()
                        .xsmall()
                        .tab_stop(true)
                        .accessibility_label(tr("Scroll left"))
                        .tooltip(tr("Scroll left"))
                        .on_click(move |_, _, _| nudge_scroll_x(&pan_left, 220.)),
                )
                .child(
                    Button::new("flow-pan-right")
                        .icon(IconName::ChevronRight)
                        .ghost()
                        .xsmall()
                        .tab_stop(true)
                        .accessibility_label(tr("Scroll right"))
                        .tooltip(tr("Scroll right"))
                        .on_click(move |_, _, _| nudge_scroll_x(&pan_right, -220.)),
                )
                .child(
                    Button::new("flow-out")
                        .icon(IconName::Minus)
                        .ghost()
                        .xsmall()
                        .tab_stop(true)
                        .accessibility_label(tr("Zoom out"))
                        .disabled(zoom <= 50)
                        .tooltip(tr("Zoom out"))
                        .on_click(move |_, _, cx| {
                            zoom_out.update(cx, |ui, cx| {
                                ui.zoom = (ui.zoom - 25).max(50);
                                cx.notify();
                            })
                        }),
                )
                .child(
                    Button::new("flow-reset")
                        .label(format!("{zoom}%"))
                        .ghost()
                        .xsmall()
                        .tab_stop(true)
                        .tooltip(tr("Reset diagram zoom"))
                        .on_click(move |_, _, cx| {
                            reset.update(cx, |ui, cx| {
                                ui.zoom = 100;
                                ui.scroll.set_offset(point(px(0.), px(0.)));
                                cx.notify();
                            })
                        }),
                )
                .child(
                    Button::new("flow-in")
                        .icon(IconName::Plus)
                        .ghost()
                        .xsmall()
                        .tab_stop(true)
                        .accessibility_label(tr("Zoom in"))
                        .disabled(zoom >= 175)
                        .tooltip(tr("Zoom in"))
                        .on_click(move |_, _, cx| {
                            zoom_in.update(cx, |ui, cx| {
                                ui.zoom = (ui.zoom + 25).min(175);
                                cx.notify();
                            })
                        }),
                )
        })
        .child(
            Button::new("flow-source")
                .ghost()
                .xsmall()
                .tab_stop(true)
                .label(tr(if show_source { "Diagram" } else { "Source" }))
                .tooltip(tr(if show_source {
                    "Show diagram"
                } else {
                    "Show Mermaid source"
                }))
                .on_click(move |_, _, cx| {
                    toggle.update(cx, |ui, cx| {
                        ui.show_source = !ui.show_source;
                        cx.notify();
                    })
                }),
        )
        .child(
            Button::new("flow-copy")
                .icon(IconName::Copy)
                .ghost()
                .xsmall()
                .tab_stop(true)
                .accessibility_label(tr("Copy diagram Markdown"))
                .tooltip(tr("Copy diagram Markdown"))
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(source.clone()))
                }),
        );
    let content = if show_source {
        div()
            .px_2()
            .child(TextView::markdown(
                SharedString::from(format!("{key}-source")),
                node.as_markdown().to_owned(),
            ))
            .into_any_element()
    } else {
        let scale = f32::from(zoom) / 100. * theme::scale();
        let height = px(((flow.size.1 + 24.) * scale).min(480. * theme::scale()));
        div()
            .relative()
            .w_full()
            .min_w_0()
            .h(height)
            .child(
                div()
                    .id("flow-scroll")
                    .size_full()
                    .overflow_scroll()
                    .track_scroll(&scroll)
                    .child(
                        h_flex()
                            .min_w_full()
                            .w(px((flow.size.0 + 38.) * scale))
                            .justify_center()
                            .child(flow_stage(flow, c(theme::ACCENT), scale)),
                    ),
            )
            .child(
                ScrollableMask::new(Axis::Horizontal, &scroll)
                    .id(SharedString::from(format!("{key}-hmask"))),
            )
            .child(Scrollbar::horizontal(&scroll).viewport_from_layout())
            .child(Scrollbar::vertical(&scroll).viewport_from_layout())
            .into_any_element()
    };
    v_flex()
        .id(key)
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .rounded(px(4.))
        .border_1()
        .border_color(c(theme::BORDER))
        .bg(c(theme::BG_SIDE))
        .child(toolbar)
        .child(content)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::closed_fence;

    #[test]
    fn waits_for_the_complete_diagram_fence() {
        assert!(closed_fence("```mermaid\nflowchart LR\nA --> B\n```"));
        assert!(closed_fence("~~~mermaid\n> A --> B\n> ~~~"));
        assert!(!closed_fence("````mermaid\nflowchart LR\nA --> B\n```"));
        assert!(!closed_fence("```mermaid\nflowchart LR\nA --> B"));
    }
}
