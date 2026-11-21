//! Syntax highlighting benchmarks.
//!
//! Run with `cargo bench -p tavryne-syntax --bench syntax`.

use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use tavryne_syntax::{Language, highlight_text};

fn rust_source(lines: usize) -> String {
    let mut text = String::with_capacity(lines * 96);
    for index in 0..lines {
        text.push_str(&format!(
            "fn function_{index}(value: i64) -> i64 {{ // comment\n    \
             let result = value * {index} + 1;\n    result\n}}\n"
        ));
    }
    text
}

fn highlight(c: &mut Criterion) {
    let text = rust_source(5_000);
    let mut group = c.benchmark_group("syntax");
    group.throughput(Throughput::Bytes(text.len() as u64));
    group.bench_function("rust/5000_lines", |b| {
        b.iter(|| highlight_text(black_box(&text), Language::Rust));
    });
    group.finish();
}

fn incremental_update(c: &mut Criterion) {
    let text = rust_source(5_000);
    let mut highlighter = tavryne_syntax::SyntaxHighlighter::new(Language::Rust);
    highlighter.update(&text, 0);

    let edited = text.replacen("value * 10", "value * 11", 1);
    let mut group = c.benchmark_group("syntax/incremental");
    group.bench_function("one_edit_5000_lines", |b| {
        b.iter(|| highlighter.update(black_box(&edited), 10));
    });
    group.finish();
}

criterion_group!(benches, highlight, incremental_update);
criterion_main!(benches);
