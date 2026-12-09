use super::flow::{self, ArrowHeads, Edge, Flow, Group, Node, Shape};
use std::collections::{HashMap, HashSet};

const MAX_NODES: usize = 192;
const MAX_EDGES: usize = 384;

pub fn parse(source: &str) -> Option<Flow> {
    if source.len() > 48 * 1024 {
        return None;
    }
    let mut statements = source.lines().flat_map(statements);
    let header = statements.next()?;
    let mut words = header.split_whitespace();
    if !matches!(words.next()?, "flowchart" | "graph") {
        return None;
    }
    let direction = words.next().unwrap_or("TD");
    if words.next().is_some() || !matches!(direction, "TD" | "TB" | "BT" | "LR" | "RL") {
        return None;
    }
    let mut f = Flow {
        right: matches!(direction, "LR" | "RL"),
        reverse: matches!(direction, "BT" | "RL"),
        ..Flow::default()
    };
    let mut ids = HashMap::new();
    let mut owners = Vec::new();
    let mut groups = Vec::new();
    let mut group_ids = HashSet::new();

    for stmt in statements {
        if let Some(group) = stmt.strip_prefix("subgraph ") {
            if groups.len() == 8 || f.groups.len() == 48 {
                return None;
            }
            let group = group.trim();
            let title = if let Some((id, tail)) = group.split_once('[') {
                if id.trim().is_empty() {
                    return None;
                }
                group_ids.insert(id.trim());
                let (name, rest) = enclosed(tail, "]")?;
                if !rest.trim().is_empty() {
                    return None;
                }
                name
            } else {
                group_ids.insert(group);
                group
            };
            if title.is_empty() {
                return None;
            }
            let parent = groups.last().copied();
            groups.push(f.groups.len());
            f.groups.push(Group {
                title: label(title),
                parent,
                rect: (0., 0., 0., 0.),
            });
            continue;
        }
        if stmt == "end" {
            groups.pop()?;
            continue;
        }
        if stmt
            .strip_prefix("direction ")
            .is_some_and(|d| d.trim() == direction)
        {
            continue;
        }

        let owner = groups.last().copied();
        let mut rest = stmt;
        let mut previous = node_list(&mut rest, &mut f, &mut ids, &mut owners, owner)?;
        while !rest.trim().is_empty() {
            let (title, dashed, heads, tail) = edge(rest)?;
            rest = tail;
            let next = node_list(&mut rest, &mut f, &mut ids, &mut owners, owner)?;
            for &from in &previous {
                for &to in &next {
                    if f.edges.len() == MAX_EDGES {
                        return None;
                    }
                    f.edges.push(Edge {
                        from,
                        to,
                        label: title.clone(),
                        dashed,
                        back: false,
                        heads,
                    });
                }
            }
            previous = next;
        }
    }
    if !groups.is_empty() || f.nodes.is_empty() || ids.keys().any(|id| group_ids.contains(id)) {
        return None;
    }
    flow::layout(&mut f);
    place_groups(&mut f, &owners);
    if f.reverse {
        let mirror = |rect: &mut (f32, f32, f32, f32)| {
            if f.right {
                rect.0 = f.size.0 - rect.0 - rect.2;
            } else {
                rect.1 = f.size.1 - rect.1 - rect.3;
            }
        };
        for node in &mut f.nodes {
            mirror(&mut node.rect);
        }
        for group in &mut f.groups {
            if group.rect.2 > 0. {
                mirror(&mut group.rect);
            }
        }
    }
    Some(f)
}

fn statements(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut end, mut depth) = (0, line.len(), 0usize);
    let (mut quoted, mut escape) = (false, false);
    for (ix, ch) in line.char_indices() {
        if quoted && ch == '\\' && !escape {
            escape = true;
            continue;
        }
        if ch == '"' && !escape {
            quoted = !quoted;
        } else if !quoted {
            match ch {
                '[' | '(' | '{' => depth += 1,
                ']' | ')' | '}' => depth = depth.saturating_sub(1),
                ';' if depth == 0 => {
                    out.push(&line[start..ix]);
                    start = ix + 1;
                }
                '%' if depth == 0 && line[ix..].starts_with("%%") => {
                    end = ix;
                    break;
                }
                _ => {}
            }
        }
        escape = false;
    }
    out.push(&line[start..end]);
    out.into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

