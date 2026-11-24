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

/// Plus, used to stage a change.
pub fn plus(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.3 * rect.width() / 24.0, color);
    let center = p(rect, 12.0, 12.0);
    let radius = rect.width() * 6.0 / 24.0;
    painter.hline((center.x - radius)..=(center.x + radius), center.y, stroke);
    painter.vline(center.x, (center.y - radius)..=(center.y + radius), stroke);
}

/// Minus, used to unstage a change.
pub fn minus(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.3 * rect.width() / 24.0, color);
    let center = p(rect, 12.0, 12.0);
    let radius = rect.width() * 6.0 / 24.0;
    painter.hline((center.x - radius)..=(center.x + radius), center.y, stroke);
}

/// Check mark, used by the commit button and completed actions.
pub fn check(painter: &Painter, rect: Rect, color: Color32) {
    polyline(
        painter,
        rect,
        &[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)],
        color,
    );
}

/// Trash can, used to discard all changes.
pub fn trash(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.4 * rect.width() / 24.0, color);
    painter.hline(
        p(rect, 4.5, 7.0).x..=p(rect, 19.5, 7.0).x,
        p(rect, 4.5, 7.0).y,
        stroke,
    );
    painter.line_segment([p(rect, 9.0, 4.5), p(rect, 15.0, 4.5)], stroke);
    polyline(
        painter,
        rect,
        &[(6.5, 7.0), (7.5, 20.0), (16.5, 20.0), (17.5, 7.0)],
        color,
    );
    painter.line_segment([p(rect, 10.0, 10.0), p(rect, 10.5, 17.0)], stroke);
    painter.line_segment([p(rect, 14.0, 10.0), p(rect, 13.5, 17.0)], stroke);
}

/// Undo arrow, used to discard a single change.
pub fn undo(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
    let center = p(rect, 12.0, 12.5);
    let radius = rect.width() * 5.8 / 24.0;
    let points: Vec<Pos2> = (0..=16)
        .map(|step| {
            let angle = (-40.0 + step as f32 * 230.0 / 16.0).to_radians();
            Pos2::new(
                center.x + angle.cos() * radius,
                center.y + angle.sin() * radius,
            )
        })
        .collect();
    painter.add(Shape::line(points, stroke));
    polyline(
        painter,
        rect,
        &[(5.5, 6.5), (6.0, 12.0), (11.5, 11.0)],
        color,
    );
}

/// Clock with hands, used to open history.
pub fn history(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
    let center = p(rect, 12.0, 12.0);
    let radius = rect.width() * 8.0 / 24.0;
    painter.circle_stroke(center, radius, stroke);
    painter.line_segment([center, p(rect, 12.0, 7.0)], stroke);
    painter.line_segment([center, p(rect, 16.0, 13.5)], stroke);
}

/// Circular refresh arrow.
pub fn refresh(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
    let center = p(rect, 12.0, 12.0);
    let radius = rect.width() * 6.5 / 24.0;
    let points: Vec<Pos2> = (0..=18)
        .map(|step| {
            let angle = (-60.0 + step as f32 * 285.0 / 18.0).to_radians();
            Pos2::new(
                center.x + angle.cos() * radius,
                center.y + angle.sin() * radius,
            )
        })
        .collect();
    painter.add(Shape::line(points, stroke));
    polyline(
        painter,
        rect,
        &[(13.5, 3.5), (19.0, 6.0), (16.5, 11.0)],
        color,
    );
}

/// Tag outline, used for tags on graph commits.
pub fn tag(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.3 * rect.width() / 24.0, color);
    let points = vec![
        p(rect, 4.0, 4.0),
        p(rect, 13.0, 4.0),
        p(rect, 20.0, 11.0),
        p(rect, 11.0, 20.0),
        p(rect, 4.0, 13.0),
    ];
    painter.add(Shape::closed_line(points, stroke));
    painter.circle_filled(p(rect, 9.0, 9.0), rect.width() * 1.2 / 24.0, color);
}

/// Three dots for overflow menus.
pub fn ellipsis(painter: &Painter, rect: Rect, color: Color32) {
    let radius = (rect.width() * 1.35 / 24.0).max(0.8);
    for x in [6.0, 12.0, 18.0] {
        painter.circle_filled(p(rect, x, 12.0), radius, color);
    }
}

/// A small cross, used to clear search results.
pub fn close(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.5 * rect.width() / 24.0, color);
    painter.line_segment([p(rect, 7.0, 7.0), p(rect, 17.0, 17.0)], stroke);
    painter.line_segment([p(rect, 17.0, 7.0), p(rect, 7.0, 17.0)], stroke);
}

/// Four-point sparkle with a smaller companion: the agent workspace.
pub fn agent(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
    let star = |cx: f32, cy: f32, r: f32| {
        [
            p(rect, cx, cy - r),
            p(rect, cx + r * 0.28, cy - r * 0.28),
            p(rect, cx + r, cy),
            p(rect, cx + r * 0.28, cy + r * 0.28),
            p(rect, cx, cy + r),
            p(rect, cx - r * 0.28, cy + r * 0.28),
            p(rect, cx - r, cy),
            p(rect, cx - r * 0.28, cy - r * 0.28),
            p(rect, cx, cy - r),
        ]
    };
    painter.add(Shape::line(star(10.5, 9.5, 6.2).to_vec(), stroke));
    painter.add(Shape::line(star(18.0, 17.0, 3.0).to_vec(), stroke));
}

/// Four rounded squares: the extensions marketplace.
pub fn extensions(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.5 * rect.width() / 24.0, color);
    for (x, y) in [(5.0, 5.0), (14.0, 5.0), (5.0, 14.0), (14.0, 14.0)] {
        painter.rect_stroke(
            Rect::from_min_max(p(rect, x, y), p(rect, x + 5.0, y + 5.0)),
            CornerRadius::same(1),
            stroke,
            StrokeKind::Middle,
        );
    }
}

/// An open book: rendered documents and guides.
pub fn book(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
    polyline(
        painter,
        rect,
        &[
            (4.0, 5.0),
            (4.0, 19.0),
            (11.0, 21.0),
            (12.0, 20.0),
            (13.0, 21.0),
            (20.0, 19.0),
            (20.0, 5.0),
            (13.0, 7.0),
            (12.0, 8.0),
            (11.0, 7.0),
            (4.0, 5.0),
        ],
        color,
    );
    let _ = stroke;
    polyline(painter, rect, &[(12.0, 8.0), (12.0, 20.0)], color);
}
