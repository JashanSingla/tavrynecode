
use gpui_kit::component::highlighter::HighlightThemeStyle;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{linear_color_stop, linear_gradient, rgb, App, Background, Hsla};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicU8, Ordering};
use std::sync::RwLock;

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tok {
    BgTitle = 0,
    BgSide = 1,
    BgEditor = 2,
    BgElevated = 3,
    BgHover = 4,
    Border = 5,
    BorderStrong = 6,
    Fg = 7,
    FgStrong = 8,
    FgMuted = 9,
    FgDim = 10,
    Accent = 11,
    OnAccent = 12,
    AccentText = 13,
    Blue = 14,
    Green = 15,
    Warn = 16,
    Danger = 17,
    Folder = 18,
    Select = 19,
    Selection = 20,
}

impl Tok {
    pub const COUNT: usize = 21;
    pub const ALL: [Tok; Self::COUNT] = [
        Tok::BgTitle,
        Tok::BgSide,
        Tok::BgEditor,
        Tok::BgElevated,
        Tok::BgHover,
        Tok::Border,
        Tok::BorderStrong,
        Tok::Fg,
        Tok::FgStrong,
        Tok::FgMuted,
        Tok::FgDim,
        Tok::Accent,
        Tok::OnAccent,
        Tok::AccentText,
        Tok::Blue,
        Tok::Green,
        Tok::Warn,
        Tok::Danger,
        Tok::Folder,
        Tok::Select,
        Tok::Selection,
    ];
}

pub const BG_TITLE: Tok = Tok::BgTitle;
pub const BG_SIDE: Tok = Tok::BgSide;
pub const BG_EDITOR: Tok = Tok::BgEditor;
pub const BG_ELEVATED: Tok = Tok::BgElevated;
pub const BG_HOVER: Tok = Tok::BgHover;
pub const BORDER: Tok = Tok::Border;
pub const BORDER_STRONG: Tok = Tok::BorderStrong;
pub const FG: Tok = Tok::Fg;
pub const FG_STRONG: Tok = Tok::FgStrong;
pub const FG_MUTED: Tok = Tok::FgMuted;
pub const FG_DIM: Tok = Tok::FgDim;
pub const ACCENT: Tok = Tok::Accent;
pub const ON_ACCENT: Tok = Tok::OnAccent;
pub const ACCENT_TEXT: Tok = Tok::AccentText;
pub const BLUE: Tok = Tok::Blue;
pub const GREEN: Tok = Tok::Green;
pub const WARN: Tok = Tok::Warn;
pub const DANGER: Tok = Tok::Danger;
pub const FOLDER: Tok = Tok::Folder;
pub const SELECT: Tok = Tok::Select;

#[derive(Clone, Copy)]
pub struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    pub note: &'static str,
    pub dark: bool,
    pub(crate) title: u32,
    pub(crate) side: u32,
    pub(crate) editor: u32,
    pub(crate) elevated: u32,
    pub(crate) hover: u32,
    pub(crate) border: u32,
    pub(crate) border_strong: u32,
    pub(crate) fg: u32,
    pub(crate) strong: u32,
    pub(crate) muted: u32,
    pub(crate) dim: u32,
    pub(crate) accent: u32,
    pub(crate) on_accent: u32,
    pub(crate) accent_text: u32,
    pub(crate) blue: u32,
    pub(crate) green: u32,
    pub(crate) warn: u32,
    pub(crate) danger: u32,
    pub(crate) folder: u32,
    pub(crate) select: u32,
    pub(crate) selection: u32,
    pub(crate) syntax: Option<&'static HighlightThemeStyle>,
}

impl Palette {
    fn hex(&self, t: Tok) -> u32 {
        match t {
            Tok::BgTitle => self.title,
            Tok::BgSide => self.side,
            Tok::BgEditor => self.editor,
            Tok::BgElevated => self.elevated,
            Tok::BgHover => self.hover,
            Tok::Border => self.border,
            Tok::BorderStrong => self.border_strong,
            Tok::Fg => self.fg,
            Tok::FgStrong => self.strong,
            Tok::FgMuted => self.muted,
            Tok::FgDim => self.dim,
            Tok::Accent => self.accent,
            Tok::OnAccent => self.on_accent,
            Tok::AccentText => self.accent_text,
            Tok::Blue => self.blue,
            Tok::Green => self.green,
            Tok::Warn => self.warn,
            Tok::Danger => self.danger,
            Tok::Folder => self.folder,
            Tok::Select => self.select,
            Tok::Selection => self.selection,
        }
    }

    pub fn swatches(&self) -> [u32; 4] {
        [self.editor, self.side, self.accent, self.fg]
    }
}

