//! Token saver: a short style instruction plus local trimming helpers.
//!
//! The instruction is prepended to prompts so the agent answers tersely. The
//! trimmers are the local safety net: they remove pleasantries from prose and
//! cap long command output, while never rewriting code.

/// Response-style packs, in menu order.
pub const PACKS: [(&str, &str, &str); 3] = [
    ("caveman", "Caveman", "Short answers: no filler, no recap."),
    (
        "lean_code",
        "Lean code",
        "Diffs and changed lines, not whole files.",
    ),
    (
        "quiet_tools",
        "Quiet tools",
        "Reads and prints only what the task needs.",
    ),
];

/// Caveman levels, in increasing terseness.
pub const LEVELS: [(&str, &str); 3] = [("lite", "Lite"), ("full", "Full"), ("ultra", "Ultra")];

/// Auto-compact thresholds offered by the UI.
pub const COMPACT_AT: [u8; 3] = [50, 70, 85];

/// Assumed context window when the agent has not reported one.
pub const DEFAULT_WINDOW: u64 = 200_000;

/// Re-send the style instruction every this many turns.
pub const REMIND_EVERY: u32 = 8;

const LABELS: [(&str, &str); 3] = [
    ("caveman", "Caveman"),
    ("lean_code", "Lean code"),
    ("quiet_tools", "Quiet tools"),
];

/// `(id, label)` for every pack, for settings controls.
pub fn pack_labels() -> &'static [(&'static str, &'static str)] {
    &LABELS
}

fn caveman(level: &str) -> &'static str {
    match level {
        "lite" => {
            "- Be brief: no greetings, no restating the question, no closing summary. Full sentences are fine."
        }
        "ultra" => {
            "- Telegraphic: the shortest wording that keeps the meaning (keywords, arrows, symbols). No prose around code."
        }
        _ => "- Terse: drop filler, hedging and pleasantries; fragments are fine.",
    }
}

fn pack_line(id: &str) -> &'static str {
    match id {
        "lean_code" => {
            "- Code: show only the changed lines or a minimal diff; never re-print unchanged files or code the user already has; no comments unless asked."
        }
        "quiet_tools" => {
            "- Tools: search before reading, read line ranges instead of whole files, cap command output (quiet flags, head/tail), don't re-read files already read, don't narrate tool calls."
        }
        _ => "",
    }
}

/// The style instruction for the enabled packs, or `None` when all are off.
pub fn guidance(level: &str, packs: &[String]) -> Option<String> {
    let mut lines = Vec::new();
    for (id, ..) in PACKS {
        if packs.iter().any(|pack| pack == id) {
            lines.push(if id == "caveman" {
                caveman(level)
            } else {
                pack_line(id)
            });
        }
    }
    if lines.is_empty() {
        return None;
    }
    Some(format!(
        "Response style (Tavryne token saver; keep following it until told otherwise):\n{}\n- Code, commands, file paths and error text always stay exact and complete.",
        lines.join("\n")
    ))
}

/// The full system prompt for the enabled packs, empty when all are off.
pub fn instruction(level: &str, packs: &[String]) -> String {
    guidance(level, packs).unwrap_or_default()
}

/// Estimated share of output tokens saved, 0.0–1.0.
pub fn estimate(packs: &[String], level: &str) -> f32 {
    let keep = packs.iter().fold(1.0f32, |keep, pack| {
        let saved = match pack.as_str() {
            "caveman" => match level {
                "lite" => 0.12,
                "ultra" => 0.35,
                _ => 0.25,
            },
            "lean_code" => 0.12,
            "quiet_tools" => 0.15,
            _ => 0.0,
        };
        keep * (1.0 - saved)
    });
    1.0 - keep
}

const FILLER_PREFIXES: [&str; 12] = [
    "Sure, ",
    "Sure! ",
    "Certainly, ",
    "Certainly! ",
    "Of course, ",
    "Of course! ",
    "Absolutely, ",
    "Great question! ",
    "Great question \u{2014} ",
    "Great question - ",
    "No problem. ",
    "Happy to help. ",
];

const FILLER_LINES: [&str; 15] = [
    "sure",
    "sure thing",
    "certainly",
    "of course",
    "absolutely",
    "no problem",
    "great question",
    "happy to help",
    "glad to help",
    "hope that helps",
    "hope this helps",
    "i hope this helps",
    "let me know if you need anything else",
    "let me know if you have any questions",
    "feel free to ask if you have questions",
];

fn is_filler_line(text: &str) -> bool {
    let low = text
        .trim()
        .trim_end_matches(['!', '.'])
        .trim()
        .to_ascii_lowercase();
    FILLER_LINES.contains(&low.as_str())
}

fn strip_filler_prefix(line: &str) -> String {
    for prefix in FILLER_PREFIXES {
        if let Some(rest) = line.strip_prefix(prefix) {
            if !rest.trim().is_empty() {
                return rest.to_string();
            }
        }
    }
    line.to_string()
}

