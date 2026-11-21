//! Translation between egui key events and the toolkit-independent command
//! and terminal key types.

use tavryne_commands::{KeyChord, KeyName};
use tavryne_terminal::{KeyModifiers, TerminalKey};

/// Map an egui key to a command key name.
pub fn key_name(key: egui::Key) -> Option<KeyName> {
    use egui::Key;
    let name = match key {
        Key::ArrowDown => KeyName::Down,
        Key::ArrowLeft => KeyName::Left,
        Key::ArrowRight => KeyName::Right,
        Key::ArrowUp => KeyName::Up,
        Key::Escape => KeyName::Escape,
        Key::Tab => KeyName::Tab,
        Key::Backspace => KeyName::Backspace,
        Key::Enter => KeyName::Enter,
        Key::Space => KeyName::Space,
        Key::Insert => KeyName::Insert,
        Key::Delete => KeyName::Delete,
        Key::Home => KeyName::Home,
        Key::End => KeyName::End,
        Key::PageUp => KeyName::PageUp,
        Key::PageDown => KeyName::PageDown,
        Key::Backtick => KeyName::Backtick,
        Key::F1 => KeyName::F1,
        Key::F2 => KeyName::F2,
        Key::F3 => KeyName::F3,
        Key::F4 => KeyName::F4,
        Key::F5 => KeyName::F5,
        Key::F6 => KeyName::F6,
        Key::F7 => KeyName::F7,
        Key::F8 => KeyName::F8,
        Key::F9 => KeyName::F9,
        Key::F10 => KeyName::F10,
        Key::F11 => KeyName::F11,
        Key::F12 => KeyName::F12,
        other => KeyName::Char(key_char(other)?),
    };
    Some(name)
}

/// The character a key would type on a US layout.
///
/// Letter keys are upper-case because the default keymap uses upper-case
/// characters; punctuation matches the character itself.
pub fn key_char(key: egui::Key) -> Option<char> {
    use egui::Key;
    let ch = match key {
        Key::Num0 => '0',
        Key::Num1 => '1',
        Key::Num2 => '2',
        Key::Num3 => '3',
        Key::Num4 => '4',
        Key::Num5 => '5',
        Key::Num6 => '6',
        Key::Num7 => '7',
        Key::Num8 => '8',
        Key::Num9 => '9',
        Key::A => 'A',
        Key::B => 'B',
        Key::C => 'C',
        Key::D => 'D',
        Key::E => 'E',
        Key::F => 'F',
        Key::G => 'G',
        Key::H => 'H',
        Key::I => 'I',
        Key::J => 'J',
        Key::K => 'K',
        Key::L => 'L',
        Key::M => 'M',
        Key::N => 'N',
        Key::O => 'O',
        Key::P => 'P',
        Key::Q => 'Q',
        Key::R => 'R',
        Key::S => 'S',
        Key::T => 'T',
        Key::U => 'U',
        Key::V => 'V',
        Key::W => 'W',
        Key::X => 'X',
        Key::Y => 'Y',
        Key::Z => 'Z',
        Key::Colon => ':',
        Key::Comma => ',',
        Key::Minus => '-',
        Key::Period => '.',
        Key::Plus => '+',
        Key::Equals => '=',
        Key::Semicolon => ';',
        Key::OpenBracket => '[',
        Key::CloseBracket => ']',
        Key::OpenCurlyBracket => '{',
        Key::CloseCurlyBracket => '}',
        Key::Backslash => '\\',
        Key::Slash => '/',
        Key::Pipe => '|',
        Key::Questionmark => '?',
        Key::Exclamationmark => '!',
        Key::Quote => '\'',
        Key::Space => ' ',
        Key::Backtick => '`',
        _ => return None,
    };
    Some(ch)
}

