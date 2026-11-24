//! Line diff engine and the unified/split diff viewer.
//!
//! The engine half of this module is pure Rust. It turns two strings into a
//! [`FileDiff`] with unified hunks, three lines of context and old/new line
//! numbers. The viewer half draws that model with egui and only reports intent
//! through [`DiffAction`]; it never writes files.
//!
//! The diff itself is computed once per `(old, new)` pair and cached in egui's
//! temporary memory, so scrolling a large diff does not repeat the algorithm
//! every frame.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use egui::{
    Align, Align2, Button, Color32, Label, Layout, Rect, RichText, ScrollArea, Sense, Stroke, Ui,
};
use tavryne_theme::Theme;

use crate::design;
use crate::util::{color32, color32_alpha};

// Engine limits ------------------------------------------------------------

/// Lines of context kept on each side of a changed run.
const CONTEXT_LINES: usize = 3;
/// Inputs larger than this fall back to a coarse prefix/suffix diff.
const MAX_DIFF_LINES: usize = 20_000;
/// Upper bound on the LCS table. 4M cells is 16 MiB of `u32`.
const MAX_LCS_CELLS: usize = 4_000_000;
/// Upper bound on each side of the middle of a coarse diff.
const MAX_COARSE_MIDDLE: usize = 10_000;

// Viewer metrics -----------------------------------------------------------

const CODE_FONT: f32 = 9.5;
const GUTTER_FONT: f32 = 8.5;
const UI_FONT: f32 = 10.0;
const BUTTON_FONT: f32 = 9.0;
const STAT_FONT: f32 = 9.0;
const DETAIL_FONT: f32 = 8.5;
const ROW_HEIGHT: f32 = 15.0;
const CHAR_WIDTH: f32 = 5.75;
const GUTTER_PAD: f32 = 12.0;
const SIGN_WIDTH: f32 = 12.0;
const TEXT_PAD: f32 = 8.0;
const MIN_TEXT_WIDTH: f32 = 48.0;
/// Characters shown before a line is truncated in the non-wrapping view.
const MAX_TRUNCATE_CHARS: usize = 400;
/// A single wrapped line is never expanded beyond this many characters.
const MAX_WRAP_CHARS: usize = 2_000;
const COPIED_SECONDS: f64 = 1.4;
const SPLIT_DIVIDER: f32 = 1.0;

// -------------------------------------------------------------------------
// Diff engine
// -------------------------------------------------------------------------

/// The role of one row in a diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiffLineKind {
    /// Unchanged line, included as hunk context.
    Context,
    /// Line that only exists in the new text.
    Added,
    /// Line that only exists in the old text.
    Removed,
    /// `@@ -old,count +new,count @@` header that starts a hunk.
    Hunk,
}

/// One row of a [`FileDiff`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    /// One-based number in the old text, for context and removed lines.
    pub old_no: Option<u32>,
    /// One-based number in the new text, for context and added lines.
    pub new_no: Option<u32>,
    /// Line content without the `+`/`-`/space prefix and without `\r`.
    /// Hunk rows hold the full `@@ ... @@` header.
    pub text: String,
}

/// A rendered line diff.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileDiff {
    pub lines: Vec<DiffLine>,
    pub added: usize,
    pub removed: usize,
    /// True when the input was too large or too expensive for a full LCS and
    /// only the changed regions were approximated.
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy)]
enum Edit {
    Same { old: usize, new: usize },
    Del { old: usize, new_at: usize },
    Add { old_at: usize, new: usize },
}

impl Edit {
    fn old_pos(self) -> usize {
        match self {
            Self::Same { old, .. } | Self::Del { old, .. } => old,
            Self::Add { old_at, .. } => old_at,
        }
    }

    fn new_pos(self) -> usize {
        match self {
            Self::Same { new, .. } | Self::Add { new, .. } => new,
            Self::Del { new_at, .. } => new_at,
        }
    }

    fn is_same(self) -> bool {
        matches!(self, Self::Same { .. })
    }
}

/// Split text into lines, normalising CRLF to LF and leaving the content of
/// each line untouched apart from the trailing `\r`.
fn split_lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}

fn to_line_no(index: usize) -> u32 {
    u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX)
}

/// Produce a unified line diff between `old` and `new`.
///
/// Unchanged runs longer than six lines are collapsed: only three lines of
/// context around each change are kept and each kept run gets a `@@` header.
/// Identical inputs produce an empty [`FileDiff::lines`].
///
/// Inputs above [`MAX_DIFF_LINES`], or whose changed middle is too large for
/// the LCS table, are diffed coarsely from their common prefix and suffix and
/// [`FileDiff::truncated`] is set.
pub fn diff_lines(old: &str, new: &str) -> FileDiff {
    let a = split_lines(old);
    let b = split_lines(new);

    if a.len() > MAX_DIFF_LINES || b.len() > MAX_DIFF_LINES {
        let (ops, capped) = coarse_ops(&a, &b);
        let mut diff = build_diff(&a, &b, &ops, true || capped);
        // Identical huge files still have an exact answer: there is no change.
        if a == b {
            diff.truncated = false;
        }
        return diff;
    }

    match lcs_ops(&a, &b) {
        Some(ops) => build_diff(&a, &b, &ops, false),
        None => {
            let (ops, _) = coarse_ops(&a, &b);
            build_diff(&a, &b, &ops, true)
        }
    }
}

/// Number of added and removed lines between two texts.
///
/// Returns `(added, removed)`. For truncated inputs the counts describe the
/// rows that were actually produced.
#[cfg(test)]
pub fn diff_stats(old: &str, new: &str) -> (usize, usize) {
    let diff = diff_lines(old, new);
    (diff.added, diff.removed)
}

