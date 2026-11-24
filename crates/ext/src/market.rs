//! VS Code Marketplace client.
//!
//! Searching uses the public gallery endpoint that `code --install-extension`
//! talks to: a JSON `extensionquery` POST whose body is built by
//! [`query_body`]. Parsing is split from the network so it can be tested
//! against recorded answers, and nothing here panics on a malformed payload.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::{Error, Result};

/// The gallery endpoint used for every search.
pub const GALLERY: &str =
    "https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery";

/// The `Accept` value that selects the 3.0-preview.1 API.
pub const ACCEPT: &str = "application/json;api-version=3.0-preview.1";

/// Asset type for the small (list) icon.
pub const ICON_SMALL: &str = "Microsoft.VisualStudio.Services.Icons.Small";
/// Asset type for the default (detail) icon.
pub const ICON_DEFAULT: &str = "Microsoft.VisualStudio.Services.Icons.Default";
/// Asset type for the rendered README/details page.
pub const DETAILS: &str = "Microsoft.VisualStudio.Services.Content.Details";
/// Asset type for the downloadable VSIX package.
pub const VSIX: &str = "Microsoft.VisualStudio.Services.VSIXPackage";

/// Results requested per search page.
pub const PAGE_SIZE: usize = 50;

/// Categories offered by the Marketplace filter menu.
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

const USER_AGENT: &str = concat!("TavryneCode/", env!("CARGO_PKG_VERSION"));
const MAX_RESPONSE: u64 = 16 << 20;
const MAX_DETAILS: u64 = 8 << 20;
const MAX_ICON: u64 = 2 << 20;

/// Maximum size of a downloaded VSIX package: one gibibyte.
pub const MAX_VSIX: u64 = 1 << 30;

/// One extension as the Marketplace lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// Publisher id, for example `ms-python`.
    pub publisher: String,
    /// Human-readable publisher name.
    pub publisher_display: String,
    /// Whether the publisher's domain was verified.
    pub verified: bool,
    /// Extension name, for example `python`.
    pub name: String,
    /// Human-readable extension name.
    pub display: String,
    /// One-line description.
    pub short: String,
    /// Version that matches the running platform, when available.
    pub version: String,
    /// Base URI used to build asset URLs.
    pub asset_uri: String,
    /// `(assetType, https URL)` pairs listed with the chosen version.
    pub files: Vec<(String, String)>,
    /// Install count.
    pub installs: u64,
    /// Average rating, when anyone rated it.
    pub rating: Option<f32>,
    /// Number of ratings.
    pub rating_count: u64,
    /// Last update date, `YYYY-MM-DD`.
    pub updated: String,
    /// Marketplace categories.
    pub categories: Vec<String>,
}

impl Item {
    /// `publisher.name`, lower-cased, matching the extension folder id.
    pub fn id(&self) -> String {
        format!("{}.{}", self.publisher, self.name).to_lowercase()
    }

    /// URL of one asset type, preferring an explicitly listed file and falling
    /// back to `asset_uri/kind`.
    pub fn asset(&self, kind: &str) -> Option<String> {
        self.files
            .iter()
            .find(|(key, _)| key == kind)
            .map(|(_, url)| url.clone())
            .or_else(|| (!self.asset_uri.is_empty()).then(|| format!("{}/{kind}", self.asset_uri)))
    }

    /// Where this item's icon is cached under `dir`.
    ///
    /// `None` when the publisher, name or version is unsafe in a file name.
    pub fn icon_cache(&self, dir: &Path) -> Option<PathBuf> {
        let folder = folder_name(&self.publisher, &self.name, &self.version)?;
        Some(dir.join(format!("{folder}.png")))
    }
}

/// A search ordering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sort {
    /// Best match for the query text.
    #[default]
    Relevance,
    /// Most installed first.
    Installs,
    /// Highest rated first.
    Rating,
    /// Most recently updated first.
    Updated,
    /// Alphabetical.
    Name,
}

