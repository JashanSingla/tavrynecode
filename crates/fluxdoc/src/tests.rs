use super::{Align, Block, Kind, flow, inline, md, parse, text};

const SAMPLE: &str = "@title Flux
@style accent=#d0a070 width=880
Intro **bold** and *it*.
Second line.

## Install

- one
  - nested
- [x] done
3. three

@table align=l,r
Name | Size
FluxCode | 16 MB
Zed | 261 MB
@end

| A | B |
|:--|:-:|
| 1 | 2 |

@note Heads up
Inside a **note**.
@end

@flow down
a([Start]) -> b{Ok?}
b -yes-> c[Ship]
b -no-> a
@end

@image shot.png alt=\"The app\" width=480
```rust
fn main() {}
```
@en
English only.
@id
Hanya Indonesia.
@all
Both.
";

#[test]
fn blocks_in_order() {
    let doc = parse(SAMPLE);
    let kinds: Vec<&str> = doc
        .blocks
        .iter()
        .map(|block| match block {
            Block::Title(_) => "title",
            Block::Para(_) => "para",
            Block::Heading(..) => "h",
            Block::Item { .. } => "item",
            Block::Row { .. } => "row",
            Block::Boxed { .. } => "box",
            Block::Flow(_) => "flow",
            Block::Image(_) => "image",
            Block::Code(_) => "code",
            _ => "other",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "title", "para", "h", "item", "item", "item", "item", "row", "row", "row", "row",
            "row", "box", "flow", "image", "code", "para", "para", "para"
        ]
    );
    assert_eq!(
        text(
            SAMPLE,
            match doc.blocks[1] {
                Block::Para(span) => span,
                _ => unreachable!(),
            }
        ),
        "Intro **bold** and *it*.\nSecond line."
    );
    assert_eq!(doc.style.accent, Some(0xd0a070));
    assert_eq!(doc.style.width, Some(880.0));
    assert!(matches!(doc.blocks[4], Block::Item { depth: 1, .. }));
    assert!(matches!(doc.blocks[5], Block::Item { check: 2, .. }));
    assert!(matches!(doc.blocks[6], Block::Item { num: 3, .. }));
    assert_eq!(doc.tables[0].align, [Align::Left, Align::Right]);
    assert_eq!(doc.tables[1].align, [Align::Left, Align::Center]);
    assert!(matches!(doc.blocks[7], Block::Row { table: 0, .. }));
    assert_eq!(doc.tables[0].row(7), (0, true));
    assert_eq!(doc.tables[0].row(9), (2, false));
    assert_eq!(std::mem::size_of::<Block>(), 16, "blocks stay small");
    assert!(matches!(
        doc.blocks[12],
        Block::Boxed {
            kind: Kind::Note,
            ..
        }
    ));
    assert_eq!(&doc.lang[16..], [1, 2, 0]);
    assert_eq!(doc.visible("en").len(), doc.blocks.len() - 1);
}

#[test]
fn inline_marks_and_links() {
    let parsed = inline("a **b** *c* `d` [e](https://x.y) {kbd Ctrl+S} ~~f~~ snake_case_name");
    assert_eq!(parsed.text, "a b c d e Ctrl+S f snake_case_name");
    let marks = |needle: &str| {
        parsed
            .runs
            .iter()
            .find(|(range, _)| &parsed.text[range.clone()] == needle)
            .map(|(_, marks)| *marks)
            .unwrap()
    };
    assert!(marks("b").bold);
    assert!(marks("c").italic);
    assert!(marks("d").code);
    assert!(marks("Ctrl+S").kbd);
    assert!(marks("f").strike);
    assert!(
        !marks(" snake_case_name").italic,
        "underscores inside words are not italic"
    );
    assert_eq!(parsed.links, [(8..9, "https://x.y".to_string())]);
    assert_eq!(inline(r"\*not italic\*").text, "*not italic*");
}