/// Classic LCS table over the changed middle, with the common prefix and
/// suffix trimmed first. Returns `None` when the table would be too large.
fn lcs_ops(a: &[&str], b: &[&str]) -> Option<Vec<Edit>> {
    let prefix_limit = a.len().min(b.len());
    let mut prefix = 0;
    while prefix < prefix_limit && a[prefix] == b[prefix] {
        prefix += 1;
    }

    let suffix_limit = (a.len() - prefix).min(b.len() - prefix);
    let mut suffix = 0;
    while suffix < suffix_limit && a[a.len() - 1 - suffix] == b[b.len() - 1 - suffix] {
        suffix += 1;
    }

    let am = &a[prefix..a.len() - suffix];
    let bm = &b[prefix..b.len() - suffix];
    if am.len().saturating_mul(bm.len()) > MAX_LCS_CELLS {
        return None;
    }

    let n = am.len();
    let m = bm.len();
    let width = m + 1;
    let mut table = vec![0u32; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i * width + j] = if am[i] == bm[j] {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }

    let mut ops = Vec::with_capacity(a.len() + b.len());
    for k in 0..prefix {
        ops.push(Edit::Same { old: k, new: k });
    }

    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && am[i] == bm[j] {
            ops.push(Edit::Same {
                old: prefix + i,
                new: prefix + j,
            });
            i += 1;
            j += 1;
        } else if j < m && (i == n || table[(i + 1) * width + j] < table[i * width + j + 1]) {
            ops.push(Edit::Add {
                old_at: prefix + i,
                new: prefix + j,
            });
            j += 1;
        } else if i < n {
            ops.push(Edit::Del {
                old: prefix + i,
                new_at: prefix + j,
            });
            i += 1;
        } else {
            ops.push(Edit::Add {
                old_at: prefix + i,
                new: prefix + j,
            });
            j += 1;
        }
    }

    for k in 0..suffix {
        ops.push(Edit::Same {
            old: a.len() - suffix + k,
            new: b.len() - suffix + k,
        });
    }

    Some(ops)
}

/// Coarse diff: common prefix, all remaining old lines removed, all remaining
/// new lines added, common suffix. Only a few context lines on each side are
/// kept because hunk headers carry the exact line numbers.
fn coarse_ops(a: &[&str], b: &[&str]) -> (Vec<Edit>, bool) {
    let prefix_limit = a.len().min(b.len());
    let mut prefix = 0;
    while prefix < prefix_limit && a[prefix] == b[prefix] {
        prefix += 1;
    }

    let suffix_limit = (a.len() - prefix).min(b.len() - prefix);
    let mut suffix = 0;
    while suffix < suffix_limit && a[a.len() - 1 - suffix] == b[b.len() - 1 - suffix] {
        suffix += 1;
    }

    let old_middle = &a[prefix..a.len() - suffix];
    let new_middle = &b[prefix..b.len() - suffix];

    let old_take = old_middle.len().min(MAX_COARSE_MIDDLE);
    let new_take = new_middle.len().min(MAX_COARSE_MIDDLE);
    let capped = old_take < old_middle.len() || new_take < new_middle.len();

    let mut ops = Vec::with_capacity(2 * CONTEXT_LINES + old_take + new_take);

    // Keep the tail of the prefix: its real indices keep the hunk offsets
    // correct without materialising an arbitrarily large common prefix.
    let prefix_keep = prefix.min(CONTEXT_LINES);
    for k in (prefix - prefix_keep)..prefix {
        ops.push(Edit::Same { old: k, new: k });
    }

    for k in 0..old_take {
        ops.push(Edit::Del {
            old: prefix + k,
            new_at: prefix + new_middle.len(),
        });
    }
    for k in 0..new_take {
        ops.push(Edit::Add {
            old_at: prefix + old_middle.len(),
            new: prefix + k,
        });
    }

    let suffix_keep = suffix.min(CONTEXT_LINES);
    for k in 0..suffix_keep {
        ops.push(Edit::Same {
            old: a.len() - suffix + k,
            new: b.len() - suffix + k,
        });
    }

    (ops, capped)
}

