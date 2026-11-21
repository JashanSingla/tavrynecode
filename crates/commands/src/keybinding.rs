//! Key chords and shortcut parsing.
//!
//! A [`KeyChord`] is a single key press with modifiers. Multi-step shortcuts
//! such as `Ctrl+K, Ctrl+O` are represented as a `Vec<KeyChord>` and resolved
//! by the [`crate::Keymap`].

use std::fmt;
use std::str::FromStr;

use thiserror::Error;

use crate::command::Command;

/// A physical key, independent of the platform keyboard layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KeyName {
    Char(char),
    Enter,
    Tab,
    Backspace,
    Delete,
    Escape,
    Space,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Backtick,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

impl KeyName {
    pub fn from_name(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        let key = match lower.as_str() {
            "enter" | "return" => Self::Enter,
            "tab" => Self::Tab,
            "backspace" | "bksp" => Self::Backspace,
            "delete" | "del" => Self::Delete,
            "escape" | "esc" => Self::Escape,
            "space" | "spacebar" => Self::Space,
            "up" | "arrowup" => Self::Up,
            "down" | "arrowdown" => Self::Down,
            "left" | "arrowleft" => Self::Left,
            "right" | "arrowright" => Self::Right,
            "home" => Self::Home,
            "end" => Self::End,
            "pageup" | "page_up" | "pgup" => Self::PageUp,
            "pagedown" | "page_down" | "pgdn" => Self::PageDown,
            "insert" | "ins" => Self::Insert,
            "backtick" | "grave" | "`" => Self::Backtick,
            "f1" => Self::F1,
            "f2" => Self::F2,
            "f3" => Self::F3,
            "f4" => Self::F4,
            "f5" => Self::F5,
            "f6" => Self::F6,
            "f7" => Self::F7,
            "f8" => Self::F8,
            "f9" => Self::F9,
            "f10" => Self::F10,
            "f11" => Self::F11,
            "f12" => Self::F12,
            _ => {
                let mut chars = name.chars();
                let first = chars.next()?;
                if chars.next().is_none() {
                    Self::Char(first)
                } else {
                    return None;
                }
            }
        };
        Some(key)
    }

    pub fn label(self) -> String {
        match self {
            Self::Char(' ') => "Space".to_string(),
            Self::Char(ch) => ch.to_string(),
            Self::Enter => "Enter".to_string(),
            Self::Tab => "Tab".to_string(),
            Self::Backspace => "Backspace".to_string(),
            Self::Delete => "Delete".to_string(),
            Self::Escape => "Escape".to_string(),
            Self::Space => "Space".to_string(),
            Self::Up => "Up".to_string(),
            Self::Down => "Down".to_string(),
            Self::Left => "Left".to_string(),
            Self::Right => "Right".to_string(),
            Self::Home => "Home".to_string(),
            Self::End => "End".to_string(),
            Self::PageUp => "PageUp".to_string(),
            Self::PageDown => "PageDown".to_string(),
            Self::Insert => "Insert".to_string(),
            Self::Backtick => "`".to_string(),
            Self::F1 => "F1".to_string(),
            Self::F2 => "F2".to_string(),
            Self::F3 => "F3".to_string(),
            Self::F4 => "F4".to_string(),
            Self::F5 => "F5".to_string(),
            Self::F6 => "F6".to_string(),
            Self::F7 => "F7".to_string(),
            Self::F8 => "F8".to_string(),
            Self::F9 => "F9".to_string(),
            Self::F10 => "F10".to_string(),
            Self::F11 => "F11".to_string(),
            Self::F12 => "F12".to_string(),
        }
    }
}

impl fmt::Display for KeyName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

/// A key press with modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyChord {
    pub key: KeyName,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
}

impl KeyChord {
    pub const fn new(key: KeyName) -> Self {
        Self {
            key,
            ctrl: false,
            shift: false,
            alt: false,
            meta: false,
        }
    }

    pub const fn with_key(mut self, key: KeyName) -> Self {
        self.key = key;
        self
    }

    pub const fn ctrl(mut self) -> Self {
        self.ctrl = true;
        self
    }

    pub const fn shift(mut self) -> Self {
        self.shift = true;
        self
    }

