use crate::i18n::tr;
use serde_json::{json, Value};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// Open VSX serves the same extensionquery API, so only the base URLs differ.
fn gallery(open_vsx: bool) -> &'static str {
    if open_vsx {
        "https://open-vsx.org/vscode/gallery/extensionquery"
    } else {
        "https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery"
    }
}

pub fn web_page(open_vsx: bool, publisher: &str, name: &str) -> String {
    if open_vsx {
        format!("https://open-vsx.org/extension/{publisher}/{name}")
    } else {
        format!("https://marketplace.visualstudio.com/items?itemName={publisher}.{name}")
    }
}

const ACCEPT: &str = "Accept: application/json;api-version=3.0-preview.1";
pub const ICON_SMALL: &str = "Microsoft.VisualStudio.Services.Icons.Small";
pub const ICON_DEFAULT: &str = "Microsoft.VisualStudio.Services.Icons.Default";
pub const DETAILS: &str = "Microsoft.VisualStudio.Services.Content.Details";
pub const VSIX: &str = "Microsoft.VisualStudio.Services.VSIXPackage";
const MAX_UNPACKED: u64 = 1 << 30;
const MAX_README: usize = 200 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub publisher: String,
    pub publisher_display: String,
    pub verified: bool,
    pub name: String,
    pub display: String,
    pub short: String,
    pub version: String,
    pub asset_uri: String,
    pub files: Vec<(String, String)>,
    pub installs: u64,
    pub rating: Option<f32>,
    pub rating_count: u64,
    pub updated: String,
    pub categories: Vec<String>,
}

impl Item {
    pub fn id(&self) -> String {
        format!("{}.{}", self.publisher, self.name).to_lowercase()
    }

    pub fn asset(&self, kind: &str) -> Option<String> {
        self.files
            .iter()
            .find(|(k, _)| k == kind)
            .map(|(_, u)| u.clone())
            .or_else(|| (!self.asset_uri.is_empty()).then(|| format!("{}/{kind}", self.asset_uri)))
    }

    pub fn icon_cache(&self) -> Option<PathBuf> {
        let file = folder_name(&self.publisher, &self.name, &self.version)?;
        Some(
            crate::settings::config_dir()
                .join("vsx-icons")
                .join(format!("{file}.png")),
        )
    }
}

pub const PAGE_SIZE: usize = 50;

pub const CATEGORIES: &[&str] = &[
    "Programming Languages",
    "Themes",
    "Snippets",
    "Linters",
    "Formatters",
    "Debuggers",
    "Keymaps",
    "AI",
    "Chat",
    "Data Science",
    "Machine Learning",
    "Notebooks",
    "Testing",
    "SCM Providers",
    "Language Packs",
    "Extension Packs",
    "Visualization",
    "Education",
    "Azure",
    "Other",
];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sort {
    Relevance,
    Installs,
    Rating,
    Updated,
    Name,
}

impl Sort {
    pub const ALL: [Sort; 5] = [
        Sort::Relevance,
        Sort::Installs,
        Sort::Rating,
        Sort::Updated,
        Sort::Name,
    ];

    fn code(self) -> (u32, u32) {
        match self {
            Sort::Relevance => (0, 0),
            Sort::Installs => (4, 0),
            Sort::Rating => (12, 0),
            Sort::Updated => (1, 0),
            Sort::Name => (2, 1),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Sort::Relevance => tr("Relevance"),
            Sort::Installs => tr("Installs"),
            Sort::Rating => tr("Rating"),
            Sort::Updated => tr("Updated"),
            Sort::Name => tr("Name"),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Query {
    pub text: String,
    pub sort: Sort,
    pub category: Option<&'static str>,
    pub open_vsx: bool,
}

impl Query {
    pub fn new(text: &str, sort: Option<Sort>, category: Option<&'static str>) -> Self {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let sort = match sort {
            Some(Sort::Relevance) | None if text.is_empty() => Sort::Installs,
            None => Sort::Relevance,
            Some(s) => s,
        };
        Query {
            text,
            sort,
            category,
            open_vsx: false,
        }
    }
}

pub type CacheKey = (String, Sort, Option<&'static str>, bool, usize);

pub fn cache_key(q: &Query, page: usize) -> CacheKey {
    (q.text.to_lowercase(), q.sort, q.category, q.open_vsx, page)
}

pub fn query_body(q: &Query, page: usize) -> String {
    let mut criteria = vec![json!({"filterType": 8, "value": "Microsoft.VisualStudio.Code"})];
    if !q.text.is_empty() {
        criteria.push(json!({"filterType": 10, "value": q.text}));
    }
    if let Some(c) = q.category {
        criteria.push(json!({"filterType": 5, "value": c}));
    }
    criteria.push(json!({"filterType": 12, "value": "4096"}));
    let (sort, order) = q.sort.code();
    json!({"filters": [{"criteria": criteria, "pageNumber": page, "pageSize": PAGE_SIZE, "sortBy": sort, "sortOrder": order}], "flags": 918}).to_string()
}

fn target() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "win32-x64",
        ("windows", "aarch64") => "win32-arm64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("macos", "aarch64") => "darwin-arm64",
        _ => "",
    }
}

fn text(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn item(e: &Value) -> Option<Item> {
    let p = e.get("publisher")?;
    let versions = e.get("versions").and_then(Value::as_array)?;
    fn plat(v: &Value) -> Option<&str> {
        v.get("targetPlatform").and_then(Value::as_str)
    }
    let ver = versions
        .iter()
        .find(|v| plat(v) == Some(target()))
        .or_else(|| {
            versions
                .iter()
                .find(|v| matches!(plat(v), None | Some("universal")))
        })
        .or(versions.first())?;
    let stat = |name: &str| {
        e.get("statistics")
            .and_then(Value::as_array)
            .and_then(|a| {
                a.iter()
                    .find(|s| s.get("statisticName").and_then(Value::as_str) == Some(name))
            })
            .and_then(|s| s.get("value"))
            .and_then(Value::as_f64)
    };
    let (publisher, name) = (text(p, "publisherName"), text(e, "extensionName"));
    if publisher.is_empty() || name.is_empty() {
        return None;
    }
    let or = |s: String, d: &str| {
        let t = s.trim();
        if t.is_empty() {
            d.to_string()
        } else {
            t.to_string()
        }
    };
    let files = ver
        .get("files")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|f| (text(f, "assetType"), text(f, "source")))
                .filter(|(k, u)| !k.is_empty() && u.starts_with("https://"))
                .collect()
        })
        .unwrap_or_default();
    Some(Item {
        publisher_display: or(text(p, "displayName"), &publisher),
        verified: text(p, "flags").to_lowercase().contains("verified")
            || p.get("isDomainVerified")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        display: or(text(e, "displayName"), &name),
        short: text(e, "shortDescription"),
        version: text(ver, "version"),
        asset_uri: text(ver, "assetUri"),
        files,
        installs: stat("install").unwrap_or(0.0).max(0.0) as u64,
        rating: stat("averagerating").filter(|r| *r > 0.0).map(|r| r as f32),
        rating_count: stat("ratingcount").unwrap_or(0.0).max(0.0) as u64,
        updated: text(e, "lastUpdated").chars().take(10).collect(),
        categories: e
            .get("categories")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|c| c.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        publisher,
        name,
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub items: Vec<Item>,
    pub total: Option<u64>,
}

fn result_count(result: &Value) -> Option<u64> {
    result
        .get("resultMetadata")?
        .as_array()?
        .iter()
        .find(|m| m.get("metadataType").and_then(Value::as_str) == Some("ResultCount"))?
        .get("metadataItems")?
        .as_array()?
        .iter()
        .find(|i| i.get("name").and_then(Value::as_str) == Some("TotalCount"))?
        .get("count")?
        .as_u64()
}

pub fn parse(body: &str) -> Result<Page, String> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| format!("The Marketplace sent something unexpected ({e})."))?;
    let result = v
        .pointer("/results/0")
        .ok_or_else(|| "The Marketplace answer has no results.".to_string())?;
    let list = result
        .get("extensions")
        .and_then(Value::as_array)
        .ok_or_else(|| "The Marketplace answer has no results.".to_string())?;
    Ok(Page {
        items: list.iter().filter_map(item).collect(),
        total: result_count(result),
    })
}

