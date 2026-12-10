use crate::i18n::tr;
use crate::theme::{self, c};
use crate::workbench::Workbench;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    input::{InputEvent, InputState},
    scroll::{ScrollableMask, Scrollbar},
    text::{markdown_ast as ast, MarkdownNode, MarkdownParseContext, TextView},
    v_flex, Disableable, Sizable,
};
use gpui_kit::{prelude::FluentBuilder, *};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub(super) type Sorts = Arc<Mutex<HashMap<SharedString, (usize, bool)>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdTable {
    pub headers: Vec<String>,
    pub aligns: Vec<Align>,
    pub explicit_align: Vec<bool>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq)]
enum SortKey {
    Num(f64),
    Text(String),
}

impl SortKey {
    fn cmp_key(&self, other: &Self) -> Ordering {
        match (self, other) {
            (SortKey::Num(a), SortKey::Num(b)) => a.partial_cmp(b).unwrap_or(Ordering::Equal),
            (SortKey::Num(_), SortKey::Text(_)) => Ordering::Less,
            (SortKey::Text(_), SortKey::Num(_)) => Ordering::Greater,
            (SortKey::Text(a), SortKey::Text(b)) => a.cmp(b),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CellDisplay {
    text: String,
    bold: bool,
    code: bool,
}

#[derive(Clone, Copy, Debug)]
struct ColSpec {
    min_w: f32,
    align: Align,
    numeric: bool,
    flex_grow: bool,
}

struct TableBlock {
    table: MdTable,
    specs: Vec<ColSpec>,
}

pub(super) const NODE_NAME: &str = "agent-table";

pub(super) fn parse_node(node: &ast::Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
    let ast::Node::Table(table) = node else {
        return None;
    };
    let cells = |row: &ast::Node| {
        row.children()
            .into_iter()
            .flatten()
            .map(|cell| {
                let Some(children) = cell.children() else {
                    return cell.to_string();
                };
                let first = children.first().and_then(|n| n.position());
                let last = children.last().and_then(|n| n.position());
                match (first, last) {
                    (Some(first), Some(last)) => cx
                        .source()
                        .get(first.start.offset..last.end.offset)
                        .map(str::to_owned)
                        .unwrap_or_else(|| cell.to_string()),
                    _ => cell.to_string(),
                }
            })
            .collect::<Vec<_>>()
    };
    let (first, rest) = table.children.split_first()?;
    let headers = cells(first);
    if headers.is_empty() || headers.len() > 32 {
        return None;
    }
    let (aligns, explicit_align) = table
        .align
        .iter()
        .map(|a| match a {
            ast::AlignKind::Left => (Align::Left, true),
            ast::AlignKind::Right => (Align::Right, true),
            ast::AlignKind::Center => (Align::Center, true),
            ast::AlignKind::None => (Align::Left, false),
        })
        .unzip();
    let rows = rest
        .iter()
        .map(|row| {
            let mut cells = cells(row);
            cells.resize(headers.len(), String::new());
            cells
        })
        .collect();
    let source = cx.node_source(node)?;
    let table = MdTable {
        headers,
        aligns,
        explicit_align,
        rows,
    };
    let specs = compute_col_specs(&table);
    Some(
        MarkdownNode::new(NODE_NAME, TableBlock { table, specs })
            .markdown(source.to_owned())
            .text(node.to_string())
            .accessibility_label(tr("Markdown table")),
    )
}

fn clean_cell(raw: &str) -> CellDisplay {
    let mut s = raw.trim();
    let mut bold = false;
    let mut code = false;
    if let Some(inner) = s.strip_prefix("**").and_then(|x| x.strip_suffix("**")) {
        if !inner.is_empty() && !inner.contains("**") {
            bold = true;
            s = inner.trim();
        }
    } else if let Some(inner) = s.strip_prefix("__").and_then(|x| x.strip_suffix("__")) {
        if !inner.is_empty() && !inner.contains("__") {
            bold = true;
            s = inner.trim();
        }
    }
    if let Some(inner) = s.strip_prefix('`').and_then(|x| x.strip_suffix('`')) {
        if !inner.is_empty() && !inner.contains('`') {
            code = true;
            s = inner.trim();
        }
    }
    let text = strip_inline_md(s).replace("\\|", "|");
    CellDisplay { text, bold, code }
}

fn strip_inline_md(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            i += 2;
            continue;
        }
        if chars[i] == '`' {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn parse_sort_key(raw: &str) -> SortKey {
    let c = clean_cell(raw);
    let trimmed = c
        .text
        .trim()
        .trim_start_matches(['~', '≈', '<', '>', '+', '$'])
        .trim();
    if trimmed.is_empty() {
        return SortKey::Text(String::new());
    }
    // Percentage e.g. "81.6%"
    if let Some(num) = trimmed.strip_suffix('%') {
        if let Ok(v) = num.trim().replace(',', "").parse::<f64>() {
            return SortKey::Num(v);
        }
    }
    // Split numeric prefix from optional byte unit suffix (e.g. "33.71 MB", "240KB", "214 B")
    let num_end = trimmed
        .find(|ch: char| !(ch.is_ascii_digit() || matches!(ch, '.' | ',' | '-' | '_')))
        .unwrap_or(trimmed.len());
    if num_end > 0 {
        let num_str = trimmed[..num_end].replace([',', '_'], "");
        let unit = trimmed[num_end..].trim().to_ascii_lowercase();
        if let Ok(v) = num_str.parse::<f64>() {
            let mult = match unit.as_str() {
                "" => Some(1.0),
                "b" | "byte" | "bytes" => Some(1.0),
                "k" | "kb" | "kib" => Some(1024.0),
                "m" | "mb" | "mib" => Some(1024.0 * 1024.0),
                "g" | "gb" | "gib" => Some(1024.0 * 1024.0 * 1024.0),
                "t" | "tb" | "tib" => Some(1024.0 * 1024.0 * 1024.0 * 1024.0),
                "ms" => Some(0.001),
                "s" | "sec" | "secs" => Some(1.0),
                "files" | "file" | "items" | "rows" | "lines" => Some(1.0),
                _ => None,
            };
            if let Some(m) = mult {
                return SortKey::Num(v * m);
            }
        }
    }
    SortKey::Text(c.text.to_lowercase())
}

fn is_numeric_value(raw: &str) -> bool {
    matches!(parse_sort_key(raw), SortKey::Num(_))
}

fn is_summary_row(row: &[String]) -> bool {
    let Some(first) = row.first() else {
        return false;
    };
    let clean = clean_cell(first);
    let low = clean.text.trim().to_ascii_lowercase();
    matches!(
        low.as_str(),
        "total" | "jumlah" | "subtotal" | "summary" | "ringkasan" | "all"
    )
}

fn compute_col_specs(t: &MdTable) -> Vec<ColSpec> {
    let ncols = t.headers.len();
    let mut specs = Vec::with_capacity(ncols);
    let mut widest_text_ix: Option<(usize, usize)> = None;

    for col in 0..ncols {
        let hdr_len = clean_cell(&t.headers[col]).text.chars().count();
        let mut max_cell = 0usize;
        let mut non_empty = 0usize;
        let mut num_hits = 0usize;
        for row in &t.rows {
            if let Some(cell) = row.get(col) {
                let d = clean_cell(cell);
                if !d.text.is_empty() {
                    non_empty += 1;
                    max_cell = max_cell.max(d.text.chars().count());
                    if is_numeric_value(cell) {
                        num_hits += 1;
                    }
                }
            }
        }
        let numeric = non_empty > 0 && num_hits * 10 >= non_empty * 6;
        let align = if t.explicit_align.get(col).copied().unwrap_or(false) {
            t.aligns[col]
        } else if numeric {
            Align::Right
        } else {
            Align::Left
        };
        let content_chars = hdr_len.max(max_cell);
        let min_w = if numeric {
            // Keep numbers & byte units (e.g. "33.71 MB", "~41.2 MB", "5,307") strictly on one line.
            (content_chars as f32 * 7.8 + 28.0).clamp(64.0, 148.0)
        } else {
            // Short folder/category names stay single-line; long file paths get generous scrollable room.
            (content_chars as f32 * 7.4 + 28.0).clamp(84.0, 440.0)
        };
        if !numeric && widest_text_ix.is_none_or(|(_, best)| content_chars > best) {
            widest_text_ix = Some((col, content_chars));
        }
        specs.push(ColSpec {
            min_w,
            align,
            numeric,
            flex_grow: false,
        });
    }

    if let Some((ix, _)) = widest_text_ix {
        specs[ix].flex_grow = true;
    } else if let Some(first) = specs.first_mut() {
        first.flex_grow = true;
    }
    specs
}

#[cfg(test)]
pub fn table_to_markdown(t: &MdTable) -> String {
    let mut out = String::new();
    out.push('|');
    for h in &t.headers {
        out.push(' ');
        out.push_str(h);
        out.push_str(" |");
    }
    out.push('\n');
    out.push('|');
    for a in &t.aligns {
        let sep = match a {
            Align::Left => " --- |",
            Align::Center => " :---: |",
            Align::Right => " ---: |",
        };
        out.push_str(sep);
    }
    out.push('\n');
    for row in &t.rows {
        out.push('|');
        for cell in row {
            out.push(' ');
            out.push_str(cell);
            out.push_str(" |");
        }
        out.push('\n');
    }
    out
}

pub fn table_to_csv(t: &MdTable) -> String {
    let esc = |s: &str| {
        let clean = clean_cell(s).text;
        if clean.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", clean.replace('"', "\"\""))
        } else {
            clean
        }
    };
    let mut out = String::new();
    out.push_str(
        &t.headers
            .iter()
            .map(|h| esc(h))
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push('\n');
    for row in &t.rows {
        out.push_str(&row.iter().map(|c| esc(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out
}

fn sorted_indices(t: &MdTable, sort: Option<(usize, bool)>) -> (Vec<usize>, Option<usize>) {
    let total_ix = (t.rows.len() >= 2 && is_summary_row(&t.rows[t.rows.len() - 1]))
        .then_some(t.rows.len() - 1);
    let body_len = total_ix.unwrap_or(t.rows.len());
    let mut order: Vec<usize> = (0..body_len).collect();
    if let Some((col, asc)) = sort {
        if col < t.headers.len() {
            let keys: Vec<_> = t.rows[..body_len]
                .iter()
                .map(|row| parse_sort_key(row.get(col).map(String::as_str).unwrap_or("")))
                .collect();
            order.sort_by(|&a, &b| {
                let cmp = keys[a].cmp_key(&keys[b]);
                if asc {
                    cmp
                } else {
                    cmp.reverse()
                }
            });
        }
    }
    (order, total_ix)
}

fn resolve_workspace_file(root: Option<&std::path::Path>, text: &str) -> Option<PathBuf> {
    let root = root?;
    let trimmed = text.trim().trim_matches(['"', '\'', '`']);
    if trimmed.is_empty() || trimmed.len() > 260 || trimmed.contains('\n') {
        return None;
    }
    let candidate = root.join(trimmed);
    if candidate.is_file() {
        return Some(candidate);
    }
    // Check common pack prefixes (e.g. "KiwHitAnimation_RP\models\..." inside resource_packs or behavior_packs)
    for prefix in ["resource_packs", "behavior_packs"] {
        let nested = root.join(prefix).join(trimmed);
        if nested.is_file() {
            return Some(nested);
        }
    }
    None
}

const PAGE_SIZE: usize = 40;

struct TableUi {
    sort: Option<(usize, bool)>,
    page: usize,
    search_open: bool,
    input: Option<Entity<InputState>>,
    search_focus: FocusHandle,
    scroll: ScrollHandle,
    _input_subscription: Option<Subscription>,
}

fn matching_rows(table: &MdTable, order: &mut Vec<usize>, query: &str) {
    let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if terms.is_empty() {
        return;
    }
    order.retain(|&i| {
        let values: Vec<String> = table.rows[i]
            .iter()
            .map(|raw| clean_cell(raw).text.to_lowercase())
            .collect();
        terms
            .iter()
            .all(|term| values.iter().any(|cell| cell.contains(term)))
    });
}

pub(super) fn render(
    node: &MarkdownNode,
    message: &SharedString,
    root: Option<&std::path::Path>,
    workbench: &WeakEntity<Workbench>,
    sorts: &Sorts,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Some(TableBlock { table, specs }) = node.data::<TableBlock>() else {
        return div().into_any_element();
    };
    let key = SharedString::from(format!(
        "{message}-table-{}",
        node.source_range().map_or(0, |r| r.start)
    ));
    let state = window.use_keyed_state(key.clone(), cx, |_, cx| TableUi {
        sort: sorts.lock().ok().and_then(|saved| saved.get(&key).copied()),
        page: 0,
        search_open: false,
        input: None,
        search_focus: cx.focus_handle(),
        scroll: ScrollHandle::new(),
        _input_subscription: None,
    });
    let ui = state.read(cx);
    let sort = ui.sort;
    let search_open = ui.search_open;
    let input = ui.input.clone();
    let search_focus = ui.search_focus.clone();
    let scroll = ui.scroll.clone();
    let query = input
        .as_ref()
        .filter(|_| search_open)
        .map(|input| input.read(cx).value().to_string())
        .unwrap_or_default();
    let filtering = !query.trim().is_empty();
    let page = ui.page;
    let scale = theme::scale();
    let col_widths: Vec<f32> = specs.iter().map(|s| (s.min_w * scale).round()).collect();
    let total_min_w: f32 = col_widths.iter().sum();

    let (mut order, total_ix) = sorted_indices(table, sort);
    let all_rows = order.len();
    if filtering {
        order.extend(total_ix);
        matching_rows(table, &mut order, &query);
    }
    let count = order.len();
    let last_page = count.saturating_sub(1) / PAGE_SIZE;
    let page = page.min(last_page);
    let end = (page * PAGE_SIZE + PAGE_SIZE).min(count);
    let total_ix = total_ix.filter(|_| !filtering && page == last_page);
    let rows_label = if filtering {
        crate::trf!("{shown} of {total} rows"; shown => count, total => table.rows.len())
    } else if all_rows == 1 {
        tr("1 row").into()
    } else {
        crate::trf!("{n} rows"; n => all_rows)
    };

    let toolbar_btn = |id: &'static str, label: &str, tip: &'static str| {
        Button::new(id)
            .ghost()
            .xsmall()
            .tab_stop(true)
            .label(label.to_owned())
            .tooltip(tr(tip))
    };
    let source = node.clone();
    let csv = node.clone();
    let wb_copy = workbench.clone();
    let wb_csv = workbench.clone();
    let search_state = state.clone();
    let close_state = state.clone();
    let previous_state = state.clone();
    let next_state = state.clone();
    let pan_left = scroll.clone();
    let pan_right = scroll.clone();

    let top_bar = h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .px_2()
        .py_1()
        .gap_1()
        .bg(c(theme::BG_ELEVATED))
        .border_b_1()
        .border_color(c(theme::BORDER))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(c(theme::FG_MUTED))
                .child(rows_label),
        )
        .child(
            Button::new("ag-table-pan-l")
                .icon(IconName::ChevronLeft)
                .ghost()
                .xsmall()
                .tab_stop(true)
                .accessibility_label(tr("Scroll left"))
                .tooltip(tr("Scroll left"))
                .on_click(move |_, _, _| crate::fluxdoc::view::nudge_scroll_x(&pan_left, 220.)),
        )
        .child(
            Button::new("ag-table-pan-r")
                .icon(IconName::ChevronRight)
                .ghost()
                .xsmall()
                .tab_stop(true)
                .accessibility_label(tr("Scroll right"))
                .tooltip(tr("Scroll right"))
                .on_click(move |_, _, _| crate::fluxdoc::view::nudge_scroll_x(&pan_right, -220.)),
        )
        .child(
            Button::new("ag-table-search")
                .icon(IconName::Search)
                .ghost()
                .xsmall()
                .tab_stop(true)
                .accessibility_label(tr("Search table"))
                .track_focus(&search_focus)
                .tooltip(tr("Search table"))
                .on_click(move |_, window, cx| {
                    search_state.update(cx, |ui, cx| {
                        if ui.input.is_none() {
                            let input = cx.new(|cx| {
                                InputState::new(window, cx).placeholder(tr("Filter rows"))
                            });
                            ui._input_subscription =
                                Some(cx.subscribe(&input, |ui, _, ev: &InputEvent, cx| {
                                    if matches!(ev, InputEvent::Change) {
                                        ui.page = 0;
                                        cx.notify();
                                    }
                                }));
                            ui.input = Some(input);
                        }
                        ui.search_open = true;
                        if let Some(input) = &ui.input {
                            input.read(cx).focus_handle(cx).focus(window, cx);
                        }
                        cx.notify();
                    });
                }),
        )
        .child(
            toolbar_btn("ag-table-copy", tr("Copy"), "Copy table as Markdown").on_click(
                move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        source.as_markdown().to_owned(),
                    ));
                    let _ = wb_copy.update(cx, |wb, cx| {
                        wb.status = tr("Table copied").into();
                        cx.notify();
                    });
                },
            ),
        )
        .child(
            toolbar_btn("ag-table-csv", "CSV", "Copy table as CSV").on_click(move |_, _, cx| {
                let Some(block) = csv.data::<TableBlock>() else {
                    return;
                };
                cx.write_to_clipboard(ClipboardItem::new_string(table_to_csv(&block.table)));
                let _ = wb_csv.update(cx, |wb, cx| {
                    wb.status = tr("CSV copied").into();
                    cx.notify();
                });
            }),
        );

    let filter_bar = input.filter(|_| search_open).map(|input| {
        h_flex()
            .id("ag-table-filter")
            .gap_2()
            .px_2()
            .py_1()
            .child(
                crate::ui::McInput::new(&input)
                    .small()
                    .cleanable(true)
                    .w_full()
                    .min_w_0(),
            )
            .child(
                Button::new("ag-table-close-filter")
                    .icon(IconName::X)
                    .accessibility_label(tr("Close table search"))
                    .ghost()
                    .xsmall()
                    .tab_stop(true)
                    .tooltip(tr("Close table search"))
                    .on_click({
                        let state = close_state.clone();
                        move |_, window, cx| close_filter(&state, window, cx)
                    }),
            )
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    close_filter(&close_state, window, cx);
                }
            })
    });

    let pager = (last_page > 0).then(|| {
        let left = page + 1;
        let right = last_page + 1;
        h_flex()
            .justify_end()
            .gap_1()
            .px_2()
            .py_1()
            .child(
                Button::new("ag-table-prev")
                    .icon(IconName::ChevronLeft)
                    .accessibility_label(tr("Previous page"))
                    .ghost()
                    .xsmall()
                    .tab_stop(true)
                    .disabled(page == 0)
                    .tooltip(tr("Previous page"))
                    .on_click(move |_, _, cx| {
                        previous_state.update(cx, |ui, cx| {
                            ui.page = page.saturating_sub(1);
                            cx.notify();
                        })
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(c(theme::FG_MUTED))
                    .child(crate::trf!("Page {page} of {pages}"; page => left, pages => right)),
            )
            .child(
                Button::new("ag-table-next")
                    .icon(IconName::ChevronRight)
                    .accessibility_label(tr("Next page"))
                    .ghost()
                    .xsmall()
                    .tab_stop(true)
                    .disabled(page == last_page)
                    .tooltip(tr("Next page"))
                    .on_click(move |_, _, cx| {
                        next_state.update(cx, |ui, cx| {
                            ui.page = (page + 1).min(last_page);
                            cx.notify();
                        })
                    }),
            )
    });

    let header_row = h_flex()
        .w_full()
        .bg(c(theme::BG_ELEVATED))
        .border_b_1()
        .border_color(c(theme::BORDER))
        .children(table.headers.iter().enumerate().map(|(col_ix, raw_hdr)| {
            let spec = specs[col_ix];
            let w = col_widths[col_ix];
            let display = clean_cell(raw_hdr);
            let active = sort.filter(|(c, _)| *c == col_ix);
            let sort_state = state.clone();
            let sort_cache = sorts.clone();
            let sort_key = key.clone();
            let default_asc = !spec.numeric;
            let tip: SharedString = tr("Click to sort").into();

            let chevron = match active {
                Some((_, true)) => IconName::ChevronUp,
                Some((_, false)) => IconName::ChevronDown,
                None => IconName::ChevronsUpDown,
            };
            div()
                .min_w(px(w))
                .when(spec.flex_grow, |d| d.flex_1())
                .when(!spec.flex_grow, |d| d.w(px(w)).flex_none())
                .when(col_ix > 0, |d| {
                    d.border_l_1().border_color(c(theme::BORDER))
                })
                .child(
                    Button::new(SharedString::from(format!("{key}-header-{col_ix}")))
                        .ghost()
                        .xsmall()
                        .tab_stop(true)
                        .w_full()
                        .label(display.text)
                        .icon(chevron)
                        .tooltip(tip)
                        .when(active.is_some(), |button| {
                            button.text_color(c(theme::ACCENT_TEXT))
                        })
                        .on_click(move |_, _, cx| {
                            let next = sort_state.update(cx, |ui, cx| {
                                ui.sort = match ui.sort {
                                    Some((c, asc)) if c == col_ix && asc == default_asc => {
                                        Some((col_ix, !default_asc))
                                    }
                                    Some((c, _)) if c == col_ix => None,
                                    _ => Some((col_ix, default_asc)),
                                };
                                ui.page = 0;
                                cx.notify();
                                ui.sort
                            });
                            if let Ok(mut saved) = sort_cache.lock() {
                                match next {
                                    Some(sort) => {
                                        saved.insert(sort_key.clone(), sort);
                                    }
                                    None => {
                                        saved.remove(&sort_key);
                                    }
                                }
                            }
                        }),
                )
        }));

    let render_row = |row_ix: usize, is_total: bool, is_last: bool| {
        let row = &table.rows[row_ix];
        h_flex()
            .id(SharedString::from(format!("{key}-row-{row_ix}")))
            .w_full()
            .items_center()
            .when(is_total, |d| {
                d.bg(c(theme::BG_ELEVATED))
                    .border_t_1()
                    .border_color(c(theme::BORDER_STRONG))
            })
            .when(!is_total && !is_last, |d| {
                d.border_b_1().border_color(c(theme::BORDER))
            })
            .when(!is_total, |d| d.hover(|s| s.bg(c(theme::BG_HOVER))))
            .children(specs.iter().enumerate().map(|(col_ix, spec)| {
                let w = col_widths[col_ix];
                let raw = row.get(col_ix).map(String::as_str).unwrap_or("");
                let cell = clean_cell(raw);
                let open_path = if !spec.numeric && !is_total {
                    resolve_workspace_file(root, &cell.text)
                } else {
                    None
                };
                let copy_val = cell.text.clone();
                let wb = workbench.clone();
                let rich = !cell.code
                    && !cell.bold
                    && (raw.contains(['~', '[', '*', '`'])
                        || raw.starts_with('_') && raw.ends_with('_'));
                let contents = if rich && !raw.is_empty() {
                    TextView::markdown(
                        SharedString::from(format!("{key}-text-{row_ix}-{col_ix}")),
                        raw.to_owned(),
                    )
                    .text_xs()
                    .into_any_element()
                } else {
                    div()
                        .whitespace_nowrap()
                        .child(cell.text.clone())
                        .into_any_element()
                };
                let is_link = open_path.is_some();
                let tip: SharedString = if is_link {
                    tr("Click to open file").into()
                } else {
                    tr("Click to copy").into()
                };

                div()
                    .id(SharedString::from(format!("{key}-cell-{row_ix}-{col_ix}")))
                    .min_w(px(w))
                    .when(spec.flex_grow, |d| d.flex_1())
                    .when(!spec.flex_grow, |d| d.w(px(w)).flex_none())
                    .px_2p5()
                    .py_1p5()
                    .flex()
                    .items_center()
                    .when(col_ix > 0, |d| {
                        d.border_l_1().border_color(c(theme::BORDER))
                    })
                    .when(spec.align == Align::Right, |d| d.justify_end())
                    .when(spec.align == Align::Center, |d| d.justify_center())
                    .text_xs()
                    .when(spec.numeric || cell.code || is_link, |d| {
                        d.font_family("Cascadia Code")
                    })
                    .when(cell.bold || is_total, |d| {
                        d.font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(theme::FG_STRONG))
                    })
                    .when(!cell.bold && !is_total && is_link, |d| {
                        d.text_color(c(theme::ACCENT_TEXT))
                    })
                    .when(!cell.bold && !is_total && !is_link, |d| {
                        d.text_color(c(if spec.numeric {
                            theme::FG_STRONG
                        } else {
                            theme::FG
                        }))
                    })
                    .when(!rich && !copy_val.is_empty(), |d| {
                        d.cursor_pointer()
                            .tooltip(move |w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                            })
                            .on_click(move |_, w, cx| {
                                let _ = wb.update(cx, |this, cx| {
                                    if let Some(p) = &open_path {
                                        this.jump_to_file_smooth(p.clone(), None, w, cx);
                                    } else {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy_val.clone(),
                                        ));
                                        this.status =
                                            crate::trf!("Copied: {0}"; 0 => copy_val.clone())
                                                .into();
                                        cx.notify();
                                    }
                                });
                            })
                    })
                    .child(contents)
            }))
    };

    let mut rendered_rows: Vec<AnyElement> = Vec::with_capacity(PAGE_SIZE + 1);
    for (pos, &rix) in order[page * PAGE_SIZE..end].iter().enumerate() {
        let is_last = page * PAGE_SIZE + pos + 1 == end && total_ix.is_none();
        rendered_rows.push(
            render_row(rix, filtering && is_summary_row(&table.rows[rix]), is_last)
                .into_any_element(),
        );
    }
    if let Some(tix) = total_ix {
        rendered_rows.push(render_row(tix, true, true).into_any_element());
    }

    v_flex()
        .id(key.clone())
        .w_full()
        .min_w_0()
        .my_1p5()
        .rounded(px(4.))
        .border_1()
        .border_color(c(theme::BORDER))
        .bg(c(theme::BG_SIDE))
        .overflow_hidden()
        .child(top_bar)
        .children(filter_bar)
        .child(
            div()
                .relative()
                .w_full()
                .min_w_0()
                .child(
                    div()
                        .id(SharedString::from(format!("{key}-scroll")))
                        .w_full()
                        .min_w_0()
                        .overflow_x_scroll()
                        .track_scroll(&scroll)
                        .pb(px(10.))
                        .child(
                            v_flex()
                                .min_w_full()
                                .w(px(total_min_w))
                                .child(header_row)
                                .when(count == 0 && filtering, |col| {
                                    col.child(
                                        div()
                                            .px_3()
                                            .py_2()
                                            .text_sm()
                                            .text_color(c(theme::FG_MUTED))
                                            .child(tr("No matching rows")),
                                    )
                                })
                                .children(rendered_rows),
                        ),
                )
                .child(
                    ScrollableMask::new(Axis::Horizontal, &scroll)
                        .id(SharedString::from(format!("{key}-mask"))),
                )
                .child(Scrollbar::horizontal(&scroll).viewport_from_layout()),
        )
        .children(pager)
        .into_any_element()
}

