//! Procedural animated backgrounds, drawn directly into an [`egui::Painter`].
//!
//! The twelve scenes are ported from FluxCode's canvas backdrop: gradients,
//! layered silhouettes, weather particles and a few sky objects. Nothing here
//! touches application state or the filesystem; callers own a [`Background`],
//! advance its clock each frame and pass the time to [`paint`].
//!
//! All placement is deterministic. Per-particle randomness comes from a tiny
//! integer hash and an LCG seeded by the scene and layer index, so two frames
//! at the same time always draw the same picture and previews are stable.

use std::f32::consts::TAU;

use egui::{Align2, Color32, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2};
use tavryne_theme::Theme;

/// Upper bounds that keep a scene inside a predictable frame budget.
const SNOW_CAP: u32 = 120;
const RAIN_CAP: u32 = 90;
const STAR_CAP: u32 = 64;

// ---------------------------------------------------------------------------
// Scene selection
// ---------------------------------------------------------------------------

/// One of the twelve built-in animated backgrounds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum Scene {
    Sky,
    Ocean,
    Mountains,
    Aurora,
    Forest,
    River,
    Beach,
    Desert,
    Anime,
    Rain,
    Snow,
    Space,
}

impl Scene {
    /// Every scene, in the order shown by the picker.
    pub const ALL: [Scene; 12] = [
        Scene::Sky,
        Scene::Ocean,
        Scene::Mountains,
        Scene::Aurora,
        Scene::Forest,
        Scene::River,
        Scene::Beach,
        Scene::Desert,
        Scene::Anime,
        Scene::Rain,
        Scene::Snow,
        Scene::Space,
    ];

    /// Stable identifier stored in configuration files.
    pub fn id(self) -> &'static str {
        match self {
            Scene::Sky => "sky",
            Scene::Ocean => "ocean",
            Scene::Mountains => "mountains",
            Scene::Aurora => "aurora",
            Scene::Forest => "forest",
            Scene::River => "river",
            Scene::Beach => "beach",
            Scene::Desert => "desert",
            Scene::Anime => "anime",
            Scene::Rain => "rain",
            Scene::Snow => "snow",
            Scene::Space => "space",
        }
    }

    /// Human-readable name shown on chips and previews.
    pub fn label(self) -> &'static str {
        match self {
            Scene::Sky => "Clouds",
            Scene::Ocean => "Ocean",
            Scene::Mountains => "Mountains",
            Scene::Aurora => "Aurora",
            Scene::Forest => "Forest",
            Scene::River => "Lake",
            Scene::Beach => "Beach",
            Scene::Desert => "Dunes",
            Scene::Anime => "City",
            Scene::Rain => "Rain",
            Scene::Snow => "Snow",
            Scene::Space => "Galaxy",
        }
    }

    /// Parse an identifier previously returned by [`Scene::id`].
    pub fn from_id(id: &str) -> Option<Scene> {
        Scene::ALL.into_iter().find(|scene| scene.id() == id)
    }
}

// ---------------------------------------------------------------------------
// Background state
// ---------------------------------------------------------------------------

/// Persistent backdrop configuration plus its animation clock.
#[derive(Clone, Copy, Debug)]
pub struct Background {
    /// The scene currently being drawn.
    pub scene: Scene,
    /// Whether the scene advances with [`Background::advance`].
    pub animate: bool,
    /// Extra darkening in `0.0..=1.0`, applied after the scene.
    pub dim: f32,
    clock: f32,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            scene: Scene::Sky,
            animate: true,
            dim: 0.0,
            clock: 0.0,
        }
    }
}

impl Background {
    /// Switch scenes and restart the local clock.
    pub fn set_scene(&mut self, scene: Scene) {
        self.scene = scene;
        self.clock = 0.0;
    }

    /// The currently selected scene.
    pub fn scene(&self) -> Scene {
        self.scene
    }

    /// Advance the clock by a frame delta.
    ///
    /// Paused backgrounds ignore the delta. The clock wraps once an hour so
    /// long-running sessions keep enough float precision for smooth motion.
    pub fn advance(&mut self, dt: f32) {
        if !self.animate || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.clock = (self.clock + dt).rem_euclid(3600.0);
    }

    /// Time to hand to [`paint`]. A paused background is frozen at zero.
    pub fn time(&self) -> f32 {
        if self.animate { self.clock } else { 0.0 }
    }
}

// ---------------------------------------------------------------------------
// Colour helpers and palettes
// ---------------------------------------------------------------------------

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    )
}

