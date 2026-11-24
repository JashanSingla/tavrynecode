//! Small, blocking web fetches used by the agent panel.
//!
//! The panel shows a title, the URL and a short snippet. Network failures are
//! ordinary results here, never panics: an offline machine still gets a card
//! that explains what happened.

use std::io::Read;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Read at most 1 MiB of a page; enough for the head and the first paragraph.
const MAX_BYTES: u64 = 1_048_576;
const SNIPPET_CHARS: usize = 240;

/// A fetched or described web page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Web {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

impl Web {
    pub fn new(
        url: impl Into<String>,
        title: impl Into<String>,
        snippet: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            url: url.into(),
            snippet: snippet.into(),
        }
    }

    /// Fetch `url` and extract its title and a snippet.
    pub fn fetch(url: &str) -> Result<Web, String> {
        let url = url.trim();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err("only http and https URLs can be fetched".to_string());
        }
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(15))
            .user_agent("Tavryne-Code")
            .build();
        let response = agent.get(url).call().map_err(friendly)?;
        let mut body = String::new();
        response
            .into_reader()
            .take(MAX_BYTES)
            .read_to_string(&mut body)
            .map_err(|e| format!("could not read the page: {e}"))?;
        Ok(parse_html(url, &body))
    }

    /// Fetch, or return a card that carries the failure text.
    pub fn fetch_or(url: &str) -> Web {
        match Self::fetch(url) {
            Ok(web) => web,
            Err(error) => Web {
                title: url.trim().to_string(),
                url: url.trim().to_string(),
                snippet: error,
            },
        }
    }

    /// The host part of the URL, for compact display.
    pub fn domain(&self) -> String {
        domain(&self.url)
    }
}

fn friendly(error: ureq::Error) -> String {
    match error {
        ureq::Error::Status(code, _) => format!("the page answered with HTTP {code}"),
        ureq::Error::Transport(error) => {
            format!("offline or the page could not be reached: {error}")
        }
    }
}

/// Host of a URL without `www.`.
pub fn domain(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.trim_start_matches("www.").to_string()
}

/// Extract a title and snippet from HTML without a parser dependency.
pub fn parse_html(url: &str, html: &str) -> Web {
    let title = tag_text(html, "title")
        .filter(|title| !title.is_empty())
        .or_else(|| meta_content(html, "og:title"))
        .map(|title| decode_entities(&title))
        .unwrap_or_default();
    let description = meta_content(html, "description")
        .or_else(|| meta_content(html, "og:description"))
        .unwrap_or_default();
    let cleaned = without_blocks(html, "script");
    let cleaned = without_blocks(&cleaned, "style");
    let text = collapse(&strip_tags(&cleaned));
    let snippet = if !description.is_empty() {
        description
    } else {
        text
    };
    Web {
        title: if title.is_empty() {
            domain_or(url)
        } else {
            title
        },
        url: url.to_string(),
        snippet: truncate(&decode_entities(&snippet), SNIPPET_CHARS),
    }
}

fn domain_or(url: &str) -> String {
    let host = domain(url);
    if host.is_empty() {
        url.to_string()
    } else {
        host
    }
}

fn tag_text(html: &str, name: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let open = lower.find(&format!("<{name}"))?;
    let start = lower[open..].find('>')? + open + 1;
    let close = lower[start..].find(&format!("</{name}"))? + start;
    Some(html[start..close].trim().to_string())
}

fn meta_content(html: &str, key: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(offset) = lower[from..].find("<meta") {
        let start = from + offset;
        let end = lower[start..]
            .find('>')
            .map(|e| start + e)
            .unwrap_or(lower.len());
        let tag = &html[start..end];
        let low_tag = &lower[start..end];
        if low_tag.contains(key) {
            if let Some(content) = attr(tag, "content") {
                let content = content.trim();
                if !content.is_empty() {
                    return Some(content.to_string());
                }
            }
        }
        from = end.saturating_add(1).min(lower.len());
    }
    None
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let position = lower.find(name)?;
    let rest = &tag[position + name.len()..];
    let equals = rest.find('=')?;
    let rest = rest[equals + 1..].trim_start();
    let first = rest.chars().next()?;
    if first == '"' || first == '\'' {
        let body = &rest[1..];
        let end = body.find(first)?;
        Some(body[..end].to_string())
    } else {
        let end = rest.find([' ', '>']).unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }
}