fn close_filter(state: &Entity<TableUi>, window: &mut Window, cx: &mut App) {
    state.update(cx, |ui, cx| {
        ui.search_open = false;
        ui.page = 0;
        if let Some(input) = &ui.input {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        ui.search_focus.focus(window, cx);
        cx.notify();
    });
}

#[cfg(test)]
mod tests {
    use super::{
        compute_col_specs, matching_rows, sorted_indices, table_to_csv, table_to_markdown, Align,
        MdTable,
    };

    fn example() -> MdTable {
        MdTable {
            headers: ["Folder", "Size", "Files"].map(str::to_owned).into(),
            aligns: vec![Align::Left; 3],
            explicit_align: vec![false; 3],
            rows: [
                ["db", "1.60 MB", "4"],
                ["resource_packs", "33.71 MB", "5307"],
                ["tools", "240 KB", "106"],
                ["behavior_packs", "5.68 MB", "379"],
                ["**total**", "**~41.2 MB**", "**5796**"],
            ]
            .into_iter()
            .map(|row| row.map(str::to_owned).into())
            .collect(),
        }
    }

    #[test]
    fn sorts_sizes_and_numbers_with_a_pinned_total() {
        let table = example();
        assert_eq!(
            sorted_indices(&table, Some((1, false))),
            (vec![1, 3, 0, 2], Some(4))
        );
        assert_eq!(sorted_indices(&table, Some((2, true))).0, vec![0, 2, 3, 1]);
        let specs = compute_col_specs(&table);
        assert_eq!(specs[1].align, Align::Right);
        assert!(specs[1].numeric && !specs[0].numeric);
    }

    #[test]
    fn filters_case_insensitively_across_cells() {
        let table = example();
        let (mut order, total) = sorted_indices(&table, Some((1, false)));
        order.extend(total);
        matching_rows(&table, &mut order, "PACKS mb");
        assert_eq!(order, vec![1, 3]);
        matching_rows(&table, &mut order, "not found");
        assert!(order.is_empty());
    }

    #[test]
    fn exports_markdown_and_csv_cleanly() {
        let mut table = example();
        table.rows[0][0] = "hello, world".into();
        assert!(table_to_csv(&table).starts_with("Folder,Size,Files\n\"hello, world\",1.60 MB,4\n"));
        assert!(table_to_markdown(&table).contains("| Folder | Size | Files |"));
    }
}
