/// Modifier state for a terminal key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl KeyModifiers {
    pub const NONE: Self = Self {
        shift: false,
        ctrl: false,
        alt: false,
    };

    pub fn new(shift: bool, ctrl: bool, alt: bool) -> Self {
        Self { shift, ctrl, alt }
    }

    pub fn any(self) -> bool {
        self.shift || self.ctrl || self.alt
    }
}

/// A key that can be sent to the terminal.
///
/// The UI maps its toolkit's key events onto this enum, which keeps terminal
/// input encoding independent of egui.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalKey {
    Char(char),
    Enter,
    Tab,
    BackTab,
    Backspace,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Delete,
    Insert,
    F(u8),
}

/// The terminal modes that affect input encoding and rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TerminalModes {
    pub application_cursor: bool,
    pub bracketed_paste: bool,
    pub alternate_screen: bool,
}

/// Encode a key press as bytes for the PTY.
///
/// Returns `None` for key combinations that have no standard encoding (for
/// example an unsupported function key).
pub fn encode_key(
    key: TerminalKey,
    modifiers: KeyModifiers,
    modes: TerminalModes,
) -> Option<Vec<u8>> {
    match key {
        TerminalKey::Char(ch) => encode_char(ch, modifiers),
        TerminalKey::Enter => Some(with_alt(modifiers, b"\r".to_vec())),
        TerminalKey::Tab => {
            if modifiers.shift {
                Some(b"\x1b[Z".to_vec())
            } else {
                Some(with_alt(modifiers, b"\t".to_vec()))
            }
        }
        TerminalKey::BackTab => Some(b"\x1b[Z".to_vec()),
        TerminalKey::Backspace => Some(with_alt(modifiers, vec![0x7f])),
        TerminalKey::Escape => Some(vec![0x1b]),
        TerminalKey::Up => Some(cursor_key(b'A', modifiers, modes.application_cursor)),
        TerminalKey::Down => Some(cursor_key(b'B', modifiers, modes.application_cursor)),
        TerminalKey::Right => Some(cursor_key(b'C', modifiers, modes.application_cursor)),
        TerminalKey::Left => Some(cursor_key(b'D', modifiers, modes.application_cursor)),
        TerminalKey::Home => Some(cursor_key(b'H', modifiers, modes.application_cursor)),
        TerminalKey::End => Some(cursor_key(b'F', modifiers, modes.application_cursor)),
        TerminalKey::PageUp => Some(tilde_key(5, modifiers)),
        TerminalKey::PageDown => Some(tilde_key(6, modifiers)),
        TerminalKey::Insert => Some(tilde_key(2, modifiers)),
        TerminalKey::Delete => Some(tilde_key(3, modifiers)),
        TerminalKey::F(number) => function_key(number, modifiers),
    }
}

fn encode_char(ch: char, modifiers: KeyModifiers) -> Option<Vec<u8>> {
    if modifiers.ctrl {
        let byte = match ch {
            'a'..='z' => ch as u8 - b'a' + 1,
            'A'..='Z' => ch as u8 - b'A' + 1,
            '@' | ' ' => 0,
            '[' => 27,
            '\\' => 28,
            ']' => 29,
            '^' => 30,
            '_' => 31,
            '?' => 127,
            _ => return None,
        };
        return Some(with_alt(modifiers, vec![byte]));
    }

    let mut bytes = Vec::with_capacity(5);
    if modifiers.alt {
        bytes.push(0x1b);
    }
    let mut buffer = [0u8; 4];
    bytes.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
    Some(bytes)
}

fn with_alt(modifiers: KeyModifiers, mut bytes: Vec<u8>) -> Vec<u8> {
    if modifiers.alt {
        bytes.insert(0, 0x1b);
    }
    bytes
}

fn modifier_parameter(modifiers: KeyModifiers) -> u8 {
    1 + u8::from(modifiers.shift) + u8::from(modifiers.alt) * 2 + u8::from(modifiers.ctrl) * 4
}

fn cursor_key(letter: u8, modifiers: KeyModifiers, application_cursor: bool) -> Vec<u8> {
    let parameter = modifier_parameter(modifiers);
    if parameter > 1 {
        let mut bytes = format!("\x1b[1;{parameter}").into_bytes();
        bytes.push(letter);
        bytes
    } else if application_cursor {
        vec![0x1b, b'O', letter]
    } else {
        vec![0x1b, b'[', letter]
    }
}

fn tilde_key(number: u8, modifiers: KeyModifiers) -> Vec<u8> {
    let parameter = modifier_parameter(modifiers);
    if parameter > 1 {
        format!("\x1b[{number};{parameter}~").into_bytes()
    } else {
        format!("\x1b[{number}~").into_bytes()
    }
}

