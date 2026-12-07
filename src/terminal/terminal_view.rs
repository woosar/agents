use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Widget;

use super::{Selection, TerminalScreen};

/// Draws a [`TerminalScreen`] cell by cell. The program's default colors become
/// the theme's foreground and background, so agents blend into the UI.
#[derive(Debug, Clone, Copy)]
pub struct TerminalView<'a> {
    screen: &'a TerminalScreen,
    fg: Color,
    bg: Color,
    selection: Option<Selection>,
    selection_bg: Color,
}

impl<'a> TerminalView<'a> {
    pub fn new(screen: &'a TerminalScreen, fg: Color, bg: Color) -> Self {
        TerminalView { screen, fg, bg, selection: None, selection_bg: Color::Reset }
    }

    #[must_use]
    pub fn with_selection(mut self, selection: Option<Selection>, background: Color) -> Self {
        self.selection = selection;
        self.selection_bg = background;
        self
    }
}

impl Widget for TerminalView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let screen = self.screen.screen();
        for row in 0..area.height {
            for col in 0..area.width {
                let target = &mut buf[(area.x + col, area.y + row)];
                let Some(cell) = screen.cell(row, col) else {
                    target.set_symbol(" ").set_style(Style::new().fg(self.fg).bg(self.bg));
                    continue;
                };
                // ratatui skips the cell after a wide character by itself.
                if cell.is_wide_continuation() {
                    continue;
                }
                let mut fg = convert(cell.fgcolor(), self.fg);
                let mut bg = convert(cell.bgcolor(), self.bg);
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if self.selection.is_some_and(|s| s.contains(row, col)) {
                    bg = self.selection_bg;
                }
                let mut style = Style::new().fg(fg).bg(bg);
                if cell.bold() {
                    style = style.add_modifier(Modifier::BOLD);
                }
                if cell.dim() {
                    style = style.add_modifier(Modifier::DIM);
                }
                if cell.italic() {
                    style = style.add_modifier(Modifier::ITALIC);
                }
                if cell.underline() {
                    style = style.add_modifier(Modifier::UNDERLINED);
                }
                let symbol = if cell.has_contents() { cell.contents() } else { " " };
                target.set_symbol(symbol).set_style(style);
            }
        }
    }
}

fn convert(color: vt100::Color, default: Color) -> Color {
    match color {
        vt100::Color::Default => default,
        vt100::Color::Idx(i) => Color::Indexed(i),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::PaneSize;

    #[test]
    fn renders_text_with_theme_defaults_and_program_colors() {
        let mut screen = TerminalScreen::new(PaneSize::new(2, 6));
        let _ = screen.process(b"hi \x1b[31mred");
        let area = Rect::new(0, 0, 6, 2);
        let mut buf = Buffer::empty(area);
        TerminalView::new(&screen, Color::White, Color::Black).render(area, &mut buf);
        assert_eq!(buf[(0, 0)].symbol(), "h");
        assert_eq!(buf[(0, 0)].fg, Color::White);
        assert_eq!(buf[(3, 0)].symbol(), "r");
        assert_eq!(buf[(3, 0)].fg, Color::Indexed(1));
        assert_eq!(buf[(0, 1)].bg, Color::Black);
    }
}
