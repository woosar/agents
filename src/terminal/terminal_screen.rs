use ratatui::crossterm::event::KeyEvent;

use super::{CursorKeys, PaneSize, PasteMode, encode_key, encode_paste};

/// Lines of scrollback kept per terminal.
const SCROLLBACK: usize = 10_000;

/// An emulated terminal screen fed with a program's output.
pub struct TerminalScreen {
    parser: vt100::Parser<Responder>,
    size: PaneSize,
}

impl std::fmt::Debug for TerminalScreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalScreen").field("size", &self.parser.screen().size()).finish_non_exhaustive()
    }
}

impl TerminalScreen {
    pub fn new(size: PaneSize) -> Self {
        TerminalScreen { parser: vt100::Parser::new_with_callbacks(size.rows(), size.cols(), SCROLLBACK, Responder::default()), size }
    }

    /// Feeds output into the screen. Returns what the program asked the terminal to
    /// answer (cursor position and device attribute queries), to be written back.
    #[must_use]
    pub fn process(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.parser.process(bytes);
        std::mem::take(&mut self.parser.callbacks_mut().replies)
    }

    pub fn resize(&mut self, size: PaneSize) {
        self.parser.set_size(size.rows(), size.cols());
        self.size = size;
    }

    pub fn size(&self) -> PaneSize {
        self.size
    }

    /// The bytes for a key press in the form the program asked for, or `None`
    /// for keys a terminal can't express.
    pub fn encode_key(&self, key: &KeyEvent) -> Option<Vec<u8>> {
        let cursor = if self.screen().application_cursor() { CursorKeys::Application } else { CursorKeys::Normal };
        encode_key(key, cursor)
    }

    /// Pasted text in the form the program asked for.
    pub fn encode_paste(&self, text: &str) -> Vec<u8> {
        let mode = if self.screen().bracketed_paste() { PasteMode::Bracketed } else { PasteMode::Plain };
        encode_paste(text, mode)
    }

    pub fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    /// Rows currently scrolled back from the live view (0 = live).
    pub fn scrollback(&self) -> usize {
        self.parser.screen().scrollback()
    }

    /// Scrolls the view by `delta` rows; positive goes back in history.
    pub fn scroll_by(&mut self, delta: isize) {
        let target = self.scrollback().saturating_add_signed(delta);
        self.parser.screen_mut().set_scrollback(target);
    }

    pub fn scroll_to_top(&mut self) {
        self.parser.screen_mut().set_scrollback(usize::MAX);
    }

    pub fn scroll_to_live(&mut self) {
        self.parser.screen_mut().set_scrollback(0);
    }

    /// The text between two cells of the current view, inclusive, lines joined with `\n`.
    pub fn text_between(&self, start: (u16, u16), end: (u16, u16)) -> String {
        self.parser.screen().contents_between(start.0, start.1, end.0, end.1.saturating_add(1))
    }
}

/// Collects answers to terminal queries the parser doesn't handle itself.
#[derive(Debug, Clone, Default)]
struct Responder {
    replies: Vec<u8>,
}

impl vt100::Callbacks for Responder {
    fn unhandled_csi(&mut self, screen: &mut vt100::Screen, i1: Option<u8>, _i2: Option<u8>, params: &[&[u16]], c: char) {
        let first = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        match (i1, c, first) {
            // DSR: report cursor position (1-based).
            (None, 'n', 6) => {
                let (row, col) = screen.cursor_position();
                self.replies.extend(format!("\x1b[{};{}R", row + 1, col + 1).into_bytes());
            }
            // DSR: report status "OK".
            (None, 'n', 5) => self.replies.extend(b"\x1b[0n"),
            // Primary device attributes: a VT220-ish terminal.
            (None, 'c', 0) => self.replies.extend(b"\x1b[?62;22c"),
            // Secondary device attributes.
            (Some(b'>'), 'c', 0) => self.replies.extend(b"\x1b[>1;10;0c"),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_cursor_position_queries() {
        let mut t = TerminalScreen::new(PaneSize::new(5, 20));
        let reply = t.process(b"ab\r\ncd\x1b[6n");
        assert_eq!(reply, b"\x1b[2;3R");
        assert!(t.process(b"plain").is_empty());
    }

    #[test]
    fn copies_text_from_the_view() {
        let mut t = TerminalScreen::new(PaneSize::new(3, 10));
        let _ = t.process(b"hello\r\nworld");
        assert_eq!(t.text_between((0, 0), (1, 4)), "hello\nworld");
        assert_eq!(t.text_between((0, 1), (0, 3)), "ell");
    }

    #[test]
    fn scrolls_through_history_and_back() {
        let mut t = TerminalScreen::new(PaneSize::new(2, 10));
        let _ = t.process(b"1\r\n2\r\n3\r\n4");
        t.scroll_by(2);
        assert_eq!(t.scrollback(), 2);
        assert_eq!(t.screen().cell(0, 0).unwrap().contents(), "1");
        t.scroll_to_live();
        assert_eq!(t.scrollback(), 0);
    }
}
