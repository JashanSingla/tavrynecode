//! Recognising agent usage-limit notices and working out when they reset.

use std::path::PathBuf;

/// State kept while a limit banner is showing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LimitState {
    /// The notice line and, when known, the Unix second it resets.
    pub hit: Option<(String, Option<i64>)>,
    /// The last prompt, so it can be re-sent when the limit clears.
    pub last: Option<(String, Vec<PathBuf>)>,
    /// Bumped whenever the pending resume should be abandoned.
    pub generation: u64,
}

/// Whether `text` reads as a usage-limit notice rather than a normal answer.
pub fn is_limit_text(text: &str) -> bool {
    let low = text.to_lowercase();
    low.len() < 600
        && (low.contains("hit your") && low.contains("limit")
            || low.contains("usage limit")
            || low.contains("rate limit")
            || low.contains("limit reached")
            || low.contains("quota") && low.contains("exceed")
            || low.contains("429"))
}

/// Read a clock time out of a limit notice, as 24-hour `(hour, minute)`.
///
/// Handles `resets 15:45`, `Resets 10:40 PM`, `resets 12am` and `12.00`.
pub fn reset_clock(text: &str) -> Option<(u32, u32)> {
    let low = text.to_lowercase();
    let rest = &low[low.find("reset")?..];
    let mut digits = rest
        .char_indices()
        .skip_while(|(_, ch)| !ch.is_ascii_digit());
    let (start, _) = digits.next()?;
    let tail = &rest[start..];
    let number: String = tail
        .chars()
        .take_while(|ch| ch.is_ascii_digit() || *ch == ':' || *ch == '.')
        .collect();
    let after = tail[number.len()..].trim_start();
    let (hour, minute) = match number.split_once([':', '.']) {
        Some((hour, minute)) => (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?),
        None => (number.parse::<u32>().ok()?, 0),
    };
    let hour = match (after.starts_with("am"), after.starts_with("pm")) {
        (true, _) if hour == 12 => 0,
        (_, true) if hour < 12 => hour + 12,
        _ => hour,
    };
    (hour < 24 && minute < 60).then_some((hour, minute))
}

fn next_local(hour: u32, minute: u32) -> Option<i64> {
    use chrono::{Local, TimeZone};

    let now = Local::now();
    let today = now.date_naive().and_hms_opt(hour, minute, 0)?;
    let candidate = Local.from_local_datetime(&today).earliest()?;
    let at = if candidate <= now {
        candidate + chrono::Duration::days(1)
    } else {
        candidate
    };
    Some(at.timestamp())
}

/// The next Unix second at which the clock time in `text` occurs locally.
pub fn next_reset_timestamp(text: &str) -> Option<i64> {
    let (hour, minute) = reset_clock(text)?;
    next_local(hour, minute)
}

/// Deterministic form used by tests and scheduling: resolve the clock time in
/// a fixed UTC offset.
pub fn next_reset_timestamp_with(text: &str, now_secs: i64, offset_secs: i32) -> Option<i64> {
    use chrono::{FixedOffset, TimeZone};

    let (hour, minute) = reset_clock(text)?;
    let offset = FixedOffset::east_opt(offset_secs.clamp(-86_399, 86_399))?;
    let now = offset.timestamp_opt(now_secs, 0).single()?;
    let naive = now.date_naive().and_hms_opt(hour, minute, 0)?;
    let at = offset.from_local_datetime(&naive).earliest()?.timestamp();
    Some(if at <= now_secs { at + 86_400 } else { at })
}

#[cfg(test)]
mod tests {
    use super::{is_limit_text, next_reset_timestamp_with, reset_clock};
    use chrono::{TimeZone, Utc};

    #[test]
    fn limit_notices_are_told_apart_from_answers() {
        assert!(is_limit_text(
            "You've hit your weekly limit \u{00b7} resets 12pm (Asia/Jakarta)"
        ));
        assert!(is_limit_text("Error: rate limit exceeded (429)"));
        assert!(!is_limit_text(
            "I set the loop limit to 10 and the tests pass."
        ));
    }

    #[test]
    fn reset_times_are_read_in_24_hours() {
        assert_eq!(
            reset_clock("You've hit your weekly limit \u{00b7} resets 12pm (Asia/Jakarta)"),
            Some((12, 0))
        );
        assert_eq!(reset_clock("resets 12am"), Some((0, 0)));
        assert_eq!(reset_clock("Resets 10:40 PM GMT+7"), Some((22, 40)));
        assert_eq!(reset_clock("Resets at 3am"), Some((3, 0)));
        assert_eq!(reset_clock("Resets 12.00"), Some((12, 0)));
        assert_eq!(reset_clock("resets 15:45"), Some((15, 45)));
        assert_eq!(reset_clock("no time here"), None);
        assert_eq!(reset_clock("resets 25:00"), None);
    }

    #[test]
    fn reset_timestamps_roll_to_the_next_day() {
        let now = Utc
            .with_ymd_and_hms(2026, 1, 1, 10, 0, 0)
            .unwrap()
            .timestamp();
        let midnight = Utc
            .with_ymd_and_hms(2026, 1, 2, 0, 0, 0)
            .unwrap()
            .timestamp();
        let noon = Utc
            .with_ymd_and_hms(2026, 1, 1, 12, 0, 0)
            .unwrap()
            .timestamp();
        let tomorrow_three = Utc
            .with_ymd_and_hms(2026, 1, 2, 3, 0, 0)
            .unwrap()
            .timestamp();
        assert_eq!(
            next_reset_timestamp_with("resets 12am", now, 0),
            Some(midnight)
        );
        assert_eq!(next_reset_timestamp_with("resets 12pm", now, 0), Some(noon));
        assert_eq!(
            next_reset_timestamp_with("resets 3am", now, 0),
            Some(tomorrow_three)
        );
        assert_eq!(next_reset_timestamp_with("no time", now, 0), None);
        // +2 h offset: local 12:00 is 10:00 UTC, already past 10:00 UTC, so
        // the next occurrence is the following day.
        assert_eq!(
            next_reset_timestamp_with("resets 12pm", now, 7_200),
            Some(noon + 86_400 - 7_200)
        );
    }
}
