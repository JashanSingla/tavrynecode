//! Shape-drawn file icons for the Explorer and other file lists.
//!
//! Icons are tessellated from a handful of paths on a 24-unit grid, so adding
//! them costs no image assets, no icon font and no extra dependency. Colours
//! follow the familiar editor convention (orange Rust, blue Markdown, …) while
//! the filename itself keeps its Git status colour.

use std::path::Path;

use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

const RUST: Color32 = Color32::from_rgb(0xe8, 0xa3, 0x3d);
const ORANGE: Color32 = Color32::from_rgb(0xe8, 0xa3, 0x3d);
const BLUE: Color32 = Color32::from_rgb(0x51, 0x9a, 0xba);
const SKY: Color32 = Color32::from_rgb(0x4f, 0xc1, 0xff);
const RED: Color32 = Color32::from_rgb(0xe0, 0x6c, 0x75);
const YELLOW: Color32 = Color32::from_rgb(0xd4, 0xb4, 0x4a);
const GREEN: Color32 = Color32::from_rgb(0x89, 0xd1, 0x85);
const PURPLE: Color32 = Color32::from_rgb(0xc5, 0x86, 0xc0);
const GREY: Color32 = Color32::from_rgb(0x9a, 0xa0, 0xa6);
const TEAL: Color32 = Color32::from_rgb(0x4e, 0xc9, 0xb0);

/// The icon shown before a filename.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileIcon {
    Rust,
    Toml,
    Config,
    Markdown,
    Readme,
    Changelog,
    Contributing,
    License,
    Security,
    Document,
    GitIgnore,
    Lock,
    Image,
    Json,
    JavaScript,
    TypeScript,
    Html,
    Css,
    Shell,
    Python,
    Yaml,
    Archive,
    Generic,
}

/// Pick an icon from a path's final component.
pub fn for_path(path: &Path) -> FileIcon {
    FileIcon::for_path(path)
}

/// Pick an icon from a filename or a full path string.
pub fn for_name(name: &str) -> FileIcon {
    FileIcon::for_name(name)
}

impl FileIcon {
    /// Pick an icon from a path's final component.
    pub fn for_path(path: &Path) -> Self {
        path.file_name()
            .and_then(|name| name.to_str())
            .map(Self::for_name)
            .unwrap_or(Self::Generic)
    }

    /// Pick an icon from a filename or a full path string.
    pub fn for_name(name: &str) -> Self {
        let lower = name.to_ascii_lowercase();
        match lower.as_str() {
            ".gitignore" | ".gitattributes" | ".gitmodules" | ".gitkeep" => Self::GitIgnore,
            "cargo.lock" | "package-lock.json" | "pnpm-lock.yaml" | "yarn.lock" => Self::Lock,
            "cargo.toml" => Self::Toml,
            "pyproject.toml" | "requirements.txt" => Self::Python,
            "tsconfig.json" => Self::TypeScript,
            ".editorconfig"
            | "deny.toml"
            | "rust-toolchain"
            | "rust-toolchain.toml"
            | "rustfmt.toml"
            | "clippy.toml"
            | "makefile"
            | "dockerfile"
            | "justfile"
            | "procfile"
            | ".env" => Self::Config,
            "readme" | "readme.md" | "readme.txt" => Self::Readme,
            "changelog" | "changelog.md" | "changes.md" | "history.md" => Self::Changelog,
            "contributing" | "contributing.md" => Self::Contributing,
            "license" | "license.md" | "license.txt" | "copying" => Self::License,
            "security" | "security.md" | "install" | "install.md" => Self::Security,
            "plan.md" | "session.md" | "welcome.md" | "notes.md" | "todo.md" => Self::Document,
            _ => Self::for_extension(lower.rsplit_once('.').map_or("", |(_, ext)| ext)),
        }
    }