fn function_key(number: u8, modifiers: KeyModifiers) -> Option<Vec<u8>> {
    let parameter = modifier_parameter(modifiers);
    match number {
        1..=4 => {
            let letter = b'P' + (number - 1);
            if parameter > 1 {
                let mut bytes = format!("\x1b[1;{parameter}").into_bytes();
                bytes.push(letter);
                Some(bytes)
            } else {
                Some(vec![0x1b, b'O', letter])
            }
        }
        5 => Some(tilde_key(15, modifiers)),
        6 => Some(tilde_key(17, modifiers)),
        7 => Some(tilde_key(18, modifiers)),
        8 => Some(tilde_key(19, modifiers)),
        9 => Some(tilde_key(20, modifiers)),
        10 => Some(tilde_key(21, modifiers)),
        11 => Some(tilde_key(23, modifiers)),
        12 => Some(tilde_key(24, modifiers)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modes() -> TerminalModes {
        TerminalModes::default()
    }

    #[test]
    fn plain_and_unicode_characters_are_utf8() {
        assert_eq!(
            encode_key(TerminalKey::Char('a'), KeyModifiers::NONE, modes()).unwrap(),
            b"a"
        );
        assert_eq!(
            encode_key(TerminalKey::Char('é'), KeyModifiers::NONE, modes()).unwrap(),
            "é".as_bytes()
        );
    }

    #[test]
    fn alt_prefixes_escape() {
        let alt = KeyModifiers {
            alt: true,
            ..KeyModifiers::NONE
        };
        assert_eq!(
            encode_key(TerminalKey::Char('x'), alt, modes()).unwrap(),
            b"\x1bx"
        );
        assert_eq!(
            encode_key(TerminalKey::Enter, alt, modes()).unwrap(),
            b"\x1b\r"
        );
    }

    #[test]
    fn ctrl_maps_letters_to_control_bytes() {
        let ctrl = KeyModifiers {
            ctrl: true,
            ..KeyModifiers::NONE
        };
        assert_eq!(
            encode_key(TerminalKey::Char('c'), ctrl, modes()).unwrap(),
            vec![0x03]
        );
        assert_eq!(
            encode_key(TerminalKey::Char('C'), ctrl, modes()).unwrap(),
            vec![0x03]
        );
        assert_eq!(
            encode_key(TerminalKey::Char('['), ctrl, modes()).unwrap(),
            vec![0x1b]
        );
    }

    #[test]
    fn ctrl_and_alt_combine() {
        let modifiers = KeyModifiers {
            ctrl: true,
            alt: true,
            ..KeyModifiers::NONE
        };
        assert_eq!(
            encode_key(TerminalKey::Char('a'), modifiers, modes()).unwrap(),
            vec![0x1b, 0x01]
        );
    }

    #[test]
    fn arrows_switch_with_application_cursor_mode() {
        assert_eq!(
            encode_key(TerminalKey::Up, KeyModifiers::NONE, modes()).unwrap(),
            b"\x1b[A"
        );
        let application = TerminalModes {
            application_cursor: true,
            ..modes()
        };
        assert_eq!(
            encode_key(TerminalKey::Up, KeyModifiers::NONE, application).unwrap(),
            b"\x1bOA"
        );
    }

    #[test]
    fn modified_arrows_use_csi_parameters() {
        let shift = KeyModifiers {
            shift: true,
            ..KeyModifiers::NONE
        };
        assert_eq!(
            encode_key(TerminalKey::Left, shift, modes()).unwrap(),
            b"\x1b[1;2D"
        );
        let ctrl_alt = KeyModifiers {
            ctrl: true,
            alt: true,
            ..KeyModifiers::NONE
        };
        assert_eq!(
            encode_key(TerminalKey::Right, ctrl_alt, modes()).unwrap(),
            b"\x1b[1;7C"
        );
    }

    #[test]
    fn home_and_end_follow_application_cursor_mode() {
        assert_eq!(
            encode_key(TerminalKey::Home, KeyModifiers::NONE, modes()).unwrap(),
            b"\x1b[H"
        );
        let application = TerminalModes {
            application_cursor: true,
            ..modes()
        };
        assert_eq!(
            encode_key(TerminalKey::End, KeyModifiers::NONE, application).unwrap(),
            b"\x1bOF"
        );
    }

    #[test]
    fn navigation_and_function_keys_use_standard_sequences() {
        assert_eq!(
            encode_key(TerminalKey::PageUp, KeyModifiers::NONE, modes()).unwrap(),
            b"\x1b[5~"
        );
        assert_eq!(
            encode_key(TerminalKey::Delete, KeyModifiers::NONE, modes()).unwrap(),
            b"\x1b[3~"
        );
        assert_eq!(
            encode_key(TerminalKey::F(1), KeyModifiers::NONE, modes()).unwrap(),
            b"\x1bOP"
        );
        assert_eq!(
            encode_key(TerminalKey::F(5), KeyModifiers::NONE, modes()).unwrap(),
            b"\x1b[15~"
        );
        assert_eq!(
            encode_key(TerminalKey::F(12), KeyModifiers::NONE, modes()).unwrap(),
            b"\x1b[24~"
        );
    }

    #[test]
    fn shift_tab_and_backtab_are_identical() {
        let shift = KeyModifiers {
            shift: true,
            ..KeyModifiers::NONE
        };
        assert_eq!(
            encode_key(TerminalKey::Tab, shift, modes()).unwrap(),
            b"\x1b[Z"
        );
        assert_eq!(
            encode_key(TerminalKey::BackTab, KeyModifiers::NONE, modes()).unwrap(),
            b"\x1b[Z"
        );
    }

    #[test]
    fn unsupported_function_keys_return_none() {
        assert!(encode_key(TerminalKey::F(13), KeyModifiers::NONE, modes()).is_none());
    }
}
