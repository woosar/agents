use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use super::DialogOutcome;
use super::popup::{centered, keep_visible};
use crate::style::{Palette, Theme, Variant, glyphs};
use crate::tui::AppCommand;

/// Every color scheme, grouped dark/light. Moving previews the scheme on the
/// whole screen; ⏎ keeps it, esc goes back (adapted from grove's Themes screen).
#[derive(Debug, Clone)]
pub struct ThemePicker {
    original: &'static Palette,
    selected: usize,
    offset: usize,
}

impl ThemePicker {
    pub fn new(current: &'static Palette) -> Self {
        let selected = Palette::ALL.iter().position(|p| p == current).unwrap_or(0);
        ThemePicker { original: current, selected, offset: 0 }
    }

    pub fn handle_key(&mut self, key: &KeyEvent) -> DialogOutcome {
        let n = Palette::ALL.len();
        let moved = match key.code {
            KeyCode::Esc => return DialogOutcome::Run(AppCommand::PreviewTheme(self.original)),
            KeyCode::Enter => return DialogOutcome::Run(AppCommand::SetTheme(&Palette::ALL[self.selected])),
            KeyCode::Down | KeyCode::Char('j') => (self.selected + 1) % n,
            KeyCode::Up | KeyCode::Char('k') => (self.selected + n - 1) % n,
            KeyCode::Char('g') | KeyCode::Home => 0,
            KeyCode::Char('G') | KeyCode::End => n - 1,
            _ => return DialogOutcome::Stay,
        };
        self.selected = moved;
        DialogOutcome::RunAndStay(AppCommand::PreviewTheme(&Palette::ALL[self.selected]))
    }

    pub fn draw(&mut self, f: &mut Frame, t: &Theme) {
        let area = centered(f.area(), 46, 30);
        let block = t.modal(format!("Themes {} {}", glyphs::SEP, Palette::ALL.len()), "esc back", t.accent());
        let inner = block.inner(area);
        f.render_widget(Clear, area);
        f.render_widget(block, area);
        let w = inner.width as usize;

        let mut lines: Vec<Line> = Vec::new();
        let mut selected_line = 0;
        let mut group = None;
        for (i, p) in Palette::ALL.iter().enumerate() {
            if group != Some(p.variant()) {
                if group.is_some() {
                    lines.push(Line::raw(""));
                }
                let label = match p.variant() {
                    Variant::Dark => "Dark",
                    Variant::Light => "Light",
                };
                lines.push(Line::from(Span::styled(label, t.dimmed())));
                group = Some(p.variant());
            }
            let selected = i == self.selected;
            if selected {
                selected_line = lines.len();
            }
            let saved = p == self.original;
            let mark = if saved {
                glyphs::CHECK
            } else if selected {
                glyphs::POINTER
            } else {
                " "
            };
            let mut spans = vec![
                Span::styled(format!("{mark} "), t.s(if saved { t.ok() } else { t.accent() })),
                Span::styled(format!("{:<width$}", p.name(), width = w.saturating_sub(18)), t.text()),
            ];
            spans.extend(swatches(p, t));
            lines.push(t.row(spans, w, selected));
        }
        let h = inner.height.saturating_sub(1) as usize;
        keep_visible(&mut self.offset, selected_line, h);
        let mut lines: Vec<Line> = lines.into_iter().skip(self.offset).take(h).collect();
        lines.push(t.hints(&[("j/k", "preview"), (glyphs::ENTER, "keep")]));
        f.render_widget(Paragraph::new(lines), inner);
    }
}

/// Colored blocks for the scheme's main colors, on its own background.
fn swatches(p: &Palette, t: &Theme) -> Vec<Span<'static>> {
    let depth = t.depth();
    let bg = depth.color(p.bg());
    let mut out = vec![Span::styled(" ", Style::new().bg(bg))];
    for c in [p.accent(), p.branch(), p.tag(), p.ok(), p.err(), p.fg()] {
        out.push(Span::styled("██", Style::new().fg(depth.color(c)).bg(bg)));
    }
    out.push(Span::styled(" ", Style::new().bg(bg)));
    out
}
