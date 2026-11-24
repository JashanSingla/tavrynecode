//! Release notes shown by the What's New surface.
//!
//! The notes are the repository's `CHANGELOG.md`, embedded at build time so
//! the modal works offline and always matches the binary. The parser knows the
//! Keep a Changelog subset the file uses: version headings, section headings,
//! paragraphs and bullet lists.

use std::sync::OnceLock;

const SOURCE: &str = include_str!("../../../CHANGELOG.md");

/// One `###` section inside a release.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub items: Vec<String>,
}

/// One released version.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub date: String,
    /// Paragraphs between the version heading and the first section.
    pub summary: Vec<String>,
    pub sections: Vec<Section>,
}

impl Release {
    /// Number of individual notes, used for the collapsed summary line.
    pub fn note_count(&self) -> usize {
        self.sections
            .iter()
            .map(|section| section.items.len())
            .sum()
    }
}

/// Every release in the embedded changelog, newest first.
pub fn all() -> &'static [Release] {
    static RELEASES: OnceLock<Vec<Release>> = OnceLock::new();
    RELEASES.get_or_init(|| parse(SOURCE))
}

/// Releases newer than `seen`, or every release when `seen` is not found.
pub fn since(seen: &str) -> Vec<Release> {
    let releases = all();
    let Some(index) = releases.iter().position(|release| release.version == seen) else {
        return releases.to_vec();
    };
    releases[..index].to_vec()
}

/// Parse a changelog body.
pub fn parse(source: &str) -> Vec<Release> {
    let mut releases: Vec<Release> = Vec::new();
    let mut section: Option<usize> = None;
    let mut paragraph = String::new();
    // A wrapped bullet continues on an indented line; remember that so the
    // continuation joins the previous note instead of becoming a paragraph.
    let mut bullet = false;

    let flush_paragraph = |release: &mut Release, section: Option<usize>, text: &mut String| {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        match section {
            Some(index) => {
                if let Some(section) = release.sections.get_mut(index) {
                    section.items.push(trimmed.to_string());
                }
            }
            None => release.summary.push(trimmed.to_string()),
        }
        text.clear();
    };

    for raw in source.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("## ") {
            if let Some(release) = releases.last_mut() {
                flush_paragraph(release, section, &mut paragraph);
            }
            section = None;
            bullet = false;
            let rest = rest.trim();
            let rest = rest.strip_prefix('[').unwrap_or(rest);
            let (version, date) = match rest.split_once(']') {
                Some((version, after)) => (
                    version.trim().to_string(),
                    after.trim().trim_start_matches('-').trim().to_string(),
                ),
                None => (rest.trim().to_string(), String::new()),
            };
            if version.is_empty() {
                continue;
            }
            releases.push(Release {
                version,
                date,
                ..Default::default()
            });
            continue;
        }
        let Some(release) = releases.last_mut() else {
            continue;
        };
        if let Some(rest) = trimmed.strip_prefix("### ") {
            flush_paragraph(release, section, &mut paragraph);
            release.sections.push(Section {
                title: rest.trim().to_string(),
                items: Vec::new(),
            });
            section = Some(release.sections.len() - 1);
            bullet = false;
            continue;
        }
        if trimmed.starts_with("# ") {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- ") {
            flush_paragraph(release, section, &mut paragraph);
            match section {
                Some(index) => {
                    if let Some(section) = release.sections.get_mut(index) {
                        section.items.push(rest.trim().to_string());
                    }
                }
                None => release.summary.push(rest.trim().to_string()),
            }
            bullet = true;
            continue;
        }
        if trimmed.is_empty() {
            flush_paragraph(release, section, &mut paragraph);
            bullet = false;
            continue;
        }
        if bullet && line.starts_with(' ') {
            let target = match section {
                Some(index) => release
                    .sections
                    .get_mut(index)
                    .and_then(|section| section.items.last_mut()),
                None => release.summary.last_mut(),
            };
            if let Some(item) = target {
                item.push(' ');
                item.push_str(trimmed);
            }
            continue;
        }
        bullet = false;
        if !paragraph.is_empty() {
            paragraph.push(' ');
        }
        paragraph.push_str(trimmed);
    }
    if let Some(release) = releases.last_mut() {
        flush_paragraph(release, section, &mut paragraph);
    }
    releases
}

impl crate::Application {
    /// Releases to show in the What's New modal.
    pub fn whats_new(&self) -> Vec<Release> {
        match self.whats_new_since.as_deref() {
            Some(seen) => since(seen),
            None => all().to_vec(),
        }
    }

    /// Open the release notes and mark this version as seen.
    pub fn open_whats_new(&mut self) {
        self.whats_new_since = None;
        self.set_overlay(crate::state::Overlay::WhatsNew);
        self.mark_changelog_seen();
    }

    /// Show the notes once after an update and remember the version.
    ///
    /// A first launch only records the version: there is no earlier release
    /// the user would recognise, so opening a modal would be noise.
    pub fn init_whats_new(&mut self) {
        let seen = self.config.settings.updates.last_seen_version.clone();
        let current = crate::update::current_version().to_string();
        if seen == current {
            return;
        }
        if !seen.is_empty() {
            self.whats_new_since = Some(seen);
            self.set_overlay(crate::state::Overlay::WhatsNew);
        }
        self.config.settings.updates.last_seen_version = current;
        if let Err(error) = self.save_settings() {
            log::warn!("could not remember the seen version: {error}");
        }
    }

    fn mark_changelog_seen(&mut self) {
        let current = crate::update::current_version().to_string();
        if self.config.settings.updates.last_seen_version == current {
            return;
        }
        self.config.settings.updates.last_seen_version = current;
        if let Err(error) = self.save_settings() {
            log::warn!("could not remember the seen version: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{all, parse, since};
    const SAMPLE: &str = "# Changelog\n\nIntro text.\n\n## [1.2.0] - 2026-01-02\n\nA short summary\nthat wraps.\n\n### Added\n\n- One thing\n- Another `thing`\n  that wraps\n\n### Fixed\n\n- A bug\n\n## [1.1.0] - 2026-01-01\n\n### Added\n\n- Older\n";

    #[test]
    fn parses_releases_sections_and_wrapped_bullets() {
        let releases = parse(SAMPLE);
        assert_eq!(releases.len(), 2);
        assert_eq!(releases[0].version, "1.2.0");
        assert_eq!(releases[0].date, "2026-01-02");
        assert_eq!(releases[0].summary, vec!["A short summary that wraps."]);
        assert_eq!(releases[0].sections.len(), 2);
        assert_eq!(releases[0].sections[0].title, "Added");
        assert_eq!(releases[0].sections[0].items.len(), 2);
        assert_eq!(
            releases[0].sections[0].items[1],
            "Another `thing` that wraps"
        );
        assert_eq!(releases[0].note_count(), 3);
    }

    #[test]
    fn embedded_changelog_is_not_empty() {
        let releases = all();
        assert!(releases.len() >= 10);
        assert!(releases.iter().all(|release| !release.version.is_empty()));
        assert!(releases[0].note_count() > 0);
    }

    #[test]
    fn since_stops_at_the_seen_version() {
        let seen = &all()[2].version;
        let newer = since(seen);
        assert_eq!(newer.len(), 2);
        assert_eq!(newer, all()[..2]);
        assert_eq!(since("not-a-version").len(), all().len());
    }
}
