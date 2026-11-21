# Performance

Performance is measured, not assumed. These are engineering targets, not
guarantees; record results on the reference machine and update the table when a
release changes the numbers.

| Metric | Target |
| --- | --- |
| Cold startup | Under 500 ms |
| Idle memory | Under 100 MB |
| Memory with 10 open files | Under 150 MB |
| Small-file opening | Under 100 ms |
| Typing latency | Under 16 ms at p95 |
| Theme switching | Under 100 ms |
| Search responsiveness | Under 200 ms for typical projects |
| Idle CPU | Near 0% |
| Background indexing | None by default |

## Criterion benchmarks

```bash
cargo bench -p tavryne-buffer --bench editing
cargo bench -p tavryne-filesystem --bench search
cargo bench -p tavryne-syntax --bench syntax
cargo bench -p tavryne-app --bench startup
```

| Bench | Covers |
| --- | --- |
| `editing` | Insert, undo/redo and line lookup in a rope-backed document |
| `search` | Gitignore-aware workspace search over a generated project |
| `syntax` | Parsing and semantic token spans for supported languages |
| `startup` | Configuration, theme, keymap and session loading without a window |

The startup benchmark excludes eframe because the window belongs to the
platform shell. Measure cold process startup end to end with a release binary:

```bash
hyperfine --warmup 3 './target/release/tavryne --portable'
```

## Renderer comparison

`glow` is the default because it has the widest driver compatibility. `wgpu` is
available as a feature and must be compared per platform before it can become
the default:

```bash
cargo run --release --no-default-features --features wgpu
```

Run the same workspace, scrolling and typing scenario with each build and
record:

- cold startup (hyperfine),
- idle and loaded memory (`/usr/bin/time -v`, or `heaptrack`),
- dropped frames or visible stutter while scrolling a large file,
- terminal throughput while a build prints output.

Do not change the default based on one machine. The renderer is a compile-time
feature, so application logic and editor benchmarks stay identical.

## Memory

There is no portable, zero-dependency memory profiler. Use the platform tool:

| Platform | Tool |
| --- | --- |
| Linux | `/usr/bin/time -v`, `heaptrack`, `massif` |
| macOS | Instruments (Allocations) |
| Windows | Task Manager / Visual Studio diagnostic tools |

Measure an empty window, one file, ten files, a large file, the terminal and a
running search separately.

## Rules that protect latency

1. Render only visible lines.
2. Keep one rope document per tab; never copy the file per keystroke.
3. Move searches, formatting, git status and CodeRun discovery to background
   workers.
4. Tag background results with a revision or generation and discard stale work.
5. Debounce filesystem refreshes and git status.
6. Poll faster only while something is happening (terminal, background work).
7. Keep terminal scrollback and search result lists bounded.
