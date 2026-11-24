//! Central keymap with multi-step chords, customization and conflict detection.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Deserialize;
use thiserror::Error;

use crate::command::{ALL_COMMANDS, Command};
use crate::keybinding::{KeyChord, KeyChordError, Keybinding, parse_sequence};

/// Result of resolving a key sequence against the keymap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyLookup {
    /// The sequence is a complete binding.
    Command(Command),
    /// The sequence is the beginning of a longer binding.
    Prefix,
    /// The sequence is not bound.
    None,
}

impl KeyLookup {
    pub fn command(self) -> Option<Command> {
        match self {
            Self::Command(command) => Some(command),
            _ => None,
        }
    }

    pub fn is_prefix(self) -> bool {
        matches!(self, Self::Prefix)
    }

    pub fn is_bound(self) -> bool {
        !matches!(self, Self::None)
    }
}

/// A shortcut sequence that two different commands want to use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub keys: Vec<KeyChord>,
    pub first: Command,
    pub second: Command,
}

impl Conflict {
    pub fn keys_display(&self) -> String {
        format_keys(&self.keys)
    }
}

impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} is bound to both {} and {}",
            self.keys_display(),
            self.first.id(),
            self.second.id()
        )
    }
}

#[derive(Debug, Error)]
pub enum KeymapError {
    #[error("could not parse keybindings: {0}")]
    Toml(#[from] toml::de::Error),

    #[error("unknown command: {0}")]
    UnknownCommand(String),

    #[error("invalid shortcut \"{input}\": {source}")]
    InvalidShortcut {
        input: String,
        #[source]
        source: KeyChordError,
    },
}

#[derive(Debug, Deserialize)]
struct KeybindingsFile {
    #[serde(default)]
    bindings: Vec<BindingEntry>,
}

#[derive(Debug, Deserialize)]
struct BindingEntry {
    command: String,
    #[serde(default)]
    keys: Option<Keys>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Keys {
    One(String),
    Many(Vec<String>),
}

impl Keys {
    fn parse(&self) -> Result<Vec<KeyChord>, KeyChordError> {
        match self {
            Self::One(text) => parse_sequence(text),
            Self::Many(items) => {
                let mut chords = Vec::new();
                for item in items {
                    chords.extend(parse_sequence(item)?);
                }
                Ok(chords)
            }
        }
    }

    fn source(&self) -> String {
        match self {
            Self::One(text) => text.clone(),
            Self::Many(items) => items.join(" "),
        }
    }
}

/// The keymap maps key sequences to commands.
///
/// Default bindings come from [`Command::default_keys`]; user bindings loaded
/// with [`Keymap::apply_toml`] override defaults. Conflicts between two user
/// bindings are recorded and exposed through [`Keymap::conflicts`].
#[derive(Debug, Clone)]
pub struct Keymap {
    bindings: BTreeMap<Vec<KeyChord>, Command>,
    defaults: BTreeSet<Vec<KeyChord>>,
    conflicts: Vec<Conflict>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self::defaults()
    }
}

impl Keymap {
    /// Build the keymap described by the blueprint.
    pub fn defaults() -> Self {
        let mut keymap = Self {
            bindings: BTreeMap::new(),
            defaults: BTreeSet::new(),
            conflicts: Vec::new(),
        };

        for &command in ALL_COMMANDS {
            for keys in command.default_keys() {
                if keys.is_empty() {
                    continue;
                }
                keymap.defaults.insert(keys.clone());
                // First command wins if two defaults ever collide. The unit
                // tests assert that the shipped defaults do not collide.
                keymap.bindings.entry(keys).or_insert(command);
            }
        }

        keymap
    }

    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    pub fn lookup(&self, keys: &[KeyChord]) -> KeyLookup {
        if let Some(&command) = self.bindings.get(keys) {
            return KeyLookup::Command(command);
        }

        let prefix = if keys.is_empty() {
            !self.bindings.is_empty()
        } else {
            self.bindings
                .keys()
                .any(|binding| binding.len() > keys.len() && binding.starts_with(keys))
        };

        if prefix {
            KeyLookup::Prefix
        } else {
            KeyLookup::None
        }
    }

