//! Rich preview for `.flux` documents and Markdown files.
//!
//! The parser and block model live in `tavryne-fluxdoc`; this module only
//! paints the parsed document with egui. A preview is read-only: links are
//! displayed, images become labelled placeholders and no file is written.
//! Parsing is cached per tab revision so scrolling never re-parses the source.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Grid, Layout, Margin, RichText,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};
use tavryne_app::Application;
use tavryne_fluxdoc::{Block, Doc, Kind, Marks, Span};
use tavryne_theme::Theme;

use crate::util::color32;

const CONTENT_WIDTH: f32 = 820.0;
const BODY_SIZE: f32 = 13.0;
const CODE_SIZE: f32 = 11.5;

/// Cached parse for one tab revision.
struct Parsed {
    key: (Option<PathBuf>, u64),
    source: String,
    doc: Arc<Doc>,
    markdown: bool,
}

/// Transient state for the document preview.
#[derive(Default)]
pub struct FluxdocUi {
    parsed: Option<Parsed>,
}

/// Draw the document preview window. Returns true when it should close.
pub fn show(ctx: &egui::Context, app: &Application, state: &mut FluxdocUi, theme: &Theme) -> bool {
    let mut open = true;
    let Some(tab) = app.active_tab() else {
        egui::Window::new("Preview")
            .id(egui::Id::new("fluxdoc-preview"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new("Open a Markdown or Flux document to preview it.")
                        .size(BODY_SIZE)
                        .color(color32(theme.colors.muted)),
                );
            });
        return !open;
    };

    let path = tab.path().map(Path::to_path_buf);
    let revision = tab.revision();
    let title = tab.title();
    let text = tab.editor().text();
    let markdown = path
        .as_deref()
        .and_then(Path::extension)
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")
        });

    let key = (path.clone(), revision);
    let needs_parse = state.parsed.as_ref().is_none_or(|parsed| parsed.key != key);
    if needs_parse {
        let converted = if markdown {
            tavryne_fluxdoc::gfm::to_flux(&text)
        } else {
            text.clone()
        };
        let doc = tavryne_fluxdoc::parse(&converted);
        state.parsed = Some(Parsed {
            key,
            source: converted,
            doc: Arc::new(doc),
            markdown,
        });
    }
    let parsed = state.parsed.as_ref().expect("parsed just above");

    let lang = if app.settings().appearance.language == "id" {
        "id"
    } else {
        "en"
    };
    egui::Window::new(format!("Preview \u{2014} {title}"))
        .id(egui::Id::new("fluxdoc-preview"))
        .collapsible(false)
        .resizable(true)
        .default_size([900.0, 680.0])
        .min_size([420.0, 260.0])
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if parsed.markdown {
                        "Markdown, rendered as Flux"
                    } else {
                        "Flux document"
                    })
                    .size(10.0)
                    .color(color32(theme.colors.muted)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(path) = &path {
                        ui.label(
                            RichText::new(path.display().to_string())
                                .size(9.5)
                                .color(color32(theme.colors.muted)),
                        );
                    }
                });
            });
            ui.separator();
            ScrollArea::vertical()
                .id_salt("fluxdoc-preview-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let available = ui.available_width();
                    let width = available.min(CONTENT_WIDTH).max(240.0);
                    let side = ((available - width) * 0.5).max(0.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(side);
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            render_blocks(ui, &parsed.doc, &parsed.source, theme, lang, None, 0);
                            ui.add_space(24.0);
                        });
                    });
                });
        });
    !open
}

fn visible(doc: &Doc, lang: &str) -> Vec<u32> {
    doc.visible(lang)
}

