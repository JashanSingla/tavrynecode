//! Converting GitHub Markdown into Flux source.
//!
//! The conversion is intentionally conservative: plain Markdown passes
//! through unchanged, front matter and HTML are stripped, GitHub alert
//! callouts become `@note`/`@tip`/`@warn`/`@danger` boxes and standalone
//! images become `@image` directives.

/// Convert GitHub Markdown to Flux.
pub fn to_flux(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut lines = source.lines().peekable();

    if lines.peek().is_some_and(|line| line.trim_end() == "---") {
        lines.next();
        for line in lines.by_ref() {
            if line.trim_end() == "---" {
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
        let trimmed = line.trim();
        if trimmed.is_empty() {
            out.push('\n');
            continue;
        }
        if let Some(directive) = alert_kind(trimmed) {
            out.push_str(directive);
            out.push('\n');
            for row in alert_body(trimmed, &mut lines) {
                out.push_str(&row);
                out.push('\n');
            }
            out.push_str("@end\n");
            continue;
        }
        if let Some(image) = image_directive(trimmed) {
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
    let trimmed = line.trim().trim_start_matches('>').trim_start();
    for (marker, directive) in [
        ("[!NOTE]", "@note"),
        ("[!TIP]", "@tip"),
        ("[!WARNING]", "@warn"),
        ("[!CAUTION]", "@danger"),
    ] {
        if trimmed.starts_with(marker) && trimmed[marker.len()..].trim().is_empty() {
            return Some(directive);
        }
    }
    None
}

fn alert_body<'a, I: Iterator<Item = &'a str>>(
    header: &str,
    lines: &mut std::iter::Peekable<I>,
) -> Vec<String> {
    let mut body = Vec::new();
    let mut rest = header.trim().trim_start_matches('>').trim_start();
    for marker in ["[!NOTE]", "[!TIP]", "[!WARNING]", "[!CAUTION]"] {
        if let Some(after) = rest.strip_prefix(marker) {
            rest = after.trim_start();
        }
    }
    if !rest.is_empty() {
        body.push(rest.to_string());
    }
    while let Some(next) = lines.peek() {
        let trimmed = next.trim();
        if !trimmed.starts_with('>') {
            break;
        }
        let inner = trimmed.trim_start_matches('>').trim_start().to_string();
        let _ = lines.next();
        body.push(inner);
    }
    body
}

fn image_directive(line: &str) -> Option<String> {
    let trimmed = line.trim();
    let nested = trimmed.starts_with("[![");
    if !nested && !trimmed.starts_with("![") {
        return None;
    }
    let (alt, path, rest) = bracket_target(trimmed, if nested { 3 } else { 2 })?;
    let link = if nested {
        let (target, leftover) = parens(rest.strip_prefix(']')?)?;
        if !leftover.is_empty() {
            return None;
        }
        Some(target)
    } else if !rest.is_empty() {
        return None;
    } else {
        None
    };
    Some(directive(&alt, path, link))
}

/// Parse `alt](target)` starting after the opening `![` (or `[![`).
fn bracket_target(source: &str, skip: usize) -> Option<(String, &str, &str)> {
    let source = source.get(skip..)?;
    let alt_close = source.find(']')?;
    let alt = source[..alt_close].trim();
    let (target, rest) = parens(&source[alt_close + 1..])?;
    Some((alt.to_string(), target, rest))
}

fn parens(source: &str) -> Option<(&str, &str)> {
    let inner = source.strip_prefix('(')?;
    let close = inner.find(')')?;
    let mut target = inner[..close].trim();
    if let Some(quote) = target.rfind(" \"") {
        if target.ends_with('"') {
            target = target[..quote].trim_end();
        }
    }
    let target = target
        .strip_prefix('<')
        .map(|path| path.strip_suffix('>').unwrap_or(path))
        .unwrap_or(target);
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
    if let Some(link) = link.filter(|link| !link.is_empty()) {
        out.push_str(&format!(" link=\"{}\"", link.replace('"', "'")));
    }
    out
}

fn strip_html(line: &str, in_comment: &mut bool) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_code = false;
    let mut chars = line.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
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
            match line[index..].find("-->") {
                Some(relative) => {
                    for _ in 0..relative + 2 {
                        chars.next();
                    }
                    *in_comment = false;
                    continue;
                }
                None => return String::new(),
            }
        }
        if ch == '<' && line[index..].starts_with("<!--") {
            match line[index..].find("-->") {
                Some(relative) => {
                    for _ in 0..relative + 2 {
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
            let opens_tag = chars
                .peek()
                .is_some_and(|(_, next)| next.is_ascii_alphabetic() || *next == '/');
            if opens_tag {
                if let Some(relative) = line[index..].find('>') {
                    for _ in 0..relative {
                        chars.next();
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
        assert!(
            out.contains(
                "@image https://img.shields.io/x.svg alt=\"badge\" link=\"https://example.com\""
            ),
            "{out}"
        );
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
}