    /// Bind a user shortcut. Overriding a default is silent; overriding another
    /// user binding records a conflict and the newest binding wins.
    pub fn bind(&mut self, keys: impl IntoIterator<Item = KeyChord>, command: Command) {
        let keys: Vec<KeyChord> = keys.into_iter().collect();
        if keys.is_empty() {
            return;
        }

        if let Some(existing) = self.bindings.get(&keys).copied() {
            if existing != command && !self.defaults.contains(&keys) {
                self.conflicts.push(Conflict {
                    keys: keys.clone(),
                    first: existing,
                    second: command,
                });
            }
        }

        self.defaults.remove(&keys);
        self.bindings.insert(keys, command);
    }

    pub fn bind_keybinding(&mut self, binding: Keybinding) {
        self.bind(binding.keys, binding.command);
    }

    pub fn unbind(&mut self, keys: &[KeyChord]) -> Option<Command> {
        self.defaults.remove(keys);
        self.bindings.remove(keys)
    }

    /// Remove every binding, default or custom, for a command.
    pub fn unbind_command(&mut self, command: Command) {
        let keys: Vec<Vec<KeyChord>> = self
            .bindings
            .iter()
            .filter(|(_, bound)| **bound == command)
            .map(|(keys, _)| keys.clone())
            .collect();
        for keys in keys {
            self.defaults.remove(&keys);
            self.bindings.remove(&keys);
        }
    }

    pub fn chords_for(&self, command: Command) -> Vec<Vec<KeyChord>> {
        self.bindings
            .iter()
            .filter(|(_, bound)| **bound == command)
            .map(|(keys, _)| keys.clone())
            .collect()
    }

    /// Human-readable shortcut for menus, e.g. `Ctrl+Shift+P`.
    pub fn display_for(&self, command: Command) -> Option<String> {
        self.chords_for(command)
            .into_iter()
            .next()
            .map(|keys| format_keys(&keys))
    }

    pub fn bindings(&self) -> impl Iterator<Item = (&[KeyChord], Command)> {
        self.bindings
            .iter()
            .map(|(keys, command)| (keys.as_slice(), *command))
    }

    pub fn is_default(&self, keys: &[KeyChord]) -> bool {
        self.defaults.contains(keys)
    }

    pub fn conflicts(&self) -> &[Conflict] {
        &self.conflicts
    }

    pub fn clear_conflicts(&mut self) {
        self.conflicts.clear();
    }

    /// Apply a `keybindings.toml` document.
    ///
    /// ```toml
    /// [[bindings]]
    /// command = "file.save"
    /// keys = "Ctrl+S"
    ///
    /// [[bindings]]
    /// command = "file.open_folder"
    /// keys = ["Ctrl+K", "Ctrl+O"]
    ///
    /// [[bindings]]
    /// command = "file.open"
    /// keys = []          # remove every binding for the command
    /// ```
    pub fn apply_toml(&mut self, text: &str) -> Result<(), KeymapError> {
        let file: KeybindingsFile = toml::from_str(text)?;
        let mut parsed = Vec::with_capacity(file.bindings.len());

        for entry in file.bindings {
            let command = Command::from_id(&entry.command)
                .ok_or_else(|| KeymapError::UnknownCommand(entry.command.clone()))?;
            let keys = match entry.keys {
                Some(keys) => {
                    Some(
                        keys.parse()
                            .map_err(|source| KeymapError::InvalidShortcut {
                                input: keys.source(),
                                source,
                            })?,
                    )
                }
                None => None,
            };
            parsed.push((command, keys));
        }

        for (command, keys) in parsed {
            match keys {
                Some(keys) if !keys.is_empty() => self.bind(keys, command),
                _ => self.unbind_command(command),
            }
        }

        Ok(())
    }