#[test]
fn flowchart_layers_and_loops() {
    let doc = parse(SAMPLE);
    let flow = &doc.flows[0];
    assert_eq!(
        flow.nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>(),
        ["a", "b", "c"]
    );
    assert_eq!(flow.nodes[1].shape, flow::Shape::Diamond);
    assert_eq!(
        flow.nodes.iter().map(|node| node.layer).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert!(
        flow.edges
            .iter()
            .any(|edge| edge.back && edge.label == "no"),
        "b -> a closes a loop"
    );
    assert!(
        flow.nodes[0].rect.1 < flow.nodes[1].rect.1 && flow.nodes[1].rect.1 < flow.nodes[2].rect.1
    );
    let mermaid = flow::to_mermaid(flow);
    assert!(mermaid.starts_with("flowchart TD"));
    assert!(mermaid.contains("b -->|yes| c"));
}

#[test]
fn markdown_for_github() {
    let doc = parse(SAMPLE);
    let markdown = md::to_markdown(&doc, SAMPLE, "en", None);
    assert!(
        markdown.starts_with(
            "# Flux\n\nIntro **bold** and *it*.\nSecond line.\n\n## Install\n\n- one\n  - nested\n- [x] done\n3. three\n"
        ),
        "{markdown}"
    );
    assert!(
        markdown
            .contains("| Name | Size |\n| --- | ---: |\n| FluxCode | 16 MB |\n| Zed | 261 MB |")
    );
    assert!(markdown.contains("> [!NOTE]\n> **Heads up**\n> Inside a **note**."));
    assert!(markdown.contains("```mermaid\nflowchart TD"));
    assert!(markdown.contains("<img src=\"shot.png\" width=\"480\" alt=\"The app\">"));
    assert!(
        markdown.contains("English only.")
            && !markdown.contains("Hanya Indonesia.")
            && markdown.contains("Both.")
    );
    assert_eq!(
        md::inline_md("{kbd Ctrl+P} ==hi=="),
        "<kbd>Ctrl+P</kbd> **hi**"
    );
    assert_eq!(
        md::slug("FluxCode, Zed and VS Code"),
        "fluxcode-zed-and-vs-code"
    );
}

#[test]
fn changelog_flux_still_reads() {
    let src = "@release 2026-11-10\n@title en: New\n@title id: Baru\n@en\nHello.\n@id\nHalo.\n";
    let doc = parse(src);
    assert!(matches!(doc.blocks[0], Block::Release(_)));
    assert_eq!(doc.lang, [0, 1, 2, 1, 2]);
    assert_eq!(
        md::to_markdown(&doc, src, "en", None),
        "## 2026-11-10\n\n# New\n\nHello.\n"
    );
    assert_eq!(
        md::to_markdown(&doc, src, "id", None),
        "## 2026-11-10\n\n# Baru\n\nHalo.\n"
    );
}

#[test]
fn empty_and_unclosed_documents_are_safe() {
    assert!(parse("").blocks.is_empty());
    assert_eq!(
        md::to_markdown(&parse(""), "", "en", None),
        "\n",
        "an empty document still ends with a newline"
    );
    let unclosed = parse("```rust\nfn main() {}\n");
    assert_eq!(unclosed.blocks.len(), 1);
    let code = md::to_markdown(&unclosed, "```rust\nfn main() {}\n", "en", None);
    assert!(code.contains("fn main() {}"), "{code}");
}

#[test]
fn table_without_header_is_padded() {
    let src = "@table header=none\nA | B\n1 | 2\n@end\n";
    let doc = parse(src);
    let markdown = md::to_markdown(&doc, src, "en", None);
    assert!(markdown.contains("| | |"), "{markdown}");
    assert!(markdown.contains("| A | B |"), "{markdown}");
    assert!(markdown.contains("| 1 | 2 |"), "{markdown}");
}

#[test]
fn directives_and_arguments() {
    let src = "@image shot.png alt=\"Two words\" width=480\n";
    let doc = parse(src);
    let span = match doc.blocks[0] {
        Block::Image(span) => span,
        _ => unreachable!(),
    };
    let parsed = super::args(src, span);
    assert_eq!(super::arg(src, &parsed, ""), Some("shot.png"));
    assert_eq!(super::arg(src, &parsed, "alt"), Some("Two words"));
    assert_eq!(super::arg(src, &parsed, "width"), Some("480"));
}

#[test]
fn inline_text_joins_quote_lines() {
    assert_eq!(super::join_lines("a\nb", false), "a b");
    assert_eq!(super::join_lines("> a\n> b", true), "a b");
}
