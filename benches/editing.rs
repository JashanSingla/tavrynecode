//! Buffer and editor throughput benchmarks.
//!
//! Run with `cargo bench -p tavryne-buffer --bench editing`.

use criterion::{BatchSize, Criterion, Throughput, criterion_group, criterion_main};
use tavryne_buffer::Document;

/// A representative source file of roughly 32 bytes per line.
fn source(lines: usize) -> String {
    let mut text = String::with_capacity(lines * 32);
    for index in 0..lines {
        text.push_str(&format!("let value_{index} = {index};\n"));
    }
    text
}

fn insert_middle(c: &mut Criterion) {
    let text = source(16_000);
    let mut group = c.benchmark_group("buffer/insert");
    group.throughput(Throughput::Bytes(text.len() as u64));
    group.bench_function("500kb_middle", |b| {
        b.iter_batched(
            || Document::new(&text),
            |mut document| {
                let middle = document.len_chars() / 2;
                document
                    .insert(middle, "let inserted = 1;\n")
                    .expect("insert");
                document
            },
            BatchSize::LargeInput,
        );
    });
    group.finish();
}

fn undo_redo(c: &mut Criterion) {
    let text = source(16_000);
    let mut document = Document::new(&text);
    let middle = document.len_chars() / 2;
    document
        .insert(middle, "let inserted = 1;\n")
        .expect("insert");

    let mut group = c.benchmark_group("buffer/undo_redo");
    group.bench_function("single_edit", |b| {
        b.iter(|| {
            document.undo();
            document.redo();
        });
    });
    group.finish();
}

fn line_lookup(c: &mut Criterion) {
    let text = source(16_000);
    let document = Document::new(&text);
    let last = document.line_count().saturating_sub(1);

    let mut group = c.benchmark_group("buffer/line_lookup");
    group.bench_function("last_line_text", |b| {
        b.iter(|| document.line_text(last));
    });
    group.bench_function("line_col_last", |b| {
        b.iter(|| document.line_col(document.len_chars().saturating_sub(1)));
    });
    group.finish();
}

criterion_group!(benches, insert_middle, undo_redo, line_lookup);
criterion_main!(benches);