    pub fn from_toml(text: &str) -> Result<Self, KeymapError> {
        let mut keymap = Self::defaults();
        keymap.apply_toml(text)?;
        Ok(keymap)
    }
}

fn format_keys(keys: &[KeyChord]) -> String {
    keys.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keybinding::primary;

    fn chord(text: &str) -> KeyChord {
        text.parse().unwrap()
    }

    #[test]
    fn defaults_follow_the_plan_table() {
        let keymap = Keymap::defaults();
        let cases = [
            (vec![primary('N')], Command::NewFile),
            (vec![primary('O')], Command::OpenFile),
            (vec![primary('S')], Command::Save),
            (vec![primary('W')], Command::CloseTab),
            (vec![primary('F')], Command::Find),
            (vec![primary('H')], Command::Replace),
            (vec![primary('G')], Command::GoToLine),
            (vec![primary('/')], Command::ToggleComment),
            (vec![chord("Shift+Alt+F")], Command::FormatDocument),
            (vec![chord("Ctrl+`")], Command::ToggleTerminal),
            (vec![chord("Ctrl+J")], Command::TogglePanel),
            (vec![chord("Ctrl+Shift+U")], Command::ShowOutput),
            (vec![chord("Ctrl+F5")], Command::RunFile),
            (vec![primary(',')], Command::OpenSettings),
            (vec![primary('B')], Command::ToggleSidebar),
            (vec![primary('\\')], Command::SplitEditor),
        ];
        for (keys, command) in cases {
            assert_eq!(
                keymap.lookup(&keys),
                KeyLookup::Command(command),
                "{keys:?}"
            );
        }
    }

    #[test]
    fn defaults_contain_no_conflicts() {
        let mut seen = BTreeMap::new();
        for &command in ALL_COMMANDS {
            for keys in command.default_keys() {
                if keys.is_empty() {
                    continue;
                }
                if let Some(previous) = seen.insert(keys.clone(), command) {
                    panic!(
                        "{} is bound to both {} and {}",
                        format_keys(&keys),
                        previous.id(),
                        command.id()
                    );
                }
            }
        }
        assert!(Keymap::defaults().conflicts().is_empty());
    }

    #[test]
    fn lookup_reports_prefixes() {
        let keymap = Keymap::defaults();
        assert_eq!(keymap.lookup(&[primary('K')]), KeyLookup::Prefix);
        assert_eq!(
            keymap.lookup(&[primary('K'), primary('O')]),
            KeyLookup::Command(Command::OpenFolder)
        );
        assert_eq!(
            keymap.lookup(&[primary('K'), primary('X')]),
            KeyLookup::None
        );
        assert_eq!(keymap.lookup(&[]), KeyLookup::Prefix);
    }

    #[test]
    fn user_binding_overrides_default() {
        let mut keymap = Keymap::defaults();
        keymap.bind([primary('S')], Command::SaveAs);
        assert_eq!(
            keymap.lookup(&[primary('S')]),
            KeyLookup::Command(Command::SaveAs)
        );
        assert!(keymap.conflicts().is_empty());
    }

    #[test]
    fn user_conflicts_are_recorded() {
        let mut keymap = Keymap::defaults();
        keymap.bind([chord("Ctrl+Shift+U")], Command::NewFile);
        keymap.bind([chord("Ctrl+Shift+U")], Command::OpenFile);
        assert_eq!(keymap.conflicts().len(), 1);
        let conflict = &keymap.conflicts()[0];
        assert_eq!(conflict.first, Command::NewFile);
        assert_eq!(conflict.second, Command::OpenFile);
        assert_eq!(
            keymap.lookup(&[chord("Ctrl+Shift+U")]),
            KeyLookup::Command(Command::OpenFile)
        );
    }

    #[test]
    fn toml_bindings_override_and_unbind() {
        let mut keymap = Keymap::defaults();
        keymap
            .apply_toml(
                r#"
                [[bindings]]
                command = "file.save"
                keys = "Ctrl+Shift+S"

                [[bindings]]
                command = "file.open_folder"
                keys = ["Ctrl+K", "Ctrl+O"]

                [[bindings]]
                command = "view.toggle_sidebar"
                keys = []
                "#,
            )
            .unwrap();

        assert_eq!(
            keymap.lookup(&[chord("Ctrl+Shift+S")]),
            KeyLookup::Command(Command::Save)
        );
        assert_eq!(
            keymap.lookup(&[chord("Ctrl+K"), chord("Ctrl+O")]),
            KeyLookup::Command(Command::OpenFolder)
        );
        assert_eq!(keymap.lookup(&[primary('B')]), KeyLookup::None);
    }

    #[test]
    fn toml_reports_unknown_commands_and_bad_keys() {
        let mut keymap = Keymap::defaults();
        assert!(matches!(
            keymap.apply_toml("[[bindings]]\ncommand = \"nope\"\nkeys = \"Ctrl+Q\"\n"),
            Err(KeymapError::UnknownCommand(_))
        ));
        assert!(matches!(
            keymap.apply_toml("[[bindings]]\ncommand = \"file.save\"\nkeys = \"Ctrl+Nope\"\n"),
            Err(KeymapError::InvalidShortcut { .. })
        ));
    }

    #[test]
    fn display_for_uses_first_binding() {
        let keymap = Keymap::defaults();
        assert_eq!(
            keymap.display_for(Command::Save),
            Some(primary('S').to_string())
        );
        assert_eq!(keymap.display_for(Command::FormatSelection), None);
    }
}
