use chrono::{DateTime, Local};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::style::{Theme, glyphs};
use crate::usage::{Freshness, UsageMeter, UsageReading};

const BAR_WIDTH: usize = 16;
/// From these percentages on, a bar changes its color.
const HIGH: u8 = 70;
const CRITICAL: u8 = 90;

/// Draws the 5-hour and weekly usage with their reset times.
#[derive(Debug, Clone)]
pub struct UsageView<'a> {
    readings: Vec<(&'static str, UsageReading)>,
    theme: &'a Theme,
}

impl<'a> UsageView<'a> {
    pub fn new(meter: &UsageMeter, theme: &'a Theme) -> Self {
        let readings = [("5h", meter.five_hour()), ("week", meter.week())];
        UsageView { readings: readings.into_iter().filter_map(|(name, r)| Some((name, r?))).collect(), theme }
    }

    /// The rows it needs, border included; 0 while nothing is known.
    pub fn height(&self) -> u16 {
        match self.readings.len() as u16 {
            0 => 0,
            count => 2 * count + 2,
        }
    }

    pub fn draw(&self, f: &mut Frame, area: Rect, now: &DateTime<Local>) {
        let block = self.theme.pane("claude usage", "", false);
        let inner = block.inner(area);
        f.render_widget(block, area);
        let lines: Vec<Line> = self.readings.iter().flat_map(|&(name, reading)| self.lines(name, reading, now)).collect();
        f.render_widget(Paragraph::new(lines), inner);
    }

    fn lines(&self, name: &'static str, reading: UsageReading, now: &DateTime<Local>) -> [Line<'a>; 2] {
        let t = self.theme;
        let window = reading.window();
        let (filled, percent, reset) = if window.is_over(now) {
            (0, "-".to_string(), "  has reset".to_string())
        } else {
            (filled_cells(window.percent()), format!("{}%", window.percent()), format!("  resets {}", window.reset_label(now)))
        };
        let (color, text) = match reading.freshness() {
            Freshness::Live => (self.color(window.percent()), t.bold(t.fg())),
            Freshness::Saved => (t.dim(), t.dimmed()),
        };
        let bar = Line::from(vec![
            Span::styled(format!("{name:<5}"), text),
            Span::styled(glyphs::BAR_FULL.repeat(filled), t.s(color)),
            Span::styled(glyphs::BAR_EMPTY.repeat(BAR_WIDTH - filled), t.s(t.border())),
            Span::styled(format!("{percent:>6}"), text),
        ]);
        [bar, Line::from(Span::styled(reset, t.dimmed()))]
    }

    fn color(&self, percent: u8) -> Color {
        match percent {
            CRITICAL.. => self.theme.err(),
            HIGH.. => self.theme.accent(),
            _ => self.theme.ok(),
        }
    }
}

/// Rounded up, so any usage shows.
fn filled_cells(percent: u8) -> usize {
    (usize::from(percent) * BAR_WIDTH).div_ceil(100).min(BAR_WIDTH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_fill_with_usage() {
        assert_eq!([0, 1, 50, 100].map(filled_cells), [0, 1, 8, 16]);
    }
}
