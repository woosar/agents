//! Turns key presses and pastes into the bytes a terminal program expects.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// How the program wants cursor keys sent (DECCKM).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CursorKeys {
    #[default]
    Normal,
    Application,
}

/// Whether the program asked for bracketed paste.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PasteMode {
    #[default]
    Plain,
    Bracketed,
}

/// The bytes for one key press, or `None` for keys a terminal can't express.
pub fn encode_key(key: &KeyEvent, cursor: CursorKeys) -> Option<Vec<u8>> {
    let m = key.modifiers;
    let ctrl = m.contains(KeyModifiers::CONTROL);
    let alt = m.contains(KeyModifiers::ALT);
    let shift = m.contains(KeyModifiers::SHIFT);
    // Windows reports AltGr as Ctrl+Alt: AltGr+Q is '@' on a German layout and must
    // arrive as plain '@', not as a control code.
    let alt_gr = ctrl && alt;
    // xterm modifier parameter: 1 + shift + 2·alt + 4·ctrl.
    let param = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);

    let bytes = match key.code {
        KeyCode::Char(c) if alt_gr && !c.is_ascii_alphabetic() => utf8(c),
        KeyCode::Char(c) if ctrl => with_alt(alt, vec![control_byte(c)?]),
        KeyCode::Char(c) => with_alt(alt, utf8(c)),
        KeyCode::Null => vec![0],
        KeyCode::Enter if shift || alt => b"\x1b\r".to_vec(),
        KeyCode::Enter => b"\r".to_vec(),
        KeyCode::Tab if shift => b"\x1b[Z".to_vec(),
        KeyCode::Tab => b"\t".to_vec(),
        KeyCode::BackTab => b"\x1b[Z".to_vec(),
        KeyCode::Backspace if ctrl => vec![0x08],
        KeyCode::Backspace => with_alt(alt, vec![0x7f]),
        KeyCode::Esc => vec![0x1b],
        KeyCode::Up => cursor_key(b'A', param, cursor),
        KeyCode::Down => cursor_key(b'B', param, cursor),
        KeyCode::Right => cursor_key(b'C', param, cursor),
        KeyCode::Left => cursor_key(b'D', param, cursor),
        KeyCode::Home => cursor_key(b'H', param, cursor),
        KeyCode::End => cursor_key(b'F', param, cursor),
        KeyCode::Insert => tilde_key(2, param),
        KeyCode::Delete => tilde_key(3, param),
        KeyCode::PageUp => tilde_key(5, param),
        KeyCode::PageDown => tilde_key(6, param),
        KeyCode::F(n @ 1..=4) => ss3_or_csi(b"PQRS"[usize::from(n - 1)], param),
        KeyCode::F(n @ 5..=12) => tilde_key([15, 17, 18, 19, 20, 21, 23, 24][usize::from(n - 5)], param),
        _ => return None,
    };
    Some(bytes)
}

/// Pasted text: line breaks become carriage returns, as real terminals send them,
/// wrapped in paste markers when the program asked for them.
pub fn encode_paste(text: &str, mode: PasteMode) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    match mode {
        PasteMode::Bracketed => format!("\x1b[200~{text}\x1b[201~").into_bytes(),
        PasteMode::Plain => text.into_bytes(),
    }
}

fn utf8(c: char) -> Vec<u8> {
    c.to_string().into_bytes()
}

fn with_alt(alt: bool, mut bytes: Vec<u8>) -> Vec<u8> {
    if alt {
        bytes.insert(0, 0x1b);
    }
    bytes
}

fn control_byte(c: char) -> Option<u8> {
    match c {
        'a'..='z' => Some(c as u8 - b'a' + 1),
        'A'..='Z' => Some(c as u8 - b'A' + 1),
        ' ' | '@' | '2' => Some(0),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '-' | '/' | '7' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    }
}

fn cursor_key(final_byte: u8, param: u8, cursor: CursorKeys) -> Vec<u8> {
    let f = char::from(final_byte);
    match (param, cursor) {
        (1, CursorKeys::Application) => format!("\x1bO{f}").into_bytes(),
        (1, CursorKeys::Normal) => format!("\x1b[{f}").into_bytes(),
        (p, _) => format!("\x1b[1;{p}{f}").into_bytes(),
    }
}

fn tilde_key(code: u8, param: u8) -> Vec<u8> {
    if param == 1 {
        format!("\x1b[{code}~").into_bytes()
    } else {
        format!("\x1b[{code};{param}~").into_bytes()
    }
}

fn ss3_or_csi(final_byte: u8, param: u8) -> Vec<u8> {
    let f = char::from(final_byte);
    if param == 1 {
        format!("\x1bO{f}").into_bytes()
    } else {
        format!("\x1b[1;{param}{f}").into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, m: KeyModifiers) -> Vec<u8> {
        encode_key(&KeyEvent::new(code, m), CursorKeys::Normal).unwrap()
    }

    #[test]
    fn plain_and_control_characters() {
        assert_eq!(key(KeyCode::Char('a'), KeyModifiers::NONE), b"a");
        assert_eq!(key(KeyCode::Char('ä'), KeyModifiers::NONE), "ä".as_bytes());
        assert_eq!(key(KeyCode::Char('c'), KeyModifiers::CONTROL), [3]);
        assert_eq!(key(KeyCode::Char(' '), KeyModifiers::CONTROL), [0]);
        assert_eq!(key(KeyCode::Char('x'), KeyModifiers::ALT), b"\x1bx");
    }

    #[test]
    fn alt_gr_characters_arrive_unchanged() {
        assert_eq!(key(KeyCode::Char('@'), KeyModifiers::CONTROL | KeyModifiers::ALT), b"@");
        assert_eq!(key(KeyCode::Char('\\'), KeyModifiers::CONTROL | KeyModifiers::ALT), b"\\");
    }

    #[test]
    fn navigation_keys_respect_modifiers_and_cursor_mode() {
        assert_eq!(key(KeyCode::Up, KeyModifiers::NONE), b"\x1b[A");
        assert_eq!(key(KeyCode::Right, KeyModifiers::CONTROL), b"\x1b[1;5C");
        assert_eq!(encode_key(&KeyEvent::new(KeyCode::Up, KeyModifiers::NONE), CursorKeys::Application).unwrap(), b"\x1bOA");
        assert_eq!(key(KeyCode::Delete, KeyModifiers::NONE), b"\x1b[3~");
        assert_eq!(key(KeyCode::F(5), KeyModifiers::NONE), b"\x1b[15~");
        assert_eq!(key(KeyCode::Enter, KeyModifiers::SHIFT), b"\x1b\r");
        assert_eq!(key(KeyCode::BackTab, KeyModifiers::SHIFT), b"\x1b[Z");
    }

    #[test]
    fn pastes_normalize_newlines_and_bracket_when_asked() {
        assert_eq!(encode_paste("a\r\nb\nc", PasteMode::Plain), b"a\rb\rc");
        assert_eq!(encode_paste("x", PasteMode::Bracketed), b"\x1b[200~x\x1b[201~");
    }
}