pub fn format_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn format_count(n: u64) -> String {
    let short = |v: f64, unit: &str| {
        let r = (v * 10.0).round() / 10.0;
        if r.fract() == 0.0 {
            format!("{}{unit}", r as u64)
        } else {
            format!("{r:.1}{unit}")
        }
    };
    match n {
        999_950_000.. => short(n as f64 / 1e9, "B"),
        999_950.. => short(n as f64 / 1e6, "M"),
        1_000.. => short(n as f64 / 1e3, "K"),
        _ => n.to_string(),
    }
}

pub fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 160
        && !s.starts_with('.')
        && !s.contains("..")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

pub fn folder_name(publisher: &str, name: &str, version: &str) -> Option<String> {
    let f = format!(
        "{}.{}-{}",
        publisher.to_lowercase(),
        name.to_lowercase(),
        version
    );
    (safe_name(publisher) && safe_name(name) && safe_name(version) && safe_name(&f)).then_some(f)
}

pub fn entry_path(name: &str) -> Option<PathBuf> {
    let rest = name.strip_prefix("extension/")?;
    if rest.is_empty() || rest.ends_with('/') {
        return None;
    }
    let mut p = PathBuf::new();
    for seg in rest.split(['/', '\\']) {
        if seg.is_empty()
            || seg == "."
            || seg == ".."
            || seg.contains(':')
            || seg.chars().any(char::is_control)
        {
            return None;
        }
        p.push(seg);
    }
    Some(p)
}

fn curl() -> Command {
    crate::proc::command(if cfg!(windows) { "curl.exe" } else { "curl" })
}

fn finish(out: std::process::Output) -> Result<Vec<u8>, String> {
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(crate::acp::curl_error(&String::from_utf8_lossy(
            &out.stderr,
        )))
    }
}

pub fn search(query: &Query, page: usize) -> Result<Page, String> {
    use std::io::Write;
    let mut child = curl()
        .args([
            "-s",
            "-S",
            "-f",
            "-L",
            "--compressed",
            "--max-time",
            "20",
            "-H",
            "User-Agent: Tavryne Code",
            "-H",
            ACCEPT,
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            gallery(query.open_vsx),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl could not start ({e})"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(query_body(query, page).as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let out = finish(child.wait_with_output().map_err(|e| e.to_string())?)?;
    parse(&String::from_utf8_lossy(&out))
}

fn download(url: &str, to: &Path, max_secs: u32, max_bytes: u64) -> Result<(), String> {
    let out = curl()
        .args([
            "-s",
            "-S",
            "-f",
            "-L",
            "--compressed",
            "-H",
            "User-Agent: Tavryne Code",
            "--max-time",
            &max_secs.to_string(),
            "--max-filesize",
            &max_bytes.to_string(),
            "-o",
        ])
        .arg(to)
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("curl could not start ({e})"))?;
    finish(out).map(|_| ())
}

pub fn fetch_icon(urls: &[String], to: &Path) -> bool {
    if valid_local_icon(to) {
        return true;
    }
    let _ = std::fs::remove_file(to);
    let Some(dir) = to.parent() else { return false };
    let _ = std::fs::create_dir_all(dir);
    let part = to.with_extension("part");
    for url in urls {
        let _ = std::fs::remove_file(&part);
        if download(url, &part, 20, 2_000_000).is_ok() {
            let Some(ext) = read_head_512(&part).as_deref().and_then(sniff_image) else {
                continue;
            };
            let ready = if ext == "svg" {
                Some(part.clone())
            } else {
                clamp_image_to(&part, &part, MAX_ICON_DIM)
            };
            if let Some(src) = ready {
                if to.exists() {
                    let _ = std::fs::remove_file(to);
                }
                if std::fs::rename(&src, to).is_ok() {
                    let _ = std::fs::remove_file(&part);
                    return true;
                }
                let _ = std::fs::remove_file(&src);
            }
        }
    }
    let _ = std::fs::remove_file(&part);
    false
}

pub fn readme(item: &Item, installed: Option<&Path>) -> Result<String, String> {
    let local = installed
        .and_then(|d| std::fs::read_dir(d).ok())
        .and_then(|rd| {
            rd.flatten()
                .find(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .eq_ignore_ascii_case("readme.md")
                })
                .and_then(|e| std::fs::read_to_string(e.path()).ok())
        });
    let mut text = match local {
        Some(t) => t,
        None => {
            let url = item
                .asset(DETAILS)
                .ok_or_else(|| tr("This extension has no README.").to_string())?;
            let out = curl()
                .args([
                    "-s",
                    "-S",
                    "-f",
                    "-L",
                    "--compressed",
                    "--max-time",
                    "20",
                    "--max-filesize",
                    "4000000",
                    "-H",
                    "User-Agent: Tavryne Code",
                    &url,
                ])
                .stdin(Stdio::null())
                .output()
                .map_err(|e| format!("curl could not start ({e})"))?;
            String::from_utf8_lossy(&finish(out)?).into_owned()
        }
    };
    if text.len() > MAX_README {
        let mut cut = MAX_README;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        text.push_str("\n\n…");
    }
    Ok(text)
}