fn build_diff(a: &[&str], b: &[&str], ops: &[Edit], truncated: bool) -> FileDiff {
    let mut diff = FileDiff {
        lines: Vec::new(),
        added: 0,
        removed: 0,
        truncated,
    };

    let changes: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, op)| !op.is_same())
        .map(|(index, _)| index)
        .collect();
    if changes.is_empty() {
        return diff;
    }

    let mut cursor = 0;
    while cursor < changes.len() {
        let first = changes[cursor];
        let mut last = first;
        cursor += 1;

        // Merge when the two changed runs would share or touch their context.
        while cursor < changes.len() && changes[cursor] <= last + 2 * CONTEXT_LINES + 1 {
            last = changes[cursor];
            cursor += 1;
        }

        let start = first.saturating_sub(CONTEXT_LINES);
        let end = (last + CONTEXT_LINES + 1).min(ops.len());
        let hunk = &ops[start..end];

        let old_count = hunk
            .iter()
            .filter(|op| !matches!(op, Edit::Add { .. }))
            .count();
        let new_count = hunk
            .iter()
            .filter(|op| !matches!(op, Edit::Del { .. }))
            .count();

        let old_start = if old_count == 0 {
            hunk.first().map(|op| op.old_pos()).unwrap_or(0)
        } else {
            hunk.iter()
                .find(|op| !matches!(op, Edit::Add { .. }))
                .map(|op| op.old_pos() + 1)
                .unwrap_or(1)
        };
        let new_start = if new_count == 0 {
            hunk.first().map(|op| op.new_pos()).unwrap_or(0)
        } else {
            hunk.iter()
                .find(|op| !matches!(op, Edit::Del { .. }))
                .map(|op| op.new_pos() + 1)
                .unwrap_or(1)
        };

        diff.lines.push(DiffLine {
            kind: DiffLineKind::Hunk,
            old_no: None,
            new_no: None,
            text: format!("@@ -{old_start},{old_count} +{new_start},{new_count} @@"),
        });

        for op in hunk {
            match *op {
                Edit::Same { old, new } => {
                    let text = a.get(old).copied().unwrap_or_default().to_owned();
                    diff.lines.push(DiffLine {
                        kind: DiffLineKind::Context,
                        old_no: Some(to_line_no(old)),
                        new_no: Some(to_line_no(new)),
                        text,
                    });
                }
                Edit::Del { old, .. } => {
                    let text = a.get(old).copied().unwrap_or_default().to_owned();
                    diff.removed += 1;
                    diff.lines.push(DiffLine {
                        kind: DiffLineKind::Removed,
                        old_no: Some(to_line_no(old)),
                        new_no: None,
                        text,
                    });
                }
                Edit::Add { new, .. } => {
                    let text = b.get(new).copied().unwrap_or_default().to_owned();
                    diff.added += 1;
                    diff.lines.push(DiffLine {
                        kind: DiffLineKind::Added,
                        old_no: None,
                        new_no: Some(to_line_no(new)),
                        text,
                    });
                }
            }
        }
    }

    diff
}

// -------------------------------------------------------------------------
// Viewer state and public entry point
// -------------------------------------------------------------------------

/// What the user asked the diff viewer to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiffAction {
    #[default]
    None,
    Close,
    Apply,
    Revert,
}

/// Persistent presentation choices for the diff viewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffUiState {
    /// Side-by-side columns instead of one unified column.
    pub split: bool,
    /// Wrap long lines instead of truncating them.
    pub wrap: bool,
    /// Draw spaces and tabs as visible glyphs.
    pub show_whitespace: bool,
    /// Whether the header offers Apply and Revert. Read-only previews hide them.
    pub editable: bool,
}

impl Default for DiffUiState {
    fn default() -> Self {
        Self {
            split: false,
            wrap: false,
            show_whitespace: false,
            editable: true,
        }
    }
}

/// Draw the diff viewer for `old` → `new`.
///
/// The caller owns the text and applies the returned action. The viewer only
/// reads the text and uses egui's clipboard for line copies.
pub fn show(
    ui: &mut Ui,
    old: &str,
    new: &str,
    title: &str,
    theme: &tavryne_theme::Theme,
    state: &mut DiffUiState,
) -> DiffAction {
    let diff = cached_diff(ui, old, new);
    let mut action = DiffAction::None;

    show_header(ui, title, &diff, theme, state, &mut action);
    ui.separator();

    if diff.truncated {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Large file: only changed regions are shown.")
                    .font(design::mono(DETAIL_FONT))
                    .color(color32(theme.colors.warning)),
            )
            .on_hover_text(
                "The file is larger than the line-by-line diff limit, so the viewer \
                 fell back to a coarse prefix/suffix comparison.",
            );
        });
        ui.add_space(2.0);
    }

    if diff.lines.is_empty() {
        ui.add_space(6.0);
        ui.label(
            RichText::new("No changes")
                .font(design::mono(UI_FONT))
                .color(color32(theme.colors.muted)),
        );
        return action;
    }

    if state.split {
        show_split(ui, &diff, theme, state);
    } else {
        show_unified(ui, &diff, theme, state);
    }

    action
}

// -------------------------------------------------------------------------
// Diff cache
// -------------------------------------------------------------------------

#[derive(Clone)]
struct CachedDiff {
    hash: u64,
    diff: FileDiff,
}

fn content_hash(old: &str, new: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    old.hash(&mut hasher);
    new.hash(&mut hasher);
    hasher.finish()
}

/// Diff once per content pair and keep it in egui's temporary memory.
fn cached_diff(ui: &Ui, old: &str, new: &str) -> FileDiff {
    let id = ui.make_persistent_id("tavryne-diff-view");
    let hash = content_hash(old, new);

    if let Some(cached) = ui.ctx().data(|data| data.get_temp::<CachedDiff>(id)) {
        if cached.hash == hash {
            return cached.diff;
        }
    }

    let diff = diff_lines(old, new);
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            id,
            CachedDiff {
                hash,
                diff: diff.clone(),
            },
        );
    });
    diff
}

// -------------------------------------------------------------------------
// Header
// -------------------------------------------------------------------------