pub static PALETTES: [Palette; 7] = [
    Palette {
        id: "tavryne-dark",
        name: "TavryneDark",
        note: "Ink and ivory, ochre accent",
        dark: true,
        title: 0x111214,
        side: 0x151619,
        editor: 0x18191c,
        elevated: 0x202226,
        hover: 0x2a2c31,
        border: 0x2c2e33,
        border_strong: 0x3a3d43,
        fg: 0xdcd7cd,
        strong: 0xf3eee4,
        muted: 0xaaa59b,
        dim: 0xa29d93,
        accent: 0xc29466,
        on_accent: 0x16120e,
        accent_text: 0xd6aa7c,
        blue: 0x93b6dc,
        green: 0x92c79a,
        warn: 0xdcb86e,
        danger: 0xe8867a,
        folder: 0xc4a47a,
        select: 0x26282d,
        selection: 0x3d3426,
        syntax: None,
    },
    Palette {
        id: "tavryne-cream",
        name: "TavryneCream",
        note: "Paper and ink, umber accent",
        dark: false,
        title: 0xe6e1d6,
        side: 0xede9e0,
        editor: 0xf6f3ec,
        elevated: 0xffffff,
        hover: 0xe2ddd1,
        border: 0xd5cfc2,
        border_strong: 0xc2bbab,
        fg: 0x2b2925,
        strong: 0x15130f,
        muted: 0x534e46,
        dim: 0x58534a,
        accent: 0x7d5230,
        on_accent: 0xffffff,
        accent_text: 0x6c4526,
        blue: 0x2a5282,
        green: 0x285c33,
        warn: 0x6b4c0e,
        danger: 0x95322a,
        folder: 0x7d5a30,
        select: 0xe6dccb,
        selection: 0xe5d5bb,
        syntax: None,
    },
    Palette {
        id: "tavryne-mono",
        name: "TavryneMono",
        note: "Grey UI, red only for errors",
        dark: true,
        title: 0x0b0b0b,
        side: 0x121212,
        editor: 0x161616,
        elevated: 0x202020,
        hover: 0x282828,
        border: 0x383838,
        border_strong: 0x444444,
        fg: 0xe6e6e6,
        strong: 0xffffff,
        muted: 0xa9a9a9,
        dim: 0xa2a2a2,
        accent: 0xe2e2e2,
        on_accent: 0x111111,
        accent_text: 0xffffff,
        blue: 0xc4c4c4,
        green: 0xd4d4d4,
        warn: 0xd9c38c,
        danger: 0xff6670,
        folder: 0xbdbdbd,
        select: 0x2c2c2c,
        selection: 0x3d3d3d,
        syntax: None,
    },
    Palette {
        id: "tavryne-red",
        name: "TavryneRed",
        note: "Dark oxblood, clay accent",
        dark: true,
        title: 0x150f10,
        side: 0x1b1314,
        editor: 0x1f1617,
        elevated: 0x2a1f20,
        hover: 0x35282a,
        border: 0x3d2e2f,
        border_strong: 0x4b393a,
        fg: 0xe6dad6,
        strong: 0xf7efec,
        muted: 0xb7a7a2,
        dim: 0xae9e99,
        accent: 0xc26e62,
        on_accent: 0x150f10,
        accent_text: 0xdc8f83,
        blue: 0x9bb8d8,
        green: 0x9cc79f,
        warn: 0xdcbc7a,
        danger: 0xf0a27a,
        folder: 0xd0a37f,
        select: 0x3a2a2b,
        selection: 0x55393a,
        syntax: None,
    },

    Palette {
        id: "tavryne-blue",
        name: "TavryneBlue",
        note: "Warm cream, river-blue accent",
        dark: false,
        title: 0xe8dfce,
        side: 0xf1e7d6,
        editor: 0xf7efdf,
        elevated: 0xf8eedb,
        hover: 0xece0cb,
        border: 0xd6c8b2,
        border_strong: 0xbfac90,
        fg: 0x072033,
        strong: 0x031a28,
        muted: 0x344f62,
        dim: 0x3d5266,
        accent: 0x035b8c,
        on_accent: 0xffffff,
        accent_text: 0x035383,
        blue: 0x075985,
        green: 0x0b5852,
        warn: 0x85300f,
        danger: 0xa51235,
        folder: 0x075985,
        select: 0xeaddc7,
        selection: 0xe1d2b9,
        syntax: None,
    },

    Palette {
        id: "tavryne-blue-dark",
        name: "TavryneBlue Dark",
        note: "Night water, river-blue accent",
        dark: true,
        title: 0x0e1922,
        side: 0x111e2a,
        editor: 0x131b26,
        elevated: 0x1a2836,
        hover: 0x223140,
        border: 0x263848,
        border_strong: 0x354b5e,
        fg: 0xcdd6f4,
        strong: 0xe8eefb,
        muted: 0x9aabc0,
        dim: 0x8da0b4,
        accent: 0x358fcc,
        on_accent: 0x07141f,
        accent_text: 0x7cc7ef,
        blue: 0x7dd3fc,
        green: 0x5fc9ab,
        warn: 0xe8b06a,
        danger: 0xef7d92,
        folder: 0x8fb9d9,
        select: 0x1a2836,
        selection: 0x28496b,
        syntax: None,
    },

    Palette {
        id: "tavryne-sky",
        name: "TavryneSky",
        note: "Dusk sky and clouds, peach accent",
        dark: true,
        title: 0x15131f,
        side: 0x191626,
        editor: 0x1c1929,
        elevated: 0x252136,
        hover: 0x2e2942,
        border: 0x332d47,
        border_strong: 0x433b5a,
        fg: 0xe4def0,
        strong: 0xf6f2fc,
        muted: 0xb3abc6,
        dim: 0xa9a1bd,
        accent: 0xe9a07c,
        on_accent: 0x1a1220,
        accent_text: 0xf2b896,
        blue: 0x9fb6ec,
        green: 0x93cfa8,
        warn: 0xe8c27a,
        danger: 0xf08a9a,
        folder: 0xd9ad8c,
        select: 0x2d2840,
        selection: 0x4a3a58,
        syntax: None,
    },
];