fn render_blocks(
    ui: &mut Ui,
    doc: &Doc,
    source: &str,
    theme: &Theme,
    lang: &str,
    only: Option<&[Block]>,
    depth: usize,
) {
    if depth > 6 {
        return;
    }
    let indices: Vec<u32> = match only {
        Some(_) => (0..0).collect(),
        None => visible(doc, lang),
    };
    if let Some(blocks) = only {
        render_slice(ui, blocks, doc, source, theme, lang, depth);
        return;
    }
    let blocks = &doc.blocks;
    let mut position = 0usize;
    while position < indices.len() {
        let index = indices[position] as usize;
        let Some(block) = blocks.get(index) else {
            break;
        };
        if let Block::Row { table, .. } = block {
            let table = *table;
            let mut end = position;
            while let Some(next) = indices
                .get(end)
                .and_then(|&index| blocks.get(index as usize))
            {
                if matches!(next, Block::Row { table: next_table, .. } if *next_table == table) {
                    end += 1;
                } else {
                    break;
                }
            }
            render_table(
                ui,
                doc,
                source,
                theme,
                table as usize,
                &indices[position..end],
            );
            position = end.max(position + 1);
            continue;
        }
        render_block(ui, block, doc, source, theme, lang, depth);
        position += 1;
    }
}

fn render_slice(
    ui: &mut Ui,
    blocks: &[Block],
    doc: &Doc,
    source: &str,
    theme: &Theme,
    lang: &str,
    depth: usize,
) {
    for block in blocks {
        render_block(ui, block, doc, source, theme, lang, depth);
    }
}

