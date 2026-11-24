//! Flow-diagram parsing and layered layout for `@flow` blocks.
//!
//! The syntax is a small subset of Mermaid:
//!
//! ```text
//! @flow right
//! start([Start]) -> check{Ready?}
//! check -yes-> ship[Ship]
//! check -no-> start
//! @end
//! ```

use super::{Span, text};

/// Node outline shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Box,
    Round,
    Pill,
    Diamond,
    Circle,
}

/// One diagram node with its computed rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub label: String,
    pub shape: Shape,
    pub fill: Option<u32>,
    pub text: Option<u32>,
    pub border: Option<u32>,
    pub layer: usize,
    /// `(x, y, width, height)` after layout.
    pub rect: (f32, f32, f32, f32),
}

/// A directed edge between two node indices.
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub label: String,
    pub dashed: bool,
    /// True when the edge closes a cycle and points backwards.
    pub back: bool,
}

/// A laid-out flow diagram.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flow {
    pub right: bool,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub size: (f32, f32),
}

/// Default node height.
pub const NODE_H: f32 = 38.0;
const GAP: f32 = 28.0;
const LAYER_GAP: f32 = 64.0;

fn label_width(label: &str) -> f32 {
    label
        .chars()
        .map(|ch| {
            if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
                8.2
            } else if ch.is_ascii() {
                7.0
            } else {
                12.0
            }
        })
        .sum()
}

fn node_ref<'a>(source: &'a str, flow: &mut Flow) -> Option<(usize, &'a str)> {
    let source = source.trim_start();
    let id_len = source
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    if id_len == 0 {
        return None;
    }
    let id = &source[..id_len];
    let rest = &source[id_len..];
    let (shape, label, rest) = if let Some(tail) = rest.strip_prefix("((") {
        let end = tail.find("))")?;
        (Shape::Circle, &tail[..end], &tail[end + 2..])
    } else if let Some(tail) = rest.strip_prefix("([") {
        let end = tail.find("])")?;
        (Shape::Pill, &tail[..end], &tail[end + 2..])
    } else if let Some(tail) = rest.strip_prefix('[') {
        let end = tail.find(']')?;
        (Shape::Box, &tail[..end], &tail[end + 1..])
    } else if let Some(tail) = rest.strip_prefix('(') {
        let end = tail.find(')')?;
        (Shape::Round, &tail[..end], &tail[end + 1..])
    } else if let Some(tail) = rest.strip_prefix('{') {
        let end = tail.find('}')?;
        (Shape::Diamond, &tail[..end], &tail[end + 1..])
    } else {
        (Shape::Box, "", rest)
    };
    let index = match flow.nodes.iter().position(|node| node.id == id) {
        Some(index) => {
            if !label.is_empty() {
                flow.nodes[index].label = label.trim().to_string();
                flow.nodes[index].shape = shape;
            }
            index
        }
        None => {
            flow.nodes.push(Node {
                id: id.to_string(),
                label: if label.is_empty() {
                    id.to_string()
                } else {
                    label.trim().to_string()
                },
                shape,
                fill: None,
                text: None,
                border: None,
                layer: 0,
                rect: (0.0, 0.0, 0.0, 0.0),
            });
            flow.nodes.len() - 1
        }
    };
    Some((index, rest))
}

/// `(label, dashed, remaining)` for an arrow at the start of `source`.
fn arrow(source: &str) -> Option<(String, bool, &str)> {
    let source = source.trim_start();
    if let Some(rest) = source
        .strip_prefix("-->")
        .or_else(|| source.strip_prefix("->"))
    {
        return Some((String::new(), false, rest));
    }
    if let Some(rest) = source.strip_prefix("..>") {
        return Some((String::new(), true, rest));
    }
    for (open, close, dashed) in [("-", "->", false), (".", ".>", true)] {
        if let Some(rest) = source.strip_prefix(open) {
            if let Some(end) = rest.find(close) {
                let label = rest[..end].trim();
                if !label.is_empty() {
                    return Some((label.to_string(), dashed, &rest[end + close.len()..]));
                }
            }
        }
    }
    None
}