fn alpha(color: Color32, a: f32) -> Color32 {
    let a = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

/// Push a colour away from its luma, used by aurora curtains and nebulae.
fn vivid(color: Color32, k: f32) -> Color32 {
    let luma =
        0.299 * f32::from(color.r()) + 0.587 * f32::from(color.g()) + 0.114 * f32::from(color.b());
    let boost = |v: u8| (luma + (f32::from(v) - luma) * k).clamp(0.0, 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(
        boost(color.r()),
        boost(color.g()),
        boost(color.b()),
        color.a(),
    )
}

/// A self-contained colour set. The editor theme only supplies the picker's
/// accent; every scene reads from its own palette so previews never depend on
/// the active theme.
#[derive(Clone, Copy)]
struct Palette {
    ink: Color32,
    top: Color32,
    mid: Color32,
    low: Color32,
    glow: Color32,
    far: Color32,
    hill: Color32,
    near: Color32,
    light: Color32,
    cool: Color32,
    green: Color32,
    accent: Color32,
}

fn palette(scene: Scene) -> Palette {
    match scene {
        // Dusk clouds: indigo sky, rose horizon, warm afterglow.
        Scene::Sky => Palette {
            ink: rgb(0x0B0E1A),
            top: rgb(0x1B2550),
            mid: rgb(0x4A3E7A),
            low: rgb(0xB36A8C),
            glow: rgb(0xF2A97E),
            far: rgb(0x2A2F55),
            hill: rgb(0x171A30),
            near: rgb(0x0A0C18),
            light: rgb(0xFFF4E6),
            cool: rgb(0x6D8DFF),
            green: rgb(0x65C995),
            accent: rgb(0x9875FF),
        },
        // Moonlit ocean.
        Scene::Ocean => Palette {
            ink: rgb(0x050912),
            top: rgb(0x0B1B3A),
            mid: rgb(0x12325A),
            low: rgb(0x1E5378),
            glow: rgb(0x7FC8E8),
            far: rgb(0x0E2542),
            hill: rgb(0x091627),
            near: rgb(0x040810),
            light: rgb(0xE8F6FF),
            cool: rgb(0x3F8FB8),
            green: rgb(0x65C9A8),
            accent: rgb(0x6FB7FF),
        },
        // Foggy blue-grey mountains.
        Scene::Mountains => Palette {
            ink: rgb(0x0C1018),
            top: rgb(0x24354B),
            mid: rgb(0x3E5770),
            low: rgb(0x7C93A8),
            glow: rgb(0xC9D8E6),
            far: rgb(0x2E4356),
            hill: rgb(0x1B2A38),
            near: rgb(0x0E161E),
            light: rgb(0xF0F5FA),
            cool: rgb(0x6D8DA8),
            green: rgb(0x8FBF9F),
            accent: rgb(0x98B8D8),
        },
        // Green aurora over a frozen ridge.
        Scene::Aurora => Palette {
            ink: rgb(0x040A14),
            top: rgb(0x0A2030),
            mid: rgb(0x0E3540),
            low: rgb(0x1C5A55),
            glow: rgb(0x5CFFB0),
            far: rgb(0x0B2A2E),
            hill: rgb(0x081C20),
            near: rgb(0x030B0D),
            light: rgb(0xEAFFF6),
            cool: rgb(0x40C8D8),
            green: rgb(0x38E8A0),
            accent: rgb(0x9875FF),
        },
        // Pine forest at night with fireflies.
        Scene::Forest => Palette {
            ink: rgb(0x050B09),
            top: rgb(0x0E241A),
            mid: rgb(0x1A3D2A),
            low: rgb(0x2D5A3C),
            glow: rgb(0xFFD27A),
            far: rgb(0x102A1E),
            hill: rgb(0x16301F),
            near: rgb(0x07120B),
            light: rgb(0xF4FFE8),
            cool: rgb(0x4FA8A0),
            green: rgb(0x7FE08C),
            accent: rgb(0xB8F07A),
        },
        // Lake between hills, warm sun on the water.
        Scene::River => Palette {
            ink: rgb(0x071018),
            top: rgb(0x1A3A50),
            mid: rgb(0x2E6070),
            low: rgb(0x6FA8A8),
            glow: rgb(0xFFD9A0),
            far: rgb(0x1B3F4A),
            hill: rgb(0x204A47),
            near: rgb(0x08161A),
            light: rgb(0xFFF2DC),
            cool: rgb(0x7FD0D8),
            green: rgb(0x7FD8B0),
            accent: rgb(0x7ADFFF),
        },
        // Sunset beach.
        Scene::Beach => Palette {
            ink: rgb(0x141024),
            top: rgb(0x38245A),
            mid: rgb(0x8C3D6A),
            low: rgb(0xE07A5F),
            glow: rgb(0xFFC46B),
            far: rgb(0x4A2A5A),
            hill: rgb(0x5A3350),
            near: rgb(0x3A2318),
            light: rgb(0xFFF0D0),
            cool: rgb(0x5F9FC8),
            green: rgb(0x7FCB9A),
            accent: rgb(0xFF9E7A),
        },
        // Dunes under a low sun.
        Scene::Desert => Palette {
            ink: rgb(0x1A1010),
            top: rgb(0x40261C),
            mid: rgb(0x7A4A2A),
            low: rgb(0xC98A4A),
            glow: rgb(0xFFD98A),
            far: rgb(0x5A3320),
            hill: rgb(0x6B4426),
            near: rgb(0x2A1A12),
            light: rgb(0xFFF6E0),
            cool: rgb(0x9AA8C0),
            green: rgb(0xB8B07A),
            accent: rgb(0xFFCF8A),
        },
        // Neon city at night.
        Scene::Anime => Palette {
            ink: rgb(0x070A14),
            top: rgb(0x131A3A),
            mid: rgb(0x2A2B5E),
            low: rgb(0x5A3E80),
            glow: rgb(0xFF7AD9),
            far: rgb(0x1A1C40),
            hill: rgb(0x17142C),
            near: rgb(0x090C18),
            light: rgb(0xF4F0FF),
            cool: rgb(0x55D8FF),
            green: rgb(0x7FFFC0),
            accent: rgb(0xFF7AD9),
        },
        // Cold rain over pines.
        Scene::Rain => Palette {
            ink: rgb(0x080B10),
            top: rgb(0x1A2028),
            mid: rgb(0x2E3946),
            low: rgb(0x505F70),
            glow: rgb(0xA8C4E0),
            far: rgb(0x252E3A),
            hill: rgb(0x1A222C),
            near: rgb(0x05080C),
            light: rgb(0xE8F0FA),
            cool: rgb(0x7FA0C0),
            green: rgb(0x7FBF9F),
            accent: rgb(0x8FB8E0),
        },
        // Pale snowfield.
        Scene::Snow => Palette {
            ink: rgb(0x0A1018),
            top: rgb(0x2A3A50),
            mid: rgb(0x536A80),
            low: rgb(0x9FB4C6),
            glow: rgb(0xE8F6FF),
            far: rgb(0x44586C),
            hill: rgb(0x40566B),
            near: rgb(0x1A2634),
            light: rgb(0xFFFFFF),
            cool: rgb(0xA8D0E8),
            green: rgb(0xA8D8C0),
            accent: rgb(0xCFE8FF),
        },
        // Galaxy with a ringed planet.
        Scene::Space => Palette {
            ink: rgb(0x03030A),
            top: rgb(0x0B0820),
            mid: rgb(0x241A4A),
            low: rgb(0x4A2E70),
            glow: rgb(0xB07AFF),
            far: rgb(0x181038),
            hill: rgb(0x120C28),
            near: rgb(0x050410),
            light: rgb(0xFFFFFF),
            cool: rgb(0x6DA8FF),
            green: rgb(0x65E0C0),
            accent: rgb(0xC792EA),
        },
    }
}

// ---------------------------------------------------------------------------
// Deterministic randomness
// ---------------------------------------------------------------------------

/// Small linear congruential generator with an xorshift scramble.
///
/// Used where a sequence matters (buildings left-to-right, nebula blobs).
/// Per-index placement uses [`hash`] so adding a particle never reshuffles the
/// ones before it.
#[derive(Clone, Copy)]
struct Lcg(u32);

impl Lcg {
    fn seeded(scene: Scene, layer: u32) -> Self {
        let seed = (scene as u32)
            .wrapping_mul(0x9E37_79B9)
            .wrapping_add(layer.wrapping_mul(0x85EB_CA6B))
            .wrapping_add(0x51ED_270B);
        // A zero state would produce a degenerate sequence; the constant keeps
        // every scene's stream alive.
        Self(seed | 1)
    }

    fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let mut x = self.0;
        x ^= x >> 16;
        x = x.wrapping_mul(0x7FEB_352D);
        x ^= x >> 15;
        (x >> 8) as f32 / 16_777_216.0
    }
}

/// Stable hash in `0.0..1.0` for a particle index and layer seed.
fn hash(i: u32, seed: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ seed.wrapping_mul(0x85EB_CA6B) ^ 0x68E3_1DA4;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0xFFFF) as f32 / 65_535.0
}

fn sway(t: f32, period: f32, phase: f32) -> f32 {
    if period.abs() < 0.0001 {
        return 0.0;
    }
    (t / period * TAU + phase).sin()
}

// ---------------------------------------------------------------------------
// Particle placement (shared by the renderer and the tests)
// ---------------------------------------------------------------------------

fn snow_positions(rect: Rect, time: f32, count: u32) -> Vec<Pos2> {
    let n = count.min(SNOW_CAP);
    let mut out = Vec::with_capacity(n as usize);
    for i in 0..n {
        let speed = 0.025 + 0.03 * hash(i, 1);
        let y = (hash(i, 2) + time * speed).rem_euclid(1.0);
        let drift = 0.01 * sway(time, 4.0 + 3.0 * hash(i, 4), hash(i, 5) * TAU);
        let x = (hash(i, 3) + drift).rem_euclid(1.0);
        out.push(Pos2::new(
            rect.left() + x * rect.width(),
            rect.top() + y * rect.height(),
        ));
    }
    out
}

fn rain_positions(rect: Rect, time: f32, count: u32) -> Vec<Pos2> {
    let n = count.min(RAIN_CAP);
    let mut out = Vec::with_capacity(n as usize);
    for i in 0..n {
        let speed = 0.9 + 0.5 * hash(i, 1);
        let y = (hash(i, 2) + time * speed).rem_euclid(1.0);
        let x = (hash(i, 3) - 0.02 * y).rem_euclid(1.0);
        out.push(Pos2::new(
            rect.left() + x * rect.width(),
            rect.top() + y * rect.height(),
        ));
    }
    out
}

// ---------------------------------------------------------------------------
// Public painting entry point
// ---------------------------------------------------------------------------

/// Draw `state.scene` over `rect`.
///
/// `time` is the scene clock in seconds (use [`Background::time`]). When
/// `state.animate` is false the scene is rendered as a still frame at zero.
/// `overlay` is painted last as a translucent scrim; pass
/// [`Color32::TRANSPARENT`] to leave the scene untouched.
pub fn paint(painter: &Painter, rect: Rect, state: &Background, time: f32, overlay: Color32) {
    // Also rejects NaN sizes: a zero-size widget must be a no-op, not a panic.
    if !(rect.width() >= 1.0 && rect.height() >= 1.0) {
        return;
    }

    let time = if state.animate && time.is_finite() {
        time.rem_euclid(3600.0)
    } else {
        0.0
    };
    let density = ((rect.width() * rect.height()) / (1400.0 * 900.0)).clamp(0.25, 1.8);
    let canvas = Canvas {
        painter,
        rect,
        t: time,
        pal: palette(state.scene),
        scene: state.scene,
        density,
    };
    canvas.draw();

    let dim = state.dim.clamp(0.0, 1.0);
    if dim > 0.0 {
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha((dim * 210.0) as u8));
    }
    if overlay.a() > 0 {
        painter.rect_filled(rect, 0.0, overlay);
    }
}

