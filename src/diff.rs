const MAX_D: usize = 4096;

#[derive(Debug, PartialEq, Clone, Copy)]
enum Op {
    Same,
    Del,
    Add,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum EditKind {
    Added,
    Changed,
    Deleted,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct EditRange {
    pub bytes: std::ops::Range<usize>,
    pub kind: EditKind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct GutterView {
    pub ranges: Vec<EditRange>,
    pub previews: Vec<Vec<PreviewRow>>,
    pub full_diff: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PreviewKind {
    Context,
    Added,
    Deleted,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PreviewRow {
    pub kind: PreviewKind,
    pub text: String,
}

struct LogicalLine<'a> {
    text: &'a str,
    terminated: bool,
    bytes: std::ops::Range<usize>,
}

fn logical_line_count(text: &str) -> usize {
    text.bytes().filter(|byte| *byte == b'\n').count()
        + usize::from(!text.is_empty() && !text.ends_with('\n'))
}

fn logical_lines(text: &str) -> Vec<LogicalLine<'_>> {
    let mut rows = Vec::new();
    let mut start = 0;
    for (ix, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            let end = ix + 1;
            let row_end = if ix > start && text.as_bytes()[ix - 1] == b'\r' {
                ix - 1
            } else {
                ix
            };
            rows.push(LogicalLine {
                text: &text[start..row_end],
                terminated: true,
                bytes: start..end,
            });
            start = end;
        }
    }
    if start < text.len() {
        rows.push(LogicalLine {
            text: &text[start..],
            terminated: false,
            bytes: start..text.len(),
        });
    }
    rows
}

fn ranges_from_ops(
    new_lines: &[LogicalLine<'_>],
    new_len: usize,
    ops: &[(Op, usize, usize)],
) -> Vec<EditRange> {
    let mut result = Vec::new();
    let mut ix = 0;
    while ix < ops.len() {
        if ops[ix].0 == Op::Same {
            ix += 1;
            continue;
        }
        let start = ix;
        let mut adds = 0;
        let mut dels = 0;
        while ix < ops.len() && ops[ix].0 != Op::Same {
            match ops[ix].0 {
                Op::Add => adds += 1,
                Op::Del => dels += 1,
                Op::Same => {}
            }
            ix += 1;
        }
        let new_start = ops[start].2;
        let new_end = new_start + adds;
        let byte_start = new_lines
            .get(new_start)
            .map_or(new_len, |line| line.bytes.start);
        let byte_end = if adds == 0 {
            byte_start
        } else {
            new_lines
                .get(new_end - 1)
                .map_or(byte_start, |line| line.bytes.end)
        };
        result.push(EditRange {
            bytes: byte_start..byte_end,
            kind: match (adds > 0, dels > 0) {
                (true, true) => EditKind::Changed,
                (true, false) => EditKind::Added,
                (false, true) => EditKind::Deleted,
                (false, false) => unreachable!(),
            },
        });
    }
    result
}

fn previews_from_ops(
    old_lines: &[LogicalLine<'_>],
    new_lines: &[LogicalLine<'_>],
    ops: &[(Op, usize, usize)],
    max_retained: usize,
) -> Option<(Vec<Vec<PreviewRow>>, usize)> {
    let mut previews = Vec::new();
    let mut retained = 0usize;
    let mut push_row = |rows: &mut Vec<PreviewRow>, row: PreviewRow| -> Option<()> {
        retained = retained.checked_add(row.text.len())?;
        if retained > max_retained {
            return None;
        }
        rows.push(row);
        Some(())
    };
    let mut ix = 0;
    while ix < ops.len() {
        if ops[ix].0 == Op::Same {
            ix += 1;
            continue;
        }
        let start = ix;
        while ix < ops.len() && ops[ix].0 != Op::Same {
            ix += 1;
        }
        let mut rows = Vec::new();
        let mut before: Vec<_> = (0..start)
            .rev()
            .take_while(|index| ops[*index].0 == Op::Same)
            .take(2)
            .collect();
        before.reverse();
        for index in before {
            let (_, old_ix, _) = ops[index];
            push_row(
                &mut rows,
                PreviewRow {
                    kind: PreviewKind::Context,
                    text: old_lines[old_ix].text.to_string(),
                },
            )?;
        }
        for (op, old_ix, new_ix) in &ops[start..ix] {
            match op {
                Op::Same => unreachable!(),
                Op::Del => push_row(
                    &mut rows,
                    PreviewRow {
                        kind: PreviewKind::Deleted,
                        text: old_lines[*old_ix].text.to_string(),
                    },
                )?,
                Op::Add => push_row(
                    &mut rows,
                    PreviewRow {
                        kind: PreviewKind::Added,
                        text: new_lines[*new_ix].text.to_string(),
                    },
                )?,
            }
        }
        for (op, old_ix, _) in ops[ix..].iter().take_while(|row| row.0 == Op::Same).take(2) {
            debug_assert_eq!(*op, Op::Same);
            push_row(
                &mut rows,
                PreviewRow {
                    kind: PreviewKind::Context,
                    text: old_lines[*old_ix].text.to_string(),
                },
            )?;
        }
        previews.push(rows);
    }
    Some((previews, retained))
}

pub(crate) fn gutter_view(
    name: &str,
    old: &str,
    new: &str,
    max_patch: usize,
    max_retained: usize,
) -> Option<GutterView> {
    if old.len() > max_patch
        || new.len() > max_patch
        || logical_line_count(old) > 32 * 1024
        || logical_line_count(new) > 32 * 1024
    {
        return None;
    }
    let old_lines = logical_lines(old);
    let new_lines = logical_lines(new);
    let a: Vec<_> = old_lines
        .iter()
        .map(|line| (line.text, line.terminated))
        .collect();
    let b: Vec<_> = new_lines
        .iter()
        .map(|line| (line.text, line.terminated))
        .collect();
    let ops = ops_with_limit(&a, &b, 512)?;
    let ranges = ranges_from_ops(&new_lines, new.len(), &ops);
    let (previews, retained) = previews_from_ops(&old_lines, &new_lines, &ops, max_retained)?;
    let full_diff = unified_from_ops_bounded(
        name,
        &a,
        &b,
        &ops,
        max_patch.min(max_retained.saturating_sub(retained)),
    );
    Some(GutterView {
        ranges,
        previews,
        full_diff,
    })
}

fn ops<T: PartialEq>(a: &[T], b: &[T]) -> Option<Vec<(Op, usize, usize)>> {
    ops_with_limit(a, b, MAX_D)
}

fn ops_with_limit<T: PartialEq>(
    a: &[T],
    b: &[T],
    max_d_limit: usize,
) -> Option<Vec<(Op, usize, usize)>> {
    let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..]
        .iter()
        .rev()
        .zip(b[pre..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (am, bm) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let (n, m) = (am.len(), bm.len());
    let mut out: Vec<(Op, usize, usize)> = (0..pre).map(|k| (Op::Same, k, k)).collect();
    if n == 0 {
        for j in 0..m {
            out.push((Op::Add, pre, pre + j));
        }
        for k in 0..suf {
            out.push((Op::Same, a.len() - suf + k, b.len() - suf + k));
        }
        return Some(out);
    }
    if m == 0 {
        for i in 0..n {
            out.push((Op::Del, pre + i, pre));
        }
        for k in 0..suf {
            out.push((Op::Same, a.len() - suf + k, b.len() - suf + k));
        }
        return Some(out);
    }

    let max_d = (n + m).min(max_d_limit);
    let offset = max_d as isize;
    let mut v = vec![0isize; 2 * max_d + 1];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut found_d = None;

    'outer: for d in 0..=max_d {
        let di = d as isize;
        trace.push(v[(max_d - d)..=(max_d + d)].to_vec());
        for k in (-di..=di).step_by(2) {
            let mut x = if k == -di
                || (k != di && v[(k - 1 + offset) as usize] < v[(k + 1 + offset) as usize])
            {
                v[(k + 1 + offset) as usize]
            } else {
                v[(k - 1 + offset) as usize] + 1
            };
            let mut y = x - k;
            while (x as usize) < n && (y as usize) < m && am[x as usize] == bm[y as usize] {
                x += 1;
                y += 1;
            }
            v[(k + offset) as usize] = x;
            if x as usize >= n && y as usize >= m {
                found_d = Some(d);
                break 'outer;
            }
        }
    }

    let final_d = found_d?;
    let mut x = n as isize;
    let mut y = m as isize;
    let mut rev: Vec<(Op, usize, usize)> = Vec::new();
    for d in (1..=final_d).rev() {
        let snap = &trace[d];
        let di = d as isize;
        let k = x - y;
        let prev_k =
            if k == -di || (k != di && snap[(k - 1 + di) as usize] < snap[(k + 1 + di) as usize]) {
                k + 1
            } else {
                k - 1
            };
        let prev_x = snap[(prev_k + di) as usize];
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
            rev.push((Op::Same, pre + x as usize, pre + y as usize));
        }
        if x == prev_x {
            y -= 1;
            rev.push((Op::Add, pre + x as usize, pre + y as usize));
        } else {
            x -= 1;
            rev.push((Op::Del, pre + x as usize, pre + y as usize));
        }
    }
    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        rev.push((Op::Same, pre + x as usize, pre + y as usize));
    }
    rev.reverse();
    out.extend(rev);
    for k in 0..suf {
        out.push((Op::Same, a.len() - suf + k, b.len() - suf + k));
    }
    Some(out)
}

pub fn counts(old: &str, new: &str) -> (usize, usize) {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    match ops(&a, &b) {
        Some(o) => (
            o.iter().filter(|x| x.0 == Op::Add).count(),
            o.iter().filter(|x| x.0 == Op::Del).count(),
        ),
        None => {
            let mut seen: std::collections::HashMap<&str, i64> = std::collections::HashMap::new();
            for l in &a {
                *seen.entry(l).or_default() += 1;
            }
            let mut added = 0;
            for l in &b {
                let e = seen.entry(l).or_default();
                if *e > 0 {
                    *e -= 1;
                } else {
                    added += 1;
                }
            }
            (
                added,
                seen.values().filter(|v| **v > 0).map(|v| *v as usize).sum(),
            )
        }
    }
}

pub fn unified(name: &str, old: &str, new: &str) -> String {
    let (old_lines, new_lines) = (logical_lines(old), logical_lines(new));
    let (a, b): (Vec<_>, Vec<_>) = (
        old_lines
            .iter()
            .map(|line| (line.text, line.terminated))
            .collect(),
        new_lines
            .iter()
            .map(|line| (line.text, line.terminated))
            .collect(),
    );
    let Some(o) = ops(&a, &b) else {
        return format!(
            "--- a/{name}\n+++ b/{name}\n(The file is too large to show line by line.)\n"
        );
    };
    unified_from_ops(name, &a, &b, &o)
}

fn unified_from_ops(
    name: &str,
    a: &[(&str, bool)],
    b: &[(&str, bool)],
    o: &[(Op, usize, usize)],
) -> String {
    unified_from_ops_bounded(name, a, b, o, usize::MAX).unwrap_or_default()
}

fn unified_from_ops_bounded(
    name: &str,
    a: &[(&str, bool)],
    b: &[(&str, bool)],
    o: &[(Op, usize, usize)],
    max_bytes: usize,
) -> Option<String> {
    let mut out = format!("--- a/{name}\n+++ b/{name}\n");
    if out.len() > max_bytes {
        return None;
    }
    let changed: Vec<usize> = o
        .iter()
        .enumerate()
        .filter(|(_, x)| x.0 != Op::Same)
        .map(|(k, _)| k)
        .collect();
    let mut k = 0;
    while k < changed.len() {
        let start = changed[k].saturating_sub(3);
        let mut end = changed[k];
        while k + 1 < changed.len() && changed[k + 1] <= end + 6 {
            k += 1;
            end = changed[k];
        }
        let end = (end + 3).min(o.len() - 1);
        let hunk = &o[start..=end];
        let old_n = hunk.iter().filter(|x| x.0 != Op::Add).count();
        let new_n = hunk.iter().filter(|x| x.0 != Op::Del).count();
        if !push_bounded(
            &mut out,
            &format!(
                "@@ -{},{} +{},{} @@\n",
                hunk[0].1 + 1,
                old_n,
                hunk[0].2 + 1,
                new_n
            ),
            max_bytes,
        ) {
            return None;
        }
        for (op, i, j) in hunk {
            match op {
                Op::Same => {
                    if !push_bounded(&mut out, &format!(" {}\n", a[*i].0), max_bytes) {
                        return None;
                    }
                    if !a[*i].1
                        && !push_bounded(&mut out, "\\ No newline at end of file\n", max_bytes)
                    {
                        return None;
                    }
                }
                Op::Del => {
                    if !push_bounded(&mut out, &format!("-{}\n", a[*i].0), max_bytes) {
                        return None;
                    }
                    if !a[*i].1
                        && !push_bounded(&mut out, "\\ No newline at end of file\n", max_bytes)
                    {
                        return None;
                    }
                }
                Op::Add => {
                    if !push_bounded(&mut out, &format!("+{}\n", b[*j].0), max_bytes) {
                        return None;
                    }
                    if !b[*j].1
                        && !push_bounded(&mut out, "\\ No newline at end of file\n", max_bytes)
                    {
                        return None;
                    }
                }
            }
        }
        k += 1;
    }
    Some(out)
}

fn push_bounded(out: &mut String, text: &str, max_bytes: usize) -> bool {
    if out.len().saturating_add(text.len()) > max_bytes {
        return false;
    }
    out.push_str(text);
    true
}

pub fn typing_frames(old: &str, new: &str, max: usize) -> Vec<(String, u32)> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let Some(o) = ops(&a, &b) else {
        return Vec::new();
    };
    let mut cuts: Vec<usize> = Vec::new();
    for (k, x) in o.iter().enumerate() {
        let next_del = o.get(k + 1).is_some_and(|y| y.0 == Op::Del);
        if x.0 == Op::Add || (x.0 == Op::Del && !next_del) {
            cuts.push(k + 1);
        }
    }
    if cuts.is_empty() {
        return Vec::new();
    }
    let picked: Vec<usize> = if cuts.len() <= max.max(1) {
        cuts
    } else {
        let n = max.max(1);
        (1..=n)
            .map(|s| cuts[(s * cuts.len()).div_ceil(n) - 1])
            .collect()
    };
    let last = picked.len() - 1;
    picked
        .into_iter()
        .enumerate()
        .map(|(s, k)| {
            let done: Vec<&str> = o[..k]
                .iter()
                .filter(|x| x.0 != Op::Del)
                .map(|x| b[x.2])
                .collect();
            let line = done.len().saturating_sub(1) as u32;
            if s == last {
                return (new.to_string(), line);
            }
            let rest = o[k..].iter().filter(|x| x.0 != Op::Add).map(|x| a[x.1]);
            (
                done.iter()
                    .copied()
                    .chain(rest)
                    .collect::<Vec<_>>()
                    .join("\n"),
                line,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{counts, gutter_view, typing_frames, unified, EditKind, PreviewKind};

    fn gutter(old: &str, new: &str) -> super::GutterView {
        gutter_view("f", old, new, usize::MAX, 8 * 1024 * 1024).unwrap()
    }

    #[test]
    fn typing_goes_line_by_line() {
        let f = typing_frames("a\nb\nc\n", "a\nB\nx\nc\n", 10);
        let texts: Vec<&str> = f.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(texts, vec!["a\nc", "a\nB\nc", "a\nB\nx\nc\n"]);
        assert_eq!(f[2].1, 2);
        assert_eq!(typing_frames("a\n", "a\n", 10).len(), 0);
        let many = typing_frames("", &"l\n".repeat(100), 8);
        assert_eq!(many.len(), 8);
        assert_eq!(many[7].0, "l\n".repeat(100));
    }

    #[test]
    fn counts_and_unified() {
        let old = "a\nb\nc\nd\ne\nf\ng\nh\n";
        let new = "a\nb\nC\nd\ne\nf\ng\nh\ni\n";
        assert_eq!(counts(old, new), (2, 1));
        assert_eq!(counts("", "x\ny\n"), (2, 0));
        assert_eq!(counts("x\n", ""), (0, 1));
        let u = unified("f.txt", old, new);
        assert!(u.starts_with("--- a/f.txt\n+++ b/f.txt\n@@ -1,"), "{u}");
        assert!(u.contains("-c\n+C\n"), "{u}");
        assert!(u.contains("+i\n"), "{u}");
    }

    #[test]
    fn large_file_diff_stays_fast_and_exact() {
        let old_lines: Vec<String> = (0..5_000).map(|i| format!("line {i}")).collect();
        let mut new_lines = old_lines.clone();
        for ix in (200..4_800).step_by(500) {
            new_lines[ix] = format!("changed {ix}");
        }
        let old = old_lines.join("\n") + "\n";
        let new = new_lines.join("\n") + "\n";
        assert_eq!(counts(&old, &new), (10, 10));
        let u = unified("big.txt", &old, &new);
        assert!(u.contains("-line 200\n+changed 200\n"), "{u}");
    }

    #[test]
    fn edit_ranges_cover_boundaries_and_utf8_bytes() {
        assert_eq!(gutter("a\nb\n", "x\na\nb\n").ranges[0].bytes, 0..2);
        assert_eq!(gutter("a\nb\n", "a\n").ranges[0].bytes, 2..2);
        assert_eq!(gutter("a\n", "a\nx").ranges[0].bytes, 2..3);
        assert_eq!(gutter("a\r\nb\r\n", "a\r\nB\r\n").ranges[0].bytes, 3..6);
        let utf8 = gutter("a\n", "🌱\n").ranges;
        assert_eq!(utf8[0].bytes, 0..5);
        assert_eq!(utf8[0].kind, EditKind::Changed);
        assert_eq!(gutter("a\nb\nc\n", "a\nc\n").ranges[0].bytes, 2..2);
        assert_eq!(gutter("removed\nkeep\n", "keep\n").ranges[0].bytes, 0..0);
    }

    #[test]
    fn edit_previews_keep_old_and_new_changed_rows_with_context() {
        let previews = gutter("before\nold\nafter\n", "before\nnew\nafter\n").previews;
        assert_eq!(previews.len(), 1);
        assert_eq!(
            previews[0]
                .iter()
                .map(|row| (row.kind, row.text.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (PreviewKind::Context, "before"),
                (PreviewKind::Deleted, "old"),
                (PreviewKind::Added, "new"),
                (PreviewKind::Context, "after"),
            ]
        );
    }

    #[test]
    fn bounded_unified_rejects_large_patches() {
        assert!(gutter_view("f", "old\n", "new\n", 256, 8 * 1024 * 1024)
            .unwrap()
            .full_diff
            .is_some());
        assert!(gutter_view("f", &"x".repeat(257), "", 256, 8 * 1024 * 1024).is_none());
    }

    #[test]
    fn unified_reports_eof_newline_changes() {
        let added = gutter("last", "last\n").full_diff.unwrap();
        assert!(added.contains("-last\n\\ No newline at end of file\n+last\n"));
        let removed = gutter("last\n", "last").full_diff.unwrap();
        assert!(removed.contains("-last\n+last\n\\ No newline at end of file\n"));
    }

    #[test]
    fn edit_ranges_distinguish_eof_newline_changes() {
        let edits = gutter("last", "last\n").ranges;
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].bytes, 0..5);
        assert_eq!(edits[0].kind, EditKind::Changed);
        let edits = gutter("one\nkeep\nlast", "ONE\nkeep\nlast\n").ranges;
        assert_eq!(edits.len(), 2);
        assert_eq!(edits[1].bytes, 9..14);
    }

    #[test]
    fn gutter_diff_budget_is_bounded() {
        let old: Vec<String> = (0..1_500).map(|i| format!("a{i}")).collect();
        let new: Vec<String> = (0..1_500).map(|i| format!("b{i}")).collect();
        assert!(gutter_view(
            "f",
            &old.join("\n"),
            &new.join("\n"),
            usize::MAX,
            8 * 1024 * 1024
        )
        .is_none());
        assert!(gutter_view(
            "f",
            "",
            &"\n".repeat(32 * 1024 + 1),
            usize::MAX,
            8 * 1024 * 1024
        )
        .is_none());

        let line = "x".repeat(257);
        let bulk = vec![line; 32 * 1024].join("\n");
        assert!(gutter_view("f", "", &bulk, usize::MAX, 8 * 1024 * 1024).is_none());
    }

    #[test]
    fn untracked_file_keeps_one_full_added_range_and_preview() {
        let new = (0..600)
            .map(|line| format!("line {line}\n"))
            .collect::<String>();
        let view = gutter("", &new);
        assert_eq!(view.ranges.len(), 1);
        assert_eq!(view.ranges[0].bytes, 0..new.len());
        assert_eq!(view.ranges[0].kind, EditKind::Added);
        assert_eq!(view.previews.len(), 1);
    }

    #[test]
    fn previews_stop_when_repeated_context_exceeds_budget() {
        let context = "c".repeat(128);
        let old = format!("{context}\nold\n{context}\nold\n");
        let new = format!("{context}\nnew\n{context}\nnew\n");
        let old_lines = super::logical_lines(&old);
        let new_lines = super::logical_lines(&new);
        let a = old_lines
            .iter()
            .map(|line| (line.text, line.terminated))
            .collect::<Vec<_>>();
        let b = new_lines
            .iter()
            .map(|line| (line.text, line.terminated))
            .collect::<Vec<_>>();
        let ops = super::ops_with_limit(&a, &b, 512).unwrap();
        assert!(super::previews_from_ops(&old_lines, &new_lines, &ops, 64).is_none());
    }

    #[test]
    fn patch_budget_keeps_gutter_data_when_full_diff_is_too_large() {
        let view = gutter_view("f", "old\n", "new\n", 32, 1024).unwrap();
        assert!(!view.ranges.is_empty());
        assert!(!view.previews.is_empty());
        assert!(view.full_diff.is_none());
    }
}
