//! Usage and limit reporting.
//!
//! Two sources feed this module: the markdown an agent prints for `/usage`
//! (parsed into [`UsageReport`]) and the structured `usage_update`
//! notifications an ACP agent sends in message `_meta` (parsed into
//! [`LiveUsage`]). Both are optional; a missing agent answer is normal.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One plan limit row, e.g. `5-hour limit — 16% — Resets 10:40 PM`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limit {
    pub name: String,
    /// Percent used, 0–100.
    pub pct: u32,
    /// The agent's own wording for the reset time, if it gave one.
    pub resets: String,
}

/// A parsed `/usage` answer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageReport {
    /// Plan or subscription line.
    pub plan: String,
    pub limits: Vec<Limit>,
    /// Formatted cost, e.g. `"$0.42"`.
    pub cost: String,
    /// `(label, value)` pairs, e.g. `("Input", "120")`.
    pub tokens: Vec<(String, String)>,
    /// `(percent, tip)` sorted by impact as the agent listed them.
    pub tips: Vec<(u32, String)>,
}

impl UsageReport {
    /// Parse either the JSON form or the markdown `/usage` reply.
    pub fn parse(text: &str) -> UsageReport {
        let trimmed = text.trim_start_matches('\u{feff}').trim();
        if trimmed.starts_with('{') {
            if let Some(report) = parse_usage_json(trimmed) {
                return report;
            }
        }
        parse_usage(text)
    }

    pub fn is_empty(&self) -> bool {
        self.plan.is_empty()
            && self.limits.is_empty()
            && self.cost.is_empty()
            && self.tokens.is_empty()
            && self.tips.is_empty()
    }

    /// Turn live ACP numbers into the same shape as a parsed report.
    pub fn from_live(live: &LiveUsage, now: i64) -> UsageReport {
        let limits = live
            .limit_rows(now)
            .into_iter()
            .map(|(name, pct, resets)| Limit {
                name,
                pct: pct.round().clamp(0.0, 100.0) as u32,
                resets: resets.unwrap_or_default(),
            })
            .collect();
        let cost = live.cost.map(|c| format!("${c:.2}")).unwrap_or_default();
        let tokens = if live.size > 0 {
            vec![(
                "Context".to_string(),
                format!("{} / {}", tokens(live.used), tokens(live.size)),
            )]
        } else {
            Vec::new()
        };
        UsageReport {
            plan: live.model.clone(),
            limits,
            cost,
            tokens,
            tips: Vec::new(),
        }
    }
}

fn strip_md(text: &str) -> String {
    text.replace("**", "")
        .replace('`', "")
        .replace("\\_", "_")
        .trim()
        .to_string()
}