fn render_block(
    ui: &mut Ui,
    block: &Block,
    doc: &Doc,
    source: &str,
    theme: &Theme,
    lang: &str,
    depth: usize,
) {
    let foreground = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);
    match *block {
        Block::Title(span) => {
            ui.add_space(4.0);
            ui.label(
                RichText::new(tavryne_fluxdoc::text(source, span))
                    .size(30.0)
                    .strong()
                    .color(foreground),
            );
            ui.add_space(6.0);
        }
        Block::Heading(level, span) => {
            ui.add_space(if level <= 2 { 8.0 } else { 4.0 });
            let size = match level {
                1 => 24.0,
                2 => 20.0,
                3 => 17.0,
                4 => 15.0,
                _ => 13.5,
            };
            ui.label(
                RichText::new(tavryne_fluxdoc::text(source, span))
                    .size(size)
                    .strong()
                    .color(foreground),
            );
            ui.add_space(2.0);
        }
        Block::Para(span) => {
            inline_paragraph(ui, tavryne_fluxdoc::text(source, span), theme, BODY_SIZE);
            ui.add_space(5.0);
        }
        Block::Item {
            num,
            depth: item_depth,
            check,
            text: span,
        } => {
            ui.horizontal(|ui| {
                ui.add_space(f32::from(item_depth) * 18.0);
                let marker = match (check, num) {
                    (1, _) => "\u{2610}".to_string(),
                    (2, _) => "\u{2611}".to_string(),
                    (0, 0) => "\u{2022}".to_string(),
                    (0, number) => format!("{number}."),
                    _ => "\u{2022}".to_string(),
                };
                ui.label(
                    RichText::new(marker)
                        .size(BODY_SIZE)
                        .color(color32(theme.colors.accent)),
                );
                ui.vertical(|ui| {
                    inline_paragraph(ui, tavryne_fluxdoc::text(source, span), theme, BODY_SIZE);
                });
            });
            ui.add_space(2.0);
        }
        Block::Quote(span) => {
            Frame::new()
                .fill(color32(theme.colors.panel))
                .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                .inner_margin(Margin::symmetric(12, 8))
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    let text =
                        tavryne_fluxdoc::join_lines(tavryne_fluxdoc::text(source, span), true);
                    inline_paragraph(ui, &text, theme, BODY_SIZE);
                });
            ui.add_space(6.0);
        }
        Block::Code(index) => {
            if let Some((lang_span, body)) = doc.codes.get(index as usize) {
                let label = tavryne_fluxdoc::text(source, *lang_span).trim();
                Frame::new()
                    .fill(color32(theme.colors.panel2))
                    .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                    .inner_margin(Margin::symmetric(12, 8))
                    .corner_radius(CornerRadius::same(4))
                    .show(ui, |ui| {
                        if !label.is_empty() {
                            ui.label(
                                RichText::new(label)
                                    .size(9.5)
                                    .monospace()
                                    .color(color32(theme.colors.muted)),
                            );
                            ui.add_space(3.0);
                        }
                        ScrollArea::horizontal()
                            .id_salt(("fluxdoc-code", body.0))
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(tavryne_fluxdoc::text(source, *body))
                                        .size(CODE_SIZE)
                                        .monospace()
                                        .color(foreground),
                                );
                            });
                    });
                ui.add_space(8.0);
            }
        }
        Block::Rule => {
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
        }
        Block::Image(span) => {
            placeholder(ui, theme, "\u{1f5bc}", image_label(source, span));
        }
        Block::Video(span) => {
            placeholder(ui, theme, "\u{25b6}", image_label(source, span));
        }
        Block::Flow(index) => {
            if let Some(flow) = doc.flows.get(index as usize) {
                render_flow(ui, flow, theme);
            }
        }
        Block::Boxed { kind, title, inner } => {
            let (tint, icon) = kind_style(kind, theme);
            Frame::new()
                .fill(color32(theme.colors.panel))
                .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
                .inner_margin(Margin::symmetric(12, 9))
                .corner_radius(CornerRadius::same(5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icon).size(13.0).color(tint));
                        let caption = tavryne_fluxdoc::text(source, title);
                        if !caption.trim().is_empty() {
                            ui.label(
                                RichText::new(caption.trim())
                                    .size(BODY_SIZE)
                                    .strong()
                                    .color(tint),
                            );
                        }
                    });
                    ui.add_space(4.0);
                    if let Some(blocks) = doc.inner.get(inner as usize) {
                        if kind == Kind::Columns {
                            ui.columns(2, |columns| {
                                let split = blocks.len() / 2;
                                render_slice(
                                    &mut columns[0],
                                    &blocks[..split],
                                    doc,
                                    source,
                                    theme,
                                    lang,
                                    depth + 1,
                                );
                                render_slice(
                                    &mut columns[1],
                                    &blocks[split..],
                                    doc,
                                    source,
                                    theme,
                                    lang,
                                    depth + 1,
                                );
                            });
                        } else {
                            render_slice(ui, blocks, doc, source, theme, lang, depth + 1);
                        }
                    }
                });
            ui.add_space(8.0);
        }
        Block::ColBreak => {
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);
        }
        Block::Toc => {
            ui.label(RichText::new("Contents").size(11.0).strong().color(muted));
            for heading in &doc.headings {
                let Some(Block::Heading(level, span)) = doc.blocks.get(*heading as usize) else {
                    continue;
                };
                ui.horizontal(|ui| {
                    ui.add_space(f32::from(*level) * 8.0);
                    ui.label(
                        RichText::new(tavryne_fluxdoc::text(source, *span))
                            .size(BODY_SIZE - 0.5)
                            .color(color32(theme.colors.accent)),
                    );
                });
            }
            ui.add_space(8.0);
        }
        Block::Release(span) => {
            ui.add_space(8.0);
            Frame::new()
                .fill(color32(theme.colors.panel))
                .inner_margin(Margin::symmetric(12, 6))
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(tavryne_fluxdoc::text(source, span))
                            .size(12.0)
                            .strong()
                            .color(color32(theme.colors.warning)),
                    );
                });
            ui.add_space(8.0);
        }
        Block::Unknown(span) => {
            ui.label(
                RichText::new(tavryne_fluxdoc::text(source, span))
                    .size(10.5)
                    .monospace()
                    .color(muted),
            );
        }
        Block::Row { .. } => {}
    }
}

fn kind_style(kind: Kind, theme: &Theme) -> (Color32, &'static str) {
    match kind {
        Kind::Note => (color32(theme.colors.info), "\u{2139}"),
        Kind::Tip => (color32(theme.colors.success), "\u{2713}"),
        Kind::Warn => (color32(theme.colors.warning), "\u{26a0}"),
        Kind::Danger => (color32(theme.colors.error), "\u{2717}"),
        Kind::Details => (color32(theme.colors.muted), "\u{25b8}"),
        Kind::Columns => (color32(theme.colors.accent_secondary), "\u{2637}"),
        Kind::Gallery => (color32(theme.colors.accent), "\u{25a3}"),
    }
}