fn decode_url_entities(s: &str) -> String {
    if s.contains("&amp;") {
        s.replace("&amp;", "&")
    } else {
        s.to_string()
    }
}

fn img_src_attr(tag: &str, tl: &str) -> Option<String> {
    let bytes = tl.as_bytes();
    let mut from = 0;
    while let Some(rel) = tl[from..].find("src") {
        let pos = from + rel;
        if pos > 0 && bytes[pos - 1].is_ascii_whitespace() {
            let mut i = pos + 3;
            while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
                i += 1;
            }
            if bytes.get(i) == Some(&b'=') {
                i += 1;
                while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
                    i += 1;
                }
                let v = tag.get(i..)?;
                let q = v.chars().next().unwrap_or(' ');
                let val = if q == '"' || q == '\'' {
                    v[1..].split(q).next().unwrap_or("")
                } else {
                    v.split_whitespace().next().unwrap_or("")
                };
                return Some(val.to_string());
            }
        }
        from = pos + 3;
    }
    None
}

pub fn readme_image_urls(md: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |u: &str| {
        let cleaned = decode_url_entities(u.trim().trim_matches(['<', '>']));
        let u = cleaned.split_whitespace().next().unwrap_or("").to_string();
        if !u.is_empty() && !u.starts_with("data:") && !out.contains(&u) {
            out.push(u);
        }
    };
    let mut rest = md;
    while let Some(i) = rest.find("](") {
        let before = &rest[..i];
        let after = &rest[i + 2..];
        let end = after.find(')').unwrap_or(after.len());
        if before
            .rfind('[')
            .is_some_and(|o| o > 0 && before.as_bytes()[o - 1] == b'!')
        {
            add(&after[..end]);
        }
        rest = &after[end.min(after.len())..];
    }
    let lower = md.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find("<img") {
        let tag_start = from + i;
        let tag_end = lower[tag_start..]
            .find('>')
            .map(|e| tag_start + e)
            .unwrap_or(lower.len());
        let tag = &md[tag_start..tag_end];
        let tl = &lower[tag_start..tag_end];
        if let Some(val) = img_src_attr(tag, tl) {
            add(&val);
        }
        from = tag_end.max(tag_start + 4);
    }
    out
}

fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).to_ascii_lowercase();
    Some(match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, ..] => "jpg",
        [b'G', b'I', b'F', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        [b'B', b'M', ..] => "bmp",
        _ if head.contains("<svg") => "svg",
        _ => return None,
    })
}

fn read_head_512(p: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(p).ok()?;
    let mut buf = [0u8; 512];
    let n = f.read(&mut buf).ok()?;
    (n > 0).then(|| buf[..n].to_vec())
}

const MAX_README_IMAGE_DIM: u32 = 4096;
const MAX_ICON_DIM: u32 = 256;
const MAX_DECODE_PIXELS: u64 = 64_000_000;