fn without_blocks(html: &str, name: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    loop {
        let lower = rest.to_ascii_lowercase();
        let Some(open) = lower.find(&format!("<{name}")) else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..open]);
        let Some(close) = lower[open..].find(&format!("</{name}")) else {
            return out;
        };
        let after = open + close;
        let Some(gt) = lower[after..].find('>') else {
            return out;
        };
        rest = &rest[after + gt + 1..];
    }
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            break;
        };
        let tag = &rest[open + 1..open + close];
        let name = tag
            .trim_start_matches('/')
            .trim_start()
            .split(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if is_block_tag(&name) {
            out.push(' ');
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

/// Block-level tags separate words; inline tags must not split them.
fn is_block_tag(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "br"
            | "dd"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "li"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "table"
            | "tbody"
            | "td"
            | "tfoot"
            | "th"
            | "thead"
            | "tr"
            | "ul"
    )
}

fn collapse(text: &str) -> String {
    let mut out = String::new();
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

fn truncate(text: &str, max_chars: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let head: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}\u{2026}", head.trim_end())
}

fn decode_entities(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';').filter(|semi| *semi <= 12) else {
            out.push('&');
            rest = after;
            continue;
        };
        let entity = &after[..semi];
        let replacement = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "hellip" => Some('\u{2026}'),
            "mdash" => Some('\u{2014}'),
            "ndash" => Some('\u{2013}'),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    entity
                        .strip_prefix('#')
                        .and_then(|dec| dec.parse::<u32>().ok())
                })
                .and_then(char::from_u32),
        };
        match replacement {
            Some(ch) => {
                out.push(ch);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::{Web, decode_entities, domain, parse_html};

    #[test]
    fn html_gives_a_title_and_clean_snippet() {
        let html = r#"<html><head>
            <title>Rust &amp; egui &mdash; notes</title>
            <meta name="description" content="A &quot;small&quot; guide to immediate mode UIs.">
            <style>.x { color: red }</style>
            <script>var secret = "not visible";</script>
        </head><body><h1>Hello</h1><p>Body text.</p></body></html>"#;
        let web = parse_html("https://www.example.com/guide", html);
        assert_eq!(web.title, "Rust & egui \u{2014} notes");
        assert_eq!(web.snippet, "A \"small\" guide to immediate mode UIs.");
        assert_eq!(web.domain(), "example.com");
        assert_eq!(web.url, "https://www.example.com/guide");
    }

    #[test]
    fn pages_without_metadata_fall_back_to_the_body() {
        let html = "<html><head><title></title></head><body><script>hidden()</script><p>First visible words</p><p>more</p></body></html>";
        let web = parse_html("https://docs.rs/thing/", html);
        assert_eq!(web.title, "docs.rs");
        assert_eq!(web.snippet, "First visible words more");
        assert!(!web.snippet.contains("hidden"));
        assert_eq!(domain("https://www.github.com/x"), "github.com");
    }

    #[test]
    fn entities_decode() {
        assert_eq!(
            decode_entities("a &amp; b &lt;c&gt; &#65; &#x42;"),
            "a & b <c> A B"
        );
        assert_eq!(decode_entities("100% &unknown;"), "100% &unknown;");
    }

    #[test]
    fn offline_and_bad_urls_are_graceful() {
        let web = Web::fetch_or("not a url");
        assert_eq!(web.url, "not a url");
        assert!(web.snippet.contains("http"), "{:?}", web.snippet);
        assert!(Web::fetch("file:///etc/passwd").is_err());
        let snip = super::truncate(&"a".repeat(300), 10);
        assert_eq!(snip.chars().count(), 10);
    }
}