    pub const fn alt(mut self) -> Self {
        self.alt = true;
        self
    }

    pub const fn meta(mut self) -> Self {
        self.meta = true;
        self
    }

    pub const fn with_ctrl(mut self, enabled: bool) -> Self {
        self.ctrl = enabled;
        self
    }

    pub const fn with_shift(mut self, enabled: bool) -> Self {
        self.shift = enabled;
        self
    }

    pub const fn with_alt(mut self, enabled: bool) -> Self {
        self.alt = enabled;
        self
    }

    pub const fn with_meta(mut self, enabled: bool) -> Self {
        self.meta = enabled;
        self
    }

    /// True when the chord has no modifier keys.
    pub const fn is_plain(&self) -> bool {
        !self.ctrl && !self.shift && !self.alt && !self.meta
    }

    /// The platform's primary modifier: Command on macOS, Control elsewhere.
    pub fn primary(key: KeyName) -> Self {
        if cfg!(target_os = "macos") {
            Self::new(key).meta()
        } else {
            Self::new(key).ctrl()
        }
    }

    pub fn primary_shift(key: KeyName) -> Self {
        Self::primary(key).shift()
    }

    pub fn primary_alt(key: KeyName) -> Self {
        Self::primary(key).alt()
    }
}

impl fmt::Display for KeyChord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        let mut modifier = |name: &str, f: &mut fmt::Formatter<'_>| -> fmt::Result {
            if !first {
                f.write_str("+")?;
            }
            first = false;
            f.write_str(name)
        };

        if self.ctrl {
            modifier("Ctrl", f)?;
        }
        if self.shift {
            modifier("Shift", f)?;
        }
        if self.alt {
            modifier(
                if cfg!(target_os = "macos") {
                    "Option"
                } else {
                    "Alt"
                },
                f,
            )?;
        }
        if self.meta {
            modifier(
                if cfg!(target_os = "macos") {
                    "Cmd"
                } else {
                    "Meta"
                },
                f,
            )?;
        }

        if !first {
            f.write_str("+")?;
        }
        write!(f, "{}", self.key)
    }
}

impl FromStr for KeyChord {
    type Err = KeyChordError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let parts = split_chord(input);
        if parts.is_empty() {
            return Err(KeyChordError::Empty);
        }

        let mut chord = KeyChord::new(KeyName::Space);
        let mut key: Option<KeyName> = None;

        for part in parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => chord.ctrl = true,
                "shift" => chord.shift = true,
                "alt" | "option" | "opt" => chord.alt = true,
                "meta" | "cmd" | "command" | "super" | "win" => chord.meta = true,
                "primary" | "cmdorctrl" | "mod" => {
                    if cfg!(target_os = "macos") {
                        chord.meta = true;
                    } else {
                        chord.ctrl = true;
                    }
                }
                _ => {
                    let parsed = KeyName::from_name(&part)
                        .ok_or_else(|| KeyChordError::UnknownKey(part.clone()))?;
                    if key.replace(parsed).is_some() {
                        return Err(KeyChordError::MultipleKeys(input.to_string()));
                    }
                }
            }
        }

        chord.key = key.ok_or_else(|| KeyChordError::MissingKey(input.to_string()))?;
        Ok(chord)
    }
}

