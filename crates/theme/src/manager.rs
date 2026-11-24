use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::builtin::builtin_themes;
use crate::theme::{DEFAULT_THEME_NAME, Theme};

#[derive(Debug, Error)]
pub enum ThemeError {
    #[error("could not read theme {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("could not parse theme {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("theme not found: {0}")]
    NotFound(String),
}

#[derive(Debug, Clone)]
pub struct ThemeManager {
    themes: BTreeMap<String, Theme>,
    active: String,
}

impl Default for ThemeManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ThemeManager {
    pub fn new() -> Self {
        let mut manager = Self {
            themes: BTreeMap::new(),
            active: DEFAULT_THEME_NAME.to_string(),
        };
        for theme in builtin_themes() {
            manager.insert(theme);
        }
        manager
    }

    pub fn insert(&mut self, mut theme: Theme) {
        // A theme file may predate the `note` field or simply omit it. Keep the
        // built-in one-line description when the name matches.
        if theme.meta.note.is_empty()
            && let Some(existing) = self.themes.get(&theme.meta.name)
        {
            theme.meta.note = existing.meta.note.clone();
        }
        self.themes.insert(theme.meta.name.clone(), theme);
    }

    pub fn remove(&mut self, name: &str) -> Option<Theme> {
        let removed = self.themes.remove(name);
        if self.active == name {
            self.active = self
                .themes
                .keys()
                .next()
                .cloned()
                .unwrap_or_else(|| DEFAULT_THEME_NAME.to_string());
        }
        removed
    }

    pub fn names(&self) -> Vec<String> {
        self.themes.keys().cloned().collect()
    }

    pub fn themes(&self) -> impl Iterator<Item = &Theme> {
        self.themes.values()
    }

    pub fn len(&self) -> usize {
        self.themes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.themes.is_empty()
    }

    pub fn active_name(&self) -> &str {
        &self.active
    }

    pub fn active(&self) -> &Theme {
        self.themes
            .get(&self.active)
            .or_else(|| self.themes.values().next())
            .expect("ThemeManager always contains at least one theme")
    }

    pub fn get(&self, name: &str) -> Option<&Theme> {
        self.themes.get(name).or_else(|| {
            self.themes
                .values()
                .find(|theme| theme.name().eq_ignore_ascii_case(name))
        })
    }

    pub fn set_active(&mut self, name: &str) -> Result<(), ThemeError> {
        if let Some(theme) = self.get(name) {
            self.active = theme.meta.name.clone();
            Ok(())
        } else {
            Err(ThemeError::NotFound(name.to_string()))
        }
    }

    pub fn next_theme(&mut self) -> &Theme {
        let names: Vec<String> = self.themes.keys().cloned().collect();
        if names.is_empty() {
            return self.active();
        }
        let index = names
            .iter()
            .position(|name| name == &self.active)
            .unwrap_or(0);
        self.active = names[(index + 1) % names.len()].clone();
        self.active()
    }

    pub fn previous_theme(&mut self) -> &Theme {
        let names: Vec<String> = self.themes.keys().cloned().collect();
        if names.is_empty() {
            return self.active();
        }
        let index = names
            .iter()
            .position(|name| name == &self.active)
            .unwrap_or(0);
        self.active = names[(index + names.len() - 1) % names.len()].clone();
        self.active()
    }

    /// Load every `.toml` theme in a directory. Invalid files are reported but
    /// do not prevent valid themes from loading.
    pub fn load_dir(&mut self, directory: impl AsRef<Path>) -> Vec<ThemeError> {
        let directory = directory.as_ref();
        let mut errors = Vec::new();
        let Ok(entries) = fs::read_dir(directory) else {
            return errors;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("toml") {
                continue;
            }
            let text = match fs::read_to_string(&path) {
                Ok(text) => text,
                Err(source) => {
                    errors.push(ThemeError::Io { path, source });
                    continue;
                }
            };
            match Theme::from_toml(&text) {
                Ok(theme) => self.insert(theme),
                Err(source) => errors.push(ThemeError::Parse { path, source }),
            }
        }
        errors
    }

    pub fn active_or_default(&self) -> Theme {
        self.active().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ships_the_reference_palette_family() {
        let manager = ThemeManager::new();
        for name in [
            "Tavryne Midnight",
            "Tavryne Obsidian",
            "Tavryne Cream",
            "Tavryne Mono",
            "Tavryne Oxblood",
            "Tavryne Muara",
            "Tavryne Muara Dark",
            "Tavryne Sky",
            "Tavryne Light",
            "Tavryne Ocean",
        ] {
            let theme = manager
                .get(name)
                .unwrap_or_else(|| panic!("missing {name}"));
            assert!(!theme.meta.note.is_empty(), "{name} has no note");
            for surface in [
                theme.colors.background,
                theme.colors.sidebar,
                theme.colors.editor,
                theme.colors.panel,
                theme.colors.panel2,
            ] {
                let ratio = theme.colors.foreground.contrast_ratio(surface);
                assert!(ratio >= 4.5, "{name}: foreground contrast is {ratio:.2}");
            }
        }
    }

    #[test]
    fn switching_is_instant_and_cyclable() {
        let mut manager = ThemeManager::new();
        manager.set_active("Tavryne Ocean").unwrap();
        assert_eq!(manager.active_name(), "Tavryne Ocean");
        let first = manager.next_theme().meta.name.clone();
        assert_ne!(first, "Tavryne Ocean");
        manager.previous_theme();
        assert_eq!(manager.active_name(), "Tavryne Ocean");
    }

    #[test]
    fn theme_files_inherit_builtin_notes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("obsidian.toml"),
            "[meta]\nname = \"Tavryne Obsidian\"\nauthor = \"Me\"\n[colors]\nbackground = \"#000000\"\n",
        )
        .unwrap();
        let mut manager = ThemeManager::new();
        let errors = manager.load_dir(dir.path());
        assert!(errors.is_empty());
        let theme = manager.get("Tavryne Obsidian").unwrap();
        assert_eq!(theme.colors.background.to_hex(), "#000000");
        assert!(!theme.meta.note.is_empty());
    }

    #[test]
    fn loads_custom_theme_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("custom.toml"),
            "[meta]\nname = \"Custom\"\nauthor = \"Me\"\n[colors]\naccent = \"#112233\"\n",
        )
        .unwrap();
        let mut manager = ThemeManager::new();
        let errors = manager.load_dir(dir.path());
        assert!(errors.is_empty());
        assert_eq!(
            manager.get("Custom").unwrap().colors.accent.to_hex(),
            "#112233"
        );
    }
}