const FILLER_TAILS: [&str; 6] = [
    " let me know if you need anything else.",
    " let me know if you have any questions.",
    " i hope this helps.",
    " hope this helps.",
    " hope that helps.",
    " feel free to ask if you have questions.",
];

fn strip_trailing_filler(mut line: &str) -> &str {
    let lower = line.to_ascii_lowercase();
    for tail in FILLER_TAILS {
        if lower.ends_with(tail) {
            line = &line[..line.len() - tail.len()];
        }
    }
    line.trim_end()
}

fn compress(line: &str) -> String {
    let mut out = line.to_string();
    for (from, to) in [
        ("In order to ", "To "),
        (" in order to ", " to "),
        ("It is worth noting that ", ""),
        ("It's worth noting that ", ""),
        ("Note that ", ""),
        ("Basically, ", ""),
        ("Great question \u{2014} ", ""),
        ("Great question - ", ""),
        ("Great question! ", ""),
        ("make sure to ", "ensure "),
        ("a large number of ", "many "),
    ] {
        out = out.replace(from, to);
    }
    while out.contains("  ") {
        out = out.replace("  ", " ");
    }
    out.trim_start().to_string()
}

/// Drop greetings, filler and repeated blank lines from prose.
///
/// Fenced code blocks are copied byte for byte: `level` never changes code,
/// commands, paths or error text. Lines holding inline code are also left
/// alone, so shell snippets survive an aggressive level.
pub fn trim_prose(text: &str, level: &str) -> String {
    let ultra = level == "ultra";
    let lite = level == "lite";
    let mut out: Vec<String> = Vec::new();
    let mut in_fence = false;
    let mut blank = false;
    for raw in text.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            out.push(line.to_string());
            blank = false;
            continue;
        }
        if in_fence {
            out.push(line.to_string());
            blank = false;
            continue;
        }
        if trimmed.is_empty() {
            if !out.is_empty() && !blank {
                out.push(String::new());
                blank = true;
            }
            continue;
        }
        blank = false;
        if is_filler_line(trimmed) {
            continue;
        }
        let mut cleaned = if lite {
            line.to_string()
        } else {
            let prefix_trimmed = strip_filler_prefix(line);
            strip_trailing_filler(&prefix_trimmed).to_string()
        };
        if ultra && !cleaned.contains('`') {
            cleaned = compress(&cleaned);
        }
        if !cleaned.trim().is_empty() {
            out.push(cleaned);
        }
    }
    while out.last().is_some_and(|line| line.is_empty()) {
        out.pop();
    }
    out.join("\n")
}

fn cap_chars(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let total = text.chars().count();
    if total <= max_chars {
        return text.to_string();
    }
    let head = max_chars / 2;
    let tail = max_chars.saturating_sub(head).saturating_sub(1);
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(total - tail).collect();
    format!("{start}\u{2026}{end}")
}

/// Cap command output to `max_lines` and `max_chars`.
///
/// The head and tail are kept, with a marker where the middle was dropped, so
/// a failing command's error at the end survives.
pub fn trim_tool_output(text: &str, max_lines: usize, max_chars: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let keep = max_lines.max(3);
    let body = if lines.len() <= keep {
        text.trim_end().to_string()
    } else {
        let head = keep / 2;
        let tail = keep.saturating_sub(head + 1);
        let skipped = lines.len().saturating_sub(head + tail);
        let mut out = String::new();
        for line in &lines[..head] {
            out.push_str(line);
            out.push('\n');
        }
        out.push_str(&format!("\u{2026} {skipped} lines omitted \u{2026}\n"));
        for line in &lines[lines.len() - tail..] {
            out.push_str(line);
            out.push('\n');
        }
        out.pop();
        out
    };
    cap_chars(&body, max_chars)
}

/// Per-session bookkeeping for when to repeat the instruction.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaverState {
    pub open: bool,
    /// When the user last changed a setting, in milliseconds.
    pub changed_ms: Option<u64>,
    sent: Option<(String, String)>,
    turns: u32,
}

impl SaverState {
    /// The block to attach to this prompt, if any.
    ///
    /// The first turn gets the instruction; after that it is repeated every
    /// [`REMIND_EVERY`] turns so long sessions do not drift back to prose.
    /// Turning every pack off sends one final "stop" note.
    pub fn block(&mut self, session: &str, packs: &[String], level: &str) -> Option<String> {
        let key = if packs.is_empty() {
            String::new()
        } else {
            format!("{}:{level}", packs.join(","))
        };
        let same = self
            .sent
            .as_ref()
            .is_some_and(|(sent_session, sent_key)| sent_session == session && *sent_key == key);
        if same {
            self.turns += 1;
            if key.is_empty() || self.turns < REMIND_EVERY {
                return None;
            }
        } else if key.is_empty() {
            let had = self.sent.as_ref().is_some_and(|(sent_session, sent_key)| {
                sent_session == session && !sent_key.is_empty()
            });
            if !had {
                self.sent = Some((session.to_string(), key));
                return None;
            }
        }
        self.sent = Some((session.to_string(), key));
        self.turns = 0;
        if packs.is_empty() {
            Some(
                "Response style: the earlier Tavryne token saver rules no longer apply. Answer normally."
                    .to_string(),
            )
        } else {
            guidance(level, packs)
        }
    }