impl Sort {
    /// Every ordering, in menu order.
    pub const ALL: [Sort; 5] = [
        Sort::Relevance,
        Sort::Installs,
        Sort::Rating,
        Sort::Updated,
        Sort::Name,
    ];

    /// The gallery's `(sortBy, sortOrder)` pair.
    pub fn code(self) -> (u32, u32) {
        match self {
            Sort::Relevance => (0, 0),
            Sort::Installs => (4, 0),
            Sort::Rating => (12, 0),
            Sort::Updated => (1, 0),
            Sort::Name => (2, 1),
        }
    }

    /// A short English label for menus.
    pub fn label(self) -> &'static str {
        match self {
            Sort::Relevance => "Relevance",
            Sort::Installs => "Installs",
            Sort::Rating => "Rating",
            Sort::Updated => "Updated",
            Sort::Name => "Name",
        }
    }
}

/// Collapse runs of whitespace so equivalent queries share a cache entry.
pub fn normalize_query(query: &str) -> String {
    query.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Relevance ordering needs text; an empty query is best answered by installs.
pub fn effective_sort(query: &str, sort: Sort) -> Sort {
    if query.trim().is_empty() && sort == Sort::Relevance {
        Sort::Installs
    } else {
        sort
    }
}

/// Build the JSON body of an `extensionquery` request.
///
/// `page` is one-based, like the gallery's own `pageNumber`.
pub fn query_body(query: &str, sort: Sort, category: Option<&str>, page: usize) -> String {
    let query = normalize_query(query);
    let mut criteria = vec![json!({"filterType": 8, "value": "Microsoft.VisualStudio.Code"})];
    if !query.is_empty() {
        criteria.push(json!({"filterType": 10, "value": query}));
    }
    if let Some(category) = category.map(str::trim).filter(|c| !c.is_empty()) {
        criteria.push(json!({"filterType": 5, "value": category}));
    }
    criteria.push(json!({"filterType": 12, "value": "4096"}));
    let (sort_by, sort_order) = effective_sort(&query, sort).code();
    json!({
        "filters": [{
            "criteria": criteria,
            "pageNumber": page.max(1),
            "pageSize": PAGE_SIZE,
            "sortBy": sort_by,
            "sortOrder": sort_order,
        }],
        "flags": 918,
    })
    .to_string()
}

fn target_platform() -> &'static str {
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

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn item(extension: &Value) -> Option<Item> {
    let publisher = extension.get("publisher")?;
    let versions = extension.get("versions").and_then(Value::as_array)?;
    fn platform(version: &Value) -> Option<&str> {
        version.get("targetPlatform").and_then(Value::as_str)
    }
    let version = versions
        .iter()
        .find(|version| platform(version) == Some(target_platform()))
        .or_else(|| {
            versions
                .iter()
                .find(|version| matches!(platform(version), None | Some("universal")))
        })
        .or_else(|| versions.first())?;
    let statistic = |name: &str| {
        extension
            .get("statistics")
            .and_then(Value::as_array)
            .and_then(|stats| {
                stats
                    .iter()
                    .find(|stat| stat.get("statisticName").and_then(Value::as_str) == Some(name))
            })
            .and_then(|stat| stat.get("value"))
            .and_then(Value::as_f64)
    };
    let (publisher_id, name) = (
        text(publisher, "publisherName"),
        text(extension, "extensionName"),
    );
    if publisher_id.is_empty() || name.is_empty() {
        return None;
    }
    let or = |value: String, fallback: &str| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            fallback.to_string()
        } else {
            trimmed.to_string()
        }
    };
    let files = version
        .get("files")
        .and_then(Value::as_array)
        .map(|files| {
            files
                .iter()
                .map(|file| (text(file, "assetType"), text(file, "source")))
                .filter(|(kind, url)| !kind.is_empty() && url.starts_with("https://"))
                .collect()
        })
        .unwrap_or_default();
    Some(Item {
        publisher_display: or(text(publisher, "displayName"), &publisher_id),
        verified: text(publisher, "flags").to_lowercase().contains("verified")
            || publisher
                .get("isDomainVerified")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        display: or(text(extension, "displayName"), &name),
        short: text(extension, "shortDescription"),
        version: text(version, "version"),
        asset_uri: text(version, "assetUri"),
        files,
        installs: statistic("install").unwrap_or(0.0).max(0.0) as u64,
        rating: statistic("averagerating")
            .filter(|rating| *rating > 0.0)
            .map(|rating| rating as f32),
        rating_count: statistic("ratingcount").unwrap_or(0.0).max(0.0) as u64,
        updated: text(extension, "lastUpdated").chars().take(10).collect(),
        categories: extension
            .get("categories")
            .and_then(Value::as_array)
            .map(|categories| {
                categories
                    .iter()
                    .filter_map(|category| category.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        publisher: publisher_id,
        name,
    })
}

fn result_count(result: &Value) -> Option<u64> {
    result
        .get("resultMetadata")?
        .as_array()?
        .iter()
        .find(|meta| meta.get("metadataType").and_then(Value::as_str) == Some("ResultCount"))?
        .get("metadataItems")?
        .as_array()?
        .iter()
        .find(|item| item.get("name").and_then(Value::as_str) == Some("TotalCount"))?
        .get("count")?
        .as_u64()
}

/// Parse an `extensionquery` answer into items and the total result count.
///
/// The count is `0` when the response omits `ResultCount`. Entries without a
/// publisher or name are skipped. Malformed JSON or a response without
/// `results` is an error, never a panic.
pub fn parse_search_response(json: &str) -> Result<(Vec<Item>, usize)> {
    let value: Value = serde_json::from_str(json).map_err(|error| {
        Error::Response(format!(
            "the Marketplace sent something unexpected ({error})"
        ))
    })?;
    let result = value
        .pointer("/results/0")
        .ok_or_else(|| Error::Response("the Marketplace answer has no results".to_string()))?;
    let extensions = result
        .get("extensions")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::Response("the Marketplace answer has no extensions".to_string()))?;
    let items: Vec<Item> = extensions.iter().filter_map(item).collect();
    let total = result_count(result)
        .and_then(|count| usize::try_from(count).ok())
        .unwrap_or(0);
    Ok((items, total))
}

/// Read the README/details payload.
///
/// The details asset normally serves rendered HTML or Markdown directly, but
/// some proxies wrap it in JSON. This accepts both: a JSON object with a
/// `content`, `readme`, `markdown`, `value` or `html` string is unwrapped;
/// anything else is returned as-is. Empty input is an error.
pub fn parse_detail_response(json: &str) -> Result<String> {
    let text = json.strip_prefix('\u{feff}').unwrap_or(json);
    if text.trim().is_empty() {
        return Err(Error::Response("the details response is empty".to_string()));
    }
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        for key in ["content", "readme", "markdown", "value", "html"] {
            if let Some(content) = value.get(key).and_then(Value::as_str) {
                return Ok(content.to_string());
            }
        }
    }
    Ok(text.to_string())
}

