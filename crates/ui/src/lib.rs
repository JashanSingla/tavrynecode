//! The egui/eframe user interface for Tavryne Code.
//!
//! The UI is a rendering and input layer over [`tavryne_app::Application`].
//! Filesystem mutations, editing, search, formatting and CodeRun all live in
//! the application core; this crate only draws state and forwards user intent.

mod activity;
mod app;
mod breadcrumbs;
mod command_palette;
mod design;
mod dialogs;
mod editor_widget;
mod file_icons;
mod git;
mod icons;
mod keymap;
mod minimap;
mod sidebar;
mod statusbar;
mod style;
mod tabs;
mod terminal_view;
mod titlebar;
mod util;
mod walkthrough;
mod welcome;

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
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tavryne Code")
            .with_app_id("tavryne-code")
            .with_decorations(false)
            .with_inner_size([1180.0, 600.0])
            .with_min_inner_size([680.0, 420.0]),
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