    /// Mark a settings change so the UI can say "applies from your next message".
    pub fn mark_changed(&mut self) {
        self.changed_ms = Some(crate::util::now_ms());
    }

    /// Forget what was sent (a new session does not need this, but callers may).
    pub fn reset(&mut self) {
        self.sent = None;
        self.turns = 0;
    }

    /// Full context fill based on live usage or a rough character estimate.
    pub fn context_fill(
        live: Option<&crate::usage::LiveUsage>,
        items: &[crate::chat::Item],
    ) -> f32 {
        if let Some(live) = live.filter(|live| live.size > 0 && live.used > 0) {
            return live.used as f32 / live.size as f32;
        }
        let chars: usize = items
            .iter()
            .map(|item| match item {
                crate::chat::Item::User(text)
                | crate::chat::Item::Text(text)
                | crate::chat::Item::Thought(text) => text.len(),
                _ => 200,
            })
            .sum();
        chars as f32 / 4.0 / DEFAULT_WINDOW as f32
    }
}

#[cfg(test)]
mod tests {
    use super::{
        SaverState, estimate, guidance, instruction, pack_labels, trim_prose, trim_tool_output,
    };

    #[test]
    fn guidance_lists_only_the_packs_that_are_on() {
        assert!(guidance("full", &[]).is_none());
        assert!(instruction("full", &[]).is_empty());
        let on = vec!["quiet_tools".to_string(), "caveman".to_string()];
        let text = guidance("ultra", &on).unwrap();
        assert!(text.contains("Telegraphic") && text.contains("Tools:"));
        assert!(!text.contains("Code: show"));
        assert!(text.find("Telegraphic").unwrap() < text.find("Tools:").unwrap());
        assert_eq!(instruction("ultra", &on), text);
        assert_eq!(pack_labels().len(), 3);
    }

    #[test]
    fn savings_combine_without_passing_100_percent() {
        assert_eq!(estimate(&[], "full"), 0.0);
        let all = estimate(
            &["caveman".into(), "lean_code".into(), "quiet_tools".into()],
            "ultra",
        );
        assert!(all > 0.35 && all < 0.6, "{all}");
    }

    #[test]
    fn prose_trims_but_code_is_untouched() {
        let code = "```rust\nfn main() {\n    // Sure, in order to loop\n    for x in y { println!(\"in order to\"); }\n}\n```";
        let input = format!(
            "Sure! Great question \u{2014} here is how.\n\nIn order to loop, do this. Let me know if you need anything else.\n\n{code}\n\nI hope this helps!\n\n\n"
        );
        let out = trim_prose(&input, "ultra");
        assert!(out.len() < input.len(), "{out}");
        assert!(!out.contains("Sure!"), "{out}");
        assert!(!out.contains("Great question"), "{out}");
        assert!(!out.contains("I hope this helps"), "{out}");
        assert!(out.contains(code), "the fenced block must be exact:\n{out}");
        assert!(out.contains("To loop, do this."), "{out}");
        assert!(!out.contains("\n\n\n"), "blank runs collapse");
        assert_eq!(trim_prose("Keep me.", "lite"), "Keep me.");
        assert_eq!(trim_prose("Sure, keep me.", "lite"), "Sure, keep me.");
    }

    #[test]
    fn tool_output_keeps_head_and_tail() {
        let text = (1..=40)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        let out = trim_tool_output(&text, 6, 10_000);
        assert!(out.starts_with("line 1\n"), "{out}");
        assert!(out.ends_with("line 40"), "{out}");
        assert!(out.contains("lines omitted"), "{out}");
        assert!(out.lines().count() < text.lines().count());
        assert_eq!(trim_tool_output("one\ntwo", 6, 10_000), "one\ntwo");
        let capped = trim_tool_output(&"x".repeat(500), 10, 40);
        assert_eq!(capped.chars().count(), 40, "{capped}");
        assert!(capped.contains('\u{2026}'));
    }

    #[test]
    fn the_instruction_is_sent_once_then_occasionally() {
        let packs = vec!["caveman".to_string()];
        let mut state = SaverState::default();
        assert!(state.block("s1", &packs, "full").is_some());
        for _ in 1..super::REMIND_EVERY {
            assert!(state.block("s1", &packs, "full").is_none());
        }
        assert!(state.block("s1", &packs, "full").is_some());
        // Turning the pack off sends one final stop note, then stays quiet.
        assert!(state.block("s1", &[], "full").is_some());
        assert!(state.block("s1", &[], "full").is_none());
        // A new session starts quiet because the pack is off.
        assert!(state.block("s2", &[], "full").is_none());
    }
}
