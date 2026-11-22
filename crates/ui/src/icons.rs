//! Shape-drawn chrome icons.
//!
//! Every icon uses the reference's 24-unit view box and 1.7-unit stroke. The
//! paths are the same silhouettes as `hero-editor/icons.svg`; egui tessellates
//! them directly, so there is no SVG, raster or icon-font dependency.

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

fn p(rect: Rect, x: f32, y: f32) -> Pos2 {
    Pos2::new(
        rect.min.x + rect.width() * x / 24.0,
        rect.min.y + rect.height() * y / 24.0,
    )
}

fn stroke(rect: Rect, color: Color32) -> Stroke {
    Stroke::new(1.7 * rect.width() / 24.0, color)
}

fn polyline(painter: &Painter, rect: Rect, points: &[(f32, f32)], color: Color32) {
    let points: Vec<Pos2> = points.iter().map(|&(x, y)| p(rect, x, y)).collect();
    painter.add(Shape::line(points, stroke(rect, color)));
}

/// Document with a folded corner and two text lines.
pub fn files(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
    // Rounded rectangle body with the top-right corner replaced by the fold.
    let body = [
        p(rect, 14.0, 3.0),
        p(rect, 7.0, 3.0),
        p(rect, 5.0, 5.0),
        p(rect, 5.0, 19.0),
        p(rect, 7.0, 21.0),
        p(rect, 17.0, 21.0),
        p(rect, 19.0, 19.0),
        p(rect, 19.0, 8.0),
        p(rect, 14.0, 3.0),
    ];
    painter.add(Shape::line(body.to_vec(), stroke));
    polyline(
        painter,
        rect,
        &[(14.0, 3.0), (14.0, 8.0), (19.0, 8.0)],
        color,
    );
    polyline(painter, rect, &[(9.0, 13.0), (15.0, 13.0)], color);
    polyline(painter, rect, &[(9.0, 17.0), (13.0, 17.0)], color);
}

/// Circle and diagonal handle.
pub fn search(painter: &Painter, rect: Rect, color: Color32) {
    painter.circle_stroke(
        p(rect, 11.0, 11.0),
        rect.width() * 6.5 / 24.0,
        stroke(rect, color),
    );
    polyline(painter, rect, &[(16.0, 16.0), (20.5, 20.5)], color);
}

/// Three nodes and two connectors.
pub fn git(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
    let radius = rect.width() * 2.5 / 24.0;
    for (x, y) in [(6.0, 6.0), (6.0, 18.0), (18.0, 8.0)] {
        painter.circle_stroke(p(rect, x, y), radius, stroke);
    }
    polyline(painter, rect, &[(6.0, 8.5), (6.0, 15.5)], color);
    polyline(
        painter,
        rect,
        &[(8.5, 6.0), (13.0, 6.0), (16.0, 9.0), (16.0, 9.5)],
        color,
    );
}

/// Filled play triangle.
pub fn play(painter: &Painter, rect: Rect, color: Color32) {
    painter.add(Shape::convex_polygon(
        vec![p(rect, 7.0, 4.5), p(rect, 7.0, 19.5), p(rect, 19.0, 12.0)],
        color,
        Stroke::NONE,
    ));
}

/// Gear: centre circle plus eight rounded teeth.
pub fn settings(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
    let center = p(rect, 12.0, 12.0);
    painter.circle_stroke(center, rect.width() * 3.0 / 24.0, stroke);
    let inner = rect.width() * 4.6 / 24.0;
    let outer = rect.width() * 6.4 / 24.0;
    for step in 0..8 {
        let angle = step as f32 * std::f32::consts::TAU / 8.0;
        painter.line_segment(
            [
                Pos2::new(
                    center.x + angle.cos() * inner,
                    center.y + angle.sin() * inner,
                ),
                Pos2::new(
                    center.x + angle.cos() * outer,
                    center.y + angle.sin() * outer,
                ),
            ],
            stroke,
        );
    }
}

/// Chevron-down; closed folders rotate it by -90° around the view-box centre.
pub fn chevron(painter: &Painter, rect: Rect, color: Color32, open: bool) {
    let raw = [(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)];
    let points: Vec<Pos2> = if open {
        raw.iter().map(|&(x, y)| p(rect, x, y)).collect()
    } else {
        let center = p(rect, 12.0, 12.0);
        raw.iter()
            .map(|&(x, y)| {
                let point = p(rect, x, y);
                let dx = point.x - center.x;
                let dy = point.y - center.y;
                Pos2::new(center.x + dy, center.y - dx)
            })
            .collect()
    };
    painter.add(Shape::line(points, stroke(rect, color)));
}

/// Terminal window with a prompt chevron and a line.
#[allow(dead_code)]
pub fn terminal(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_stroke(
        Rect::from_min_max(p(rect, 3.0, 4.0), p(rect, 21.0, 20.0)),
        CornerRadius::same(2),
        stroke(rect, color),
        StrokeKind::Inside,
    );
    polyline(
        painter,
        rect,
        &[(7.0, 9.0), (10.0, 12.0), (7.0, 15.0)],
        color,
    );
    polyline(painter, rect, &[(13.0, 15.0), (17.0, 15.0)], color);
}

