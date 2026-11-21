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
