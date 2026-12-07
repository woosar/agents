use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::terminal::{PaneSize, Selection, TerminalScreen};

/// What a key in copy mode leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyAction {
    Stay,
    Exit,
    Copy(String),
}

/// Scrolling back through an agent's output and selecting text to copy. The
/// cursor and selection are in view coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CopyMode {
    cursor: (u16, u16),
    anchor: Option<(u16, u16)>,
}

impl CopyMode {
    /// Starts with the cursor at the bottom-left of the view.
    pub fn new(size: PaneSize) -> Self {
        CopyMode { cursor: (size.rows().get() - 1, 0), anchor: None }
    }

    /// Starts a mouse selection at `cell`.
    pub fn selecting_from(cell: (u16, u16)) -> Self {
        CopyMode { cursor: cell, anchor: Some(cell) }
    }

    pub fn drag_to(&mut self, cell: (u16, u16)) {
        self.cursor = cell;
    }

    pub fn selection(&self) -> Option<Selection> {
        self.anchor.map(|a| Selection::new(a, self.cursor))
    }

    /// The selected text, unless nothing (or a single click) is selected.
    pub fn selected_text(&self, screen: &TerminalScreen) -> Option<String> {
        let anchor = self.anchor.filter(|a| *a != self.cursor)?;
        let (start, end) = Selection::new(anchor, self.cursor).ordered();
        let text = screen.text_between(start, end);
        (!text.trim().is_empty()).then_some(text)
    }

    pub fn handle_key(&mut self, key: &KeyEvent, screen: &mut TerminalScreen, size: PaneSize) -> CopyAction {
        let rows = size.rows().get();
        let cols = size.cols().get();
        let page = rows as isize;
        let half = (page / 2).max(1);
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => return CopyAction::Exit,
            KeyCode::Enter | KeyCode::Char('y') => {
                return self.selected_text(screen).map_or(CopyAction::Exit, CopyAction::Copy);
            }
            KeyCode::Char('v') | KeyCode::Char(' ') => {
                self.anchor = match self.anchor {
                    Some(_) => None,
                    None => Some(self.cursor),
                };
            }
            KeyCode::Char('u') if ctrl => screen.scroll_by(half),
            KeyCode::Char('d') if ctrl => screen.scroll_by(-half),
            KeyCode::PageUp | KeyCode::Char('b') => screen.scroll_by(page),
            KeyCode::PageDown | KeyCode::Char('f') => screen.scroll_by(-page),
            KeyCode::Char('g') | KeyCode::Home => screen.scroll_to_top(),
            KeyCode::Char('G') | KeyCode::End => screen.scroll_to_live(),
            KeyCode::Up | KeyCode::Char('k') => {
                if self.cursor.0 == 0 {
                    screen.scroll_by(1);
                } else {
                    self.cursor.0 -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.cursor.0 + 1 >= rows {
                    screen.scroll_by(-1);
                } else {
                    self.cursor.0 += 1;
                }
            }
            KeyCode::Left | KeyCode::Char('h') => self.cursor.1 = self.cursor.1.saturating_sub(1),
            KeyCode::Right | KeyCode::Char('l') => self.cursor.1 = (self.cursor.1 + 1).min(cols - 1),
            KeyCode::Char('0') => self.cursor.1 = 0,
            KeyCode::Char('$') => self.cursor.1 = cols - 1,
            _ => {}
        }
        CopyAction::Stay
    }

    /// The cursor cell, for drawing.
    pub fn cursor(&self) -> (u16, u16) {
        self.cursor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
    }

    #[test]
    fn selects_with_keys_and_copies() {
        let size = PaneSize::new(3, 10);
        let mut screen = TerminalScreen::new(size);
        let _ = screen.process(b"one\r\ntwo\r\nthree");
        let mut m = CopyMode::new(size);
        assert_eq!(m.cursor(), (2, 0));
        m.handle_key(&key('k'), &mut screen, size);
        m.handle_key(&key('v'), &mut screen, size);
        for _ in 0..4 {
            m.handle_key(&key('l'), &mut screen, size);
        }
        m.handle_key(&key('j'), &mut screen, size);
        assert_eq!(m.handle_key(&key('y'), &mut screen, size), CopyAction::Copy("two\nthree".into()));
    }

    #[test]
    fn a_click_without_drag_copies_nothing() {
        let size = PaneSize::new(3, 10);
        let screen = TerminalScreen::new(size);
        assert_eq!(CopyMode::selecting_from((1, 1)).selected_text(&screen), None);
    }
}