fn enclosed<'a>(s: &'a str, close: &str) -> Option<(&'a str, &'a str)> {
    let (mut quoted, mut escape) = (false, false);
    for (ix, ch) in s.char_indices() {
        if !quoted && s[ix..].starts_with(close) {
            return Some((&s[..ix], &s[ix + close.len()..]));
        }
        if quoted && ch == '\\' && !escape {
            escape = true;
            continue;
        }
        if ch == '"' && !escape {
            quoted = !quoted;
        }
        escape = false;
    }
    None
}

fn label(value: &str) -> String {
    let value = value.trim();
    let value = value
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(value);
    let value = value
        .replace("<br />", "\n")
        .replace("<br/>", "\n")
        .replace("<br>", "\n")
        .replace("#quot;", "\"")
        .replace("&quot;", "\"")
        .replace("\\\"", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    let mut out = String::new();
    for line in value.lines().take(16) {
        if !out.is_empty() {
            out.push('\n');
        }
        for (ix, ch) in line.chars().take(400).enumerate() {
            if ix > 0 && ix % 48 == 0 {
                out.push('\n');
            }
            out.push(ch);
        }
    }
    out
}

fn node_list<'a>(
    rest: &mut &'a str,
    f: &mut Flow,
    ids: &mut HashMap<&'a str, usize>,
    owners: &mut Vec<Option<usize>>,
    owner: Option<usize>,
) -> Option<Vec<usize>> {
    let mut list = Vec::new();
    loop {
        let input = rest.trim_start();
        let len = input
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if len == 0 {
            return None;
        }
        let id = &input[..len];
        let mut tail = input[len..].trim_start();
        let shape = [
            ("((", "))", Shape::Circle),
            ("([", "])", Shape::Pill),
            ("[[", "]]", Shape::Round),
            ("[", "]", Shape::Box),
            ("(", ")", Shape::Round),
            ("{", "}", Shape::Diamond),
        ]
        .into_iter()
        .find(|(open, _, _)| tail.starts_with(open));
        let description = if let Some((open, close, kind)) = shape {
            let (title, remaining) = enclosed(&tail[open.len()..], close)?;
            tail = remaining;
            Some((label(title), kind))
        } else {
            None
        };
        let i = if let Some(&i) = ids.get(id) {
            i
        } else {
            if f.nodes.len() == MAX_NODES {
                return None;
            }
            let i = f.nodes.len();
            ids.insert(id, i);
            owners.push(owner);
            f.nodes.push(Node {
                id: id.into(),
                label: label(id),
                shape: Shape::Box,
                fill: None,
                text: None,
                border: None,
                layer: 0,
                rect: (0., 0., 0., 0.),
            });
            i
        };
        if let Some((title, shape)) = description {
            f.nodes[i].label = title;
            f.nodes[i].shape = shape;
            if owner.is_some() {
                owners[i] = owner;
            }
        }
        list.push(i);
        if let Some(after) = tail.trim_start().strip_prefix('&') {
            *rest = after;
        } else {
            *rest = tail;
            return Some(list);
        }
    }
}

fn edge(input: &str) -> Option<(String, bool, ArrowHeads, &str)> {
    let s = input.trim_start();
    for (arrow, dashed, heads) in [
        ("<-->", false, ArrowHeads::Both),
        ("-.->", true, ArrowHeads::End),
        ("-->", false, ArrowHeads::End),
        ("==>", false, ArrowHeads::End),
        ("---", false, ArrowHeads::None),
        ("→", false, ArrowHeads::End),
        ("⟶", false, ArrowHeads::End),
    ] {
        if let Some(tail) = s.strip_prefix(arrow) {
            if let Some(text) = tail.trim_start().strip_prefix('|') {
                let (title, rest) = enclosed(text, "|")?;
                return Some((label(title), dashed, heads, rest));
            }
            return Some((String::new(), dashed, heads, tail));
        }
    }
    for (open, close, dashed) in [
        ("--", "-->", false),
        ("-.", ".->", true),
        ("==", "==>", false),
    ] {
        if let Some(tail) = s.strip_prefix(open) {
            let (title, rest) = enclosed(tail, close)?;
            return Some((label(title).trim().into(), dashed, ArrowHeads::End, rest));
        }
    }
    None
}

