//! Bottom-panel tabs and the output log.
//!
//! The panel can show either a live terminal or a read-only log of what the
//! editor did. The log captures every notification, so a command that only
//! produced a message (a failed Git call, a finished update check) can still be
//! read after the toast disappeared.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::state::NotificationLevel;

/// Cap on retained output lines.
const MAX_LINES: usize = 2000;

/// Which surface the bottom panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PanelTab {
    #[default]
    Terminal,
    Output,
}

/// One line in the output log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputLine {
    pub level: NotificationLevel,
    pub message: String,
    /// Time since the application started.
    pub elapsed: Duration,
}

impl OutputLine {
    /// `mm:ss` stamp used by the output view.
    pub fn clock(&self) -> String {
        let total = self.elapsed.as_secs();
        format!("{:02}:{:02}", total / 60, total % 60)
    }
}

/// A capped notification log.
#[derive(Debug)]
pub struct OutputLog {
    lines: VecDeque<OutputLine>,
    started: Instant,
}

impl Default for OutputLog {
    fn default() -> Self {
        Self::new()
    }
}

impl OutputLog {
    pub fn new() -> Self {
        Self {
            lines: VecDeque::new(),
            started: Instant::now(),
        }
    }

    /// Append one message, splitting embedded newlines into separate lines.
    pub fn push(&mut self, level: NotificationLevel, message: impl Into<String>) {
        let elapsed = self.started.elapsed();
        let message = message.into();
        for line in message.lines() {
            if line.trim().is_empty() {
                continue;
            }
            self.lines.push_back(OutputLine {
                level,
                message: line.to_string(),
                elapsed,
            });
        }
        while self.lines.len() > MAX_LINES {
            self.lines.pop_front();
        }
    }

    pub fn lines(&self) -> &VecDeque<OutputLine> {
        &self.lines
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// Panel tab plus its log.
#[derive(Debug, Default)]
pub struct PanelState {
    pub tab: PanelTab,
    pub output: OutputLog,
}

#[cfg(test)]
mod tests {
    use super::{MAX_LINES, OutputLog};
    use crate::state::NotificationLevel;

    #[test]
    fn splits_multiline_messages_and_keeps_each_line() {
        let mut log = OutputLog::new();
        log.push(NotificationLevel::Info, "first\n\nsecond");
        assert_eq!(log.lines().len(), 2);
        assert_eq!(log.lines()[0].message, "first");
        assert_eq!(log.lines()[1].message, "second");
    }

    #[test]
    fn caps_the_log_and_drops_the_oldest_lines() {
        let mut log = OutputLog::new();
        for index in 0..MAX_LINES + 5 {
            log.push(NotificationLevel::Info, format!("line {index}"));
        }
        assert_eq!(log.lines().len(), MAX_LINES);
        assert_eq!(log.lines()[0].message, "line 5");
    }

    #[test]
    fn clock_is_minutes_and_seconds() {
        let line = super::OutputLine {
            level: NotificationLevel::Info,
            message: String::new(),
            elapsed: std::time::Duration::from_secs(125),
        };
        assert_eq!(line.clock(), "02:05");
    }
}