pub const FADE: std::time::Duration = std::time::Duration::from_millis(340);
pub const HOVER_FADE: std::time::Duration = std::time::Duration::from_millis(260);

#[derive(Clone, Copy)]
struct FadeState {
    from: Palette,
    started_ms: u64,
    duration_ms: u64,
    ease_out: bool,
}

static FADE_STATE: RwLock<Option<FadeState>> = RwLock::new(None);
static FADING_ACTIVE: AtomicBool = AtomicBool::new(false);
static THEME_EPOCH: AtomicU64 = AtomicU64::new(1);
static CLOCK: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
static LAST_CUSTOM_SYNTAX: AtomicBool = AtomicBool::new(false);

fn bump_epoch() {
    THEME_EPOCH.fetch_add(1, Ordering::Relaxed);
}

#[repr(C, align(64))]
struct ColorLut {
    epoch: u64,
    colors: [Hsla; Tok::COUNT],
}

thread_local! {
    static COLOR_LUT: RefCell<ColorLut> = const {
        RefCell::new(ColorLut {
            epoch: 0,
            colors: [gpui_kit::transparent_black(); Tok::COUNT],
        })
    };
    static MONO_FONT_CACHE: RefCell<Option<(String, gpui_kit::SharedString)>> = const { RefCell::new(None) };
}

fn now_ms() -> u64 {
    CLOCK.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

pub fn fade_from_snapshot(from: Palette, duration: std::time::Duration, ease_out: bool) {
    let duration_ms = (duration.as_millis() as u64).max(1);
    *FADE_STATE.write().unwrap_or_else(|e| e.into_inner()) = Some(FadeState {
        from,
        started_ms: now_ms(),
        duration_ms,
        ease_out,
    });
    FADING_ACTIVE.store(true, Ordering::Relaxed);
    bump_epoch();
}

/// Captures the current on-screen interpolated colors so mid-fade theme changes glide without snapping.
pub fn snapshot_live() -> Palette {
    let mut p = *palette();
    p.dark = live_dark();
    p.title = live(Tok::BgTitle);
    p.side = live(Tok::BgSide);
    p.editor = live(Tok::BgEditor);
    p.elevated = live(Tok::BgElevated);
    p.hover = live(Tok::BgHover);
    p.border = live(Tok::Border);
    p.border_strong = live(Tok::BorderStrong);
    p.fg = live(Tok::Fg);
    p.strong = live(Tok::FgStrong);
    p.muted = live(Tok::FgMuted);
    p.dim = live(Tok::FgDim);
    p.accent = live(Tok::Accent);
    p.on_accent = live(Tok::OnAccent);
    p.accent_text = live(Tok::AccentText);
    p.blue = live(Tok::Blue);
    p.green = live(Tok::Green);
    p.warn = live(Tok::Warn);
    p.danger = live(Tok::Danger);
    p.folder = live(Tok::Folder);
    p.select = live(Tok::Select);
    p.selection = live(Tok::Selection);
    p
}

fn fade() -> Option<(Palette, f32)> {
    if !FADING_ACTIVE.load(Ordering::Relaxed) {
        return None;
    }
    let state_opt = *FADE_STATE.read().unwrap_or_else(|e| e.into_inner());
    let Some(state) = state_opt else {
        FADING_ACTIVE.store(false, Ordering::Relaxed);
        bump_epoch();
        return None;
    };
    let t = (now_ms().saturating_sub(state.started_ms)) as f32 / state.duration_ms as f32;
    if t >= 1. {
        *FADE_STATE.write().unwrap_or_else(|e| e.into_inner()) = None;
        FADING_ACTIVE.store(false, Ordering::Relaxed);
        bump_epoch();
        return None;
    }
    let e = if state.ease_out {
        1. - (1. - t).powi(3)
    } else if t < 0.5 {
        4. * t * t * t
    } else {
        1. - (-2. * t + 2.).powi(3) / 2.
    };
    Some((state.from, e))
}

pub fn fading() -> bool {
    fade().is_some()
}

fn now(t: Tok) -> Hsla {
    let to = palette().hex(t);
    match fade() {
        Some((from, e)) => rgb(mix(from.hex(t), to, e)).into(),
        None => rgb(to).into(),
    }
}

pub fn live(t: Tok) -> u32 {
    let to = palette().hex(t);
    match fade() {
        Some((from, e)) => mix(from.hex(t), to, e),
        None => to,
    }
}

pub fn live_dark() -> bool {
    match fade() {
        Some((from, e)) if e < 0.5 => from.dark,
        _ => palette().dark,
    }
}

pub fn mix(a: u32, b: u32, e: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xff) as f32, ((b >> s) & 0xff) as f32);
        ((x + (y - x) * e).round().clamp(0., 255.) as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}