fn show_header(
    ui: &mut Ui,
    title: &str,
    diff: &FileDiff,
    theme: &Theme,
    state: &mut DiffUiState,
    action: &mut DiffAction,
) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let close = Button::new(RichText::new("Close").font(design::mono(BUTTON_FONT))).small();
            if ui
                .add(close)
                .on_hover_text("Close the diff viewer")
                .clicked()
            {
                *action = DiffAction::Close;
            }

            if state.editable {
                let revert =
                    Button::new(RichText::new("Revert").font(design::mono(BUTTON_FONT))).small();
                if ui
                    .add(revert)
                    .on_hover_text("Discard the modified text and keep the original")
                    .clicked()
                {
                    *action = DiffAction::Revert;
                }

                let apply = Button::new(
                    RichText::new("Apply")
                        .font(design::mono(BUTTON_FONT))
                        .color(color32(theme.colors.background)),
                )
                .fill(color32(theme.colors.accent))
                .stroke(Stroke::NONE)
                .small();
                if ui
                    .add(apply)
                    .on_hover_text("Write the modified text back")
                    .clicked()
                {
                    *action = DiffAction::Apply;
                }
            }

            if ui
                .selectable_label(
                    state.wrap,
                    RichText::new("Wrap").font(design::mono(BUTTON_FONT)),
                )
                .on_hover_text("Wrap long lines instead of truncating them")
                .clicked()
            {
                state.wrap = !state.wrap;
            }

            let mode = if state.split { "Unified" } else { "Split" };
            let mode_hint = if state.split {
                "Show one unified column"
            } else {
                "Show old and new side by side"
            };
            if ui
                .add(Button::new(
                    RichText::new(mode).font(design::mono(BUTTON_FONT)),
                ))
                .on_hover_text(mode_hint)
                .clicked()
            {
                state.split = !state.split;
            }

            if ui
                .selectable_label(
                    state.show_whitespace,
                    RichText::new("\u{00B6}").font(design::mono(BUTTON_FONT)),
                )
                .on_hover_text("Show spaces and tabs")
                .clicked()
            {
                state.show_whitespace = !state.show_whitespace;
            }

            if copied_hint_active(ui) {
                ui.label(
                    RichText::new("Copied")
                        .font(design::mono(DETAIL_FONT))
                        .color(color32(theme.colors.accent)),
                );
            }

            ui.label(
                RichText::new(format!("-{}", diff.removed))
                    .font(design::mono(STAT_FONT))
                    .color(color32(theme.colors.error)),
            );
            ui.label(
                RichText::new(format!("+{}", diff.added))
                    .font(design::mono(STAT_FONT))
                    .color(color32(theme.colors.success)),
            );

            let title = if title.is_empty() { "Diff" } else { title };
            ui.add(
                Label::new(
                    RichText::new(title)
                        .font(design::mono(UI_FONT))
                        .color(color32(theme.colors.foreground)),
                )
                .truncate(),
            )
            .on_hover_text(title);
        });
    });
}

// -------------------------------------------------------------------------
// Clipboard hint
// -------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct CopiedMark {
    at: f64,
}

fn copied_hint_active(ui: &Ui) -> bool {
    let id = ui.make_persistent_id("tavryne-diff-copied");
    let Some(mark) = ui.ctx().data(|data| data.get_temp::<CopiedMark>(id)) else {
        return false;
    };
    let now = ui.input(|input| input.time);
    let elapsed = now - mark.at;
    if (0.0..COPIED_SECONDS).contains(&elapsed) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(COPIED_SECONDS - elapsed));
        true
    } else {
        false
    }
}

fn mark_copied(ui: &Ui) {
    let id = ui.make_persistent_id("tavryne-diff-copied");
    let now = ui.input(|input| input.time);
    ui.ctx().data_mut(|data| {
        data.insert_temp(id, CopiedMark { at: now });
    });
    ui.ctx().request_repaint();
}

fn copy_line(ui: &Ui, text: &str) {
    ui.ctx().copy_text(text.to_owned());
    mark_copied(ui);
}

// -------------------------------------------------------------------------
// Row layout helpers
// -------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct RowMetrics {
    gutter: f32,
    sign: f32,
    pad: f32,
    chars_per_row: usize,
    wrap: bool,
}

#[derive(Clone, Copy)]
struct LineColors {
    bg: Option<Color32>,
    sign: &'static str,
    sign_color: Color32,
    text: Color32,
}

fn line_colors(theme: &Theme, kind: DiffLineKind) -> LineColors {
    let foreground = color32(theme.colors.foreground);
    let muted = color32(theme.colors.muted);
    match kind {
        DiffLineKind::Context => LineColors {
            bg: None,
            sign: " ",
            sign_color: muted,
            text: foreground,
        },
        DiffLineKind::Added => LineColors {
            bg: Some(color32_alpha(theme.colors.success, 30)),
            sign: "+",
            sign_color: color32(theme.colors.success),
            text: foreground,
        },
        DiffLineKind::Removed => LineColors {
            bg: Some(color32_alpha(theme.colors.error, 28)),
            sign: "-",
            sign_color: color32(theme.colors.error),
            text: foreground,
        },
        DiffLineKind::Hunk => LineColors {
            bg: Some(color32(theme.colors.panel2)),
            sign: " ",
            sign_color: muted,
            text: muted,
        },
    }
}

fn line_digits(diff: &FileDiff) -> usize {
    let max = diff
        .lines
        .iter()
        .flat_map(|line| [line.old_no, line.new_no])
        .flatten()
        .max()
        .unwrap_or(0);
    max.to_string().len().max(2)
}

/// Number of fixed-height rows a line occupies in the wrapped view.
fn segment_count(text: &str, width: usize) -> usize {
    if width == 0 || text.is_empty() {
        return 1;
    }
    // Bytes are an upper bound on chars, so short lines take the fast path.
    if text.len() <= width {
        return 1;
    }
    let chars = text.chars().take(MAX_WRAP_CHARS + 1).count();
    chars.clamp(1, MAX_WRAP_CHARS).div_ceil(width)
}

/// Whether the segment that starts at `start` is the last one and the text
/// continues past the display limit.
fn segment_ellipsis(text: &str, start: usize, limit: usize, wrap: bool) -> bool {
    if wrap {
        let counted = text.chars().take(MAX_WRAP_CHARS + 1).count();
        let capped = counted > MAX_WRAP_CHARS;
        let total = counted.min(MAX_WRAP_CHARS);
        let last = start.saturating_add(limit) >= total;
        last && (capped || start.saturating_add(limit) < total)
    } else {
        text.chars().take(MAX_TRUNCATE_CHARS + 1).count() > MAX_TRUNCATE_CHARS
    }
}