/// Responsive grid of live scene previews for Settings → Appearance.
///
/// Cards lay themselves out five-to-a-row and shrink to fit narrow panels. The
/// selection is stored as a [`Scene::id`] string; a final "None" card clears it
/// by storing `"none"`.
///
/// Returns `true` when the selected scene changed.
pub fn scene_grid(ui: &mut egui::Ui, scene: &mut String, theme: &Theme) -> bool {
    const GAP: f32 = 10.0;
    const LABEL_HEIGHT: f32 = 24.0;
    const RADIUS: f32 = 8.0;
    const NONE: &str = "none";

    let accent = crate::util::color32(theme.colors.accent);
    let foreground = crate::util::color32(theme.colors.foreground);
    let muted = crate::util::color32(theme.colors.muted);
    let border = crate::util::color32(theme.colors.border);
    let panel2 = crate::util::color32(theme.colors.panel2);
    let editor = crate::util::color32(theme.colors.editor);
    let checker = crate::util::color32_alpha(theme.colors.panel2, 90);

    let available = ui.available_width().max(120.0);
    let cols = ((available + GAP) / 145.0).floor().clamp(2.0, 5.0) as usize;
    let card_width = (available - GAP * cols.saturating_sub(1) as f32) / cols as f32;
    let preview_height = card_width * 0.56;
    let card_height = preview_height + LABEL_HEIGHT;

    let total = Scene::ALL.len() + 1;
    let rows = total.div_ceil(cols);

    let previous_spacing = ui.spacing().item_spacing;
    ui.spacing_mut().item_spacing = Vec2::new(GAP, 0.0);

    let mut changed = false;

    for row in 0..rows {
        ui.horizontal(|ui| {
            for column in 0..cols {
                let index = row * cols + column;
                if index >= total {
                    break;
                }

                let none = index == Scene::ALL.len();
                let (label, selected, id) = if none {
                    ("None", scene.as_str() == NONE, NONE.to_string())
                } else {
                    let value = Scene::ALL[index];
                    (
                        value.label(),
                        scene.as_str() == value.id(),
                        value.id().to_string(),
                    )
                };

                let (card, response) =
                    ui.allocate_exact_size(Vec2::new(card_width, card_height), Sense::click());
                let response = response.on_hover_text(label);
                if !ui.is_rect_visible(card) {
                    continue;
                }

                let preview = Rect::from_min_max(
                    Pos2::new(card.left() + 1.0, card.top() + 1.0),
                    Pos2::new(card.right() - 1.0, card.top() + preview_height),
                );
                let label_rect = Rect::from_min_max(
                    Pos2::new(card.left(), card.top() + preview_height),
                    card.max,
                );
                let painter = ui.painter();

                painter.rect_filled(card, RADIUS, panel2);
                if none {
                    // Flat editor tint plus a checkerboard reads as "no image".
                    painter.rect_filled(preview, 0.0, editor);
                    let cell = (preview_height / 4.0).max(7.0);
                    let mut y = preview.top();
                    let mut band = 0usize;
                    while y < preview.bottom() {
                        let mut x = preview.left() + if band % 2 == 0 { 0.0 } else { cell };
                        while x < preview.right() {
                            let square = Rect::from_min_max(
                                Pos2::new(x, y),
                                Pos2::new(
                                    (x + cell).min(preview.right()),
                                    (y + cell).min(preview.bottom()),
                                ),
                            );
                            painter.rect_filled(square, 0.0, checker);
                            x += cell * 2.0;
                        }
                        y += cell;
                        band += 1;
                    }
                } else {
                    let value = Scene::ALL[index];
                    let still = Background {
                        scene: value,
                        animate: false,
                        dim: 0.0,
                        clock: 0.0,
                    };
                    let preview_painter = painter.with_clip_rect(preview);
                    paint(&preview_painter, preview, &still, 0.0, Color32::TRANSPARENT);
                }

                painter.text(
                    label_rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    crate::design::ui(11.5),
                    if selected { foreground } else { muted },
                );

                let (thickness, color) = if selected {
                    (1.5_f32, accent)
                } else if response.hovered() {
                    (1.0_f32, muted)
                } else {
                    (1.0_f32, border)
                };
                painter.rect_stroke(
                    card,
                    RADIUS,
                    Stroke::new(thickness, color),
                    StrokeKind::Inside,
                );

                if response.clicked() && !selected {
                    *scene = id;
                    changed = true;
                }
            }
        });
        if row + 1 < rows {
            ui.add_space(GAP);
        }
    }

    ui.spacing_mut().item_spacing = previous_spacing;
    changed
}

// ---------------------------------------------------------------------------
// Canvas
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ridge {
    Smooth,
    Peaks,
    Pines,
}

struct Canvas<'a> {
    painter: &'a Painter,
    rect: Rect,
    t: f32,
    pal: Palette,
    scene: Scene,
    density: f32,
}