#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize, Default)]
pub enum Visibility {
    Subtle,
    #[default]
    Balanced,
    Strong,
}

impl Visibility {
    pub const ALL: [Visibility; 3] = [Visibility::Subtle, Visibility::Balanced, Visibility::Strong];

    pub fn label(self) -> &'static str {
        match self {
            Visibility::Subtle => "Subtle",
            Visibility::Balanced => "Balanced",
            Visibility::Strong => "Strong",
        }
    }

    fn strength(self) -> f32 {
        match self {
            Visibility::Subtle => 0.10,
            Visibility::Balanced => 0.15,
            Visibility::Strong => 0.25,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize, Default)]
pub enum UiSize {
    Compact,
    #[default]
    Medium,
    Large,
}

impl UiSize {
    pub const ALL: [UiSize; 3] = [UiSize::Compact, UiSize::Medium, UiSize::Large];

    pub fn label(self) -> &'static str {
        match self {
            UiSize::Compact => "Compact",
            UiSize::Medium => "Medium",
            UiSize::Large => "Large",
        }
    }

    fn factor(self) -> f32 {
        match self {
            UiSize::Compact => 1.0,
            UiSize::Medium => 1.15,
            UiSize::Large => 1.3,
        }
    }
}

static ACTIVE: AtomicPtr<Palette> = AtomicPtr::new(std::ptr::null_mut());
static EXTRA: RwLock<Vec<&'static Palette>> = RwLock::new(Vec::new());
static UI_SIZE: AtomicU8 = AtomicU8::new(1);

pub fn set_ui_size(size: UiSize) {
    UI_SIZE.store(UiSize::ALL.iter().position(|s| *s == size).unwrap_or(1) as u8, Ordering::Relaxed);
}

pub fn scale() -> f32 {
    UiSize::ALL[UI_SIZE.load(Ordering::Relaxed) as usize % 3].factor()
}

pub fn u(v: f32) -> gpui_kit::Pixels {
    gpui_kit::px((v * scale()).round())
}

pub fn rem() -> gpui_kit::Pixels {
    gpui_kit::px(16. * scale())
}
static IMAGE: AtomicU8 = AtomicU8::new(0);
static GLASS: AtomicBool = AtomicBool::new(false);
static SCENE: AtomicBool = AtomicBool::new(false);

pub fn set_scene_backdrop(on: bool) {
    SCENE.store(on, Ordering::Relaxed);
    bump_epoch();
}

pub fn has_scene_backdrop() -> bool {
    SCENE.load(Ordering::Relaxed)
}

fn strength(v: Visibility) -> f32 {
    // Calibrated at 1.35x so dark screentone branches stay >= 4.5:1 AA on light themes at Balanced.
    v.strength() * if SCENE.load(Ordering::Relaxed) { 1.35 } else { 1. }
}

pub fn set_glass(on: bool) {
    GLASS.store(on, Ordering::Relaxed);
    bump_epoch();
}

pub fn glass() -> bool {
    GLASS.load(Ordering::Relaxed)
}

pub fn palette() -> &'static Palette {
    let p = ACTIVE.load(Ordering::Relaxed);
    if p.is_null() {
        &PALETTES[0]
    } else {
        unsafe { &*p }
    }
}

pub fn all() -> Vec<&'static Palette> {
    let extra = EXTRA.read().unwrap_or_else(|e| e.into_inner());
    PALETTES.iter().chain(extra.iter().copied()).collect()
}

pub fn find(id: &str) -> Option<&'static Palette> {
    if let Some(p) = PALETTES.iter().find(|p| p.id == id) {
        return Some(p);
    }
    EXTRA.read().unwrap_or_else(|e| e.into_inner()).iter().copied().find(|p| p.id == id)
}

