//! Workspace search benchmarks.
//!
//! Run with `cargo bench -p tavryne-filesystem --bench search`.

use std::fs;

use criterion::{Criterion, criterion_group, criterion_main};
use tavryne_filesystem::{SearchOptions, search_workspace};
use tempfile::TempDir;

/// Build a synthetic project with the requested number of files.
fn project(files: usize, lines: usize) -> TempDir {
    let directory = TempDir::new().expect("temp directory");
    for file in 0..files {
        let module = directory.path().join(format!("module_{}", file / 100));
        fs::create_dir_all(&module).expect("create module");
        let mut text = String::with_capacity(lines * 28);
        for line in 0..lines {
            if line % 7 == 0 {
                text.push_str(&format!("let needle_{line} = {line};\n"));
            } else {
                text.push_str(&format!("let value_{line} = {line};\n"));
            }
        }
        fs::write(module.join(format!("file_{file}.rs")), text).expect("write file");
    }
    directory
}

fn search(c: &mut Criterion) {
    let directory = project(1_000, 40);
    let options = SearchOptions {
        query: "needle_".to_string(),
        respect_gitignore: false,
        ..SearchOptions::default()
    };

    let mut group = c.benchmark_group("search");
    group.bench_function("1000_files", |b| {
        b.iter(|| search_workspace(directory.path(), &options).expect("search"));
    });
    group.finish();
}

criterion_group!(benches, search);
criterion_main!(benches);
