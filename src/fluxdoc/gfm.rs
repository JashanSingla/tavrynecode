
pub fn to_flux(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut lines = src.lines().peekable();

    if lines.peek().is_some_and(|l| l.trim_end() == "---") {
        lines.next();
        for l in lines.by_ref() {
            if l.trim_end() == "---" {
                break;
            }
        }
    }

    let mut in_fence = false;
    let mut in_comment = false;
    while let Some(line) = lines.next() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if in_fence {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let t = line.trim();
        if t.is_empty() {
            out.push('\n');
            continue;
        }
        if let Some(kind) = alert_kind(t) {
            out.push_str(kind);
            out.push('\n');
            for b in alert_body(t, &mut lines) {
                out.push_str(&b);
                out.push('\n');
            }
            out.push_str("@end\n");
            continue;
        }
        if let Some(image) = image_directive(t) {
            out.push_str(&image);
            out.push('\n');
            continue;
        }
        let stripped = strip_html(line, &mut in_comment);
        if stripped.is_empty() {
            continue;
        }
        out.push_str(&stripped);
        out.push('\n');
    }
    out
}

fn alert_kind(line: &str) -> Option<&'static str> {
    let t = line.trim().trim_start_matches('>').trim_start();
    for (marker, directive) in [
        ("[!NOTE]", "@note"),
        ("[!TIP]", "@tip"),
        ("[!WARNING]", "@warn"),
        ("[!CAUTION]", "@danger"),
    ] {
        if t.starts_with(marker) && t[marker.len()..].trim().is_empty() {
            return Some(directive);
        }
    }
    None
}

fn alert_body<'a, I: Iterator<Item = &'a str>>(header: &str, lines: &mut std::iter::Peekable<I>) -> Vec<String> {
    let mut body = Vec::new();
    let mut rest = header.trim().trim_start_matches('>').trim_start();
    for marker in ["[!NOTE]", "[!TIP]", "[!WARNING]", "[!CAUTION]"] {
        if let Some(r) = rest.strip_prefix(marker) {
            rest = r.trim_start();
        }
    }
    if !rest.is_empty() {
        body.push(rest.to_string());
    }
    while let Some(next) = lines.peek() {
        let t = next.trim();
        if !t.starts_with('>') {
            break;
        }
        let inner = t.trim_start_matches('>').trim_start().to_string();
        let _ = lines.next();
        body.push(inner);
    }
    body
}

fn image_directive(line: &str) -> Option<String> {
    let t = line.trim();
    let nested = t.starts_with("[![");
    if !nested && !t.starts_with("![") {
        return None;
    }
    let (alt, path, rest) = bracket_target(t, if nested { 3 } else { 2 })?;
    let link = if nested {
        let (l, leftover) = parens(rest.strip_prefix(']')?)?;
        if !leftover.is_empty() {
            return None;
        }
        Some(l)
    } else if !rest.is_empty() {
        return None;
    } else {
        None
    };
    Some(directive(&alt, path, link))
}

fn bracket_target(t: &str, skip: usize) -> Option<(String, &str, &str)> {
    let t = &t[skip..];
    let alt_close = t.find(']')?;
    let alt = t[..alt_close].trim();
    let (target, rest) = parens(&t[alt_close + 1..])?;
    Some((alt.to_string(), target, rest))
}

fn parens(s: &str) -> Option<(&str, &str)> {
    let inner = s.strip_prefix('(')?;
    let close = inner.find(')')?;
    let mut target = inner[..close].trim();
    if let Some(q) = target.rfind(" \"") {
        if target.ends_with('"') {
            target = target[..q].trim_end();
        }
    }
    let target = target.strip_prefix('<').map(|p| p.strip_suffix('>').unwrap_or(p)).unwrap_or(target);
    if target.is_empty() {
        return None;
    }
    Some((target, &inner[close + 1..]))
}

fn directive(alt: &str, path: &str, link: Option<&str>) -> String {
    let mut out = format!("@image {path}");
    if !alt.is_empty() {
        out.push_str(&format!(" alt=\"{}\"", alt.replace('"', "'")));
    }
    if let Some(link) = link.filter(|l| !l.is_empty()) {
        out.push_str(&format!(" link=\"{}\"", link.replace('"', "'")));
    }
    out
}