/// Validate that a string can be used as one path component.
pub fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 160
        && !name.starts_with('.')
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// The install folder for one item: `publisher.name-version`, lower-cased.
pub fn folder_name(publisher: &str, name: &str, version: &str) -> Option<String> {
    let folder = format!(
        "{}.{}-{}",
        publisher.to_lowercase(),
        name.to_lowercase(),
        version
    );
    (safe_name(publisher) && safe_name(name) && safe_name(version) && safe_name(&folder))
        .then_some(folder)
}

/// Format an integer with thousands separators.
pub fn format_thousands(number: u64) -> String {
    let digits = number.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, character) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(character);
    }
    out
}

/// Format an install count compactly (`5.6K`, `48.4M`, `2B`).
pub fn format_count(number: u64) -> String {
    let short = |value: f64, unit: &str| {
        let rounded = (value * 10.0).round() / 10.0;
        if rounded.fract() == 0.0 {
            format!("{}{unit}", rounded as u64)
        } else {
            format!("{rounded:.1}{unit}")
        }
    };
    match number {
        999_950_000.. => short(number as f64 / 1e9, "B"),
        999_950.. => short(number as f64 / 1e6, "M"),
        1_000.. => short(number as f64 / 1e3, "K"),
        _ => number.to_string(),
    }
}