/// Build one display chunk, optionally replacing whitespace with visible
/// glyphs and appending an ellipsis.
fn render_segment(
    text: &str,
    start: usize,
    limit: usize,
    show_whitespace: bool,
    ellipsis: bool,
) -> String {
    let mut out = String::with_capacity(limit.min(text.len()) + 1);
    for ch in text.chars().skip(start).take(limit) {
        if show_whitespace {
            match ch {
                ' ' => out.push('\u{00B7}'),
                '\t' => out.push('\u{2192}'),
                _ => out.push(ch),
            }
        } else {
            out.push(ch);
        }
    }
    if ellipsis {
        out.push('\u{2026}');
    }
    out
}

fn prefix_sums(counts: &[usize]) -> Vec<usize> {
    let mut sums = Vec::with_capacity(counts.len() + 1);
    sums.push(0);
    let mut total = 0usize;
    for count in counts {
        total = total.saturating_add(*count);
        sums.push(total);
    }
    sums
}

/// Map a display row back to `(line index, segment index)`.
fn locate_row(prefix: &[usize], row: usize, line_count: usize) -> (usize, usize) {
    if line_count == 0 || prefix.len() < 2 {
        return (0, 0);
    }
    let mut index = prefix
        .partition_point(|start| *start <= row)
        .saturating_sub(1);
    if index >= line_count {
        index = line_count - 1;
    }
    let start = prefix.get(index).copied().unwrap_or(0);
    (index, row.saturating_sub(start))
}

fn split_halves(rect: Rect) -> (Rect, Rect) {
    let half = ((rect.width() - SPLIT_DIVIDER) * 0.5).max(1.0);
    let left = Rect::from_min_size(rect.left_top(), egui::vec2(half, rect.height()));
    let right = Rect::from_min_size(
        egui::pos2(rect.left() + half + SPLIT_DIVIDER, rect.top()),
        egui::vec2(
            (rect.width() - half - SPLIT_DIVIDER).max(1.0),
            rect.height(),
        ),
    );
    (left, right)
}

// -------------------------------------------------------------------------
// Unified view
// -------------------------------------------------------------------------

fn show_unified(ui: &mut Ui, diff: &FileDiff, theme: &Theme, state: &DiffUiState) {
    let available = ui.available_width().max(180.0);
    let digits = line_digits(diff);
    let gutter = digits as f32 * CHAR_WIDTH + GUTTER_PAD;

    let text_width = (available - 2.0 * gutter - SIGN_WIDTH - TEXT_PAD - 8.0).max(MIN_TEXT_WIDTH);
    let chars_per_row = if state.wrap {
        (text_width / CHAR_WIDTH).floor().max(8.0) as usize
    } else {
        MAX_TRUNCATE_CHARS
    };

    let counts: Vec<usize> = diff
        .lines
        .iter()
        .map(|line| {
            if state.wrap && line.kind != DiffLineKind::Hunk {
                segment_count(&line.text, chars_per_row)
            } else {
                1
            }
        })
        .collect();
    let prefix = prefix_sums(&counts);
    let total = prefix.last().copied().unwrap_or(0);
    if total == 0 {
        return;
    }

    let max_chars = diff
        .lines
        .iter()
        .map(|line| line.text.len().min(MAX_TRUNCATE_CHARS))
        .max()
        .unwrap_or(0);
    let content_width = if state.wrap {
        available
    } else {
        (2.0 * gutter + SIGN_WIDTH + TEXT_PAD + max_chars as f32 * CHAR_WIDTH + 16.0).max(available)
    };

    let metrics = RowMetrics {
        gutter,
        sign: SIGN_WIDTH,
        pad: TEXT_PAD,
        chars_per_row,
        wrap: state.wrap,
    };

    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;

        let scroll = if state.wrap {
            ScrollArea::vertical()
        } else {
            ScrollArea::both()
        };
        scroll
            .id_salt(("diff-unified", state.wrap))
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, total, |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_min_width(content_width);

                for display_row in range {
                    let (line_index, segment) = locate_row(&prefix, display_row, diff.lines.len());
                    let Some(line) = diff.lines.get(line_index) else {
                        ui.allocate_exact_size(
                            egui::vec2(content_width, ROW_HEIGHT),
                            Sense::hover(),
                        );
                        continue;
                    };

                    let (rect, response) = ui
                        .allocate_exact_size(egui::vec2(content_width, ROW_HEIGHT), Sense::click());
                    paint_unified_row(
                        ui.painter(),
                        rect,
                        line,
                        segment,
                        &metrics,
                        theme,
                        state.show_whitespace,
                    );

                    if response.clicked() {
                        copy_line(ui, &line.text);
                    }
                    let hint = if line.kind == DiffLineKind::Hunk {
                        "Click to copy the hunk header"
                    } else {
                        "Click to copy this line"
                    };
                    let _ = response.on_hover_text(hint);
                }
            });
    });
}

