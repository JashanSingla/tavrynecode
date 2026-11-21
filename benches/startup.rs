//! Startup benchmarks for the toolkit-independent application core.
//!
//! Run with `cargo bench -p tavryne-app --bench startup`.
//!
//! This measures configuration, theme, keymap and session loading. The window
//! itself is excluded because eframe owns it; use `hyperfine` or the release
//! binary to measure cold process startup end to end.

use criterion::{Criterion, criterion_group, criterion_main};
use tavryne_app::Application;
use tavryne_config::{Config, ConfigPaths};

fn startup(c: &mut Criterion) {
    let directory = tempfile::tempdir().expect("temp directory");
    let paths = ConfigPaths::portable(directory.path());
    paths.ensure_dirs().expect("config directories");

    let mut config = Config::with_paths(paths).expect("config");
    // Keep the benchmark deterministic: no CodeRun probe and no session files.
    config.settings.tools.coderun.enabled = false;
    config.settings.session.restore_workspace = false;
    config.settings.session.restore_open_files = false;

    let mut group = c.benchmark_group("startup");
    group.bench_function("application_new", |b| {
        b.iter(|| Application::new(config.clone()));
    });
    group.finish();
}

criterion_group!(benches, startup);
criterion_main!(benches);