    fn for_extension(extension: &str) -> Self {
        match extension {
            "rs" => Self::Rust,
            "toml" | "ini" | "cfg" | "conf" | "env" => Self::Toml,
            "md" | "markdown" => Self::Markdown,
            "json" | "jsonc" => Self::Json,
            "js" | "mjs" | "cjs" | "jsx" => Self::JavaScript,
            "ts" | "tsx" => Self::TypeScript,
            "html" | "htm" => Self::Html,
            "css" | "scss" | "sass" | "less" => Self::Css,
            "sh" | "bash" | "zsh" | "fish" => Self::Shell,
            "py" | "pyw" => Self::Python,
            "yml" | "yaml" => Self::Yaml,
            "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "ico" | "bmp" | "tif" | "tiff" => {
                Self::Image
            }
            "zip" | "tar" | "gz" | "xz" | "7z" | "rar" | "bz2" => Self::Archive,
            "lock" => Self::Lock,
            "txt" | "log" | "pdf" => Self::Document,
            _ => Self::Generic,
        }
    }

    fn color(self) -> Color32 {
        match self {
            Self::Rust => RUST,
            Self::Toml => ORANGE,
            Self::Config => GREY,
            Self::Markdown => BLUE,
            Self::Readme => SKY,
            Self::Changelog => ORANGE,
            Self::Contributing => RED,
            Self::License => YELLOW,
            Self::Security => BLUE,
            Self::Document => SKY,
            Self::GitIgnore => ORANGE,
            Self::Lock => GREY,
            Self::Image => PURPLE,
            Self::Json => YELLOW,
            Self::JavaScript => YELLOW,
            Self::TypeScript => BLUE,
            Self::Html => RED,
            Self::Css => BLUE,
            Self::Shell => GREEN,
            Self::Python => TEAL,
            Self::Yaml => GREY,
            Self::Archive => ORANGE,
            Self::Generic => GREY,
        }
    }
}

/// Draw a file icon centred in `rect`.
pub fn draw(painter: &Painter, rect: Rect, icon: FileIcon) {
    let color = icon.color();
    match icon {
        FileIcon::Rust | FileIcon::Toml | FileIcon::Config => gear(painter, rect, color),
        FileIcon::GitIgnore => diamond(painter, rect, color),
        FileIcon::Lock => list(painter, rect, color),
        FileIcon::Readme | FileIcon::Changelog => info(painter, rect, color),
        FileIcon::Contributing | FileIcon::License => person(painter, rect, color),
        FileIcon::Security => shield(painter, rect, color),
        FileIcon::Document => arrow(painter, rect, color),
        FileIcon::Image => picture(painter, rect, color),
        FileIcon::Json => text(painter, rect, color, "{}"),
        FileIcon::JavaScript => text(painter, rect, color, "JS"),
        FileIcon::TypeScript => text(painter, rect, color, "TS"),
        FileIcon::Html => angles(painter, rect, color),
        FileIcon::Css => hash(painter, rect, color),
        FileIcon::Shell => terminal(painter, rect, color),
        FileIcon::Python => text(painter, rect, color, "PY"),
        FileIcon::Yaml => text(painter, rect, color, "Y"),
        FileIcon::Archive => archive(painter, rect, color),
        FileIcon::Markdown | FileIcon::Generic => document(painter, rect, color),
    }
}

/// Draw a folder. `open` folds the lid back slightly.
pub fn folder(painter: &Painter, rect: Rect, color: Color32, open: bool) {
    let stroke = stroke(rect, color);
    let body: Vec<Pos2> = if open {
        vec![
            p(rect, 3.0, 8.0),
            p(rect, 21.0, 8.0),
            p(rect, 19.0, 20.0),
            p(rect, 3.0, 20.0),
            p(rect, 3.0, 8.0),
        ]
    } else {
        vec![
            p(rect, 3.0, 7.0),
            p(rect, 9.0, 7.0),
            p(rect, 11.0, 9.0),
            p(rect, 21.0, 9.0),
            p(rect, 21.0, 19.0),
            p(rect, 3.0, 19.0),
            p(rect, 3.0, 7.0),
        ]
    };
    painter.add(Shape::convex_polygon(
        body,
        color.gamma_multiply(0.16),
        stroke,
    ));
    if !open {
        polyline(painter, rect, &[(3.0, 9.0), (21.0, 9.0)], color);
    }
}

fn p(rect: Rect, x: f32, y: f32) -> Pos2 {
    Pos2::new(
        rect.min.x + rect.width() * x / 24.0,
        rect.min.y + rect.height() * y / 24.0,
    )
}