/// Parse the body of an `@flow` block.
pub fn parse(src: &str, args: Span, body: Span) -> Flow {
    let mut flow = Flow {
        right: text(src, args)
            .split_whitespace()
            .any(|word| matches!(word, "right" | "lr" | "LR")),
        ..Flow::default()
    };
    for line in text(src, body).lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("style ") {
            let mut words = rest.split_whitespace();
            let Some(id) = words.next() else { continue };
            let Some(index) = flow.nodes.iter().position(|node| node.id == id) else {
                continue;
            };
            for pair in words {
                if let Some((key, value)) = pair.split_once('=') {
                    let color = super::hex(value);
                    match key {
                        "fill" => flow.nodes[index].fill = color,
                        "text" | "color" => flow.nodes[index].text = color,
                        "border" | "stroke" => flow.nodes[index].border = color,
                        _ => {}
                    }
                }
            }
            continue;
        }
        let Some((mut previous, mut rest)) = node_ref(line, &mut flow) else {
            continue;
        };
        while let Some((label, dashed, tail)) = arrow(rest) {
            let Some((next, remainder)) = node_ref(tail, &mut flow) else {
                break;
            };
            flow.edges.push(Edge {
                from: previous,
                to: next,
                label,
                dashed,
                back: false,
            });
            previous = next;
            rest = remainder;
        }
    }
    layout(&mut flow);
    flow
}