pub fn set_extra(list: Vec<&'static Palette>) {
    *EXTRA.write().unwrap_or_else(|e| e.into_inner()) = list;
}

fn image() -> Option<Visibility> {
    match IMAGE.load(Ordering::Relaxed) {
        0 => None,
        n => Visibility::ALL.get(n as usize - 1).copied(),
    }
}

pub fn set(id: &str, image: Option<Visibility>) {
    let p: &'static Palette = find(id).unwrap_or(&PALETTES[0]);
    ACTIVE.store(p as *const Palette as *mut Palette, Ordering::Relaxed);
    let v = image.map_or(0, |v| Visibility::ALL.iter().position(|x| *x == v).unwrap_or(1) as u8 + 1);
    IMAGE.store(v, Ordering::Relaxed);
    bump_epoch();
}

pub enum Paint {
    Tok(Tok),
    Hex(u32),
}
impl From<Tok> for Paint {
    fn from(t: Tok) -> Self {
        Paint::Tok(t)
    }
}
impl From<u32> for Paint {
    fn from(h: u32) -> Self {
        Paint::Hex(h)
    }
}

fn c_uncached(t: Tok) -> Hsla {
    let col: Hsla = now(t);
    match (image(), t) {
        (Some(v), Tok::BgTitle) => col.opacity(1. - strength(v) * 0.5),
        (Some(v), Tok::BgSide) => col.opacity(1. - strength(v) * 0.8),
        (Some(v), Tok::BgEditor) => col.opacity(1. - strength(v) * 0.6),
        (Some(v), Tok::BgElevated) => col.opacity(1. - strength(v) * 0.3),
        (None, Tok::BgTitle) if glass() => col.opacity(0.72),
        (None, Tok::BgSide) if glass() => col.opacity(0.76),
        (None, Tok::BgEditor) if glass() => col.opacity(0.88),
        (None, Tok::BgElevated) if glass() => col.opacity(0.9),
        _ => col,
    }
}

pub fn c(p: impl Into<Paint>) -> Hsla {
    match p.into() {
        Paint::Hex(h) => rgb(h).into(),
        Paint::Tok(t) => {
            if FADING_ACTIVE.load(Ordering::Relaxed) {
                return c_uncached(t);
            }
            let epoch = THEME_EPOCH.load(Ordering::Relaxed);
            COLOR_LUT.with(|cell| {
                let mut lut = cell.borrow_mut();
                if lut.epoch != epoch {
                    for tok in Tok::ALL {
                        lut.colors[tok as usize] = c_uncached(tok);
                    }
                    lut.epoch = epoch;
                }
                lut.colors[t as usize]
            })
        }
    }
}

pub fn tint(hex: Option<u32>) -> Hsla {
    match hex {
        None => c(FG_MUTED),
        Some(h) if palette().dark => rgb(h).into(),
        Some(h) => {
            let f = |sh: u32| (((h >> sh) & 0xff) as f32 * 0.62) as u32;
            rgb((f(16) << 16) | (f(8) << 8) | f(0)).into()
        }
    }
}

pub fn welcome_tint() -> Background {
    let base: Hsla = now(Tok::BgEditor);
    let a = if live_dark() { 0.6 } else { 0.62 };
    linear_gradient(
        180.,
        linear_color_stop(base.opacity(a * 0.8), 0.),
        linear_color_stop(base.opacity(a), 1.),
    )
}

pub fn editor_wash() -> Background {
    let base: Hsla = now(Tok::BgEditor);
    match image() {
        None if glass() => base.opacity(0.88).into(),
        None => base.into(),
        Some(v) => linear_gradient(
            90.,
            linear_color_stop(base.opacity(1. - v.strength() * 0.6), 0.45),
            linear_color_stop(base.opacity(1. - strength(v)), 1.),
        ),
    }
}

fn editor_gutter_color() -> Hsla {
    c(BG_EDITOR).alpha(1.)
}

pub(crate) fn editor_scrollbar(
    viewport: gpui_kit::base::input::EditorScrollbarContext,
    _: &mut gpui_kit::Window,
    _: &mut gpui_kit::App,
) -> gpui_kit::AnyElement {
    use gpui_kit::base::{Scrollbar, ScrollbarHandle};
    use gpui_kit::prelude::FluentBuilder as _;
    use gpui_kit::{div, px, IntoElement, ParentElement, Styled};

    let width = (-viewport.offset().x)
        .min(viewport.viewport_bounds().size.width)
        .clamp(px(0.), px(12.));
    div()
        .relative()
        .size_full()
        .when(width > px(0.), |d| {
            let color = editor_gutter_color();
            let fade = linear_gradient(
                90.,
                linear_color_stop(color, 0.),
                linear_color_stop(color.alpha(0.), 1.),
            );
            d.child(div().absolute().left_0().top_0().w(width).h_full().bg(fade))
        })
        .child(Scrollbar::new(&viewport).axis(viewport.axis()))
        .into_any_element()
}

