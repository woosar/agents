//! Placement of dialogs over the screen.

use ratatui::layout::Rect;

/// A `width`×`height` rectangle centered in `area`, shrunk to fit.
pub fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width.saturating_sub(2)).max(1);
    let h = height.min(area.height.saturating_sub(2)).max(1);
    Rect { x: area.x + (area.width.saturating_sub(w)) / 2, y: area.y + (area.height.saturating_sub(h)) / 2, width: w, height: h }
}

/// Keeps `selected` inside a window of `rows` lines starting at `offset`.
pub fn keep_visible(offset: &mut usize, selected: usize, rows: usize) {
    if rows == 0 {
        return;
    }
    if selected < *offset {
        *offset = selected;
    } else if selected >= *offset + rows {
        *offset = selected + 1 - rows;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centers_and_scrolls() {
        assert_eq!(centered(Rect::new(0, 0, 100, 40), 50, 10), Rect::new(25, 15, 50, 10));
        assert_eq!(centered(Rect::new(0, 0, 20, 10), 50, 30).width, 18);
        let mut offset = 0;
        keep_visible(&mut offset, 12, 5);
        assert_eq!(offset, 8);
        keep_visible(&mut offset, 3, 5);
        assert_eq!(offset, 3);
    }
}