fn strip_html(line: &str, in_comment: &mut bool) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_code = false;
    let mut chars = line.char_indices().peekable();
    while let Some((i, ch)) = chars.next() {
        if in_code {
            if ch == '`' {
                in_code = false;
            }
            out.push(ch);
            continue;
        }
        if ch == '`' {
            in_code = true;
            out.push(ch);
            continue;
        }
        if *in_comment {
            match line[i..].find("-->") {
                Some(rel) => {
                    for _ in 0..rel + 2 {
                        chars.next();
                    }
                    *in_comment = false;
                    continue;
                }
                None => return String::new(),
            }
        }
        if ch == '<' && line[i..].starts_with("<!--") {
            match line[i..].find("-->") {
                Some(rel) => {
                    for _ in 0..rel + 2 {
                        chars.next();
                    }
                    continue;
                }
                None => {
                    *in_comment = true;
                    break;
                }
            }
        }
        if ch == '<' {
            let opens_tag = chars.peek().is_some_and(|(_, n)| n.is_ascii_alphabetic() || *n == '/');
            if opens_tag {
                if let Some(end) = line[i..].find('>') {
                    let inner = line[i + 1..i + end].trim();
                    let lower = inner.to_ascii_lowercase();
                    for _ in 0..end {
                        chars.next();
                    }
                    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
                        out.push_str(inner);
                    } else if matches!(lower.as_str(), "br" | "br/" | "br /") {
                        out.push('\n');
                    } else if matches!(lower.as_str(), "hr" | "hr/" | "hr /") {
                        if !out.trim().is_empty() {
                            out.push('\n');
                        }
                        out.push_str("---");
                    }
                    continue;
                }
            }
        }
        out.push(ch);
    }
    if out.trim().is_empty() {
        String::new()
    } else {
        out.trim_end().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_matter_is_stripped() {
        let src = "---\ntitle: Hi\n---\n\n# Hello\n";
        assert_eq!(to_flux(src), "\n# Hello\n");
    }

    #[test]
    fn badge_and_plain_image_lines_become_image_directives() {
        let src = "[![badge](https://img.shields.io/x.svg)](https://example.com)\n![shot](assets/a.png)\n";
        let out = to_flux(src);
        assert!(out.contains("@image https://img.shields.io/x.svg alt=\"badge\" link=\"https://example.com\""), "{out}");
        assert!(out.contains("@image assets/a.png alt=\"shot\""), "{out}");
    }

    #[test]
    fn image_line_variants() {
        let out = to_flux("![alt](p \"Title\")\n");
        assert_eq!(out, "@image p alt=\"alt\"\n");
        let out = to_flux("![alt](<p with spaces>)\n");
        assert_eq!(out, "@image p with spaces alt=\"alt\"\n");
    }

    #[test]
    fn github_alerts_become_flux_callouts() {
        assert_eq!(to_flux("> [!NOTE]\n> careful\n"), "@note\ncareful\n@end\n");
        assert_eq!(to_flux("> [!CAUTION]\n> hot\n"), "@danger\nhot\n@end\n");
        assert_eq!(to_flux("> [!WARNING]\n> warm\n"), "@warn\nwarm\n@end\n");
        assert_eq!(to_flux("> [!TIP]\n> handy\n"), "@tip\nhandy\n@end\n");
    }

    #[test]
    fn alert_block() {
        let src = "> [!NOTE]\n> one\n>\n> two\n\nafter\n";
        assert_eq!(to_flux(src), "@note\none\n\ntwo\n@end\n\nafter\n");
    }

    #[test]
    fn pure_html_lines_are_dropped_and_inline_tags_unwrapped() {
        let src = "<div align=\"center\">\ntext <b>x</b> tail\n</div>\n";
        assert_eq!(to_flux(src), "text x tail\n");
    }

    #[test]
    fn code_spans_keep_their_angle_brackets() {
        assert_eq!(to_flux("use `<div>` here\n"), "use `<div>` here\n");
    }

    #[test]
    fn html_comments_vanish() {
        let banner = "<!-- Made from README.flux by Tavryne Code. Edit README.flux, not this file. -->\n# Title\n";
        assert_eq!(to_flux(banner), "# Title\n");
        let multi = "before <!-- open\nhidden\n--> after\n";
        assert_eq!(to_flux(multi), "before\n after\n");
        let inline = to_flux("x <!-- hidden --> y\n");
        assert!(!inline.contains("<!--"), "{inline}");
        assert!(inline.contains('x') && inline.contains('y'), "{inline}");
        assert_eq!(to_flux("use `<!--` marker\n"), "use `<!--` marker\n");
    }

    #[test]
    fn generated_files_draw_without_html() {
        for f in ["README.md", "README.id.md", "docs/flux.md"] {
            let src = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(f)).unwrap();
            let out = to_flux(&src);
            for l in out.lines() {
                assert!(!l.contains("<!--"), "{f}: {l}");
            }
            if f != "docs/flux.md" {
                for l in out.lines() {
                    assert!(!l.contains("</details>") && !l.contains("<details>"), "{f}: {l}");
                }
            }
        }
    }

    #[test]
    fn code_fences_untouched() {
        let src = "```rust\n![x](y)\n<div>\n```\n![after](p.png)\n";
        let out = to_flux(src);
        assert!(out.contains("![x](y)"), "{out}");
        assert!(out.contains("<div>"), "{out}");
        assert!(out.contains("@image p.png"), "{out}");
        assert_eq!(out.matches("```").count(), 2);
    }

    #[test]
    fn plain_markdown_passes_through() {
        let src = "# Title\n\n- item\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n> quoted\n---\n";
        assert_eq!(to_flux(src), src);
    }

    #[test]
    fn lines_starting_with_multibyte_characters_pass_through() {
        let src = "→ forward\nÜber all of it\n![Übersicht](plan.png)\n";
        let out = to_flux(src);
        assert!(out.starts_with("→ forward\n"), "{out}");
        assert!(out.contains("Über all of it"), "{out}");
        assert!(out.contains("@image plan.png alt=\"Übersicht\""), "{out}");
    }

    #[test]
    fn br_hr_and_autolinks_are_preserved() {
        assert_eq!(to_flux("one<br>two<br/>three\n"), "one\ntwo\nthree\n");
        assert_eq!(to_flux("see <https://example.com> now\n"), "see https://example.com now\n");
        assert_eq!(to_flux("<hr>\n"), "---\n");
    }
}