fn layout(flow: &mut Flow) {
    let count = flow.nodes.len();
    if count == 0 {
        return;
    }

    let outgoing: Vec<Vec<usize>> = (0..count)
        .map(|index| {
            flow.edges
                .iter()
                .enumerate()
                .filter(|(_, edge)| edge.from == index)
                .map(|(edge, _)| edge)
                .collect()
        })
        .collect();

    // Mark edges that close a cycle so they do not affect layering.
    let mut state = vec![0u8; count];
    fn visit(node: usize, flow: &mut Flow, outgoing: &[Vec<usize>], state: &mut [u8]) {
        state[node] = 1;
        for &edge in &outgoing[node] {
            let to = flow.edges[edge].to;
            match state[to] {
                1 => flow.edges[edge].back = true,
                0 => visit(to, flow, outgoing, state),
                _ => {}
            }
        }
        state[node] = 2;
    }
    let has_incoming: Vec<bool> = (0..count)
        .map(|index| {
            flow.edges
                .iter()
                .any(|edge| edge.to == index && edge.from != index)
        })
        .collect();
    for node in (0..count).filter(|&node| !has_incoming[node]) {
        if state[node] == 0 {
            visit(node, flow, &outgoing, &mut state);
        }
    }
    for node in 0..count {
        if state[node] == 0 {
            visit(node, flow, &outgoing, &mut state);
        }
    }

    let mut layer = vec![0usize; count];
    for _ in 0..count {
        let mut moved = false;
        for edge in flow
            .edges
            .iter()
            .filter(|edge| !edge.back && edge.from != edge.to)
        {
            if layer[edge.to] < layer[edge.from] + 1 {
                layer[edge.to] = layer[edge.from] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }

    let depth = layer.iter().max().copied().unwrap_or(0) + 1;
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); depth];
    for node in 0..count {
        rows[layer[node]].push(node);
    }

    // Two barycenter sweeps reduce edge crossings.
    for _ in 0..2 {
        let positions: Vec<f32> = {
            let mut positions = vec![0.0f32; count];
            for row in &rows {
                for (index, &node) in row.iter().enumerate() {
                    positions[node] = index as f32;
                }
            }
            positions
        };
        for row in rows.iter_mut().skip(1) {
            let key = |node: usize| {
                let values: Vec<f32> = flow
                    .edges
                    .iter()
                    .filter(|edge| edge.to == node && !edge.back)
                    .map(|edge| positions[edge.from])
                    .collect();
                if values.is_empty() {
                    positions[node]
                } else {
                    values.iter().sum::<f32>() / values.len() as f32
                }
            };
            row.sort_by(|a, b| {
                key(*a)
                    .partial_cmp(&key(*b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
    }

    for node in &mut flow.nodes {
        let (width, height) = if node.shape == Shape::Diamond {
            (
                (label_width(&node.label) * 1.4 + 60.0).max(104.0),
                NODE_H + 24.0,
            )
        } else {
            ((label_width(&node.label) + 28.0).max(72.0), NODE_H)
        };
        node.rect = (0.0, 0.0, width, height);
    }

    let span = |row: &Vec<usize>, flow: &Flow| -> f32 {
        let along: f32 = row
            .iter()
            .map(|&node| {
                if flow.right {
                    flow.nodes[node].rect.3
                } else {
                    flow.nodes[node].rect.2
                }
            })
            .sum();
        along + GAP * (row.len().saturating_sub(1)) as f32
    };
    let widest = rows
        .iter()
        .map(|row| span(row, flow))
        .fold(0.0f32, f32::max);

    let mut depth_at = 0.0f32;
    for row in &rows {
        let thickness = row
            .iter()
            .map(|&node| {
                if flow.right {
                    flow.nodes[node].rect.2
                } else {
                    flow.nodes[node].rect.3
                }
            })
            .fold(0.0f32, f32::max);
        let mut at = (widest - span(row, flow)) / 2.0;
        for &node in row {
            let (width, height) = (flow.nodes[node].rect.2, flow.nodes[node].rect.3);
            flow.nodes[node].layer = layer[node];
            flow.nodes[node].rect = if flow.right {
                (depth_at + (thickness - width) / 2.0, at, width, height)
            } else {
                (at, depth_at + (thickness - height) / 2.0, width, height)
            };
            at += (if flow.right { height } else { width }) + GAP;
        }
        depth_at += thickness + LAYER_GAP;
    }
    let total_depth = depth_at - LAYER_GAP;
    let back = if flow.edges.iter().any(|edge| edge.back) {
        40.0
    } else {
        0.0
    };
    flow.size = if flow.right {
        (total_depth, widest + back)
    } else {
        (widest + back, total_depth)
    };
}

/// Render a flow diagram as a Mermaid `flowchart` block body.
pub fn to_mermaid(flow: &Flow) -> String {
    let mut out = format!("flowchart {}\n", if flow.right { "LR" } else { "TD" });
    let quote = |label: &str| label.replace('"', "#quot;");
    for node in &flow.nodes {
        let label = quote(&node.label);
        let shape = match node.shape {
            Shape::Box => format!("[\"{label}\"]"),
            Shape::Round => format!("(\"{label}\")"),
            Shape::Pill => format!("([\"{label}\"])"),
            Shape::Diamond => format!("{{\"{label}\"}}"),
            Shape::Circle => format!("((\"{label}\"))"),
        };
        out.push_str(&format!("    {}{shape}\n", node.id));
    }
    for edge in &flow.edges {
        let arrow = if edge.dashed { "-.->" } else { "-->" };
        let label = if edge.label.is_empty() {
            String::new()
        } else {
            format!("|{}|", quote(&edge.label))
        };
        out.push_str(&format!(
            "    {} {arrow}{label} {}\n",
            flow.nodes[edge.from].id, flow.nodes[edge.to].id
        ));
    }
    for node in &flow.nodes {
        let mut parts = Vec::new();
        if let Some(color) = node.fill {
            parts.push(format!("fill:#{color:06x}"));
        }
        if let Some(color) = node.text {
            parts.push(format!("color:#{color:06x}"));
        }
        if let Some(color) = node.border {
            parts.push(format!("stroke:#{color:06x}"));
        }
        if !parts.is_empty() {
            out.push_str(&format!("    style {} {}\n", node.id, parts.join(",")));
        }
    }
    out
}