/// A Marketplace client with a shared connection pool and a 20 second timeout.
#[derive(Clone, Debug)]
pub struct Marketplace {
    agent: ureq::Agent,
}

impl Default for Marketplace {
    fn default() -> Self {
        Self::new()
    }
}

impl Marketplace {
    /// Network timeout applied to every request.
    pub const TIMEOUT: Duration = Duration::from_secs(20);

    /// Create a client with a 20 second connect and overall timeout.
    pub fn new() -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout(Self::TIMEOUT)
            .timeout_connect(Self::TIMEOUT)
            .build();
        Self { agent }
    }

    /// Search one page of the Marketplace.
    ///
    /// `page` is one-based. `sort` is adjusted like the UI does: an empty query
    /// with [`Sort::Relevance`] becomes [`Sort::Installs`].
    pub fn search(
        &self,
        query: &str,
        sort: Sort,
        category: Option<&str>,
        page: usize,
    ) -> Result<Vec<Item>> {
        self.search_page(query, sort, category, page)
            .map(|(items, _)| items)
    }

    /// Search one page and return the total result count too.
    pub fn search_page(
        &self,
        query: &str,
        sort: Sort,
        category: Option<&str>,
        page: usize,
    ) -> Result<(Vec<Item>, usize)> {
        let body = query_body(query, sort, category, page);
        let request = self
            .agent
            .post(GALLERY)
            .set("User-Agent", USER_AGENT)
            .set("Accept", ACCEPT)
            .set("Content-Type", "application/json");
        let response = finish(request.send_string(&body))?;
        let text = read_text(response, MAX_RESPONSE)?;
        parse_search_response(&text)
    }

    /// Fetch the README/details page for an item.
    pub fn detail(&self, item: &Item) -> Result<String> {
        let url = item
            .asset(DETAILS)
            .ok_or_else(|| Error::MissingAsset("a details page".to_string()))?;
        let response = finish(self.agent.get(&url).set("User-Agent", USER_AGENT).call())?;
        parse_detail_response(&read_text(response, MAX_DETAILS)?)
    }

    /// Download an item's VSIX package into memory.
    pub fn download(&self, item: &Item) -> Result<Vec<u8>> {
        let url = item
            .asset(VSIX)
            .ok_or_else(|| Error::MissingAsset("a VSIX package".to_string()))?;
        self.download_url(&url, MAX_VSIX)
    }

    /// Download an item's VSIX package to `path`, returning the byte count.
    ///
    /// The parent directory is created when needed. A partial file is removed
    /// when the transfer fails or exceeds [`MAX_VSIX`].
    pub fn download_to(&self, item: &Item, path: &Path) -> Result<u64> {
        let url = item
            .asset(VSIX)
            .ok_or_else(|| Error::MissingAsset("a VSIX package".to_string()))?;
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| Error::write(parent, error))?;
        }
        let response = finish(self.agent.get(&url).set("User-Agent", USER_AGENT).call())?;
        let mut reader = response.into_reader().take(MAX_VSIX.saturating_add(1));
        let mut file = std::fs::File::create(path).map_err(|error| Error::write(path, error))?;
        let copied =
            std::io::copy(&mut reader, &mut file).map_err(|error| Error::write(path, error))?;
        drop(file);
        if copied > MAX_VSIX {
            let _ = std::fs::remove_file(path);
            return Err(Error::TooLarge {
                entry: url,
                size: copied,
                limit: MAX_VSIX,
            });
        }
        Ok(copied)
    }

    /// Download any URL into memory, refusing bodies above `max_bytes`.
    pub fn download_url(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>> {
        let response = finish(self.agent.get(url).set("User-Agent", USER_AGENT).call())?;
        read_bytes(response, max_bytes)
    }

    /// Download the icon for `item` into `dir`, trying the small icon first.
    ///
    /// Returns the cached path. An existing non-empty file is reused, so this
    /// is safe to call for every visible row.
    pub fn download_icon(&self, item: &Item, dir: &Path) -> Result<PathBuf> {
        let path = item
            .icon_cache(dir)
            .ok_or_else(|| Error::InvalidName(item.id()))?;
        if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > 0) {
            return Ok(path);
        }
        std::fs::create_dir_all(dir).map_err(|error| Error::write(dir, error))?;
        let partial = path.with_extension("part");
        for kind in [ICON_SMALL, ICON_DEFAULT] {
            let Some(url) = item.asset(kind) else {
                continue;
            };
            let Ok(bytes) = self.download_url(&url, MAX_ICON) else {
                continue;
            };
            if bytes.is_empty() {
                continue;
            }
            std::fs::write(&partial, &bytes).map_err(|error| Error::write(&partial, error))?;
            std::fs::rename(&partial, &path).map_err(|error| Error::write(&path, error))?;
            return Ok(path);
        }
        let _ = std::fs::remove_file(&partial);
        Err(Error::MissingAsset("an icon".to_string()))
    }
}