const MONO_FALLBACKS: &[&str] = &[
    "Cascadia Code",
    "Cascadia Mono",
    "Consolas",
    "JetBrains Mono",
    "Fira Code",
    "SF Mono",
    "Menlo",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Courier New",
];

fn pick_mono_font(preferred: &str, available: &[String]) -> String {
    if let Some(exact) = available.iter().find(|n| n.eq_ignore_ascii_case(preferred)) {
        return exact.clone();
    }
    for &cand in MONO_FALLBACKS {
        if let Some(found) = available.iter().find(|n| n.eq_ignore_ascii_case(cand)) {
            return found.clone();
        }
    }
    preferred.to_string()
}

pub fn resolve_mono_font(preferred: &str, cx: &App) -> gpui_kit::SharedString {
    use std::sync::OnceLock;
    static FONTS: OnceLock<Vec<String>> = OnceLock::new();
    MONO_FONT_CACHE.with(|cache| {
        let mut slot = cache.borrow_mut();
        if let Some((prev, resolved)) = slot.as_ref() {
            if prev == preferred {
                return resolved.clone();
            }
        }
        let available = FONTS.get_or_init(|| cx.text_system().all_font_names());
        let picked: gpui_kit::SharedString = pick_mono_font(preferred, available).into();
        *slot = Some((preferred.to_string(), picked.clone()));
        picked
    })
}

