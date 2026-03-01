use gpui_kit::{prelude::FluentBuilder, *};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

const SCREENTONE_LIGHT_PATH: &str = "backgrounds/screentone-light.webp";
const SCREENTONE_DARK_PATH: &str = "backgrounds/screentone-dark.webp";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene {
    Screentone,
}

impl Scene {
    pub const DEFAULT: Scene = Scene::Screentone;
    pub const ALL: [Scene; 1] = [Self::DEFAULT];

    pub fn id(self) -> &'static str {
        match self {
            Scene::Screentone => "screentone",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Scene::Screentone => "Screentone",
        }
    }

    pub fn asset_path(self, dark: bool) -> &'static str {
        match (self, dark) {
            (Scene::Screentone, true) => SCREENTONE_DARK_PATH,
            (Scene::Screentone, false) => SCREENTONE_LIGHT_PATH,
        }
    }

    pub fn from_id(id: &str) -> Option<Scene> {
        Scene::ALL.into_iter().find(|s| s.id() == id)
    }
}

pub fn load_asset(path: &str) -> Option<&'static [u8]> {
    match path {
        SCREENTONE_LIGHT_PATH => Some(include_bytes!("../assets/backgrounds/screentone-light.webp")),
        SCREENTONE_DARK_PATH => Some(include_bytes!("../assets/backgrounds/screentone-dark.webp")),
        _ => None,
    }
}

static SCENE: AtomicU8 = AtomicU8::new(0);

pub fn set(scene: Option<Scene>) {
    let n = scene
        .and_then(|s| Scene::ALL.iter().position(|x| *x == s))
        .map_or(0, |i| i as u8 + 1);
    SCENE.store(n, Ordering::Relaxed);
}

pub fn current() -> Option<Scene> {
    match SCENE.load(Ordering::Relaxed) {
        0 => None,
        n => Scene::ALL.get(n as usize - 1).copied(),
    }
}

pub fn active() -> bool {
    current().is_some()
}

pub fn preview(scene: Scene) -> impl IntoElement {
    img(scene.asset_path(crate::theme::live_dark()))
        .size_full()
        .object_fit(ObjectFit::Cover)
}

pub struct Shell {
    workbench: Entity<crate::workbench::Workbench>,
}

impl Shell {
    pub fn new(workbench: Entity<crate::workbench::Workbench>, _cx: &mut Context<Self>) -> Self {
        Shell { workbench }
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        window.set_rem_size(crate::theme::rem());
        let mut style = StyleRefinement::default();
        style.size.width = Some(relative(1.).into());
        style.size.height = Some(relative(1.).into());
        static SCENE_ONLY: OnceLock<bool> = OnceLock::new();
        let only = *SCENE_ONLY
            .get_or_init(|| std::env::var_os("TAVRYNECODE_SCENE_ONLY").is_some_and(|v| v == "1"));
        let vp = window.viewport_size();
        let scene = if vp.width > px(1.) && vp.height > px(1.)
            && (only || crate::theme::has_scene_backdrop())
        {
            current()
        } else {
            None
        };
        div()
            .size_full()
            .relative()
            .when_some(scene, |d, s| {
                d.child(
                    img(s.asset_path(crate::theme::live_dark()))
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                )
            })
            .when(!only, |d| d.child(self.workbench.clone().cached(style)))
    }
}

#[cfg(test)]
mod tests {
    use super::{load_asset, Scene};

    #[test]
    fn scene_ids_round_trip_and_assets_load() {
        for s in Scene::ALL {
            assert_eq!(Scene::from_id(s.id()), Some(s));
            assert!(load_asset(s.asset_path(false)).is_some_and(|b| !b.is_empty()));
            assert!(load_asset(s.asset_path(true)).is_some_and(|b| !b.is_empty()));
        }
        assert_eq!(Scene::from_id("none"), None);
        for removed in [
            "sky",
            "ocean",
            "river",
            "beach",
            "mountains",
            "anime",
            "aurora",
            "rain",
            "snow",
            "desert",
            "forest",
            "space",
        ] {
            assert_eq!(Scene::from_id(removed), None);
        }
    }
}