/// Build a command chord from an egui key press.
pub fn chord(key: egui::Key, modifiers: egui::Modifiers) -> Option<KeyChord> {
    let key = key_name(key)?;
    let mut chord = KeyChord::new(key);
    chord.shift = modifiers.shift;
    chord.alt = modifiers.alt;
    if cfg!(target_os = "macos") {
        chord.ctrl = modifiers.ctrl;
        chord.meta = modifiers.command;
    } else {
        chord.ctrl = modifiers.ctrl || modifiers.command;
        chord.meta = modifiers.mac_cmd;
    }
    Some(chord)
}

/// Whether a chord should be offered to the command keymap before the editor
/// or terminal receives it.
pub fn is_command_chord(chord: KeyChord) -> bool {
    chord.ctrl
        || chord.meta
        || chord.alt
        || matches!(
            chord.key,
            KeyName::F1
                | KeyName::F2
                | KeyName::F3
                | KeyName::F4
                | KeyName::F5
                | KeyName::F6
                | KeyName::F7
                | KeyName::F8
                | KeyName::F9
                | KeyName::F10
                | KeyName::F11
                | KeyName::F12
        )
}

/// Whether a chord is likely to be a shell binding rather than an editor
/// command while the terminal has focus.
///
/// Plain Ctrl+letter combinations are reserved for the shell (`Ctrl+C`,
/// `Ctrl+R`, `Ctrl+W`, …). Application shortcuts in the terminal use
/// Ctrl+Shift, Alt, Cmd, or function keys.
pub fn terminal_shortcut(chord: KeyChord) -> bool {
    if chord.meta || chord.alt {
        return true;
    }
    if matches!(
        chord.key,
        KeyName::F1
            | KeyName::F2
            | KeyName::F3
            | KeyName::F4
            | KeyName::F5
            | KeyName::F6
            | KeyName::F7
            | KeyName::F8
            | KeyName::F9
            | KeyName::F10
            | KeyName::F11
            | KeyName::F12
    ) {
        return true;
    }
    if chord.ctrl && chord.shift {
        return true;
    }
    matches!(
        chord.key,
        KeyName::Tab | KeyName::PageUp | KeyName::PageDown | KeyName::Backtick
    )
}

/// Map an egui key to a terminal key.
pub fn terminal_key(key: egui::Key) -> Option<TerminalKey> {
    use egui::Key;
    let key = match key {
        Key::Enter => TerminalKey::Enter,
        Key::Tab => TerminalKey::Tab,
        Key::Backspace => TerminalKey::Backspace,
        Key::Escape => TerminalKey::Escape,
        Key::ArrowUp => TerminalKey::Up,
        Key::ArrowDown => TerminalKey::Down,
        Key::ArrowLeft => TerminalKey::Left,
        Key::ArrowRight => TerminalKey::Right,
        Key::Home => TerminalKey::Home,
        Key::End => TerminalKey::End,
        Key::PageUp => TerminalKey::PageUp,
        Key::PageDown => TerminalKey::PageDown,
        Key::Delete => TerminalKey::Delete,
        Key::Insert => TerminalKey::Insert,
        Key::F1 => TerminalKey::F(1),
        Key::F2 => TerminalKey::F(2),
        Key::F3 => TerminalKey::F(3),
        Key::F4 => TerminalKey::F(4),
        Key::F5 => TerminalKey::F(5),
        Key::F6 => TerminalKey::F(6),
        Key::F7 => TerminalKey::F(7),
        Key::F8 => TerminalKey::F(8),
        Key::F9 => TerminalKey::F(9),
        Key::F10 => TerminalKey::F(10),
        Key::F11 => TerminalKey::F(11),
        Key::F12 => TerminalKey::F(12),
        other => TerminalKey::Char(key_char(other)?),
    };
    Some(key)
}

/// Convert egui modifiers to terminal modifiers.
pub fn terminal_modifiers(modifiers: egui::Modifiers) -> KeyModifiers {
    KeyModifiers {
        shift: modifiers.shift,
        ctrl: modifiers.ctrl,
        alt: modifiers.alt,
    }
}

/// Render a chord sequence for the pending-shortcut indicator.
pub fn format_sequence(chords: &[KeyChord]) -> String {
    chords
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}
