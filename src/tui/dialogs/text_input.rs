use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

/// A single-line editable text field (ported from grove).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextInput {
    value: String,
    /// Cursor position in chars.
    cursor: usize,
}

impl TextInput {
    pub fn new(value: impl Into<String>) -> Self {
        let value = value.into();
        let cursor = value.chars().count();
        TextInput { value, cursor }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set(&mut self, value: impl Into<String>) {
        *self = TextInput::new(value);
    }

    fn byte_at(&self, char_idx: usize) -> usize {
        self.value.char_indices().nth(char_idx).map_or(self.value.len(), |(i, _)| i)
    }

    /// Applies an editing key; returns whether the value changed. Keys it doesn't
    /// use (enter, esc, tab, up/down) change nothing.
    pub fn handle(&mut self, key: &KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt_gr = ctrl && key.modifiers.contains(KeyModifiers::ALT);
        let len = self.value.chars().count();
        match key.code {
            KeyCode::Char('u') if ctrl && !alt_gr => {
                let at = self.byte_at(self.cursor);
                self.value.replace_range(..at, "");
                self.cursor = 0;
                true
            }
            KeyCode::Char('a') if ctrl && !alt_gr => {
                self.cursor = 0;
                false
            }
            KeyCode::Char('e') if ctrl && !alt_gr => {
                self.cursor = len;
                false
            }
            KeyCode::Char(c) if !ctrl || alt_gr => {
                let at = self.byte_at(self.cursor);
                self.value.insert(at, c);
                self.cursor += 1;
                true
            }
            KeyCode::Backspace if self.cursor > 0 => {
                let at = self.byte_at(self.cursor - 1);
                self.value.remove(at);
                self.cursor -= 1;
                true
            }
            KeyCode::Delete if self.cursor < len => {
                let at = self.byte_at(self.cursor);
                self.value.remove(at);
                true
            }
            KeyCode::Left => {
                self.cursor = self.cursor.saturating_sub(1);
                false
            }
            KeyCode::Right => {
                self.cursor = (self.cursor + 1).min(len);
                false
            }
            KeyCode::Home => {
                self.cursor = 0;
                false
            }
            KeyCode::End => {
                self.cursor = len;
                false
            }
            _ => false,
        }
    }

    /// Inserts pasted text at the cursor (line breaks dropped).
    pub fn paste(&mut self, text: &str) {
        for c in text.chars().filter(|c| !c.is_control()) {
            let at = self.byte_at(self.cursor);
            self.value.insert(at, c);
            self.cursor += 1;
        }
    }

    /// The value with a block cursor when focused.
    pub fn line<'a>(&self, style: Style, focused: bool) -> Line<'a> {
        if !focused {
            return Line::from(Span::styled(self.value.clone(), style));
        }
        let at = self.byte_at(self.cursor);
        let (before, rest) = self.value.split_at(at);
        let mut chars = rest.chars();
        let under = chars.next().map_or_else(|| " ".to_string(), |c| c.to_string());
        Line::from(vec![
            Span::styled(before.to_string(), style),
            Span::styled(under, style.add_modifier(Modifier::REVERSED)),
            Span::styled(chars.as_str().to_string(), style),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(input: &mut TextInput, code: KeyCode, m: KeyModifiers) -> bool {
        input.handle(&KeyEvent::new(code, m))
    }

    #[test]
    fn edits_at_the_cursor() {
        let mut t = TextInput::new("ac");
        press(&mut t, KeyCode::Left, KeyModifiers::NONE);
        assert!(press(&mut t, KeyCode::Char('b'), KeyModifiers::NONE));
        assert_eq!(t.value(), "abc");
        assert!(press(&mut t, KeyCode::Char('@'), KeyModifiers::CONTROL | KeyModifiers::ALT), "AltGr characters type");
        assert_eq!(t.value(), "ab@c");
        assert!(press(&mut t, KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(t.value(), "c");
        t.paste("x\ny");
        assert_eq!(t.value(), "xyc");
    }
}