fn stroke(rect: Rect, color: Color32) -> Stroke {
    Stroke::new((1.6 * rect.width() / 24.0).max(1.0), color)
}

fn polyline(painter: &Painter, rect: Rect, points: &[(f32, f32)], color: Color32) {
    let points: Vec<Pos2> = points.iter().map(|&(x, y)| p(rect, x, y)).collect();
    painter.add(Shape::line(points, stroke(rect, color)));
}

fn gear(painter: &Painter, rect: Rect, color: Color32) {
    let center = p(rect, 12.0, 12.0);
    let stroke = stroke(rect, color);
    painter.circle_stroke(center, rect.width() * 2.2 / 24.0, stroke);
    let inner = rect.width() * 4.2 / 24.0;
    let outer = rect.width() * 6.3 / 24.0;
    for step in 0..6 {
        let angle = step as f32 * std::f32::consts::TAU / 6.0;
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

fn diamond(painter: &Painter, rect: Rect, color: Color32) {
    polyline(
        painter,
        rect,
        &[
            (12.0, 3.0),
            (21.0, 12.0),
            (12.0, 21.0),
            (3.0, 12.0),
            (12.0, 3.0),
        ],
        color,
    );
    painter.circle_filled(p(rect, 12.0, 12.0), rect.width() * 1.3 / 24.0, color);
}

fn list(painter: &Painter, rect: Rect, color: Color32) {
    for y in [7.0, 12.0, 17.0] {
        painter.circle_filled(p(rect, 5.0, y), rect.width() * 1.1 / 24.0, color);
        polyline(painter, rect, &[(8.0, y), (19.0, y)], color);
    }
}

fn info(painter: &Painter, rect: Rect, color: Color32) {
    painter.circle_stroke(
        p(rect, 12.0, 12.0),
        rect.width() * 8.0 / 24.0,
        stroke(rect, color),
    );
    painter.circle_filled(p(rect, 12.0, 8.0), rect.width() * 1.2 / 24.0, color);
    polyline(painter, rect, &[(12.0, 11.0), (12.0, 16.5)], color);
}

fn person(painter: &Painter, rect: Rect, color: Color32) {
    painter.circle_filled(p(rect, 12.0, 8.0), rect.width() * 3.0 / 24.0, color);
    polyline(
        painter,
        rect,
        &[
            (5.0, 20.0),
            (6.5, 15.0),
            (9.0, 13.0),
            (15.0, 13.0),
            (17.5, 15.0),
            (19.0, 20.0),
        ],
        color,
    );
}

fn shield(painter: &Painter, rect: Rect, color: Color32) {
    let points = [
        p(rect, 12.0, 3.0),
        p(rect, 19.0, 6.0),
        p(rect, 18.0, 13.0),
        p(rect, 12.0, 21.0),
        p(rect, 6.0, 13.0),
        p(rect, 5.0, 6.0),
    ];
    painter.add(Shape::convex_polygon(
        points.to_vec(),
        color.gamma_multiply(0.22),
        stroke(rect, color),
    ));
    polyline(
        painter,
        rect,
        &[(8.5, 11.5), (11.0, 14.0), (16.0, 9.0)],
        color,
    );
}

fn arrow(painter: &Painter, rect: Rect, color: Color32) {
    polyline(painter, rect, &[(12.0, 4.0), (12.0, 16.0)], color);
    polyline(
        painter,
        rect,
        &[(8.0, 12.0), (12.0, 16.0), (16.0, 12.0)],
        color,
    );
    polyline(painter, rect, &[(7.0, 20.0), (17.0, 20.0)], color);
}

fn picture(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_stroke(
        Rect::from_min_max(p(rect, 3.0, 5.0), p(rect, 21.0, 19.0)),
        CornerRadius::same(2),
        stroke(rect, color),
        StrokeKind::Inside,
    );
    painter.circle_stroke(
        p(rect, 8.5, 9.5),
        rect.width() * 1.4 / 24.0,
        stroke(rect, color),
    );
    polyline(
        painter,
        rect,
        &[
            (4.0, 17.0),
            (9.0, 12.0),
            (13.0, 16.0),
            (16.0, 13.0),
            (20.0, 17.0),
        ],
        color,
    );
}

fn text(painter: &Painter, rect: Rect, color: Color32, label: &str) {
    let size = if label.len() > 1 {
        rect.width() * 0.52
    } else {
        rect.width() * 0.68
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::monospace(size),
        color,
    );
}

fn angles(painter: &Painter, rect: Rect, color: Color32) {
    polyline(
        painter,
        rect,
        &[(9.0, 7.0), (4.0, 12.0), (9.0, 17.0)],
        color,
    );
    polyline(
        painter,
        rect,
        &[(15.0, 7.0), (20.0, 12.0), (15.0, 17.0)],
        color,
    );
}

fn hash(painter: &Painter, rect: Rect, color: Color32) {
    polyline(painter, rect, &[(9.0, 4.0), (7.0, 20.0)], color);
    polyline(painter, rect, &[(17.0, 4.0), (15.0, 20.0)], color);
    polyline(painter, rect, &[(4.0, 9.0), (20.0, 9.0)], color);
    polyline(painter, rect, &[(4.0, 15.0), (20.0, 15.0)], color);
}

fn terminal(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_stroke(
        Rect::from_min_max(p(rect, 3.0, 5.0), p(rect, 21.0, 19.0)),
        CornerRadius::same(2),
        stroke(rect, color),
        StrokeKind::Inside,
    );
    polyline(
        painter,
        rect,
        &[(7.0, 9.0), (11.0, 12.0), (7.0, 15.0)],
        color,
    );
    polyline(painter, rect, &[(13.0, 15.0), (17.0, 15.0)], color);
}

fn archive(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_stroke(
        Rect::from_min_max(p(rect, 4.0, 4.0), p(rect, 20.0, 20.0)),
        CornerRadius::same(2),
        stroke(rect, color),
        StrokeKind::Inside,
    );
    polyline(painter, rect, &[(4.0, 9.0), (20.0, 9.0)], color);
    polyline(painter, rect, &[(12.0, 9.0), (12.0, 15.0)], color);
    polyline(
        painter,
        rect,
        &[(10.0, 13.0), (12.0, 15.0), (14.0, 13.0)],
        color,
    );
}

fn document(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = stroke(rect, color);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_project_files_to_distinct_icons() {
        assert_eq!(FileIcon::for_name("main.rs"), FileIcon::Rust);
        assert_eq!(FileIcon::for_name("Cargo.toml"), FileIcon::Toml);
        assert_eq!(FileIcon::for_name("Cargo.lock"), FileIcon::Lock);
        assert_eq!(FileIcon::for_name(".gitignore"), FileIcon::GitIgnore);
        assert_eq!(FileIcon::for_name(".editorconfig"), FileIcon::Config);
        assert_eq!(FileIcon::for_name("README.md"), FileIcon::Readme);
        assert_eq!(FileIcon::for_name("CHANGELOG.md"), FileIcon::Changelog);
        assert_eq!(
            FileIcon::for_name("CONTRIBUTING.md"),
            FileIcon::Contributing
        );
        assert_eq!(FileIcon::for_name("LICENSE"), FileIcon::License);
        assert_eq!(FileIcon::for_name("SECURITY.md"), FileIcon::Security);
        assert_eq!(FileIcon::for_name("plan.md"), FileIcon::Document);
        assert_eq!(FileIcon::for_name("welcome.md"), FileIcon::Document);
        assert_eq!(FileIcon::for_name("notes.txt"), FileIcon::Document);
        assert_eq!(FileIcon::for_name("app.tsx"), FileIcon::TypeScript);
        assert_eq!(FileIcon::for_name("app.js"), FileIcon::JavaScript);
        assert_eq!(FileIcon::for_name("index.html"), FileIcon::Html);
        assert_eq!(FileIcon::for_name("style.css"), FileIcon::Css);
        assert_eq!(FileIcon::for_name("script.sh"), FileIcon::Shell);
        assert_eq!(FileIcon::for_name("model.py"), FileIcon::Python);
        assert_eq!(FileIcon::for_name("data.yaml"), FileIcon::Yaml);
        assert_eq!(FileIcon::for_name("bundle.zip"), FileIcon::Archive);
        assert_eq!(FileIcon::for_name("logo.svg"), FileIcon::Image);
        assert_eq!(FileIcon::for_name("unknown.zzz"), FileIcon::Generic);
    }
}