fn image_label<'a>(source: &'a str, span: Span) -> &'a str {
    let text = tavryne_fluxdoc::text(source, span).trim();
    let args = tavryne_fluxdoc::args(source, span);
    tavryne_fluxdoc::arg(source, &args, "caption")
        .or_else(|| tavryne_fluxdoc::arg(source, &args, "src"))
        .unwrap_or_else(|| {
            args.first()
                .map(|(_, value)| tavryne_fluxdoc::text(source, *value))
                .unwrap_or(text)
        })
}

fn placeholder(ui: &mut Ui, theme: &Theme, icon: &str, label: &str) {
    Frame::new()
        .fill(color32(theme.colors.panel))
        .stroke(Stroke::new(1.0_f32, color32(theme.colors.border)))
        .inner_margin(Margin::symmetric(12, 14))
        .corner_radius(CornerRadius::same(4))
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(icon)
                        .size(22.0)
                        .color(color32(theme.colors.muted)),
                );
                if !label.trim().is_empty() {
                    ui.label(
                        RichText::new(label.trim())
                            .size(10.5)
                            .color(color32(theme.colors.muted)),
                    );
                }
            });
        });
    ui.add_space(8.0);
}

fn inline_paragraph(ui: &mut Ui, source: &str, theme: &Theme, size: f32) {
    let parsed = tavryne_fluxdoc::inline(source);
    if parsed.text.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if parsed.runs.is_empty() {
            ui.label(
                RichText::new(&parsed.text)
                    .size(size)
                    .color(color32(theme.colors.foreground)),
            );
            return;
        }
        for (range, marks) in &parsed.runs {
            let Some(segment) = parsed.text.get(range.clone()) else {
                continue;
            };
            if segment.is_empty() {
                continue;
            }
            ui.label(rich_for(segment, *marks, theme, size));
        }
    });
}

fn rich_for(text: &str, marks: Marks, theme: &Theme, size: f32) -> RichText {
    let mut rich = RichText::new(text).size(size);
    if let Some(color) = marks.color {
        rich = rich.color(Color32::from_rgb(
            ((color >> 16) & 0xff) as u8,
            ((color >> 8) & 0xff) as u8,
            (color & 0xff) as u8,
        ));
    } else if marks.code {
        rich = rich
            .monospace()
            .size(size - 1.0)
            .background_color(color32(theme.colors.panel2))
            .color(color32(theme.colors.warning));
    } else {
        rich = rich.color(color32(theme.colors.foreground));
    }
    if marks.bold {
        rich = rich.strong();
    }
    if marks.italic {
        rich = rich.italics();
    }
    if marks.strike {
        rich = rich.strikethrough();
    }
    if marks.mark {
        rich = rich.background_color(color32(theme.colors.selection));
    }
    if marks.kbd {
        rich = rich
            .monospace()
            .size(size - 1.0)
            .background_color(color32(theme.colors.panel2))
            .color(color32(theme.colors.foreground));
    }
    if marks.badge {
        rich = rich
            .size(size - 2.0)
            .background_color(color32(theme.colors.accent))
            .color(color32(theme.colors.background));
    }
    rich
}