pub fn apply(cx: &mut App) {
    let p = palette();
    let dark = match fade() {
        Some((from, e)) if e < 0.5 => from.dark,
        _ => p.dark,
    };
    let mono = resolve_mono_font("Cascadia Code", cx);
    let want_mode = if dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    let had_custom_syntax = LAST_CUSTOM_SYNTAX.swap(p.syntax.is_some(), Ordering::Relaxed);
    let mode_changed = cx.try_global::<Theme>().is_none_or(|t| t.mode != want_mode);
    if mode_changed || (had_custom_syntax && p.syntax.is_none()) {
        Theme::change(want_mode, None, cx);
    }
    Theme::update(cx, |t| {
        t.font_size = u(13.);
        t.mono_font_family = mono;
        t.mono_font_size = gpui_kit::px(14.);
        t.radius = gpui_kit::px(4.);
        t.radius_lg = gpui_kit::px(6.);

        let k = &mut t.colors;
        k.background = c(BG_EDITOR);
        k.foreground = c(FG);
        k.muted = c(BG_ELEVATED);
        k.muted_foreground = c(FG_MUTED);
        k.border = c(BORDER);
        k.input = c(BORDER_STRONG);
        k.ring = c(ACCENT);
        k.accent = c(BG_HOVER);
        k.accent_foreground = c(FG_STRONG);
        k.primary = c(ACCENT);
        k.primary_hover = c(ACCENT).opacity(0.88);
        k.primary_active = c(ACCENT).opacity(0.76);
        k.primary_foreground = c(ON_ACCENT);
        k.button_primary = c(ACCENT);
        k.button_primary_hover = c(ACCENT).opacity(0.88);
        k.button_primary_active = c(ACCENT).opacity(0.76);
        k.button_primary_foreground = c(ON_ACCENT);
        k.secondary = c(BG_ELEVATED);
        k.secondary_hover = c(BG_HOVER);
        k.secondary_foreground = c(FG);
        k.danger = c(DANGER);
        k.success = c(GREEN);
        k.info = c(BLUE);
        k.warning = c(WARN);
        k.red = c(DANGER);
        k.yellow = c(WARN);
        k.link = c(BLUE);
        k.link_hover = c(BLUE).opacity(0.84);
        k.link_active = c(BLUE).opacity(0.70);
        k.caret = c(ACCENT_TEXT);
        k.selection = c(Tok::Selection);
        k.sidebar = c(BG_SIDE);
        k.sidebar_foreground = c(FG);
        k.sidebar_border = c(BORDER);
        k.title_bar = c(BG_TITLE);
        k.title_bar_border = c(BORDER);
        k.status_bar = c(BG_TITLE);
        k.status_bar_border = c(BORDER);
        k.tab_bar = c(BG_SIDE);
        k.tab = gpui_kit::transparent_black();
        k.tab_active = c(BG_EDITOR);
        k.tab_foreground = c(FG_MUTED);
        k.tab_active_foreground = c(FG_STRONG);
        k.list = gpui_kit::transparent_black();
        k.list_hover = c(BG_HOVER);
        k.list_active = c(SELECT);
        k.list_active_border = gpui_kit::transparent_black();
        k.popover = if glass() { now(Tok::BgElevated).opacity(0.94) } else { now(Tok::BgElevated) };
        k.popover_foreground = c(FG);
        k.window_border = c(BORDER);
        k.scrollbar = gpui_kit::transparent_black();
        k.scrollbar_thumb = c(BORDER_STRONG);
        k.scrollbar_thumb_hover = c(FG_DIM);

        let mut hl = (*t.highlight_theme).clone();
        if let Some(own) = p.syntax {
            hl.style.syntax = own.syntax.clone();
            hl.style.status = own.status.clone();
        }
        let st = &mut hl.style;
        st.editor_background = Some(if image().is_some() { gpui_kit::transparent_black() } else { c(BG_EDITOR) });
        st.editor_gutter_background = Some(editor_gutter_color());
        st.editor_foreground = Some(c(FG));
        st.editor_active_line = Some(c(FG).opacity(0.05));
        st.editor_line_number = Some(c(FG_DIM));
        st.editor_active_line_number = Some(c(FG_STRONG));
        st.editor_invisible = Some(c(FG_DIM).opacity(0.32));
        t.highlight_theme = std::sync::Arc::new(hl);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Palette, fade and glass state are process-wide, so tests that change them take turns.
    static THEME_STATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn own_theme_state() -> std::sync::MutexGuard<'static, ()> {
        THEME_STATE.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn luminance(h: u32) -> f64 {
        let channel = |shift: u32| {
            let c = ((h >> shift) & 0xff) as f64 / 255.;
            if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    fn contrast(fg: u32, bg: u32) -> f64 {
        let (a, b) = (luminance(fg), luminance(bg));
        let (hi, lo) = (a.max(b), a.min(b));
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn every_palette_is_readable_on_every_surface() {
        let text = [Tok::Fg, Tok::FgStrong, Tok::FgMuted, Tok::FgDim, Tok::AccentText, Tok::Blue, Tok::Green, Tok::Warn, Tok::Danger, Tok::Folder];
        let surfaces = [Tok::BgTitle, Tok::BgSide, Tok::BgEditor, Tok::BgElevated, Tok::BgHover, Tok::Select];
        for p in PALETTES.iter() {
            for t in text {
                for s in surfaces {
                    let r = contrast(p.hex(t), p.hex(s));
                    assert!(r >= 4.5, "{}: {:?} on {:?} is only {r:.2}:1", p.id, t, s);
                }
            }
            let r = contrast(p.hex(Tok::OnAccent), p.hex(Tok::Accent));
            assert!(r >= 5.1, "{}: OnAccent on Accent is only {r:.2}:1", p.id);
        }
        let cream = find("tavryne-blue").unwrap();
        let (_, strongest) = glass_pop_opacity(cream.id, Some(Visibility::Strong));
        let (_, subtle) = glass_pop_opacity(cream.id, Some(Visibility::Subtle));
        assert!(strongest < subtle && subtle < glass_pop_opacity(cream.id, None).1);
        let over_black = mix(0, cream.elevated, strongest);
        for t in text {
            let r = contrast(cream.hex(t), over_black);
            assert!(
                r >= 4.5,
                "{}: {t:?} on popup over black is only {r:.2}:1",
                cream.id
            );
        }
    }

    #[test]
    fn pick_mono_font_falls_back_to_installed_monospace() {
        let win10 = vec!["Segoe UI".to_string(), "Consolas".to_string(), "Courier New".to_string()];
        assert_eq!(pick_mono_font("Cascadia Code", &win10), "Consolas");
        assert_eq!(pick_mono_font("Courier New", &win10), "Courier New");
        let with_cascadia = vec!["Cascadia Code".to_string(), "Consolas".to_string()];
        assert_eq!(pick_mono_font("Cascadia Code", &with_cascadia), "Cascadia Code");
    }

    #[test]
    fn extension_palettes_join_the_list_and_can_be_selected() {
        let _theme = own_theme_state();
        let mut p = Palette { ..PALETTES[1] };
        p.id = "vsx:test.theme/one";
        p.name = "One";
        let leaked: &'static Palette = Box::leak(Box::new(p));
        set_extra(vec![leaked]);
        assert!(all().iter().any(|p| p.id == "vsx:test.theme/one"));
        assert_eq!(find("vsx:test.theme/one").map(|p| p.name), Some("One"));
        set("vsx:test.theme/one", None);
        assert_eq!(palette().id, "vsx:test.theme/one");
        set_extra(Vec::new());
        set("vsx:test.theme/one", None);
        assert_eq!(palette().id, PALETTES[0].id);
    }

    #[test]
    fn a_theme_change_fades_between_the_palettes() {
        let _theme = own_theme_state();
        assert_eq!(mix(0x000000, 0xffffff, 0.), 0x000000);
        assert_eq!(mix(0x000000, 0xffffff, 1.), 0xffffff);
        assert_eq!(mix(0x102030, 0x304050, 0.5), 0x203040);
        assert!(find("tavryne-sky").is_some_and(|p| p.dark));
        set("tavryne-dark", None);
        let snap = snapshot_live();
        set("tavryne-cream", None);
        fade_from_snapshot(snap, std::time::Duration::from_millis(260), true);
        assert!(fading());
        let mid = snapshot_live();
        assert_ne!(mid.editor, PALETTES[1].editor);
        *FADE_STATE.write().unwrap_or_else(|e| e.into_inner()) = None;
        assert!(!fading());
    }

    #[test]
    fn tavryne_blue_comes_in_light_and_dark() {
        for id in ["tavryne-blue", "tavryne-blue-dark"] {
            assert!(PALETTES.iter().any(|p| p.id == id), "{id} palette is missing");
        }
    }

    #[test]
    fn color_lut_matches_uncached_across_modes_and_is_fast() {
        let _theme = own_theme_state();
        *FADE_STATE.write().unwrap_or_else(|e| e.into_inner()) = None;
        FADING_ACTIVE.store(false, Ordering::Relaxed);
        set_glass(false);
        set_scene_backdrop(false);
        for (id, vis) in [
            ("tavryne-dark", None),
            ("tavryne-cream", Some(Visibility::Balanced)),
            ("tavryne-blue-dark", None),
        ] {
            set(id, vis);
            set_glass(vis.is_none());
            for tok in Tok::ALL {
                assert_eq!(c(tok), c_uncached(tok), "LUT mismatch for {id} {tok:?}");
            }
        }
        set("tavryne-dark", None);
        set_glass(false);
        let t0 = std::time::Instant::now();
        let mut sum = 0.0f32;
        for i in 0..2000usize {
            let col = c(Tok::ALL[i % Tok::COUNT]);
            sum += col.l + col.a;
        }
        let elapsed = t0.elapsed();
        std::hint::black_box(sum);
        eprintln!("theme::c LUT 2,000 lookups: {:?} ({:.2} ns/lookup)", elapsed, elapsed.as_nanos() as f64 / 2000.0);
        assert!(elapsed.as_millis() < 10);
    }
}

pub fn glass_fill() -> Background {
    glass_with(0.9, 0.84)
}

pub fn glass_pop_fill() -> Background {
    let base: Hsla = now(Tok::BgElevated);
    if !glass() {
        return base.into();
    }
    let dark = live_dark();
    let top = Hsla {
        l: (base.l + if dark { 0.05 } else { 0.03 }).clamp(0., 1.),
        ..base
    };
    let (a_top, a_bottom) = glass_pop_opacity(palette().id, image());
    linear_gradient(180., linear_color_stop(top.opacity(a_top), 0.), linear_color_stop(base.opacity(a_bottom), 1.))
}

fn glass_pop_opacity(theme: &str, backdrop: Option<Visibility>) -> (f32, f32) {
    match (theme, backdrop) {
        ("tavryne-blue", Some(vis)) => (0.96 - vis.strength() * 0.28, 0.94 - vis.strength() * 0.36),
        _ => (0.97, 0.95),
    }
}

pub fn glass_pop_edge() -> Hsla {
    if live_dark() {
        gpui_kit::hsla(0., 0., 1., 0.14)
    } else {
        gpui_kit::hsla(0., 0., 0., 0.09)
    }
}

fn glass_with(top_a: f32, bottom_a: f32) -> Background {
    let base: Hsla = now(Tok::BgElevated);
    if !glass() && image().is_none() {
        return base.into();
    }
    let lift = if live_dark() { 0.06 } else { -0.03 };
    let top = Hsla {
        l: (base.l + lift).clamp(0., 1.),
        ..base
    };
    linear_gradient(
        180.,
        linear_color_stop(top.opacity(top_a), 0.),
        linear_color_stop(base.opacity(bottom_a), 1.),
    )
}

pub fn glass_edge() -> Hsla {
    if live_dark() {
        gpui_kit::hsla(0., 0., 1., 0.10)
    } else {
        gpui_kit::hsla(0., 0., 0., 0.10)
    }
}

pub trait GlassExt: gpui_kit::Styled + Sized {
    fn glass(self) -> Self {
        self.bg(glass_fill()).border_1().border_color(glass_edge()).rounded(gpui_kit::px(6.)).shadow_lg()
    }
    fn glass_pop(self) -> Self {
        self.bg(glass_pop_fill()).border_1().border_color(glass_pop_edge()).rounded(gpui_kit::px(6.)).shadow_lg()
    }
}
impl<T: gpui_kit::Styled> GlassExt for T {}

pub fn has_backdrop() -> bool {
    image().is_some()
}