impl Canvas<'_> {
    fn draw(&self) {
        match self.scene {
            Scene::Sky => self.scene_sky(),
            Scene::Ocean => self.scene_ocean(),
            Scene::Mountains => self.scene_mountains(),
            Scene::Aurora => self.scene_aurora(),
            Scene::Forest => self.scene_forest(),
            Scene::River => self.scene_river(),
            Scene::Beach => self.scene_beach(),
            Scene::Desert => self.scene_desert(),
            Scene::Anime => self.scene_anime(),
            Scene::Rain => self.scene_rain(),
            Scene::Snow => self.scene_snow(),
            Scene::Space => self.scene_space(),
        }
    }

    // -- layout and primitive helpers --------------------------------------

    fn width(&self) -> f32 {
        self.rect.width()
    }

    fn height(&self) -> f32 {
        self.rect.height()
    }

    /// Seed for one scene layer, combining the scene id with the layer index.
    fn seed(&self, layer: u32) -> u32 {
        (self.scene as u32)
            .wrapping_mul(0x9E37_79B9)
            .wrapping_add(layer.wrapping_mul(0x85EB_CA6B))
            .wrapping_add(0x51ED_270B)
    }

    /// Scaled particle count, always at least three.
    fn n(&self, base: f32) -> u32 {
        (base * self.density).round().max(3.0) as u32
    }

    fn fill(&self, rect: Rect, color: Color32) {
        if rect.width() <= 0.0
            || rect.height() <= 0.0
            || color.a() == 0
            || !self.rect.intersects(rect)
        {
            return;
        }
        self.painter.rect_filled(rect, 0.0, color);
    }

    fn round(&self, rect: Rect, radius: f32, color: Color32) {
        if rect.width() <= 0.0
            || rect.height() <= 0.0
            || color.a() == 0
            || !self.rect.intersects(rect)
        {
            return;
        }
        self.painter.rect_filled(rect, radius, color);
    }

    /// Soft ellipse used for clouds, glows and nebulae.
    fn blob(&self, cx: f32, cy: f32, w: f32, h: f32, color: Color32) {
        if w <= 0.1 || h <= 0.1 || color.a() == 0 {
            return;
        }
        let bounds = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(w, h));
        if !self.rect.intersects(bounds) {
            return;
        }
        self.painter.add(Shape::ellipse_filled(
            Pos2::new(cx, cy),
            Vec2::new(w * 0.5, h * 0.5),
            color,
        ));
    }

    /// Vertical gradient drawn as a single vertex-coloured mesh.
    fn grad(&self, from: f32, to: f32, stops: &[(f32, Color32)]) {
        let top = self.rect.top() + self.height() * from;
        let bottom = self.rect.top() + self.height() * to;
        if bottom.partial_cmp(&top) != Some(std::cmp::Ordering::Greater) {
            return;
        }
        if stops.len() < 2 {
            if let Some(&(_, color)) = stops.first() {
                self.fill(
                    Rect::from_min_max(
                        Pos2::new(self.rect.left(), top),
                        Pos2::new(self.rect.right(), bottom),
                    ),
                    color,
                );
            }
            return;
        }

        let mut mesh = Mesh::default();
        for &(position, color) in stops {
            let y = top + (bottom - top) * position.clamp(0.0, 1.0);
            let index = mesh.vertices.len() as u32;
            mesh.colored_vertex(Pos2::new(self.rect.left(), y), color);
            mesh.colored_vertex(Pos2::new(self.rect.right(), y), color);
            if index >= 2 {
                mesh.add_triangle(index - 2, index - 1, index);
                mesh.add_triangle(index - 1, index + 1, index);
            }
        }
        self.painter.add(Shape::mesh(mesh));
    }

    fn glow(&self, cx: f32, cy: f32, w: f32, h: f32, color: Color32, a: f32) {
        for layer in 0..3 {
            let expand = 1.0 + layer as f32 * 0.8;
            self.blob(cx, cy, w * expand, h * expand, alpha(color, a / expand));
        }
    }

    fn disc(&self, cx: f32, cy: f32, r: f32, color: Color32, halo: f32) {
        if r <= 0.5 {
            return;
        }
        self.glow(cx, cy, r * 3.2, r * 3.2, color, halo);
        let bounds = Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(r * 2.0));
        if !self.rect.intersects(bounds) {
            return;
        }
        self.painter
            .circle_filled(Pos2::new(cx, cy), r, alpha(color, 0.94));
        self.blob(
            cx + r * 0.35,
            cy + r * 0.35,
            r * 1.3,
            r * 1.3,
            alpha(self.pal.ink, 0.12),
        );
    }

    fn mist(&self, from: f32, to: f32, color: Color32, a: f32) {
        self.grad(
            from,
            to,
            &[
                (0.0, alpha(color, 0.0)),
                (0.6, alpha(color, a)),
                (1.0, alpha(color, 0.0)),
            ],
        );
    }

    fn fog(&self, y: f32, color: Color32, a: f32, speed: f32, seed: u32) {
        let span = self.width() * 1.5;
        for i in 0..4u32 {
            let x = self.rect.left()
                + (hash(i, seed) * span + self.t * speed * self.width() * 0.01).rem_euclid(span)
                - self.width() * 0.25;
            let bw = self.width() * (0.35 + 0.3 * hash(i, seed.wrapping_add(1)));
            let bh = self.height() * (0.035 + 0.03 * hash(i, seed.wrapping_add(2)));
            let yy = self.rect.top()
                + self.height() * (y + 0.02 * (hash(i, seed.wrapping_add(3)) - 0.5));
            self.blob(x, yy, bw, bh, alpha(color, a));
        }
    }

    // -- sky objects -------------------------------------------------------

    fn stars(&self, count: f32, bottom: f32, seed: u32) {
        let bottom = bottom.clamp(0.01, 1.0);
        let n = self.n(count).min(STAR_CAP);
        for i in 0..n {
            let sx = hash(i, seed);
            let sy = hash(i, seed.wrapping_add(1)).powf(1.3) * bottom;
            let r = 0.7 + hash(i, seed.wrapping_add(2)).powi(3) * 1.8;
            let twinkle = 0.6
                + 0.4
                    * sway(
                        self.t,
                        2.2 + hash(i, seed.wrapping_add(3)) * 5.0,
                        hash(i, seed.wrapping_add(4)) * TAU,
                    );
            let a = (1.0 - sy / bottom).powf(0.7)
                * twinkle
                * (0.35 + 0.6 * hash(i, seed.wrapping_add(5)));
            self.painter.circle_filled(
                Pos2::new(
                    self.rect.left() + sx * self.width(),
                    self.rect.top() + sy * self.height(),
                ),
                r * 0.5,
                alpha(self.pal.light, a),
            );
        }
    }

    fn meteor(&self, every: f32, seed: u32) {
        if every <= 0.0 || self.t < 0.0 {
            return;
        }
        let step = self.t / every;
        let index = step.floor();
        let local = step - index;
        if local > 0.1 {
            return;
        }
        let progress = local / 0.1;
        let key = index as u32;
        let sx = 0.25 + 0.65 * hash(key, seed.wrapping_add(1));
        let sy = 0.05 + 0.25 * hash(key, seed.wrapping_add(2));
        let (dx, dy) = (-0.22, 0.12);
        for d in 0..14u32 {
            let q = progress - d as f32 * 0.02;
            if !(0.0..=1.0).contains(&q) {
                continue;
            }
            let a = (1.0 - d as f32 / 14.0) * (1.0 - progress).min(progress * 5.0).min(1.0);
            if a <= 0.0 {
                continue;
            }
            let pos = Pos2::new(
                self.rect.left() + self.width() * (sx + dx * q),
                self.rect.top() + self.height() * (sy + dy * q),
            );
            let r = 2.2 - d as f32 * 0.1;
            self.painter
                .circle_filled(pos, (r * 0.5).max(0.2), alpha(self.pal.light, a));
        }
    }

    // -- clouds ------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn cloud(&self, cx: f32, cy: f32, size: f32, shade: Color32, lit: Color32, a: f32, seed: u32) {
        if size <= 0.1 {
            return;
        }
        let bounds = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(size * 4.0, size * 2.6));
        if !self.rect.intersects(bounds) {
            return;
        }

        let n = 7u32;
        for i in 0..n {
            let dx = (i as f32 / (n - 1) as f32 - 0.5) * 2.0 + (hash(i, seed) - 0.5) * 0.25;
            let lift = 1.0 - dx.abs().powf(1.5);
            let r = size * (0.45 + 0.35 * hash(i, seed.wrapping_add(1))) * (0.55 + 0.45 * lift);
            let x = cx + dx * size * 1.7;
            let y = cy - size * 0.35 * lift - r * 0.15 * hash(i, seed.wrapping_add(2));
            self.blob(x, y + r * 0.3, r * 3.2, r * 1.5, alpha(shade, a * 0.8));
        }
        for i in 0..n {
            let dx = (i as f32 / (n - 1) as f32 - 0.5) * 1.8
                + (hash(i, seed.wrapping_add(9)) - 0.5) * 0.25;
            let lift = 1.0 - dx.abs().powf(1.5);
            let r = size * (0.32 + 0.3 * hash(i, seed.wrapping_add(10))) * (0.55 + 0.45 * lift);
            let x = cx + dx * size * 1.6;
            let y = cy - size * 0.42 * lift - r * 0.25;
            self.blob(x, y, r * 2.6, r * 1.05, alpha(lit, a * 0.55));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn bank(
        &self,
        y: f32,
        size: f32,
        count: u32,
        shade: Color32,
        lit: Color32,
        a: f32,
        drift: f32,
        seed: u32,
    ) {
        let count = count.clamp(1, 6);
        for i in 0..count {
            let base = (i as f32 + 0.5 + (hash(i, seed) - 0.5) * 0.6) / count as f32;
            let x = (base + self.t * drift).rem_euclid(1.2) - 0.1;
            let s = size * (0.75 + 0.5 * hash(i, seed.wrapping_add(1))) * self.height();
            let yy = self.rect.top()
                + self.height() * (y + 0.04 * (hash(i, seed.wrapping_add(2)) - 0.5));
            self.cloud(
                self.rect.left() + x * self.width(),
                yy,
                s,
                shade,
                lit,
                a,
                seed.wrapping_add(i.wrapping_mul(31)),
            );
        }
    }

    // -- terrain -----------------------------------------------------------

    fn profile(kind: Ridge, xf: f32, seed: u32) -> f32 {
        let phase = |k: u32| hash(seed, k) * TAU;
        match kind {
            Ridge::Smooth => {
                let v = 0.55 * (xf * TAU * 1.1 + phase(1)).sin()
                    + 0.3 * (xf * TAU * 2.7 + phase(2)).sin()
                    + 0.15 * (xf * TAU * 6.3 + phase(3)).sin();
                0.5 + 0.5 * v
            }
            Ridge::Peaks => {
                let r = |f: f32, k: u32| 1.0 - (xf * TAU * f + phase(k)).sin().abs();
                let v = 0.6 * r(1.2, 1) + 0.28 * r(2.9, 2) + 0.12 * r(7.3, 3);
                v.clamp(0.0, 1.0).powf(1.15)
            }
            Ridge::Pines => {
                let ground = 0.2 * Self::profile(Ridge::Smooth, xf, seed.wrapping_add(7));
                let spacing = 0.016;
                let index = (xf / spacing).floor() as i32;
                let mut tree = 0.0f32;
                for k in index - 1..=index + 1 {
                    let key = (k + 10_000) as u32;
                    let cx = (k as f32 + 0.5 + (hash(key, seed) - 0.5) * 0.7) * spacing;
                    let th = 0.45 + 0.55 * hash(key, seed.wrapping_add(1));
                    let half = spacing * (0.42 + 0.25 * th);
                    let d = (xf - cx).abs();
                    if d < half {
                        tree = tree.max(th * (1.0 - d / half));
                    }
                }
                ground + 0.8 * tree
            }
        }
    }

    /// Filled silhouette. `drift` shifts the periodic profile sideways for
    /// cheap parallax; pine silhouettes stay put so their tree edges do not
    /// jump at the wrap point.
    fn ridge(&self, kind: Ridge, base: f32, amp: f32, seed: u32, color: Color32, drift: f32) {
        let step = match kind {
            Ridge::Pines => (self.width() / 420.0).max(1.5),
            _ => (self.width() / 100.0).max(2.0),
        };
        let n = ((self.width() / step).ceil() as usize + 1).clamp(2, 460);
        let shift = if kind == Ridge::Pines { 0.0 } else { drift };
        let bottom = self.rect.bottom();
        let mut mesh = Mesh::default();
        for i in 0..=n {
            let xf = i as f32 / n as f32;
            let sample = (xf + shift).rem_euclid(1.0);
            let top =
                self.rect.top() + self.height() * (base - amp * Self::profile(kind, sample, seed));
            let x = self.rect.left() + xf * self.width();
            let index = mesh.vertices.len() as u32;
            mesh.colored_vertex(Pos2::new(x, top), color);
            mesh.colored_vertex(Pos2::new(x, bottom), color);
            if index >= 2 {
                mesh.add_triangle(index - 2, index - 1, index);
                mesh.add_triangle(index - 1, index + 1, index);
            }
        }
        self.painter.add(Shape::mesh(mesh));
    }

    /// Shoreline with a moving surf line.
    fn shore(&self, sand: Color32, foam: Color32) {
        let n = ((self.width() / 3.0).ceil() as usize + 1).clamp(2, 280);
        let mut mesh = Mesh::default();
        let mut foam_points = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let xf = i as f32 / n as f32;
            let y = 0.80
                + 0.014 * (xf * TAU * 1.7 + self.t * 0.55).sin()
                + 0.006 * (xf * TAU * 5.3 - self.t * 0.9).sin();
            let x = self.rect.left() + xf * self.width();
            let top = self.rect.top() + self.height() * y;
            foam_points.push(Pos2::new(x, top));
            let index = mesh.vertices.len() as u32;
            mesh.colored_vertex(Pos2::new(x, top), sand);
            mesh.colored_vertex(
                Pos2::new(x, self.rect.bottom()),
                mix(sand, self.pal.ink, 0.45),
            );
            if index >= 2 {
                mesh.add_triangle(index - 2, index - 1, index);
                mesh.add_triangle(index - 1, index + 1, index);
            }
        }
        self.painter.add(Shape::mesh(mesh));
        self.painter.add(Shape::line(
            foam_points,
            Stroke::new(1.4_f32, alpha(foam, 0.45)),
        ));
    }

    // -- water -------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn water(
        &self,
        top: f32,
        upper: Color32,
        lower: Color32,
        light: Color32,
        light_x: f32,
        sheen: f32,
    ) {
        self.grad(top, 1.0, &[(0.0, upper), (1.0, lower)]);
        let y0 = self.rect.top() + self.height() * top;
        let depth = self.height() * (1.0 - top);

        let columns = self.n(26.0).min(36);
        for k in 0..columns {
            let f = k as f32 / columns as f32;
            let y = y0 + depth * f.powf(1.7);
            let wide = self.width()
                * (0.03 + 0.16 * f)
                * (0.55 + 0.45 * sway(self.t, 2.4 + hash(k, 3) * 2.0, hash(k, 4) * TAU));
            let x = self.rect.left()
                + self.width() * light_x
                + self.width() * 0.012 * sway(self.t, 6.0, k as f32)
                - wide * 0.5;
            let hh = 1.2 + 2.2 * f;
            self.round(
                Rect::from_min_size(Pos2::new(x, y), Vec2::new(wide, hh)),
                hh * 0.5,
                alpha(light, sheen * (0.95 - 0.6 * f)),
            );
        }

        let rows = self.n(14.0).min(18);
        for row in 0..rows {
            let f = (row as f32 + 0.5) / rows as f32;
            let y = y0 + depth * f.powf(1.5);
            for dash in 0..3u32 {
                let len = self.width() * (0.02 + 0.06 * f) * (0.5 + hash(row * 7 + dash, 11));
                let speed = 0.004 + 0.01 * f;
                let direction = if row % 2 == 0 { 1.0 } else { -0.7 };
                let x = self.rect.left()
                    + (hash(row * 7 + dash, 12) + self.t * speed * direction).rem_euclid(1.0)
                        * self.width();
                self.round(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(len, 1.0 + f)),
                    1.0,
                    alpha(light, 0.07 + 0.05 * f),
                );
            }
        }
    }

    // -- particles and lights ---------------------------------------------

    fn fall(&self, count: u32, snow: bool, color: Color32, seed: u32) {
        if snow {
            for (i, point) in snow_positions(self.rect, self.t, count)
                .into_iter()
                .enumerate()
            {
                let i = i as u32;
                let r = 1.2 + 2.4 * hash(i, seed.wrapping_add(5));
                let a = 0.35 + 0.4 * hash(i, seed.wrapping_add(6));
                self.painter.circle_filled(point, r * 0.5, alpha(color, a));
            }
        } else {
            for (i, point) in rain_positions(self.rect, self.t, count)
                .into_iter()
                .enumerate()
            {
                let i = i as u32;
                let len = 8.0 + 14.0 * hash(i, seed.wrapping_add(5));
                let tail = Pos2::new(point.x - len * 0.18, point.y + len);
                self.painter
                    .line_segment([point, tail], Stroke::new(1.0_f32, alpha(color, 0.28)));
            }
        }
    }

    fn sparks(&self, count: u32, from: f32, to: f32, color: Color32, seed: u32) {
        let n = self.n(count as f32).min(40);
        for i in 0..n {
            let xf = hash(i, seed)
                + 0.03
                    * sway(
                        self.t,
                        9.0 + 6.0 * hash(i, seed.wrapping_add(1)),
                        hash(i, seed.wrapping_add(2)) * TAU,
                    );
            let yf = from
                + (to - from) * hash(i, seed.wrapping_add(3))
                + 0.02
                    * sway(
                        self.t,
                        7.0 + 5.0 * hash(i, seed.wrapping_add(4)),
                        hash(i, seed.wrapping_add(5)) * TAU,
                    );
            let pulse = (0.5
                + 0.5
                    * sway(
                        self.t,
                        2.5 + 3.0 * hash(i, seed.wrapping_add(6)),
                        hash(i, seed.wrapping_add(7)) * TAU,
                    ))
            .powi(2);
            if pulse <= 0.01 {
                continue;
            }
            let x = self.rect.left() + xf.rem_euclid(1.0) * self.width();
            let y = self.rect.top() + yf * self.height();
            self.glow(x, y, 7.0, 7.0, color, 0.55 * pulse);
            self.painter
                .circle_filled(Pos2::new(x, y), 1.0, alpha(self.pal.light, 0.8 * pulse));
        }
    }

    // -- city --------------------------------------------------------------

    fn city(&self, base: f32, tall: f32, color: Color32, windows: bool, seed: u32) {
        let unit = (self.width() / 1400.0).clamp(0.25, 1.4);
        let mut rng = Lcg::seeded(self.scene, seed);
        let mut x = 0.0f32;
        let mut index = 0u32;
        while x < self.width() && index < 120 {
            let building_w = (26.0 + 64.0 * rng.next_f32()) * unit;
            let building_h = self.height() * tall * (0.3 + 0.7 * rng.next_f32().powf(1.3));
            let top = self.rect.top() + self.height() * base - building_h;
            self.fill(
                Rect::from_min_size(
                    Pos2::new(self.rect.left() + x, top),
                    Vec2::new(building_w + 0.5, self.rect.bottom() - top),
                ),
                color,
            );

            if windows && unit > 0.35 {
                let cols = (((building_w - 6.0) / 9.0).floor().max(0.0) as u32).min(8);
                let rows = (((building_h - 8.0) / 12.0).floor().max(0.0) as u32).min(24);
                for row in 0..rows {
                    for col in 0..cols {
                        let id = index * 4099 + row * 131 + col;
                        let period = 7.0 + 16.0 * hash(id, seed.wrapping_add(2));
                        let slot =
                            (self.t / period + hash(id, seed.wrapping_add(3))).floor() as u32;
                        if hash(id, slot.wrapping_add(seed)) > 0.74 {
                            let window = mix(self.pal.glow, self.pal.light, 0.45);
                            self.fill(
                                Rect::from_min_size(
                                    Pos2::new(
                                        self.rect.left() + x + 4.0 + col as f32 * 9.0,
                                        top + 6.0 + row as f32 * 12.0,
                                    ),
                                    Vec2::new(4.0, 6.0),
                                ),
                                alpha(window, 0.5),
                            );
                        }
                    }
                }
            }

            if windows && hash(index, seed.wrapping_add(4)) > 0.82 {
                let on = sway(self.t, 2.2, index as f32) > 0.4;
                self.painter.circle_filled(
                    Pos2::new(self.rect.left() + x + building_w * 0.5, top - 4.0),
                    1.5,
                    alpha(self.pal.accent, if on { 0.9 } else { 0.15 }),
                );
            }

            x += building_w + 2.0 * unit;
            index += 1;
        }
    }

    // -- aurora ------------------------------------------------------------

    fn aurora_ribbons(&self, seed: u32) {
        let step = (self.width() / 80.0).max(4.0);
        let n = ((self.width() / step).ceil() as usize + 1).clamp(2, 180);
        let accent = vivid(self.pal.accent, 1.8);
        for curtain in 0..2u32 {
            let offset = f32::from(curtain as u8) * 1.9 + hash(seed, curtain) * 0.4;
            let base = vivid(
                if curtain == 0 {
                    self.pal.green
                } else {
                    self.pal.cool
                },
                2.1,
            );
            let mut mesh = Mesh::default();
            for i in 0..=n {
                let xf = i as f32 / n as f32;
                let wave = 0.5 * (xf * TAU * 1.1 + self.t * 0.11 + offset).sin()
                    + 0.3 * (xf * TAU * 2.8 - self.t * 0.19 + offset).sin()
                    + 0.2 * (xf * TAU * 6.1 + self.t * 0.33).sin();
                let top = 0.10 + 0.07 * wave + f32::from(curtain as u8) * 0.06;
                let len = 0.20 + 0.08 * (xf * TAU * 2.1 + self.t * 0.17 + offset).sin();
                let on =
                    (0.5 + 0.5 * (xf * TAU * 3.4 - self.t * 0.25 + offset * 2.0).sin()).powf(1.5);
                let blend =
                    (0.25 + 0.25 * (xf * TAU * 0.7 + self.t * 0.04 + offset).sin()).clamp(0.0, 1.0);
                let color = mix(base, accent, blend);
                let y0 = self.rect.top() + self.height() * top;
                let hh = self.height() * len.max(0.02);
                let al = 0.12 + 0.4 * on;
                let x = self.rect.left() + xf * self.width();
                let index = mesh.vertices.len() as u32;
                mesh.colored_vertex(Pos2::new(x, y0), alpha(color, 0.0));
                mesh.colored_vertex(Pos2::new(x, y0 + hh), alpha(color, al));
                if index >= 2 {
                    mesh.add_triangle(index - 2, index - 1, index);
                    mesh.add_triangle(index - 1, index + 1, index);
                }
            }
            self.painter.add(Shape::mesh(mesh));
        }
    }

    // ---------------------------------------------------------------------
    // Scenes
    // ---------------------------------------------------------------------

    fn scene_sky(&self) {
        let p = self.pal;
        let s = self.seed(1);
        self.grad(
            0.0,
            1.0,
            &[
                (0.0, p.ink),
                (0.30, p.top),
                (0.55, p.mid),
                (0.70, p.low),
                (0.86, mix(p.low, p.ink, 0.5)),
                (1.0, p.ink),
            ],
        );
        self.stars(40.0, 0.5, s.wrapping_add(1));
        self.meteor(13.0, s.wrapping_add(2));

        let cx = self.rect.center().x;
        let cy = self.rect.top() + self.height() * 0.68;
        self.glow(
            cx,
            cy,
            self.width() * 0.5 * (1.0 + 0.04 * sway(self.t, 14.0, 0.0)),
            self.height() * 0.14,
            p.glow,
            0.22,
        );

        let shade = mix(p.mid, p.ink, 0.35);
        let lit = mix(p.low, p.glow, 0.45);
        self.bank(
            0.16,
            0.05,
            4,
            mix(p.top, p.mid, 0.5),
            lit,
            0.4,
            0.0016,
            s.wrapping_add(3),
        );
        self.bank(0.55, 0.11, 5, shade, lit, 0.9, -0.0022, s.wrapping_add(4));
        self.bank(
            0.90,
            0.16,
            4,
            mix(shade, p.ink, 0.35),
            lit,
            0.95,
            0.0012,
            s.wrapping_add(5),
        );
    }

    fn scene_ocean(&self) {
        let p = self.pal;
        let s = self.seed(2);
        self.grad(
            0.0,
            1.0,
            &[(0.0, p.ink), (0.4, p.top), (0.56, mix(p.mid, p.cool, 0.12))],
        );
        self.stars(40.0, 0.5, s.wrapping_add(1));
        self.meteor(17.0, s.wrapping_add(2));

        let mx = self.rect.left() + self.width() * 0.72;
        let my = self.rect.top() + self.height() * 0.20;
        self.disc(mx, my, self.height() * 0.045, p.light, 0.10);
        self.bank(
            0.32,
            0.045,
            3,
            mix(p.mid, p.top, 0.4),
            p.light,
            0.3,
            0.001,
            s.wrapping_add(3),
        );

        let sea_top = mix(p.top, p.cool, 0.15);
        self.water(0.56, sea_top, p.ink, p.light, 0.72, 0.45);
        self.mist(0.50, 0.58, p.mid, 0.4);
    }

    fn scene_mountains(&self) {
        let p = self.pal;
        let s = self.seed(3);
        self.grad(
            0.0,
            1.0,
            &[(0.0, p.ink), (0.35, p.top), (0.60, p.mid), (0.75, p.low)],
        );
        self.stars(40.0, 0.45, s.wrapping_add(1));
        self.meteor(19.0, s.wrapping_add(2));
        self.disc(
            self.rect.left() + self.width() * 0.68,
            self.rect.top() + self.height() * 0.24,
            self.height() * 0.04,
            p.light,
            0.12,
        );

        self.ridge(
            Ridge::Peaks,
            0.58,
            0.30,
            s.wrapping_add(3),
            mix(p.far, p.mid, 0.3),
            0.002,
        );
        self.mist(0.42, 0.60, p.low, 0.35);
        self.ridge(Ridge::Peaks, 0.70, 0.28, s.wrapping_add(4), p.far, 0.003);
        self.fog(0.66, p.light, 0.08, 0.35, s.wrapping_add(5));
        self.ridge(Ridge::Peaks, 0.84, 0.26, s.wrapping_add(6), p.hill, 0.004);
        self.fog(0.82, p.light, 0.07, -0.25, s.wrapping_add(7));
        self.ridge(Ridge::Smooth, 1.0, 0.14, s.wrapping_add(8), p.near, 0.005);
    }

    fn scene_aurora(&self) {
        let p = self.pal;
        let s = self.seed(4);
        self.grad(
            0.0,
            1.0,
            &[(0.0, p.ink), (0.5, p.top), (0.8, mix(p.top, p.cool, 0.15))],
        );
        self.stars(48.0, 0.75, s.wrapping_add(1));
        self.aurora_ribbons(s.wrapping_add(2));
        self.ridge(
            Ridge::Peaks,
            0.80,
            0.22,
            s.wrapping_add(3),
            mix(p.hill, p.light, 0.12),
            0.0015,
        );
        self.ridge(
            Ridge::Smooth,
            0.92,
            0.10,
            s.wrapping_add(4),
            mix(p.near, p.light, 0.08),
            0.0025,
        );
        self.ridge(Ridge::Pines, 1.0, 0.12, s.wrapping_add(5), p.near, 0.0);
    }

    fn scene_forest(&self) {
        let p = self.pal;
        let s = self.seed(5);
        self.grad(
            0.0,
            1.0,
            &[(0.0, p.ink), (0.4, p.top), (0.7, mix(p.mid, p.green, 0.12))],
        );
        self.stars(40.0, 0.45, s.wrapping_add(1));
        self.disc(
            self.rect.left() + self.width() * 0.25,
            self.rect.top() + self.height() * 0.22,
            self.height() * 0.05,
            p.light,
            0.12,
        );
        self.ridge(Ridge::Peaks, 0.60, 0.18, s.wrapping_add(2), p.far, 0.001);
        self.ridge(
            Ridge::Pines,
            0.74,
            0.20,
            s.wrapping_add(3),
            mix(p.hill, p.green, 0.08),
            0.0,
        );
        self.fog(0.72, p.light, 0.08, 0.3, s.wrapping_add(4));
        self.mist(0.60, 0.80, p.mid, 0.35);
        self.ridge(Ridge::Pines, 1.0, 0.30, s.wrapping_add(5), p.near, 0.0);
        self.sparks(24, 0.55, 0.95, mix(p.green, p.glow, 0.5), s.wrapping_add(6));
    }

    fn scene_river(&self) {
        let p = self.pal;
        let s = self.seed(6);
        self.grad(0.0, 1.0, &[(0.0, p.top), (0.45, p.mid), (0.62, p.low)]);
        self.stars(36.0, 0.35, s.wrapping_add(1));
        self.disc(
            self.rect.left() + self.width() * 0.30,
            self.rect.top() + self.height() * 0.44,
            self.height() * 0.05,
            p.glow,
            0.20,
        );
        self.bank(
            0.24,
            0.05,
            3,
            p.mid,
            mix(p.low, p.glow, 0.4),
            0.5,
            0.0012,
            s.wrapping_add(2),
        );
        self.ridge(Ridge::Peaks, 0.60, 0.22, s.wrapping_add(3), p.far, 0.0015);
        self.ridge(Ridge::Smooth, 0.63, 0.09, s.wrapping_add(4), p.hill, 0.0025);
        self.water(
            0.63,
            mix(p.low, p.hill, 0.5),
            p.ink,
            mix(p.glow, p.light, 0.3),
            0.30,
            0.42,
        );
        self.fog(0.62, p.light, 0.10, 0.25, s.wrapping_add(5));
        self.ridge(Ridge::Pines, 0.98, 0.16, s.wrapping_add(6), p.near, 0.0);
    }

    fn scene_beach(&self) {
        let p = self.pal;
        let s = self.seed(7);
        self.grad(
            0.0,
            1.0,
            &[
                (0.0, p.top),
                (0.3, p.mid),
                (0.5, p.low),
                (0.6, mix(p.low, p.glow, 0.35)),
            ],
        );
        self.stars(32.0, 0.25, s.wrapping_add(1));
        self.disc(
            self.rect.left() + self.width() * 0.5,
            self.rect.top() + self.height() * 0.6,
            self.height() * 0.09,
            mix(p.glow, p.light, 0.25),
            0.22,
        );
        self.bank(
            0.34,
            0.055,
            4,
            mix(p.mid, p.low, 0.4),
            mix(p.glow, p.light, 0.3),
            0.55,
            0.0015,
            s.wrapping_add(2),
        );
        self.water(
            0.60,
            mix(p.low, p.top, 0.5),
            mix(p.top, p.ink, 0.4),
            mix(p.glow, p.light, 0.35),
            0.50,
            0.55,
        );
        let sand = mix(p.low, p.near, 0.45);
        self.shore(sand, mix(p.glow, p.light, 0.4));
        self.grad(
            0.8,
            1.0,
            &[(0.0, alpha(p.ink, 0.0)), (1.0, alpha(p.ink, 0.35))],
        );
    }

    fn scene_desert(&self) {
        let p = self.pal;
        let s = self.seed(8);
        let warm = mix(p.low, p.glow, 0.25);
        self.grad(0.0, 1.0, &[(0.0, p.top), (0.35, p.mid), (0.60, warm)]);
        self.stars(32.0, 0.3, s.wrapping_add(1));
        self.disc(
            self.rect.left() + self.width() * 0.62,
            self.rect.top() + self.height() * 0.5,
            self.height() * 0.07,
            mix(p.glow, p.light, 0.3),
            0.20,
        );

        let sand = |k: f32| mix(mix(p.low, p.near, k), p.glow, 0.12);
        self.ridge(
            Ridge::Smooth,
            0.66,
            0.10,
            s.wrapping_add(2),
            sand(0.25),
            0.001,
        );
        self.mist(0.50, 0.66, warm, 0.3);
        self.ridge(
            Ridge::Smooth,
            0.78,
            0.12,
            s.wrapping_add(3),
            sand(0.5),
            0.0015,
        );
        self.ridge(
            Ridge::Smooth,
            0.92,
            0.12,
            s.wrapping_add(4),
            sand(0.75),
            0.002,
        );

        let n = self.n(40.0).min(48);
        for i in 0..n {
            let x = (hash(i, s.wrapping_add(5))
                + self.t * (0.01 + 0.02 * hash(i, s.wrapping_add(6))))
            .rem_euclid(1.0);
            let y = 0.72 + 0.26 * hash(i, s.wrapping_add(7));
            let len = self.width() * (0.01 + 0.03 * hash(i, s.wrapping_add(8)));
            self.round(
                Rect::from_min_size(
                    Pos2::new(
                        self.rect.left() + x * self.width(),
                        self.rect.top() + y * self.height(),
                    ),
                    Vec2::new(len, 1.0),
                ),
                0.5,
                alpha(p.light, 0.12),
            );
        }
    }

    fn scene_anime(&self) {
        let p = self.pal;
        let s = self.seed(9);
        self.grad(
            0.0,
            1.0,
            &[
                (0.0, p.top),
                (0.35, p.mid),
                (0.62, p.low),
                (0.72, mix(p.low, p.glow, 0.3)),
            ],
        );
        self.stars(36.0, 0.4, s.wrapping_add(1));
        self.disc(
            self.rect.center().x,
            self.rect.top() + self.height() * 0.62,
            self.height() * 0.13,
            mix(p.glow, p.light, 0.2),
            0.20,
        );
        self.bank(
            0.22,
            0.05,
            3,
            p.mid,
            mix(p.low, p.glow, 0.4),
            0.5,
            0.0013,
            s.wrapping_add(2),
        );
        self.city(0.78, 0.36, mix(p.far, p.mid, 0.3), false, s.wrapping_add(3));
        self.mist(0.55, 0.78, p.low, 0.3);
        self.city(1.0, 0.42, p.near, true, s.wrapping_add(4));
    }

    fn scene_rain(&self) {
        let p = self.pal;
        let s = self.seed(10);
        let grey = mix(p.mid, p.ink, 0.25);
        self.grad(
            0.0,
            1.0,
            &[(0.0, mix(p.ink, p.top, 0.4)), (0.6, grey), (1.0, p.ink)],
        );
        self.bank(
            0.10,
            0.12,
            5,
            mix(grey, p.ink, 0.4),
            mix(grey, p.light, 0.12),
            0.9,
            0.0018,
            s.wrapping_add(1),
        );
        self.bank(
            0.30,
            0.10,
            4,
            mix(grey, p.ink, 0.2),
            mix(grey, p.light, 0.08),
            0.7,
            -0.0012,
            s.wrapping_add(2),
        );
        self.ridge(Ridge::Smooth, 0.80, 0.14, s.wrapping_add(3), p.hill, 0.001);
        self.mist(0.55, 0.80, grey, 0.5);
        self.ridge(Ridge::Pines, 1.0, 0.14, s.wrapping_add(4), p.near, 0.0);
        self.fall(
            self.n(90.0).min(RAIN_CAP),
            false,
            p.light,
            s.wrapping_add(5),
        );
    }

    fn scene_snow(&self) {
        let p = self.pal;
        let s = self.seed(11);
        let pale = mix(p.mid, p.light, 0.35);
        self.grad(
            0.0,
            1.0,
            &[(0.0, p.top), (0.6, pale), (1.0, mix(pale, p.light, 0.1))],
        );
        self.bank(
            0.14,
            0.09,
            4,
            mix(p.top, pale, 0.5),
            mix(pale, p.light, 0.2),
            0.6,
            0.0009,
            s.wrapping_add(1),
        );

        let snowy = |k: f32| mix(p.hill, p.light, 0.25 + k * 0.35);
        self.ridge(
            Ridge::Peaks,
            0.66,
            0.20,
            s.wrapping_add(2),
            snowy(0.6),
            0.001,
        );
        self.ridge(
            Ridge::Smooth,
            0.80,
            0.12,
            s.wrapping_add(3),
            snowy(0.8),
            0.0015,
        );
        self.ridge(
            Ridge::Pines,
            0.90,
            0.12,
            s.wrapping_add(4),
            mix(p.near, p.ink, 0.2),
            0.0,
        );
        self.ridge(
            Ridge::Smooth,
            1.0,
            0.07,
            s.wrapping_add(5),
            snowy(1.0),
            0.002,
        );
        self.fall(
            self.n(120.0).min(SNOW_CAP),
            true,
            p.light,
            s.wrapping_add(6),
        );
    }

    fn scene_space(&self) {
        let p = self.pal;
        let s = self.seed(12);
        self.grad(
            0.0,
            1.0,
            &[(0.0, p.ink), (0.5, mix(p.ink, p.top, 0.6)), (1.0, p.ink)],
        );

        let mut rng = Lcg::seeded(self.scene, s);
        let nebulae = [
            p.accent,
            p.cool,
            mix(p.accent, p.cool, 0.5),
            p.green,
            p.glow,
            p.cool,
        ];
        for (i, color) in nebulae.iter().enumerate() {
            let x = self.rect.left()
                + self.width()
                    * (0.15
                        + 0.7 * rng.next_f32()
                        + 0.03 * sway(self.t, 60.0 + 30.0 * rng.next_f32(), i as f32));
            let y = self.rect.top()
                + self.height()
                    * (0.15
                        + 0.6 * rng.next_f32()
                        + 0.02 * sway(self.t, 50.0 + 20.0 * rng.next_f32(), i as f32 * 2.0));
            let bw = self.width() * (0.22 + 0.28 * rng.next_f32());
            let bh = self.height() * (0.12 + 0.20 * rng.next_f32());
            self.blob(x, y, bw, bh, alpha(vivid(*color, 1.8), 0.36));
        }

        self.stars(48.0, 1.0, s.wrapping_add(1));
        self.blob(
            self.rect.center().x,
            self.rect.top() + self.height() * 0.42,
            self.width() * 1.2,
            self.height() * 0.16,
            alpha(vivid(mix(p.cool, p.light, 0.3), 1.3), 0.12),
        );
        self.meteor(9.0, s.wrapping_add(2));

        let px = self.rect.left() + self.width() * 0.80;
        let py = self.rect.top() + self.height() * 0.72;
        let r = self.height() * 0.11;
        self.glow(px, py, r * 2.2, r * 2.2, vivid(p.cool, 1.5), 0.12);
        self.painter.add(Shape::ellipse_stroke(
            Pos2::new(px, py),
            Vec2::new(r * 2.3, r * 0.62),
            Stroke::new(1.2_f32, alpha(mix(p.light, p.cool, 0.4), 0.28)),
        ));
        self.painter
            .circle_filled(Pos2::new(px, py), r, vivid(mix(p.mid, p.cool, 0.45), 1.5));
        self.blob(
            px - r * 0.35,
            py - r * 0.35,
            r * 1.2,
            r * 1.2,
            alpha(p.light, 0.20),
        );
        self.blob(
            px + r * 0.45,
            py + r * 0.45,
            r * 1.6,
            r * 1.6,
            alpha(p.ink, 0.55),
        );
        self.painter.add(Shape::ellipse_stroke(
            Pos2::new(px, py),
            Vec2::new(r * 1.85, r * 0.46),
            Stroke::new(2.0_f32, alpha(mix(p.light, p.cool, 0.4), 0.5)),
        ));
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_ids_round_trip() {
        for scene in Scene::ALL {
            assert_eq!(Scene::from_id(scene.id()), Some(scene), "{}", scene.id());
        }
        assert_eq!(Scene::from_id("none"), None);
        assert_eq!(Scene::ALL.len(), 12);
    }

    #[test]
    fn scene_labels_match_flux_code() {
        let labels = Scene::ALL.map(Scene::label);
        assert_eq!(
            labels,
            [
                "Clouds",
                "Ocean",
                "Mountains",
                "Aurora",
                "Forest",
                "Lake",
                "Beach",
                "Dunes",
                "City",
                "Rain",
                "Snow",
                "Galaxy",
            ]
        );
    }

    #[test]
    fn particle_positions_are_deterministic_and_capped() {
        let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(320.0, 180.0));

        let snow_a = snow_positions(rect, 3.5, 500);
        let snow_b = snow_positions(rect, 3.5, 500);
        assert_eq!(snow_a.len(), SNOW_CAP as usize);
        assert_eq!(snow_a, snow_b);
        assert!(snow_a.iter().all(|point| rect.contains(*point)));

        let rain_a = rain_positions(rect, 1.25, 500);
        let rain_b = rain_positions(rect, 1.25, 500);
        assert_eq!(rain_a.len(), RAIN_CAP as usize);
        assert_eq!(rain_a, rain_b);
        assert!(rain_a.iter().all(|point| rect.contains(*point)));

        assert_ne!(
            snow_positions(rect, 0.0, 10),
            snow_positions(rect, 1.0, 10),
            "falling particles must move over time"
        );
    }

    #[test]
    fn background_clamps_and_freezes_its_clock() {
        let mut background = Background::default();
        assert_eq!(background.scene(), Scene::Sky);
        background.advance(0.5);
        assert!((background.time() - 0.5).abs() < 1e-6);

        background.animate = false;
        assert_eq!(background.time(), 0.0);
        background.advance(2.0);
        assert_eq!(background.time(), 0.0);

        background.animate = true;
        background.set_scene(Scene::Ocean);
        assert_eq!(background.scene(), Scene::Ocean);
        assert_eq!(background.time(), 0.0);
    }

    #[test]
    fn painting_never_panics_and_handles_zero_size() {
        egui::__run_test_ui(|ui| {
            let rect = Rect::from_min_size(ui.min_rect().min, Vec2::new(320.0, 180.0));
            let rect = rect.intersect(ui.clip_rect());
            if rect.width() >= 1.0 && rect.height() >= 1.0 {
                for scene in Scene::ALL {
                    let state = Background {
                        scene,
                        animate: false,
                        dim: 0.25,
                        clock: 0.0,
                    };
                    paint(
                        ui.painter(),
                        rect,
                        &state,
                        1.0,
                        Color32::from_black_alpha(16),
                    );
                }
            }

            let zero = Rect::from_min_size(Pos2::new(4.0, 4.0), Vec2::ZERO);
            paint(
                ui.painter(),
                zero,
                &Background::default(),
                0.0,
                Color32::TRANSPARENT,
            );
        });
    }
}