fn finish(result: std::result::Result<ureq::Response, ureq::Error>) -> Result<ureq::Response> {
    match result {
        Ok(response) => Ok(response),
        Err(ureq::Error::Status(status, response)) => Err(Error::Http {
            status,
            message: response.status_text().to_string(),
        }),
        Err(error) => Err(Error::Network(Box::new(error))),
    }
}

fn read_bytes(response: ureq::Response, limit: u64) -> Result<Vec<u8>> {
    let mut reader = response.into_reader().take(limit.saturating_add(1));
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|error| Error::Response(format!("could not read the response body ({error})")))?;
    if bytes.len() as u64 > limit {
        return Err(Error::TooLarge {
            entry: "response".to_string(),
            size: bytes.len() as u64,
            limit,
        });
    }
    Ok(bytes)
}

fn read_text(response: ureq::Response, limit: u64) -> Result<String> {
    Ok(String::from_utf8_lossy(&read_bytes(response, limit)?).into_owned())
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
        let value: Value = serde_json::from_str(body).unwrap();
        let criteria = value["filters"][0]["criteria"]
            .as_array()
            .unwrap()
            .iter()
            .map(|criterion| {
                (
                    criterion["filterType"].as_i64().unwrap(),
                    criterion["value"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        (value, criteria)
    }

    #[test]
    fn paged_query_body_with_sort_and_category() {
        let (value, found) = criteria(&query_body("", Sort::Relevance, None, 1));
        let filter = &value["filters"][0];
        assert_eq!(
            (
                filter["sortBy"].as_i64(),
                filter["sortOrder"].as_i64(),
                filter["pageNumber"].as_i64()
            ),
            (Some(4), Some(0), Some(1))
        );
        assert_eq!(filter["pageSize"], PAGE_SIZE);
        assert_eq!(value["flags"], 918);
        assert_eq!(
            found,
            [
                (8, "Microsoft.VisualStudio.Code".to_string()),
                (12, "4096".to_string())
            ]
        );

        let (value, found) = criteria(&query_body(
            "  python   \"x\" ",
            Sort::Relevance,
            Some("Themes"),
            3,
        ));
        assert_eq!(value["filters"][0]["sortBy"].as_i64(), Some(0));
        assert_eq!(value["filters"][0]["pageNumber"].as_i64(), Some(3));
        assert!(found.contains(&(10, "python \"x\"".into())));
        assert!(found.contains(&(5, "Themes".into())));

        let (value, _) = criteria(&query_body("go", Sort::Name, None, 2));
        assert_eq!(
            (
                value["filters"][0]["sortBy"].as_i64(),
                value["filters"][0]["sortOrder"].as_i64()
            ),
            (Some(2), Some(1))
        );
        assert_eq!(effective_sort(" ", Sort::Relevance), Sort::Installs);
        assert_eq!(effective_sort("", Sort::Rating), Sort::Rating);
        let (value, _) = criteria(&query_body("x", Sort::Relevance, None, 0));
        assert_eq!(value["filters"][0]["pageNumber"].as_i64(), Some(1));
    }

    #[test]
    fn parses_a_gallery_answer() {
        let (items, total) = parse_search_response(FIXTURE).unwrap();
        assert_eq!(total, 125_913);
        assert_eq!(items.len(), 2, "the entry without a publisher is skipped");
        let python = &items[0];
        assert_eq!(python.id(), "ms-python.python");
        assert_eq!(
            (
                python.display.as_str(),
                python.publisher_display.as_str(),
                python.verified
            ),
            ("Python", "Microsoft", true)
        );
        assert_eq!(python.installs, 48_412_345);
        assert_eq!(python.rating_count, 610);
        assert!((python.rating.unwrap() - 4.21).abs() < 1e-4);
        assert_eq!(python.updated, "2026-10-30");
        assert_eq!(python.categories, ["Programming Languages", "Debuggers"]);
        let expected = match target_platform() {
            "win32-x64" => "https://cdn/win",
            "linux-x64" => "https://cdn/linux",
            _ => "https://cdn/any",
        };
        assert_eq!(python.asset_uri, expected);
        assert_eq!(python.asset(VSIX).unwrap(), format!("{expected}/{VSIX}"));
        let theme = &items[1];
        assert_eq!(
            (
                theme.display.as_str(),
                theme.publisher_display.as_str(),
                theme.verified,
                theme.rating
            ),
            ("theme", "someone", false, None)
        );
        assert_eq!(
            theme.asset(ICON_SMALL).unwrap(),
            format!("https://cdn/t/{ICON_SMALL}")
        );
    }

    #[test]
    fn malformed_answers_are_errors_not_panics() {
        assert!(parse_search_response("{}").is_err());
        assert!(parse_search_response("not json").is_err());
        assert!(parse_search_response(r#"{"results":[]}"#).is_err());
        assert!(parse_search_response(r#"{"results":[{}]}"#).is_err());
        assert_eq!(
            parse_search_response(r#"{"results":[{"extensions":[]}]}"#).unwrap(),
            (Vec::new(), 0)
        );
        assert!(
            parse_search_response(r#"{"results":[{"extensions":[{}, 3, null]}]}"#)
                .unwrap()
                .0
                .is_empty()
        );
        assert!(parse_detail_response("").is_err());
        assert_eq!(parse_detail_response("<p>hi</p>").unwrap(), "<p>hi</p>");
        assert_eq!(
            parse_detail_response(r##"{"content":"# Title"}"##).unwrap(),
            "# Title"
        );
        assert_eq!(parse_detail_response("\u{feff}plain").unwrap(), "plain");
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
    fn safe_folder_names_and_icon_paths() {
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
        let item = Item {
            publisher: "acme".into(),
            name: "night".into(),
            version: "1.0.0".into(),
            ..Default::default()
        };
        assert_eq!(
            item.icon_cache(Path::new("/cache")),
            Some(PathBuf::from("/cache/acme.night-1.0.0.png"))
        );
        let unsafe_item = Item {
            name: "../x".into(),
            ..item
        };
        assert_eq!(unsafe_item.icon_cache(Path::new("/cache")), None);
    }

    #[test]
    fn counts_are_human_readable() {
        assert_eq!(format_thousands(125_913), "125,913");
        assert_eq!(format_thousands(1_234_567), "1,234,567");
        assert_eq!(format_thousands(999), "999");
        assert_eq!(format_thousands(0), "0");
        assert_eq!(format_count(950), "950");
        assert_eq!(format_count(5_600), "5.6K");
        assert_eq!(format_count(12_345), "12.3K");
        assert_eq!(format_count(48_412_345), "48.4M");
        assert_eq!(format_count(1_000_000), "1M");
        assert_eq!(format_count(999_999), "1M");
        assert_eq!(format_count(2_000_000_000), "2B");
    }
}