/// Split a chord string on `+`, treating a doubled `+` as a literal plus key.
fn split_chord(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    for ch in input.chars() {
        if ch == '+' {
            if current.is_empty() {
                parts.push("+".to_string());
            } else {
                parts.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

/// Parse a whitespace-separated sequence of chords, e.g. `Ctrl+K Ctrl+O`.
pub fn parse_sequence(input: &str) -> Result<Vec<KeyChord>, KeyChordError> {
    input.split_whitespace().map(KeyChord::from_str).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum KeyChordError {
    #[error("empty shortcut")]
    Empty,
    #[error("unknown key: {0}")]
    UnknownKey(String),
    #[error("shortcut has more than one key: {0}")]
    MultipleKeys(String),
    #[error("shortcut has no key: {0}")]
    MissingKey(String),
}

/// One command bound to one shortcut sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keybinding {
    pub command: Command,
    pub keys: Vec<KeyChord>,
}

impl Keybinding {
    pub fn new(command: Command, keys: impl IntoIterator<Item = KeyChord>) -> Self {
        Self {
            command,
            keys: keys.into_iter().collect(),
        }
    }

    pub fn single(command: Command, chord: KeyChord) -> Self {
        Self {
            command,
            keys: vec![chord],
        }
    }

    pub fn parse(command: Command, keys: &str) -> Result<Self, KeyChordError> {
        Ok(Self {
            command,
            keys: parse_sequence(keys)?,
        })
    }

    pub fn keys_display(&self) -> String {
        self.keys
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl fmt::Display for Keybinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} = {}", self.command.id(), self.keys_display())
    }
}

/// Primary-modifier shortcuts used by the default keymap.
pub fn primary(key: char) -> KeyChord {
    KeyChord::primary(KeyName::Char(key))
}

pub fn primary_shift(key: char) -> KeyChord {
    KeyChord::primary_shift(KeyName::Char(key))
}

pub fn primary_alt(key: char) -> KeyChord {
    KeyChord::primary_alt(KeyName::Char(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_modified_chords() {
        assert_eq!(
            "a".parse::<KeyChord>().unwrap(),
            KeyChord::new(KeyName::Char('a'))
        );
        assert_eq!(
            "Ctrl+Shift+P".parse::<KeyChord>().unwrap(),
            KeyChord::new(KeyName::Char('P')).ctrl().shift()
        );
        assert_eq!(
            "Shift+Alt+F".parse::<KeyChord>().unwrap(),
            KeyChord::new(KeyName::Char('F')).shift().alt()
        );
        assert_eq!(
            "Ctrl+F5".parse::<KeyChord>().unwrap(),
            KeyChord::new(KeyName::F5).ctrl()
        );
        assert_eq!(
            "Ctrl+`".parse::<KeyChord>().unwrap(),
            KeyChord::new(KeyName::Backtick).ctrl()
        );
    }

    #[test]
    fn parses_literal_plus_key() {
        assert_eq!(
            "Ctrl++".parse::<KeyChord>().unwrap(),
            KeyChord::new(KeyName::Char('+')).ctrl()
        );
        assert_eq!(
            "+".parse::<KeyChord>().unwrap(),
            KeyChord::new(KeyName::Char('+'))
        );
    }

    #[test]
    fn parses_cmdorctrl() {
        let chord = "CmdOrCtrl+S".parse::<KeyChord>().unwrap();
        if cfg!(target_os = "macos") {
            assert!(chord.meta);
            assert!(!chord.ctrl);
        } else {
            assert!(chord.ctrl);
            assert!(!chord.meta);
        }
    }

    #[test]
    fn display_round_trips() {
        for text in ["Ctrl+S", "Ctrl+Shift+P", "Shift+Alt+F", "Ctrl+`", "F5"] {
            let chord = text.parse::<KeyChord>().unwrap();
            assert_eq!(chord.to_string().parse::<KeyChord>().unwrap(), chord);
        }
    }

    #[test]
    fn parses_sequences() {
        let sequence = parse_sequence("Ctrl+K Ctrl+O").unwrap();
        assert_eq!(sequence.len(), 2);
        assert_eq!(sequence[0], "Ctrl+K".parse::<KeyChord>().unwrap());
        assert_eq!(sequence[1], "Ctrl+O".parse::<KeyChord>().unwrap());
    }

    #[test]
    fn rejects_invalid_chords() {
        assert!("".parse::<KeyChord>().is_err());
        assert!("Ctrl+Shift".parse::<KeyChord>().is_err());
        assert!("Ctrl+A+B".parse::<KeyChord>().is_err());
        assert!("Ctrl+NotAKey".parse::<KeyChord>().is_err());
    }

    #[test]
    fn keybinding_display_lists_sequence() {
        let binding = Keybinding::parse(Command::OpenFolder, "Ctrl+K Ctrl+O").unwrap();
        assert_eq!(binding.keys_display(), "Ctrl+K Ctrl+O");
        assert_eq!(binding.to_string(), "file.open_folder = Ctrl+K Ctrl+O");
    }
}