fn place_groups(f: &mut Flow, owners: &[Option<usize>]) {
    if f.groups.is_empty() {
        return;
    }
    let mut lane = 84.;
    let largest_rank = f.nodes.iter().map(|n| n.layer).max().unwrap_or(0);
    for owner in (0..f.groups.len()).map(Some).chain([None]) {
        let mut ranks = vec![Vec::new(); largest_rank + 1];
        for (i, n) in f.nodes.iter().enumerate() {
            if owners[i] == owner {
                ranks[n.layer].push(i);
            }
        }
        let span = |rank: &[usize], nodes: &[Node]| {
            rank.iter()
                .map(|&i| {
                    let r = nodes[i].rect;
                    (if f.right { r.3 } else { r.2 }) + 28.
                })
                .sum::<f32>()
        };
        let breadth = ranks.iter().map(|r| span(r, &f.nodes)).fold(0., f32::max);
        if breadth == 0. {
            continue;
        }
        for rank in ranks {
            let mut at = lane + (breadth - span(&rank, &f.nodes)) / 2.;
            for i in rank {
                let rect = &mut f.nodes[i].rect;
                if f.right {
                    rect.1 = at;
                    rect.0 += 84.;
                    at += rect.3 + 28.;
                } else {
                    rect.0 = at;
                    rect.1 += 84.;
                    at += rect.2 + 28.;
                }
            }
        }
        lane += breadth + 52.;
    }
    let mut bounds = vec![None; f.groups.len()];
    for (n, owner) in f.nodes.iter().zip(owners) {
        let mut group = *owner;
        let (x, y, w, h) = n.rect;
        let mut pad = 0.;
        while let Some(i) = group {
            let (l, t, r, b) = (
                x - 10. - pad,
                y - 22. - pad,
                x + w + 10. + pad,
                y + h + 10. + pad,
            );
            bounds[i] = match bounds[i] {
                Some((a, c, d, e)) => Some((l.min(a), t.min(c), r.max(d), b.max(e))),
                None => Some((l, t, r, b)),
            };
            group = f.groups[i].parent;
            pad += 8.;
        }
    }
    for (group, bounds) in f.groups.iter_mut().zip(bounds) {
        if let Some((l, t, r, b)) = bounds {
            group.rect = (l.max(0.), t.max(0.), r - l.max(0.), b - t.max(0.));
        }
    }
    if f.right {
        f.size.0 += 110.;
        f.size.1 = lane;
    } else {
        f.size.0 = lane;
        f.size.1 += 110.;
    }
}

#[cfg(test)]
mod tests {
    use super::parse;
    use crate::fluxdoc::flow::{ArrowHeads, Shape};

    #[test]
    fn preserves_grouped_decisions_and_labeled_branches() {
        let f = parse(
            r#"flowchart TD
            subgraph SALE["Penjualan"]
                B1["Buat addon"] --> B2{"Sudah dibeli?"}
                B2 -- "ya" --> BX["Ditolak<br/>Cek [riwayat]"]
                B2 -->|belum| B3["Checkout"]
            end
            subgraph PAY["Pencairan"]
                B3 --> P
            end
        "#,
        )
        .expect("flowchart");
        assert_eq!(f.groups.len(), 2);
        assert_eq!(f.nodes.len(), 5);
        assert_eq!(f.nodes[1].shape, Shape::Diamond);
        assert_eq!(f.nodes[2].label, "Ditolak\nCek [riwayat]");
        assert_eq!(f.edges[1].label, "ya");
        assert_eq!(f.edges[2].label, "belum");
        assert!(f.groups[0].rect.0 + f.groups[0].rect.2 < f.groups[1].rect.0);
    }

    #[test]
    fn keeps_orientation_and_distinguishes_arrow_types() {
        let f = parse("graph RL; A -. next .-> B; B <--> C; C --- D; A & B --> E").unwrap();
        assert!(f.right && f.reverse);
        assert!(f.nodes[0].rect.0 > f.nodes[1].rect.0);
        assert!(f.edges[0].dashed);
        assert_eq!(f.edges[1].heads, ArrowHeads::Both);
        assert_eq!(f.edges[2].heads, ArrowHeads::None);
        assert_eq!(f.edges.len(), 5);
    }

    #[test]
    fn rejects_unsupported_and_incomplete_source() {
        assert!(parse("sequenceDiagram\nA->>B: sample").is_none());
        assert!(parse("graph TD\nA --> B\nclick A \"https://example.com\"").is_none());
        assert!(parse("graph TD\nsubgraph A\nB --> C").is_none());
    }
}