fn render_table(
    ui: &mut Ui,
    doc: &Doc,
    source: &str,
    theme: &Theme,
    table_index: usize,
    rows: &[u32],
) {
    let Some(table) = doc.tables.get(table_index) else {
        return;
    };
    let border = color32(theme.colors.border);
    Frame::new()
        .fill(color32(theme.colors.panel))
        .stroke(Stroke::new(1.0_f32, border))
        .inner_margin(Margin::same(1))
        .show(ui, |ui| {
            Grid::new(("fluxdoc-table", table_index))
                .num_columns(table.cols.max(1))
                .spacing(Vec2::new(12.0, 5.0))
                .striped(true)
                .show(ui, |ui| {
                    for (row_number, index) in rows.iter().enumerate() {
                        let Some(Block::Row { line, .. }) = doc.blocks.get(*index as usize) else {
                            continue;
                        };
                        let cells = tavryne_fluxdoc::cells(source, *line, table.pipes);
                        let header = table.header && row_number == 0;
                        for column in 0..table.cols {
                            let text = cells
                                .get(column)
                                .map(|cell| tavryne_fluxdoc::text(source, *cell))
                                .unwrap_or("");
                            let parsed = tavryne_fluxdoc::inline(text);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                let mut rich = RichText::new(parsed.text)
                                    .size(BODY_SIZE - 1.0)
                                    .color(color32(if header {
                                        theme.colors.foreground
                                    } else {
                                        theme.colors.muted
                                    }));
                                if header {
                                    rich = rich.strong();
                                }
                                ui.label(rich);
                            });
                        }
                        ui.end_row();
                    }
                });
        });
    ui.add_space(8.0);
}

fn render_flow(ui: &mut Ui, flow: &tavryne_fluxdoc::flow::Flow, theme: &Theme) {
    if flow.nodes.is_empty() {
        return;
    }
    let (width, height) = flow.size;
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let available = ui.available_width().max(240.0);
    let scale = (available / width).min(1.6);
    let size = Vec2::new(width * scale, height * scale);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    let to_screen =
        |x: f32, y: f32| egui::Pos2::new(rect.left() + x * scale, rect.top() + y * scale);
    let line = color32(theme.colors.border);
    for edge in &flow.edges {
        let (Some(from), Some(to)) = (flow.nodes.get(edge.from), flow.nodes.get(edge.to)) else {
            continue;
        };
        let (fx, fy, fw, fh) = from.rect;
        let (tx, ty, tw, _th) = to.rect;
        let start = to_screen(fx + fw / 2.0, fy + fh);
        let end = to_screen(tx + tw / 2.0, ty);
        painter.line_segment([start, end], Stroke::new(1.2_f32, line));
        let direction = (end - start).normalized();
        let normal = Vec2::new(-direction.y, direction.x);
        let tip = end;
        let base = tip - direction * 7.0;
        painter.add(egui::Shape::convex_polygon(
            vec![tip, base + normal * 3.5, base - normal * 3.5],
            line,
            Stroke::NONE,
        ));
        if !edge.label.is_empty() {
            painter.text(
                start + (end - start) * 0.5 + normal * 8.0,
                Align2::CENTER_CENTER,
                &edge.label,
                FontId::proportional(9.0),
                color32(theme.colors.muted),
            );
        }
    }
    for node in &flow.nodes {
        let (x, y, w, h) = node.rect;
        let node_rect = egui::Rect::from_min_size(to_screen(x, y), Vec2::new(w * scale, h * scale));
        let fill = node
            .fill
            .map(|hex| {
                Color32::from_rgb(
                    ((hex >> 16) & 0xff) as u8,
                    ((hex >> 8) & 0xff) as u8,
                    (hex & 0xff) as u8,
                )
            })
            .unwrap_or_else(|| color32(theme.colors.panel2));
        let radius = match node.shape {
            tavryne_fluxdoc::flow::Shape::Round | tavryne_fluxdoc::flow::Shape::Pill => {
                node_rect.height() / 2.0
            }
            _ => 4.0,
        };
        painter.rect(
            node_rect,
            CornerRadius::same(radius as u8),
            fill,
            Stroke::new(1.0_f32, color32(theme.colors.accent_secondary)),
            egui::StrokeKind::Inside,
        );
        painter.text(
            node_rect.center(),
            Align2::CENTER_CENTER,
            &node.label,
            FontId::proportional(10.0),
            color32(theme.colors.foreground),
        );
    }
    ui.add_space(10.0);
}

/// The file extension this module can preview.
pub fn is_previewable(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "flux" | "md" | "markdown"
            )
        })
}