fn paint_unified_row(
    painter: &egui::Painter,
    rect: Rect,
    line: &DiffLine,
    segment: usize,
    metrics: &RowMetrics,
    theme: &Theme,
    show_whitespace: bool,
) {
    let painter = painter.with_clip_rect(rect);

    if line.kind == DiffLineKind::Hunk {
        painter.rect_filled(rect, 0.0, color32(theme.colors.panel2));
        painter.text(
            egui::pos2(rect.left() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            &line.text,
            design::mono(GUTTER_FONT),
            color32(theme.colors.muted),
        );
        return;
    }

    let colors = line_colors(theme, line.kind);
    if let Some(bg) = colors.bg {
        painter.rect_filled(rect, 0.0, bg);
    }

    let old_rect = Rect::from_min_size(rect.left_top(), egui::vec2(metrics.gutter, rect.height()));
    let new_rect = Rect::from_min_size(
        egui::pos2(rect.left() + metrics.gutter, rect.top()),
        egui::vec2(metrics.gutter, rect.height()),
    );
    let sign_rect = Rect::from_min_size(
        egui::pos2(new_rect.right(), rect.top()),
        egui::vec2(metrics.sign, rect.height()),
    );
    let text_left = sign_rect.right() + metrics.pad;

    let number_font = design::mono(GUTTER_FONT);
    if let Some(number) = line.old_no {
        painter.text(
            egui::pos2(old_rect.right() - 4.0, rect.center().y),
            Align2::RIGHT_CENTER,
            number.to_string(),
            number_font.clone(),
            color32(theme.colors.muted),
        );
    }
    if let Some(number) = line.new_no {
        painter.text(
            egui::pos2(new_rect.right() - 4.0, rect.center().y),
            Align2::RIGHT_CENTER,
            number.to_string(),
            number_font.clone(),
            color32(theme.colors.muted),
        );
    }

    painter.text(
        sign_rect.center(),
        Align2::CENTER_CENTER,
        colors.sign,
        number_font,
        colors.sign_color,
    );

    let start = segment.saturating_mul(metrics.chars_per_row);
    let ellipsis = segment_ellipsis(&line.text, start, metrics.chars_per_row, metrics.wrap);
    let text = render_segment(
        &line.text,
        start,
        metrics.chars_per_row,
        show_whitespace,
        ellipsis,
    );
    painter.text(
        egui::pos2(text_left, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        design::mono(CODE_FONT),
        colors.text,
    );

    let stroke = Stroke::new(1.0_f32, color32_alpha(theme.colors.border, 80));
    painter.vline(old_rect.right(), rect.y_range(), stroke);
    painter.vline(new_rect.right(), rect.y_range(), stroke);
}

// -------------------------------------------------------------------------
// Split view
// -------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct SplitRow {
    left: Option<usize>,
    right: Option<usize>,
}

fn build_split_rows(lines: &[DiffLine]) -> Vec<SplitRow> {
    let mut rows = Vec::with_capacity(lines.len());
    let mut index = 0;

    while index < lines.len() {
        match lines[index].kind {
            DiffLineKind::Hunk => {
                rows.push(SplitRow {
                    left: Some(index),
                    right: None,
                });
                index += 1;
            }
            DiffLineKind::Context => {
                rows.push(SplitRow {
                    left: Some(index),
                    right: Some(index),
                });
                index += 1;
            }
            DiffLineKind::Removed | DiffLineKind::Added => {
                let mut removed = Vec::new();
                let mut added = Vec::new();
                while index < lines.len() {
                    match lines[index].kind {
                        DiffLineKind::Removed => removed.push(index),
                        DiffLineKind::Added => added.push(index),
                        _ => break,
                    }
                    index += 1;
                }
                let paired = removed.len().max(added.len());
                for pair in 0..paired {
                    rows.push(SplitRow {
                        left: removed.get(pair).copied(),
                        right: added.get(pair).copied(),
                    });
                }
            }
        }
    }

    rows
}

fn split_row_segments(row: SplitRow, lines: &[DiffLine], width: usize, wrap: bool) -> usize {
    if !wrap {
        return 1;
    }
    if row
        .left
        .and_then(|index| lines.get(index))
        .is_some_and(|line| line.kind == DiffLineKind::Hunk)
    {
        return 1;
    }
    let left = row
        .left
        .and_then(|index| lines.get(index))
        .map(|line| segment_count(&line.text, width))
        .unwrap_or(1);
    let right = row
        .right
        .and_then(|index| lines.get(index))
        .map(|line| segment_count(&line.text, width))
        .unwrap_or(1);
    left.max(right).max(1)
}

fn show_split(ui: &mut Ui, diff: &FileDiff, theme: &Theme, state: &DiffUiState) {
    let rows = build_split_rows(&diff.lines);
    if rows.is_empty() {
        return;
    }

    let width = ui.available_width().max(220.0);
    let digits = line_digits(diff);
    let gutter = digits as f32 * CHAR_WIDTH + GUTTER_PAD;
    let (left_preview, _) = split_halves(Rect::from_min_size(
        egui::pos2(0.0, 0.0),
        egui::vec2(width, ROW_HEIGHT),
    ));
    let half_text_width =
        (left_preview.width() - gutter - SIGN_WIDTH - TEXT_PAD - 4.0).max(MIN_TEXT_WIDTH);
    let chars_per_row = if state.wrap {
        (half_text_width / CHAR_WIDTH).floor().max(6.0) as usize
    } else {
        MAX_TRUNCATE_CHARS
    };

    let counts: Vec<usize> = rows
        .iter()
        .map(|row| split_row_segments(*row, &diff.lines, chars_per_row, state.wrap))
        .collect();
    let prefix = prefix_sums(&counts);
    let total = prefix.last().copied().unwrap_or(0);
    if total == 0 {
        return;
    }

    let metrics = RowMetrics {
        gutter,
        sign: SIGN_WIDTH,
        pad: TEXT_PAD,
        chars_per_row,
        wrap: state.wrap,
    };

    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical()
            .id_salt(("diff-split", state.wrap))
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, total, |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_min_width(width);

                for display_row in range {
                    let (row_index, segment) = locate_row(&prefix, display_row, rows.len());
                    let Some(row) = rows.get(row_index).copied() else {
                        ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), Sense::hover());
                        continue;
                    };

                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), Sense::hover());
                    let painter = ui.painter().with_clip_rect(rect);

                    let hunk = row
                        .left
                        .and_then(|index| diff.lines.get(index))
                        .filter(|line| line.kind == DiffLineKind::Hunk);

                    if let Some(hunk) = hunk {
                        painter.rect_filled(rect, 0.0, color32(theme.colors.panel2));
                        painter.text(
                            egui::pos2(rect.left() + 8.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            &hunk.text,
                            design::mono(GUTTER_FONT),
                            color32(theme.colors.muted),
                        );

                        let id = ui.id().with(("diff-split-hunk", row_index));
                        let response = ui.interact(rect, id, Sense::click());
                        if response.clicked() {
                            copy_line(ui, &hunk.text);
                        }
                        let _ = response.on_hover_text("Click to copy the hunk header");
                        continue;
                    }

                    let (left_rect, right_rect) = split_halves(rect);
                    painter.vline(
                        left_rect.right() + SPLIT_DIVIDER * 0.5,
                        rect.y_range(),
                        Stroke::new(1.0_f32, color32(theme.colors.border)),
                    );

                    let left_line = row.left.and_then(|index| diff.lines.get(index));
                    let right_line = row.right.and_then(|index| diff.lines.get(index));

                    if let Some(line) = left_line {
                        paint_split_cell(
                            &painter,
                            left_rect,
                            line,
                            segment,
                            true,
                            &metrics,
                            theme,
                            state.show_whitespace,
                        );
                    }
                    if let Some(line) = right_line {
                        paint_split_cell(
                            &painter,
                            right_rect,
                            line,
                            segment,
                            false,
                            &metrics,
                            theme,
                            state.show_whitespace,
                        );
                    }

                    for (side, cell_rect, line) in
                        [(0u8, left_rect, left_line), (1u8, right_rect, right_line)]
                    {
                        let Some(line) = line else {
                            continue;
                        };
                        let id = ui.id().with(("diff-split-cell", row_index, side));
                        let response = ui.interact(cell_rect, id, Sense::click());
                        if response.clicked() {
                            copy_line(ui, &line.text);
                        }
                        let _ = response.on_hover_text("Click to copy this line");
                    }
                }
            });
    });
}