fn is_svg_path(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

fn image_dimensions_sniffed(src: &Path) -> Option<(u32, u32)> {
    image::ImageReader::open(src)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

fn valid_local_icon(p: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else {
        return false;
    };
    if !meta.is_file() || meta.len() == 0 || meta.len() > 8_000_000 {
        return false;
    }
    let Some(ext) = read_head_512(p).as_deref().and_then(sniff_image) else {
        return false;
    };
    if ext == "svg" {
        return true;
    }
    image_dimensions_sniffed(p).is_some_and(|(w, h)| {
        w > 0
            && h > 0
            && w <= MAX_README_IMAGE_DIM
            && h <= MAX_README_IMAGE_DIM
            && (w as u64).saturating_mul(h as u64) <= MAX_DECODE_PIXELS
    })
}

fn clamp_image_to(src: &Path, dst: &Path, max_dim: u32) -> Option<PathBuf> {
    if is_svg_path(src) {
        return Some(src.to_path_buf());
    }
    let (w, h) = image_dimensions_sniffed(src)?;
    if w == 0 || h == 0 || (w as u64).saturating_mul(h as u64) > MAX_DECODE_PIXELS {
        return None;
    }
    if w <= max_dim && h <= max_dim {
        return Some(src.to_path_buf());
    }
    // Downscale tall images (e.g. sprite sheets) under GPU texture limits before GPUI uploads them.
    let img = image::ImageReader::open(src)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let scale = (max_dim as f64 / w as f64).min(max_dim as f64 / h as f64);
    let nw = ((w as f64 * scale).round() as u32).max(1);
    let nh = ((h as f64 * scale).round() as u32).max(1);
    let resized = img.resize_exact(nw, nh, image::imageops::FilterType::Triangle);
    let png_dst = dst.with_extension("png");
    let part = png_dst.with_extension("fit.part");
    resized
        .save_with_format(&part, image::ImageFormat::Png)
        .ok()?;
    if png_dst.exists() {
        let _ = std::fs::remove_file(&png_dst);
    }
    std::fs::rename(&part, &png_dst).ok()?;
    if src == dst && src != png_dst {
        let _ = std::fs::remove_file(src);
    }
    Some(png_dst)
}

pub fn fetch_readme_images(md: &str, installed: Option<&Path>) -> HashMap<String, PathBuf> {
    let cache = dir().join(".readme-images");
    let _ = std::fs::create_dir_all(&cache);
    let mut out = HashMap::new();
    for url in readme_image_urls(md).into_iter().take(30) {
        if url.starts_with("http://") || url.starts_with("https://") {
            let key = sha1_smol::Sha1::from(url.as_bytes()).digest().to_string();
            let known = ["png", "jpg", "gif", "webp", "bmp", "svg"]
                .iter()
                .map(|e| cache.join(format!("{key}.{e}")))
                .find(|p| p.is_file());
            if let Some(p) = known {
                if let Some(ready) = clamp_image_to(&p, &p, MAX_README_IMAGE_DIM) {
                    out.insert(url, ready);
                } else {
                    let _ = std::fs::remove_file(&p);
                }
                continue;
            }
            let part = cache.join(format!("{key}.part"));
            if download(&url, &part, 15, 6_000_000).is_ok() {
                if let Some(ext) = read_head_512(&part).as_deref().and_then(sniff_image) {
                    let to = cache.join(format!("{key}.{ext}"));
                    if to.exists() {
                        let _ = std::fs::remove_file(&to);
                    }
                    if std::fs::rename(&part, &to).is_ok() {
                        if let Some(ready) = clamp_image_to(&to, &to, MAX_README_IMAGE_DIM) {
                            out.insert(url, ready);
                        } else {
                            let _ = std::fs::remove_file(&to);
                        }
                        continue;
                    }
                }
            }
            let _ = std::fs::remove_file(&part);
        } else if let Some(folder) = installed {
            let rel = url
                .trim_start_matches("./")
                .split(['?', '#'])
                .next()
                .unwrap_or("");
            if Path::new(rel).components().any(|c| {
                matches!(
                    c,
                    std::path::Component::ParentDir
                        | std::path::Component::RootDir
                        | std::path::Component::Prefix(_)
                )
            }) {
                continue;
            }
            let p = folder.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            if p.is_file() && p.starts_with(folder) {
                let key = sha1_smol::Sha1::from(p.to_string_lossy().as_bytes())
                    .digest()
                    .to_string();
                let fit = cache.join(format!("{key}-local.png"));
                let ready = if fit.is_file() {
                    Some(fit)
                } else {
                    clamp_image_to(&p, &fit, MAX_README_IMAGE_DIM)
                };
                if let Some(ready) = ready {
                    out.insert(url, ready);
                }
            }
        }
    }
    out
}

pub fn dir() -> PathBuf {
    super::home().join(".tavrynecode").join("vscode-extensions")
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Installed {
    pub id: String,
    pub folder: PathBuf,
    pub publisher: String,
    pub name: String,
    pub display: String,
    pub description: String,
    pub version: String,
    pub categories: Vec<String>,
    pub icon: Option<PathBuf>,
    pub contributes: Vec<String>,
    pub has_code: bool,
    pub bundled: bool,
}

impl Installed {
    pub fn item(&self) -> Item {
        Item {
            publisher: self.publisher.clone(),
            publisher_display: self.publisher.clone(),
            name: self.name.clone(),
            display: self.display.clone(),
            short: self.description.clone(),
            version: self.version.clone(),
            categories: self.categories.clone(),
            ..Default::default()
        }
    }
}

pub fn contributes(pkg: &Value) -> Vec<String> {
    let Some(c) = pkg.get("contributes") else {
        return Vec::new();
    };
    let n = |k: &str| c.get(k).and_then(Value::as_array).map_or(0, Vec::len);
    let view_count = c.get("views").and_then(Value::as_object).map_or(0, |o| {
        o.values().filter_map(Value::as_array).map(Vec::len).sum()
    });
    let kinds: [(&str, &'static str, &'static str); 9] = [
        ("themes", "1 color theme", "{n} color themes"),
        ("iconThemes", "1 file icon theme", "{n} file icon themes"),
        ("languages", "1 language", "{n} languages"),
        ("grammars", "1 grammar", "{n} grammars"),
        ("snippets", "snippets", "snippets"),
        ("commands", "1 command", "{n} commands"),
        ("keybindings", "1 keybinding", "{n} keybindings"),
        ("debuggers", "1 debugger", "{n} debuggers"),
        ("customEditors", "1 custom editor", "{n} custom editors"),
    ];
    let mut out: Vec<String> = Vec::new();
    if view_count == 1 {
        out.push(tr("1 sidebar view").to_string());
    } else if view_count > 1 {
        out.push(crate::i18n::fill(
            tr("{n} sidebar views"),
            &[("n", &view_count as &dyn std::fmt::Display)],
        ));
    }
    out.extend(kinds.into_iter().filter_map(|(k, one, many)| match n(k) {
        0 => None,
        1 => Some(tr(one).to_string()),
        m => Some(crate::i18n::fill(
            tr(many),
            &[("n", &m as &dyn std::fmt::Display)],
        )),
    }));
    out
}

pub(crate) fn localized(folder: &Path, s: &str, nls: &mut Option<Value>) -> String {
    let Some(key) = s.strip_prefix('%').and_then(|k| k.strip_suffix('%')) else {
        return s.to_string();
    };
    let v = nls.get_or_insert_with(|| {
        std::fs::read_to_string(folder.join("package.nls.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null)
    });
    match v.get(key) {
        Some(Value::String(t)) => t.clone(),
        Some(o) => o
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or(s)
            .to_string(),
        None => s.to_string(),
    }
}

fn read_installed(folder: &Path) -> Option<Installed> {
    let pkg: Value =
        serde_json::from_str(&std::fs::read_to_string(folder.join("package.json")).ok()?).ok()?;
    let (publisher, name) = (text(&pkg, "publisher"), text(&pkg, "name"));
    if publisher.is_empty() || name.is_empty() {
        return None;
    }
    let mut nls = None;
    let display = localized(folder, &text(&pkg, "displayName"), &mut nls);
    let icon = pkg
        .get("icon")
        .and_then(Value::as_str)
        .filter(|i| !i.contains(".."))
        .map(|i| folder.join(i))
        .filter(|p| valid_local_icon(p));
    Some(Installed {
        id: format!("{publisher}.{name}").to_lowercase(),
        folder: folder.to_path_buf(),
        display: if display.trim().is_empty() {
            name.clone()
        } else {
            display
        },
        description: localized(folder, &text(&pkg, "description"), &mut nls),
        version: text(&pkg, "version"),
        categories: pkg
            .get("categories")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|c| c.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        icon,
        contributes: contributes(&pkg),
        has_code: pkg.get("main").is_some() || pkg.get("browser").is_some(),
        bundled: false,
        publisher,
        name,
    })
}

pub fn installed_list() -> Vec<Installed> {
    let mut out: Vec<Installed> = std::fs::read_dir(dir())
        .map(|rd| {
            rd.flatten()
                .filter(|e| safe_name(&e.file_name().to_string_lossy()))
                .filter_map(|e| read_installed(&e.path()))
                .collect()
        })
        .unwrap_or_default();
    if !out
        .iter()
        .any(|i| i.id == super::vsx_icons::MATERIAL_EXT_ID)
    {
        out.push(Installed {
            id: super::vsx_icons::MATERIAL_EXT_ID.into(),
            folder: PathBuf::new(),
            publisher: "PKief".into(),
            name: "material-icon-theme".into(),
            display: "Material Icon Theme".into(),
            description: "Material Design Icons for Visual Studio Code".into(),
            version: "5.40.0".into(),
            categories: vec!["Themes".into()],
            icon: None,
            contributes: vec![tr("1 file icon theme").to_string()],
            has_code: false,
            bundled: true,
        });
    }
    out.sort_by_key(|i| i.display.to_lowercase());
    out
}

pub fn install(item: &Item) -> Result<(), String> {
    let folder = folder_name(&item.publisher, &item.name, &item.version).ok_or_else(bad_name)?;
    let url = item
        .asset(VSIX)
        .ok_or_else(|| tr("The Marketplace lists no package for it.").to_string())?;
    let tmp = std::env::temp_dir().join(format!("tavrynecode-{folder}.vsix"));
    download(&url, &tmp, 900, 1 << 30)?;
    let bytes = std::fs::read(&tmp).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&tmp);
    unpack(&bytes?, &folder, &item.id())
}

pub fn install_file(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let entries = super::zip::list(&bytes).ok_or_else(not_vsix)?;
    let pkg = entries
        .iter()
        .find(|e| e.name == "extension/package.json")
        .and_then(|e| super::zip::read(&bytes, e, 4 << 20))
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .ok_or_else(|| tr("The package has no extension/package.json.").to_string())?;
    let (publisher, name, version) = (
        text(&pkg, "publisher"),
        text(&pkg, "name"),
        text(&pkg, "version"),
    );
    let folder = folder_name(&publisher, &name, &version).ok_or_else(bad_name)?;
    unpack(
        &bytes,
        &folder,
        &format!("{publisher}.{name}").to_lowercase(),
    )?;
    let display = text(&pkg, "displayName");
    Ok(if display.is_empty() || display.starts_with('%') {
        name
    } else {
        display
    })
}

fn bad_name() -> String {
    tr("The extension's name or version has characters Tavryne Code won't use in a folder name.")
        .to_string()
}

fn not_vsix() -> String {
    tr("The file is not a VSIX package.").to_string()
}

fn unpack(bytes: &[u8], folder: &str, id: &str) -> Result<(), String> {
    let entries = super::zip::list(bytes).ok_or_else(not_vsix)?;
    let root = dir();
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let partial = root.join(format!(".partial-{folder}"));
    let _ = std::fs::remove_dir_all(&partial);
    let write = || -> Result<(), String> {
        let mut total = 0u64;
        for e in &entries {
            let Some(rel) = entry_path(&e.name) else {
                continue;
            };
            total += e.size as u64;
            if total > MAX_UNPACKED {
                return Err(tr("The package unpacks to more than 1 GB.").into());
            }
            let data = super::zip::read(bytes, e, (MAX_UNPACKED - total + e.size as u64) as usize)
                .ok_or_else(|| format!("{}: unreadable entry", e.name))?;
            let to = partial.join(rel);
            if let Some(d) = to.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            std::fs::write(&to, data).map_err(|e| e.to_string())?;
        }
        if !partial.join("package.json").is_file() {
            return Err(tr("The package has no extension/package.json.").into());
        }
        Ok(())
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(e);
    }
    for old in installed_list().into_iter().filter(|i| i.id == id) {
        let _ = std::fs::remove_dir_all(&old.folder);
    }
    let dest = root.join(folder);
    let _ = std::fs::remove_dir_all(&dest);
    std::fs::rename(&partial, &dest).map_err(|e| e.to_string())
}

pub fn uninstall(folder: &Path) -> Result<(), String> {
    let ok = folder.parent() == Some(dir().as_path())
        && folder
            .file_name()
            .is_some_and(|n| safe_name(&n.to_string_lossy()));
    if !ok {
        return Err(format!(
            "{} is not in {}",
            folder.display(),
            dir().display()
        ));
    }
    std::fs::remove_dir_all(folder).map_err(|e| e.to_string())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Busy {
    Installing,
    Removing,
}

const CACHE_PAGES: usize = 400;

#[derive(Default)]
pub struct Market {
    pub sort: Option<Sort>,
    pub category: Option<&'static str>,
    pub shown: Option<Query>,
    pub items: Vec<Item>,
    pub total: Option<u64>,
    pub pages: usize,
    pub done: bool,
    pub loading: bool,
    pub loading_more: bool,
    pub error: Option<String>,
    pub more_error: Option<String>,
    pub generation: u64,
    pub kicked: Cell<bool>,
    pub cache: HashMap<CacheKey, Page>,
    pub scroll: gpui_kit::UniformListScrollHandle,
    pub icons: HashMap<String, PathBuf>,
    pub icons_tried: HashSet<String>,
    pub icons_running: usize,
    pub icon_queue: Vec<(String, Vec<String>, PathBuf)>,
    pub installed: Vec<Installed>,
    pub busy: HashMap<String, Busy>,
    pub open: Option<Item>,
    pub copied_id: Option<String>,
    pub readme: HashMap<String, Result<String, String>>,
    pub readme_images: HashMap<String, std::sync::Arc<HashMap<String, PathBuf>>>,
}

impl Market {
    pub fn installed(&self, id: &str) -> Option<&Installed> {
        self.installed.iter().find(|i| i.id == id)
    }

    pub fn remember(&mut self, key: CacheKey, page: Page) {
        if self.cache.len() >= CACHE_PAGES {
            self.cache.clear();
        }
        self.cache.insert(key, page);
    }

    pub fn show_first(&mut self, q: Query, page: Page) {
        self.done = page.items.len() < PAGE_SIZE;
        self.items = page.items;
        self.total = page.total;
        self.pages = 1;
        self.shown = Some(q);
        self.loading = false;
        self.loading_more = false;
        self.error = None;
        self.more_error = None;
        self.icon_queue.clear();
    }

    pub fn append(&mut self, page: Page) {
        self.done = page.items.len() < PAGE_SIZE;
        let seen: HashSet<String> = self.items.iter().map(Item::id).collect();
        self.items
            .extend(page.items.into_iter().filter(|i| !seen.contains(&i.id())));
        if page.total.is_some() {
            self.total = page.total;
        }
        self.pages += 1;
        self.loading_more = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{"results":[{"extensions":[
        {"publisher":{"publisherName":"ms-python","displayName":"Microsoft","flags":"verified"},
         "extensionName":"python","displayName":"Python","shortDescription":"Python language support",
         "lastUpdated":"2026-10-30T18:02:11.5Z","categories":["Programming Languages","Debuggers"],
         "versions":[
           {"version":"2026.18.0","targetPlatform":"linux-x64","assetUri":"https://cdn/linux"},
           {"version":"2026.18.0","targetPlatform":"win32-x64","assetUri":"https://cdn/win"},
           {"version":"2026.18.0","assetUri":"https://cdn/any","files":[{"assetType":"Microsoft.VisualStudio.Services.Icons.Small","source":"https://cdn/any/small.png"}]}],
         "statistics":[{"statisticName":"install","value":48412345.0},{"statisticName":"averagerating","value":4.21},{"statisticName":"ratingcount","value":610}]},
        {"publisher":{"publisherName":"someone","displayName":"","flags":"none","isDomainVerified":false},
         "extensionName":"theme","versions":[{"version":"1.0.0","assetUri":"https://cdn/t"}]},
        {"publisher":{"publisherName":""},"extensionName":"broken","versions":[{"version":"1"}]}
    ],
    "resultMetadata":[{"metadataType":"ResultCount","metadataItems":[{"name":"TotalCount","count":125913}]},
                      {"metadataType":"Categories","metadataItems":[{"name":"Themes","count":19044}]}]}]}"#;

    fn criteria(body: &str) -> (Value, Vec<(i64, String)>) {
        let v: Value = serde_json::from_str(body).unwrap();
        let crit = v["filters"][0]["criteria"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                (
                    c["filterType"].as_i64().unwrap(),
                    c["value"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        (v, crit)
    }

    #[test]
    fn paged_query_body_with_sort_and_category() {
        let (v, crit) = criteria(&query_body(&Query::new("", None, None), 1));
        let f = &v["filters"][0];
        assert_eq!(
            (
                f["sortBy"].as_i64(),
                f["sortOrder"].as_i64(),
                f["pageNumber"].as_i64()
            ),
            (Some(4), Some(0), Some(1))
        );
        assert_eq!(f["pageSize"], PAGE_SIZE);
        assert_eq!(v["flags"], 918);
        assert_eq!(
            crit,
            [
                (8, "Microsoft.VisualStudio.Code".to_string()),
                (12, "4096".to_string())
            ]
        );

        let q = Query::new("  python   \"x\" ", None, Some("Themes"));
        assert_eq!((q.text.as_str(), q.sort), ("python \"x\"", Sort::Relevance));
        let (v, crit) = criteria(&query_body(&q, 3));
        assert_eq!(
            (
                v["filters"][0]["sortBy"].as_i64(),
                v["filters"][0]["pageNumber"].as_i64()
            ),
            (Some(0), Some(3))
        );
        assert!(
            crit.contains(&(10, "python \"x\"".into())) && crit.contains(&(5, "Themes".into()))
        );

        let by_name = Query::new("go", Some(Sort::Name), None);
        let (v, _) = criteria(&query_body(&by_name, 2));
        assert_eq!(
            (
                v["filters"][0]["sortBy"].as_i64(),
                v["filters"][0]["sortOrder"].as_i64()
            ),
            (Some(2), Some(1))
        );
        assert_eq!(
            Query::new(" ", Some(Sort::Relevance), None).sort,
            Sort::Installs
        );
        assert_eq!(Query::new("", Some(Sort::Rating), None).sort, Sort::Rating);
    }

    #[test]
    fn readme_pictures_are_found() {
        let md = "# X\n![logo](images/logo.png)\n[a link](https://x.dev)\n<p><img src=\"https://img.shields.io/badge/a-b-green\" width=\"80\"></p>\n![again](images/logo.png \"title\")\n";
        assert_eq!(
            readme_image_urls(md),
            vec![
                "images/logo.png".to_string(),
                "https://img.shields.io/badge/a-b-green".to_string()
            ]
        );
        assert_eq!(sniff_image(b"\x89PNG\r\n"), Some("png"));
        assert_eq!(
            sniff_image(b"<?xml version=\"1.0\"?><svg xmlns=\"\">"),
            Some("svg")
        );
        assert_eq!(sniff_image(b"hello"), None);
    }

    #[test]
    fn cache_keys() {
        let a = Query::new("Python  Debugger", None, None);
        let b = Query::new(" python debugger ", None, None);
        assert_eq!(
            cache_key(&a, 1),
            cache_key(&b, 1),
            "case and spaces don't matter"
        );
        assert_ne!(cache_key(&a, 1), cache_key(&a, 2));
        assert_ne!(
            cache_key(&a, 1),
            cache_key(&Query::new("python debugger", Some(Sort::Rating), None), 1)
        );
        assert_ne!(
            cache_key(&a, 1),
            cache_key(&Query::new("python debugger", None, Some("Debuggers")), 1)
        );
    }

    #[test]
    fn result_counts() {
        assert_eq!(parse(FIXTURE).unwrap().total, Some(125_913));
        assert_eq!(
            parse(r#"{"results":[{"extensions":[]}]}"#).unwrap(),
            Page::default()
        );
        assert_eq!(format_thousands(125_913), "125,913");
        assert_eq!(format_thousands(1_234_567), "1,234,567");
        assert_eq!(format_thousands(999), "999");
        assert_eq!(format_thousands(0), "0");
    }

    #[test]
    fn appending_pages_skips_repeats() {
        let it = |n: &str| Item {
            publisher: "p".into(),
            name: n.into(),
            ..Default::default()
        };
        let mut m = Market::default();
        m.show_first(
            Query::new("", None, None),
            Page {
                items: (0..PAGE_SIZE).map(|i| it(&i.to_string())).collect(),
                total: Some(60),
            },
        );
        assert!(!m.done && m.pages == 1);
        m.append(Page {
            items: vec![it("49"), it("x")],
            total: None,
        });
        assert_eq!(
            (m.items.len(), m.pages, m.done, m.total),
            (PAGE_SIZE + 1, 2, true, Some(60))
        );
    }

    #[test]
    fn install_counts() {
        assert_eq!(format_count(950), "950");
        assert_eq!(format_count(5_600), "5.6K");
        assert_eq!(format_count(12_345), "12.3K");
        assert_eq!(format_count(48_412_345), "48.4M");
        assert_eq!(format_count(1_000_000), "1M");
        assert_eq!(format_count(999_999), "1M");
        assert_eq!(format_count(2_000_000_000), "2B");
    }

    #[test]
    fn parses_a_gallery_answer() {
        let list = parse(FIXTURE).unwrap().items;
        assert_eq!(list.len(), 2, "the entry without a publisher is skipped");
        let py = &list[0];
        assert_eq!(py.id(), "ms-python.python");
        assert_eq!(
            (
                py.display.as_str(),
                py.publisher_display.as_str(),
                py.verified
            ),
            ("Python", "Microsoft", true)
        );
        assert_eq!(py.installs, 48_412_345);
        assert_eq!(py.rating_count, 610);
        assert!((py.rating.unwrap() - 4.21).abs() < 1e-4);
        assert_eq!(py.updated, "2026-10-30");
        assert_eq!(py.categories, ["Programming Languages", "Debuggers"]);
        let expect = match target() {
            "win32-x64" => "https://cdn/win",
            "linux-x64" => "https://cdn/linux",
            _ => "https://cdn/any",
        };
        assert_eq!(py.asset_uri, expect);
        assert_eq!(py.asset(VSIX).unwrap(), format!("{expect}/{VSIX}"));
        let t = &list[1];
        assert_eq!(
            (
                t.display.as_str(),
                t.publisher_display.as_str(),
                t.verified,
                t.rating
            ),
            ("theme", "someone", false, None)
        );
        assert_eq!(
            t.asset(ICON_SMALL).unwrap(),
            format!("https://cdn/t/{ICON_SMALL}")
        );
        assert!(parse("{}").is_err() && parse("not json").is_err());
    }

    #[test]
    fn store_picks_the_urls() {
        assert_eq!(
            gallery(false),
            "https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery"
        );
        assert_eq!(
            gallery(true),
            "https://open-vsx.org/vscode/gallery/extensionquery"
        );
        assert_eq!(
            web_page(false, "ms-python", "python"),
            "https://marketplace.visualstudio.com/items?itemName=ms-python.python"
        );
        assert_eq!(
            web_page(true, "ms-python", "python"),
            "https://open-vsx.org/extension/ms-python/python"
        );
        let q = Query::new("python", None, None);
        assert!(
            !q.open_vsx,
            "the Visual Studio Marketplace stays the default"
        );
        let ovsx = Query {
            open_vsx: true,
            ..q.clone()
        };
        assert_ne!(cache_key(&q, 1), cache_key(&ovsx, 1));
    }

    #[test]
    fn parses_an_open_vsx_answer() {
        // Trimmed from a real open-vsx.org/vscode/gallery/extensionquery reply (flags 918).
        const OPEN_VSX: &str = r#"
            {
              "results": [
                {
                  "extensions": [
                    {
                      "extensionName": "python",
                      "displayName": "Python",
                      "shortDescription": "Python language support with extension access points for IntelliSense (Pylance), Debugging (Python Debugger), linting, formatting, refactoring, unit tests, and more.",
                      "publisher": {
                        "displayName": "ms-python",
                        "publisherName": "ms-python",
                        "isDomainVerified": null
                      },
                      "statistics": [
                        {
                          "statisticName": "install",
                          "value": 67252694.0
                        },
                        {
                          "statisticName": "averagerating",
                          "value": 3.875
                        },
                        {
                          "statisticName": "ratingcount",
                          "value": 16.0
                        }
                      ],
                      "lastUpdated": "2026-12-10T03:52:13.371044Z",
                      "categories": [
                        "Programming Languages",
                        "Debuggers",
                        "Other",
                        "Data Science",
                        "Machine Learning"
                      ],
                      "flags": "",
                      "versions": [
                        {
                          "version": "2026.14.0",
                          "targetPlatform": "universal",
                          "assetUri": "https://open-vsx.org/vscode/asset/ms-python/python/2026.14.0",
                          "files": [
                            {
                              "assetType": "Microsoft.VisualStudio.Services.Icons.Default",
                              "source": "https://open-vsx.org/api/ms-python/python/2026.14.0/file/icon.png"
                            },
                            {
                              "assetType": "Microsoft.VisualStudio.Services.VSIXPackage",
                              "source": "https://open-vsx.org/api/ms-python/python/2026.14.0/file/ms-python.python-2026.14.0.vsix"
                            }
                          ]
                        },
                        {
                          "version": "2026.14.0",
                          "targetPlatform": "linux-x64",
                          "assetUri": "https://open-vsx.org/vscode/asset/ms-python/python/2026.14.0",
                          "files": [
                            {
                              "assetType": "Microsoft.VisualStudio.Services.Icons.Default",
                              "source": "https://open-vsx.org/api/ms-python/python/linux-x64/2026.14.0/file/icon.png"
                            },
                            {
                              "assetType": "Microsoft.VisualStudio.Services.VSIXPackage",
                              "source": "https://open-vsx.org/api/ms-python/python/linux-x64/2026.14.0/file/ms-python.python-2026.14.0@linux-x64.vsix"
                            }
                          ]
                        },
                        {
                          "version": "2026.14.0",
                          "targetPlatform": "win32-x64",
                          "assetUri": "https://open-vsx.org/vscode/asset/ms-python/python/2026.14.0",
                          "files": [
                            {
                              "assetType": "Microsoft.VisualStudio.Services.Icons.Default",
                              "source": "https://open-vsx.org/api/ms-python/python/win32-x64/2026.14.0/file/icon.png"
                            },
                            {
                              "assetType": "Microsoft.VisualStudio.Services.VSIXPackage",
                              "source": "https://open-vsx.org/api/ms-python/python/win32-x64/2026.14.0/file/ms-python.python-2026.14.0@win32-x64.vsix"
                            }
                          ]
                        }
                      ]
                    }
                  ],
                  "resultMetadata": [
                    {
                      "metadataType": "ResultCount",
                      "metadataItems": [
                        {
                          "name": "TotalCount",
                          "count": 1119
                        }
                      ]
                    }
                  ]
                }
              ]
            }
        "#;
        let page = parse(OPEN_VSX).unwrap();
        assert_eq!(page.total, Some(1119));
        let py = &page.items[0];
        assert_eq!(py.id(), "ms-python.python");
        assert_eq!(
            (
                py.display.as_str(),
                py.publisher_display.as_str(),
                py.verified
            ),
            ("Python", "ms-python", false)
        );
        assert_eq!(
            (py.version.as_str(), py.installs, py.rating_count),
            ("2026.14.0", 67_252_694, 16)
        );
        assert!((py.rating.unwrap() - 3.875).abs() < 1e-4);
        assert_eq!(py.updated, "2026-12-10");
        let vsix = match target() {
            "linux-x64" => "linux-x64/2026.14.0/file/ms-python.python-2026.14.0@linux-x64.vsix",
            "win32-x64" => "win32-x64/2026.14.0/file/ms-python.python-2026.14.0@win32-x64.vsix",
            _ => "2026.14.0/file/ms-python.python-2026.14.0.vsix",
        };
        assert_eq!(
            py.asset(VSIX).unwrap(),
            format!("https://open-vsx.org/api/ms-python/python/{vsix}")
        );
        assert!(py.asset(ICON_DEFAULT).unwrap().ends_with("/file/icon.png"));
        assert!(py.asset(DETAILS).unwrap().ends_with(DETAILS));
    }

    #[test]
    fn listed_files_win_over_the_asset_uri() {
        let any = Item {
            asset_uri: "https://cdn/any".into(),
            files: vec![(ICON_SMALL.into(), "https://cdn/any/small.png".into())],
            ..Default::default()
        };
        assert_eq!(any.asset(ICON_SMALL).unwrap(), "https://cdn/any/small.png");
        assert_eq!(Item::default().asset(VSIX), None);
    }

    #[test]
    fn safe_folder_names() {
        assert!(safe_name("ms-python.python-2026.18.0"));
        assert!(!safe_name(""));
        assert!(!safe_name(".."));
        assert!(!safe_name(".hidden"));
        assert!(!safe_name("a/b") && !safe_name("a\\b") && !safe_name("C:x") && !safe_name("a..b"));
        assert_eq!(
            folder_name("MS-Python", "Python", "1.2.3").as_deref(),
            Some("ms-python.python-1.2.3")
        );
        assert_eq!(folder_name("x", "..", "1"), None);
        assert_eq!(folder_name("x", "y", "1/../../2"), None);
        assert_eq!(
            entry_path("extension/package.json"),
            Some(PathBuf::from("package.json"))
        );
        assert_eq!(
            entry_path("extension/out/a.js"),
            Some(Path::new("out").join("a.js"))
        );
        assert_eq!(entry_path("extension.vsixmanifest"), None);
        assert_eq!(entry_path("extension/../evil"), None);
        assert_eq!(entry_path("extension/a/..\\..\\evil"), None);
        assert_eq!(entry_path("extension/C:/evil"), None);
        assert_eq!(entry_path("extension/dir/"), None);
    }

    #[test]
    fn contributes_in_words() {
        let pkg: Value = serde_json::from_str(r#"{"contributes":{"themes":[{},{},{}],"languages":[{},{}],"snippets":[{}],"commands":[{}]}}"#).unwrap();
        assert_eq!(
            contributes(&pkg),
            ["3 color themes", "2 languages", "snippets", "1 command"]
        );
        assert!(contributes(&json!({})).is_empty());
    }

    #[test]
    fn unpacks_only_the_extension_folder() {
        let mut z = super::super::zip::Zip::default();
        z.add("extension.vsixmanifest", b"<x/>");
        z.add("extension/package.json", br#"{"publisher":"p","name":"n","version":"1.0.0","displayName":"%dn%","contributes":{"themes":[{}]}}"#);
        z.add("extension/package.nls.json", br#"{"dn":"Nice Theme"}"#);
        z.add("extension/../escape.txt", b"no");
        let bytes = z.finish();
        let root = std::env::temp_dir().join(format!("fx-vsx-{}", std::process::id()));
        let folder = root.join("p.n-1.0.0");
        for e in super::super::zip::list(&bytes).unwrap() {
            if let Some(rel) = entry_path(&e.name) {
                let to = folder.join(rel);
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::write(to, super::super::zip::read(&bytes, &e, 1 << 20).unwrap()).unwrap();
            }
        }
        assert!(!root.join("escape.txt").exists());
        let i = read_installed(&folder).unwrap();
        assert_eq!(
            (i.id.as_str(), i.display.as_str(), i.has_code),
            ("p.n", "Nice Theme", false)
        );
        assert_eq!(i.contributes, ["1 color theme"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn readme_image_urls_and_clamp_hardening() {
        let md = concat!(
            "<img data-src=\"https://example.com/ignored.png\" src = \"https://img.shields.io/a?x=1&amp;y=2\">\n",
            "![b](https://example.com/b.png?p=1&amp;q=2)\n",
        );
        assert_eq!(
            readme_image_urls(md),
            vec![
                "https://example.com/b.png?p=1&q=2".to_string(),
                "https://img.shields.io/a?x=1&y=2".to_string(),
            ]
        );
    }

    #[test]
    fn clamp_image_downscales_oversized_png_and_keeps_small() {
        let dir = std::env::temp_dir().join(format!("fx-img-clamp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let small = dir.join("small.png");
        image::RgbaImage::new(100, 200)
            .save_with_format(&small, image::ImageFormat::Png)
            .unwrap();
        assert_eq!(
            clamp_image_to(&small, &small, 400).as_deref(),
            Some(small.as_path())
        );
        assert_eq!(image::image_dimensions(&small).unwrap(), (100, 200));
        assert!(valid_local_icon(&small));

        let tall_part = dir.join("tall.part");
        image::RgbaImage::new(80, 400)
            .save_with_format(&tall_part, image::ImageFormat::Png)
            .unwrap();
        let out = clamp_image_to(&tall_part, &tall_part, 200).unwrap();
        assert_eq!(out, dir.join("tall.png"));
        assert_eq!(image::image_dimensions(&out).unwrap(), (40, 200));

        let fake = dir.join("fake.png");
        std::fs::write(&fake, b"<html>404</html>").unwrap();
        assert_eq!(clamp_image_to(&fake, &fake, 200), None);
        assert!(!valid_local_icon(&fake));

        let svg = dir.join("ok.svg");
        std::fs::write(&svg, b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>").unwrap();
        assert!(valid_local_icon(&svg));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