/// 7 × 9 outline used before file names in the explorer.
pub fn file_glyph(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_stroke(
        rect,
        CornerRadius::same(1),
        Stroke::new(1.0_f32, color),
        StrokeKind::Inside,
    );
}

/// The Tavryne mark: three orange arcs orbiting a hexagonal core.
pub fn logo(painter: &Painter, rect: Rect) {
    let radius = CornerRadius::same((rect.width() * 0.22).round() as u8);
    painter.rect_filled(rect, radius, Color32::from_rgb(0x18, 0x19, 0x1b));
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, Color32::from_rgb(0x2c, 0x2e, 0x33)),
        StrokeKind::Inside,
    );

    let center = rect.center();
    let orbit = rect.width() * 26.0 / 64.0;
    let band = (rect.width() * 6.4 / 64.0).max(1.6);
    arc(
        painter,
        center,
        orbit,
        -96.0,
        4.0,
        band,
        Color32::from_rgb(0xff, 0xb3, 0x6b),
    );
    arc(
        painter,
        center,
        orbit,
        24.0,
        124.0,
        band,
        Color32::from_rgb(0xf4, 0x76, 0x1f),
    );
    arc(
        painter,
        center,
        orbit,
        144.0,
        244.0,
        band,
        Color32::from_rgb(0xc9, 0x4d, 0x0e),
    );

    let outer = rect.width() * 7.0 / 64.0;
    let inner = rect.width() * 3.1 / 64.0;
    painter.add(Shape::convex_polygon(
        hexagon(center, outer),
        Color32::from_rgb(0xff, 0xd9, 0xa8),
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        hexagon(center, inner),
        Color32::from_rgb(0x18, 0x19, 0x1b),
        Stroke::NONE,
    ));
}

fn arc(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    start: f32,
    end: f32,
    width: f32,
    color: Color32,
) {
    const SEGMENTS: usize = 20;
    let points = (0..=SEGMENTS)
        .map(|step| {
            let t = step as f32 / SEGMENTS as f32;
            let angle = (start + (end - start) * t).to_radians();
            Pos2::new(
                center.x + angle.cos() * radius,
                center.y + angle.sin() * radius,
            )
        })
        .collect();
    painter.add(Shape::line(points, Stroke::new(width, color)));
}

fn hexagon(center: Pos2, radius: f32) -> Vec<Pos2> {
    (0..6)
        .map(|step| {
            let angle = (-90.0 + 60.0 * step as f32).to_radians();
            Pos2::new(
                center.x + angle.cos() * radius,
                center.y + angle.sin() * radius,
            )
        })
        .collect()
}

/// Layout template: an outer window with a left sidebar and a bottom panel.
pub fn layout(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
    let body = Rect::from_min_max(p(rect, 3.0, 4.0), p(rect, 21.0, 20.0));
    painter.rect_stroke(body, CornerRadius::same(1), stroke, StrokeKind::Inside);
    let split = body.left() + body.width() * 0.38;
    painter.vline(split, body.y_range(), stroke);
    painter.hline(
        split..=body.right(),
        body.top() + body.height() * 0.66,
        stroke,
    );
}

/// Secondary pane: a window with the right column marked.
pub fn sidebar_right(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
    let body = Rect::from_min_max(p(rect, 3.0, 4.0), p(rect, 21.0, 20.0));
    painter.rect_stroke(body, CornerRadius::same(1), stroke, StrokeKind::Inside);
    painter.vline(body.left() + body.width() * 0.66, body.y_range(), stroke);
}

/// Back navigation: a shaft with a left chevron.
pub fn arrow_left(painter: &Painter, rect: Rect, color: Color32) {
    painter.line_segment(
        [p(rect, 20.0, 12.0), p(rect, 6.0, 12.0)],
        stroke(rect, color),
    );
    polyline(
        painter,
        rect,
        &[(11.0, 6.5), (5.0, 12.0), (11.0, 17.5)],
        color,
    );
}

/// Forward navigation: a shaft with a right chevron.
pub fn arrow_right(painter: &Painter, rect: Rect, color: Color32) {
    painter.line_segment(
        [p(rect, 4.0, 12.0), p(rect, 18.0, 12.0)],
        stroke(rect, color),
    );
    polyline(
        painter,
        rect,
        &[(13.0, 6.5), (19.0, 12.0), (13.0, 17.5)],
        color,
    );
}

/// Primary sidebar: a window with the left column marked.
pub fn sidebar(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
    let body = Rect::from_min_max(p(rect, 3.0, 4.0), p(rect, 21.0, 20.0));
    painter.rect_stroke(body, CornerRadius::same(1), stroke, StrokeKind::Inside);
    painter.vline(body.left() + body.width() * 0.34, body.y_range(), stroke);
}

/// Bottom panel: a window with the lower strip marked.
pub fn panel(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
    let body = Rect::from_min_max(p(rect, 3.0, 4.0), p(rect, 21.0, 20.0));
    painter.rect_stroke(body, CornerRadius::same(1), stroke, StrokeKind::Inside);
    painter.hline(body.x_range(), body.top() + body.height() * 0.66, stroke);
}
