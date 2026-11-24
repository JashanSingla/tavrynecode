//! The egui/eframe user interface for Tavryne Code.
//!
//! The UI is a rendering and input layer over [`tavryne_app::Application`].
//! Filesystem mutations, editing, search, formatting and CodeRun all live in
//! the application core; this crate only draws state and forwards user intent.

mod activity;
mod agent_settings_view;
mod agent_view;
mod app;
mod background;
mod breadcrumbs;
mod command_palette;
mod design;
mod dialogs;
mod diff_view;
mod editor_widget;
mod extensions_view;
mod file_icons;
mod fluxdoc_view;
mod git;
mod github_view;
mod icons;
mod keymap;
mod liveshare_view;
mod minimap;
mod preview_view;
mod remote_view;
mod run_view;
mod sidebar;
mod statusbar;
mod style;
mod tabs;
mod terminal_view;
mod theme_menu;
mod titlebar;
mod util;
mod viewer_view;
mod walkthrough;
mod welcome;
mod whats_new_view;
mod worktree_view;

pub use app::TavryneApp;

use tavryne_config::Config;

/// Open the editor window and run until it closes.
///
/// The configuration is moved into the application core on the first frame.
/// Building [`TavryneApp`] never blocks on CodeRun discovery or a terminal.
pub fn run(config: Config) -> eframe::Result<()> {
    run_with_paths(config, Vec::new(), None)
}

/// Open the editor window with files or folders from the command line.
///
/// `run_file` is opened and handed to CodeRun once the window is ready.
pub fn run_with_paths(
    config: Config,
    paths: Vec<std::path::PathBuf>,
    run_file: Option<std::path::PathBuf>,
) -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Tavryne Code")
        .with_app_id("tavryne-code")
        .with_decorations(false)
        .with_inner_size([1180.0, 600.0])
        .with_min_inner_size([680.0, 420.0]);
    if let Some(icon) = app_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Tavryne Code",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            // Bind the embedded faces before the first pass: `set_fonts` takes
            // effect on the next frame, and the chrome uses the medium family
            // during that first pass.
            style::install_fonts(&cc.egui_ctx);
            let mut app = TavryneApp::new(config);
            app.open_startup(&paths, run_file);
            Ok(Box::new(app))
        }),
    )
}

/// The window icon, decoded from the 128 px runtime cut in `assets/icons`.
///
/// Window managers request at most 128 px, so decoding the 512 px packaging
/// master at launch only cost time and memory.
fn app_icon() -> Option<egui::IconData> {
    let image = image::load_from_memory(include_bytes!("../../../assets/icons/tavryne-128.png"))
        .ok()?
        .into_rgba8();
    let (width, height) = image.dimensions();
    Some(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    })
}