/// Parse the markdown `/usage` answer.
pub fn parse_usage(markdown: &str) -> UsageReport {
    let mut report = UsageReport::default();
    let mut section = "";
    let mut in_last_day = false;
    for line in markdown.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("### ") {
            section = if heading.contains("Limits") {
                "limits"
            } else if heading.contains("session") {
                "session"
            } else if heading.contains("using") {
                "using"
            } else {
                ""
            };
            continue;
        }
        if report.plan.is_empty() && section.is_empty() {
            if let Some(plan) = trimmed.strip_prefix("> ") {
                report.plan = strip_md(plan);
                continue;
            }
        }
        match section {
            "limits" if trimmed.starts_with("**") => {
                let parts: Vec<&str> = trimmed.split("**").collect();
                let name = parts
                    .get(1)
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                let pct = parts
                    .get(3)
                    .and_then(|p| p.trim().trim_end_matches('%').parse().ok())
                    .unwrap_or(0);
                let resets = parts
                    .get(4..)
                    .map(|p| p.join("**"))
                    .unwrap_or_default()
                    .trim()
                    .trim_start_matches('·')
                    .trim()
                    .to_string();
                if !name.is_empty() {
                    report.limits.push(Limit { name, pct, resets });
                }
            }
            "session" if trimmed.starts_with('|') => {
                let cells: Vec<String> =
                    trimmed.trim_matches('|').split('|').map(strip_md).collect();
                if cells
                    .iter()
                    .all(|c| c.starts_with(':') || c.starts_with('-') || c.is_empty())
                {
                    continue;
                }
                if cells.first().is_some_and(|c| c.starts_with('$')) {
                    report.cost = cells[0].clone();
                } else if cells.len() == 2 && !["Breakdown", "Cost"].contains(&cells[0].as_str()) {
                    report.tokens.push((cells[0].clone(), cells[1].clone()));
                }
            }
            "using" => {
                if trimmed.starts_with("**Last 24h**") {
                    in_last_day = true;
                } else if trimmed.starts_with("**Last 7d**") {
                    in_last_day = false;
                } else if in_last_day {
                    if let Some(rest) = trimmed.strip_prefix("- **") {
                        let (pct, text) = rest.split_once("**").unwrap_or(("", rest));
                        if let Ok(pct) = pct.trim_end_matches('%').parse() {
                            report.tips.push((pct, strip_md(text)));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    report
}

/// Parse a JSON usage answer. Returns `None` when nothing recognisable is
/// present, so callers can fall back to markdown or keep the old report.
pub fn parse_usage_json(text: &str) -> Option<UsageReport> {
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}').trim()).ok()?;
    let object = value.as_object()?;
    let source = object
        .get("usage")
        .and_then(Value::as_object)
        .unwrap_or(object);
    let mut report = UsageReport::default();

    if let Some(plan) = source.get("plan").and_then(Value::as_str) {
        report.plan = plan.to_string();
    }
    if let Some(limits) = source.get("limits").and_then(Value::as_array) {
        for limit in limits {
            let name = limit
                .get("name")
                .or_else(|| limit.get("label"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if name.is_empty() {
                continue;
            }
            let resets = limit
                .get("resets")
                .or_else(|| limit.get("reset"))
                .map(stringish)
                .unwrap_or_default();
            report.limits.push(Limit {
                name,
                pct: percent_of(limit),
                resets,
            });
        }
    }
    if let Some(cost) = source.get("cost") {
        report.cost = stringish(cost);
    }
    if let Some(tokens) = source.get("tokens") {
        match tokens {
            Value::Object(map) => {
                for (key, value) in map {
                    report.tokens.push((key.clone(), stringish(value)));
                }
            }
            Value::Array(list) => {
                for entry in list {
                    let name = entry
                        .get("name")
                        .or_else(|| entry.get("label"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let value = entry.get("value").map(stringish).unwrap_or_default();
                    if !name.is_empty() {
                        report.tokens.push((name.to_string(), value));
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(tips) = source.get("tips").and_then(Value::as_array) {
        for tip in tips {
            if let Some(text) = tip.as_str() {
                report.tips.push((0, strip_md(text)));
            } else if let Some(text) = tip.get("text").and_then(Value::as_str) {
                report.tips.push((percent_of(tip), strip_md(text)));
            }
        }
    }
    if report.is_empty() {
        None
    } else {
        Some(report)
    }
}

fn percent_of(value: &Value) -> u32 {
    let raw = value
        .get("pct")
        .or_else(|| value.get("percent"))
        .or_else(|| value.get("utilization"))
        .and_then(|v| v.as_f64().or_else(|| v.as_u64().map(|n| n as f64)))
        .unwrap_or(0.0);
    let percent = if raw > 0.0 && raw < 1.0 {
        raw * 100.0
    } else {
        raw
    };
    percent.round().clamp(0.0, 100.0) as u32
}

fn stringish(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => String::new(),
    }
}

/// Parse the `/context` answer: `(used, total, percent)`.
pub fn parse_context(markdown: &str) -> Option<(String, String, u32)> {
    let line = markdown.lines().find(|line| line.contains("**Tokens:**"))?;
    let rest = strip_md(line.split("**Tokens:**").nth(1)?);
    let (used, more) = rest.split_once('/')?;
    let (total, pct) = more.trim().split_once('(').unwrap_or((more.trim(), ""));
    Some((
        used.trim().to_string(),
        total.trim().to_string(),
        pct.trim_end_matches([')', '%', ' ']).parse().unwrap_or(0),
    ))
}

/// Compact token text used by the usage surfaces.
pub fn tokens(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{}k", (n as f64 / 1000.0).round() as u64),
        _ => {
            let millions = n as f64 / 1_000_000.0;
            if (millions - millions.round()).abs() < 0.05 {
                format!("{}M", millions.round() as u64)
            } else {
                format!("{millions:.1}M")
            }
        }
    }
}

/// A friendly "in 4 h 12 min" for a future Unix timestamp.
pub fn until(resets: i64, now: i64) -> Option<String> {
    let seconds = resets - now;
    if seconds <= 0 {
        return None;
    }
    let (days, hours, minutes) = (
        seconds / 86_400,
        (seconds % 86_400) / 3_600,
        (seconds % 3_600) / 60,
    );
    Some(if days > 0 {
        format!(
            "{days} {} {hours} h",
            if days == 1 { "day" } else { "days" }
        )
    } else if hours > 0 {
        format!("{hours} h {minutes} min")
    } else {
        format!("{} min", minutes.max(1))
    })
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// One rolling rate-limit window from an agent.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// Agent key, e.g. `five_hour` or `seven_day`.
    pub key: String,
    /// Fraction used, 0.0–1.0.
    pub used: f32,
    /// Unix seconds when the window resets.
    pub resets: i64,
}

/// Context and window usage pushed by an agent; no `/usage` call needed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveUsage {
    pub used: u64,
    pub size: u64,
    pub cost: Option<f64>,
    pub windows: Vec<Window>,
    pub model: String,
}

impl LiveUsage {
    /// Merge one `usage_update` payload (the `update` object itself).
    pub fn take(&mut self, update: &Value) {
        if let Some(n) = update.get("used").and_then(Value::as_u64) {
            self.used = n;
        }
        if let Some(n) = update.get("size").and_then(Value::as_u64) {
            self.size = n;
        }
        if let Some(amount) = update.pointer("/cost/amount").and_then(Value::as_f64) {
            self.cost = Some(amount);
        }
        if let Some(model) = update
            .pointer("/_meta/_claude~1model")
            .and_then(Value::as_str)
        {
            self.model = model.to_string();
        }
        if let Some(windows) = update
            .pointer("/_meta/_claude~1rateLimit/unifiedWindows")
            .and_then(Value::as_object)
        {
            for (key, value) in windows {
                let used = value
                    .get("utilization")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0) as f32;
                let resets = value.get("resetsAt").and_then(Value::as_i64).unwrap_or(0);
                match self.windows.iter_mut().find(|window| window.key == *key) {
                    Some(window) => {
                        window.used = used;
                        window.resets = resets;
                    }
                    None => self.windows.push(Window {
                        key: key.clone(),
                        used,
                        resets,
                    }),
                }
            }
        }
    }

    /// Percent used of the context window, 0.0–1.0.
    pub fn context_share(&self) -> Option<f32> {
        (self.size > 0).then(|| (self.used as f32 / self.size as f32).clamp(0.0, 1.0))
    }

    /// Window rows ready for display: `(name, percent, reset text)`.
    pub fn limit_rows(&self, now: i64) -> Vec<(String, f32, Option<String>)> {
        self.windows
            .iter()
            .map(|window| {
                let name = match window.key.as_str() {
                    "five_hour" => "5-hour limit".to_string(),
                    "seven_day" => "Weekly limit".to_string(),
                    key => key.replace('_', " "),
                };
                (
                    name,
                    window.used * 100.0,
                    until(window.resets, now).map(|left| format!("Resets in {left}")),
                )
            })
            .collect()
    }
}

/// UI-facing usage state: whichever source arrived last wins for display.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsageState {
    pub open: bool,
    pub live: Option<LiveUsage>,
    pub report: Option<UsageReport>,
    pub context: Option<(String, String, u32)>,
    pub error: Option<String>,
}

impl UsageState {
    /// The rows the limits card draws.
    pub fn limit_rows(&self, now: i64) -> Vec<(String, f32, Option<String>)> {
        if let Some(report) = self.report.as_ref().filter(|r| !r.limits.is_empty()) {
            return report
                .limits
                .iter()
                .map(|limit| {
                    (
                        limit.name.clone(),
                        limit.pct as f32,
                        (!limit.resets.is_empty()).then(|| limit.resets.clone()),
                    )
                })
                .collect();
        }
        self.live
            .as_ref()
            .map(|live| live.limit_rows(now))
            .unwrap_or_default()
    }

    pub fn context_share(&self) -> Option<f32> {
        self.live.as_ref().and_then(LiveUsage::context_share)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Limit, LiveUsage, UsageReport, Window, parse_context, parse_usage, parse_usage_json,
        tokens, until,
    };

    const USAGE: &str = "## Usage\n\n> Claude enterprise subscription usage\n\n### Limits\n\n**5-hour limit** \u{2014} **16%** \u{00b7} Resets Nov 10, 10:40 PM GMT+7\n\n`\u{2588}\u{2588}\u{2588}\u{2591}\u{2591}`\n\n**Weekly \u{00b7} all models** \u{2014} **31%** \u{00b7} Resets Nov 16, 12:00 PM GMT+7\n\n**Weekly \u{00b7} Fable** \u{2014} **0%** \u{00b7} Resets Nov 16, 12:00 PM GMT+7\n\n---\n\n### This session\n\n| Cost | API time | Active |\n|:--|:--|:--|\n| $0.42 | 0s | 13s |\n\n| Breakdown | Tokens |\n|:--|--:|\n| Input | 120 |\n| Output | 0 |\n\n---\n\n### What\u{2019}s using your limits?\n\n**Last 24h** \u{00b7} 1678 requests \u{00b7} 10 sessions\n\n- **94%** Start fresh when you switch tasks \u{00b7} run /clear\n- **78%** Give simple subagents a cheaper model\n\n**Last 7d** \u{00b7} 14379 requests\n\n- **92%** Other\n";

    #[test]
    fn reads_the_usage_reply() {
        let report = parse_usage(USAGE);
        assert_eq!(report.plan, "Claude enterprise subscription usage");
        assert_eq!(report.limits.len(), 3, "{report:?}");
        assert_eq!(
            report.limits[0],
            Limit {
                name: "5-hour limit".into(),
                pct: 16,
                resets: "Resets Nov 10, 10:40 PM GMT+7".into(),
            }
        );
        assert_eq!(report.limits[2].name, "Weekly \u{00b7} Fable");
        assert_eq!(report.limits[1].resets, "Resets Nov 16, 12:00 PM GMT+7");
        assert_eq!(report.cost, "$0.42");
        assert_eq!(report.tokens[0], ("Input".into(), "120".into()));
        assert_eq!(report.tips.len(), 2);
        assert_eq!(report.tips[0].0, 94);
        assert!(!report.is_empty());
    }

    #[test]
    fn reads_json_usage() {
        let json = r#"{"usage":{"plan":"Pro","limits":[{"name":"5-hour","pct":16,"resets":"10:40 PM"},{"name":"Weekly","utilization":0.31}],"cost":"$0.42","tokens":{"Input":120},"tips":[{"pct":94,"text":"start fresh"}]}}"#;
        let report = parse_usage_json(json).expect("json usage");
        assert_eq!(report.plan, "Pro");
        assert_eq!(report.limits[0].pct, 16);
        assert_eq!(report.limits[1].pct, 31);
        assert_eq!(report.limits[1].resets, "");
        assert_eq!(report.cost, "$0.42");
        assert_eq!(report.tokens, vec![("Input".into(), "120".into())]);
        assert_eq!(report.tips, vec![(94, "start fresh".into())]);
        assert_eq!(UsageReport::parse(json), report);
        assert!(parse_usage_json(r#"{"nothing":true}"#).is_none());
        assert_eq!(UsageReport::parse("## Usage"), UsageReport::default());
    }

    #[test]
    fn reads_context_and_live_updates() {
        assert_eq!(
            parse_context("**Model:** x  \n**Tokens:** 34.6k / 1m (3%)\n"),
            Some(("34.6k".into(), "1m".into(), 3))
        );
        let mut live = LiveUsage::default();
        live.take(&serde_json::json!({"used": 59125, "size": 1000000, "_meta": {"_claude/rateLimit": {"unifiedWindows": {"five_hour": {"utilization": 0.18, "resetsAt": 100}}}, "_claude/model": "claude-haiku-5-5"}}));
        live.take(&serde_json::json!({"used": 60000, "cost": {"amount": 0.02}}));
        assert_eq!(
            (live.used, live.size, live.cost),
            (60000, 1000000, Some(0.02))
        );
        assert_eq!(
            live.windows,
            vec![Window {
                key: "five_hour".into(),
                used: 0.18,
                resets: 100
            }]
        );
        assert_eq!(live.model, "claude-haiku-5-5");
        assert_eq!(live.context_share(), Some(0.06));
        assert_eq!(tokens(59125), "59k");
        assert_eq!(tokens(1_000_000), "1M");
        assert_eq!(
            until(100 + 4 * 3600 + 12 * 60, 100).as_deref(),
            Some("4 h 12 min")
        );
        assert_eq!(
            until(100 + 2 * 86_400 + 3 * 3600, 100).as_deref(),
            Some("2 days 3 h")
        );
        assert_eq!(until(50, 100), None);
        let report = UsageReport::from_live(&live, 100);
        assert_eq!(report.plan, "claude-haiku-5-5");
        assert_eq!(report.limits[0].pct, 18);
        assert_eq!(report.cost, "$0.02");
    }
}