#[allow(clippy::too_many_arguments)]
fn paint_split_cell(
    painter: &egui::Painter,
    rect: Rect,
    line: &DiffLine,
    segment: usize,
    old_side: bool,
    metrics: &RowMetrics,
    theme: &Theme,
    show_whitespace: bool,
) {
    let painter = painter.with_clip_rect(rect);
    let colors = line_colors(theme, line.kind);
    if let Some(bg) = colors.bg {
        painter.rect_filled(rect, 0.0, bg);
    }

    let gutter_rect =
        Rect::from_min_size(rect.left_top(), egui::vec2(metrics.gutter, rect.height()));
    let sign_rect = Rect::from_min_size(
        egui::pos2(gutter_rect.right(), rect.top()),
        egui::vec2(metrics.sign, rect.height()),
    );
    let text_left = sign_rect.right() + metrics.pad;

    let number_font = design::mono(GUTTER_FONT);
    let number = if old_side { line.old_no } else { line.new_no };
    if let Some(number) = number {
        painter.text(
            egui::pos2(gutter_rect.right() - 4.0, rect.center().y),
            Align2::RIGHT_CENTER,
            number.to_string(),
            number_font.clone(),
            color32(theme.colors.muted),
        );
    }

    painter.text(
        sign_rect.center(),
        Align2::CENTER_CENTER,
        colors.sign,
        number_font,
        colors.sign_color,
    );

    let start = segment.saturating_mul(metrics.chars_per_row);
    let ellipsis = segment_ellipsis(&line.text, start, metrics.chars_per_row, metrics.wrap);
    let text = render_segment(
        &line.text,
        start,
        metrics.chars_per_row,
        show_whitespace,
        ellipsis,
    );
    painter.text(
        egui::pos2(text_left, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        design::mono(CODE_FONT),
        colors.text,
    );

    painter.vline(
        gutter_rect.right(),
        rect.y_range(),
        Stroke::new(1.0_f32, color32_alpha(theme.colors.border, 80)),
    );
}

// -------------------------------------------------------------------------
// Tests
// -------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(diff: &FileDiff) -> Vec<&str> {
        diff.lines
            .iter()
            .filter(|line| line.kind == DiffLineKind::Hunk)
            .map(|line| line.text.as_str())
            .collect()
    }

    fn kinds(diff: &FileDiff) -> Vec<DiffLineKind> {
        diff.lines.iter().map(|line| line.kind).collect()
    }

    fn numbered(count: usize) -> String {
        (1..=count).map(|i| format!("line {i}\n")).collect()
    }

    #[test]
    fn identical_text_has_no_rows() {
        let diff = diff_lines("a\nb\nc\n", "a\nb\nc\n");
        assert!(diff.lines.is_empty());
        assert_eq!((diff.added, diff.removed), (0, 0));
        assert!(!diff.truncated);
        assert_eq!(diff_stats("a\nb\nc\n", "a\nb\nc\n"), (0, 0));
    }

    #[test]
    fn one_insertion_gets_context_and_numbers() {
        let diff = diff_lines("a\nb\n", "a\nx\nb\n");
        assert_eq!(headers(&diff), vec!["@@ -1,2 +1,3 @@"]);
        assert_eq!(
            kinds(&diff),
            vec![
                DiffLineKind::Hunk,
                DiffLineKind::Context,
                DiffLineKind::Added,
                DiffLineKind::Context,
            ]
        );
        assert_eq!(diff.lines[1].old_no, Some(1));
        assert_eq!(diff.lines[1].new_no, Some(1));
        assert_eq!(diff.lines[2].old_no, None);
        assert_eq!(diff.lines[2].new_no, Some(2));
        assert_eq!(diff.lines[2].text, "x");
        assert_eq!((diff.added, diff.removed), (1, 0));
        assert_eq!(diff_stats("a\nb\n", "a\nx\nb\n"), (1, 0));
    }

    #[test]
    fn one_deletion_gets_context_and_numbers() {
        let diff = diff_lines("a\nx\nb\n", "a\nb\n");
        assert_eq!(headers(&diff), vec!["@@ -1,3 +1,2 @@"]);
        assert_eq!(diff.lines[2].kind, DiffLineKind::Removed);
        assert_eq!(diff.lines[2].old_no, Some(2));
        assert_eq!(diff.lines[2].new_no, None);
        assert_eq!(diff.lines[2].text, "x");
        assert_eq!(diff.lines[3].old_no, Some(3));
        assert_eq!(diff.lines[3].new_no, Some(2));
        assert_eq!((diff.added, diff.removed), (0, 1));
    }

    #[test]
    fn replacement_pairs_removed_before_added() {
        let diff = diff_lines("a\nb\nc", "a\nB\nc");
        assert_eq!(diff.lines[0].text, "@@ -1,3 +1,3 @@");
        assert_eq!(
            kinds(&diff),
            vec![
                DiffLineKind::Hunk,
                DiffLineKind::Context,
                DiffLineKind::Removed,
                DiffLineKind::Added,
                DiffLineKind::Context,
            ]
        );
        assert_eq!(diff.lines[2].old_no, Some(2));
        assert_eq!(diff.lines[2].text, "b");
        assert_eq!(diff.lines[3].new_no, Some(2));
        assert_eq!(diff.lines[3].text, "B");
        assert_eq!((diff.added, diff.removed), (1, 1));
    }

    #[test]
    fn long_unchanged_runs_are_folded() {
        let old = numbered(40);
        let mut lines: Vec<String> = (1..=40).map(|i| format!("line {i}")).collect();
        lines[9] = "changed 10".to_owned();
        lines[29] = "changed 30".to_owned();
        let new = lines.join("\n") + "\n";

        let diff = diff_lines(&old, &new);
        assert_eq!(headers(&diff), vec!["@@ -7,7 +7,7 @@", "@@ -27,7 +27,7 @@"]);

        let context: Vec<u32> = diff
            .lines
            .iter()
            .filter(|line| line.kind == DiffLineKind::Context)
            .filter_map(|line| line.new_no)
            .collect();
        assert_eq!(context.len(), 12);
        assert!(context.iter().all(|number| *number < 14 || *number > 26));
    }

    #[test]
    fn hunk_offsets_cover_start_and_end_edges() {
        let start_insert = diff_lines("a\nb\nc\nd\n", "x\na\nb\nc\nd\n");
        assert_eq!(headers(&start_insert), vec!["@@ -1,3 +1,4 @@"]);
        assert_eq!(start_insert.lines[1].kind, DiffLineKind::Added);
        assert_eq!(start_insert.lines[1].new_no, Some(1));

        let empty_old = diff_lines("", "x\ny\n");
        assert_eq!(headers(&empty_old), vec!["@@ -0,0 +1,2 @@"]);
        assert_eq!(empty_old.added, 2);

        let empty_new = diff_lines("x\ny\n", "");
        assert_eq!(headers(&empty_new), vec!["@@ -1,2 +0,0 @@"]);
        assert_eq!(empty_new.removed, 2);
    }

    #[test]
    fn empty_and_newline_spellings_are_normalised() {
        let empty = diff_lines("", "");
        assert!(empty.lines.is_empty());

        let crlf_same = diff_lines("a\r\nb\r\n", "a\nb\n");
        assert!(crlf_same.lines.is_empty());

        let crlf_changed = diff_lines("a\r\nb\r\n", "a\r\nB\r\n");
        assert_eq!(headers(&crlf_changed), vec!["@@ -1,2 +1,2 @@"]);
        assert!(
            crlf_changed
                .lines
                .iter()
                .all(|line| !line.text.contains('\r'))
        );
        assert!(
            crlf_changed
                .lines
                .iter()
                .any(|line| line.kind == DiffLineKind::Removed && line.text == "b")
        );
        assert!(
            crlf_changed
                .lines
                .iter()
                .any(|line| line.kind == DiffLineKind::Added && line.text == "B")
        );

        // A missing final newline is not a changed line.
        assert!(diff_lines("a\nb", "a\nb\n").lines.is_empty());
        let added_last = diff_lines("a\nb", "a\nb\nc");
        assert_eq!(added_last.added, 1);
        assert_eq!(
            added_last.lines.last().map(|line| line.text.as_str()),
            Some("c")
        );
    }

    #[test]
    fn oversized_inputs_fall_back_to_a_coarse_diff() {
        let count = MAX_DIFF_LINES + 1;
        let old: String = (0..count).map(|i| format!("line {i}\n")).collect();
        let mut lines: Vec<String> = (0..count).map(|i| format!("line {i}")).collect();
        lines[count / 2] = "changed".to_owned();
        let new = lines.join("\n") + "\n";

        let diff = diff_lines(&old, &new);
        assert!(diff.truncated);
        assert_eq!((diff.added, diff.removed), (1, 1));
        assert_eq!(headers(&diff).len(), 1);
        assert!(!diff.lines.is_empty());

        // An unchanged huge file is still exact: nothing to report.
        let same = diff_lines(&old, &old);
        assert!(same.lines.is_empty());
        assert!(!same.truncated);
    }
}
