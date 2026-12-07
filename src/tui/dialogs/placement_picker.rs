use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use super::DialogOutcome;
use super::popup::centered;
use crate::agents::AgentId;
use crate::shells::{Placement, SplitDirection};
use crate::style::{Theme, glyphs};
use crate::tui::AppCommand;

const RIGHT: Placement = Placement::Split(SplitDirection::Right);
const BELOW: Placement = Placement::Split(SplitDirection::Below);

/// Chooses where a new terminal goes.
#[derive(Debug, Clone)]
pub struct PlacementPicker {
    agent: AgentId,
    selected: Placement,
}

impl PlacementPicker {
    /// Starts on `current`, so Enter repeats the last choice.
    pub fn new(agent: AgentId, current: Placement) -> Self {
        PlacementPicker { agent, selected: current }
    }

    pub fn handle_key(&mut self, key: &KeyEvent) -> DialogOutcome {
        let open = |placement| DialogOutcome::Run(AppCommand::OpenShell { agent: self.agent, placement });
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => DialogOutcome::Close,
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                self.selected = self.selected.next();
                DialogOutcome::Stay
            }
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => {
                // One back is two forward among three.
                self.selected = self.selected.next().next();
                DialogOutcome::Stay
            }
            KeyCode::Char('1' | 'v') => open(RIGHT),
            KeyCode::Char('2' | 'h') => open(BELOW),
            KeyCode::Char('3' | 'l') => open(Placement::Layered),
            KeyCode::Enter => open(self.selected),
            _ => DialogOutcome::Stay,
        }
    }

    pub fn draw(&self, f: &mut Frame, t: &Theme) {
        let area = centered(f.area(), 60, 9);
        let block = t.modal("Open a terminal", "esc cancel", t.accent());
        let inner = block.inner(area);
        f.render_widget(Clear, area);
        f.render_widget(block, area);
        let mut lines = vec![Line::raw("")];
        for (i, placement) in Placement::ALL.into_iter().enumerate() {
            let picked = placement == self.selected;
            let pointer = if picked { glyphs::POINTER } else { " " };
            let (letter, what) = match placement {
                RIGHT => ("v", "right of the focused pane"),
                BELOW => ("h", "below the focused pane"),
                Placement::Layered => ("l", "one at a time, full size"),
            };
            let spans = vec![
                Span::styled(format!("{pointer} {} {letter} ", i + 1), t.s(t.accent())),
                Span::styled(format!("{:<14}", placement.label()), if picked { t.bold(t.fg()) } else { t.text() }),
                Span::styled(what, t.dimmed()),
            ];
            lines.push(t.row(spans, inner.width as usize, picked));
        }
        lines.push(Line::raw(""));
        lines.push(t.hints(&[("j/k", "choose"), (glyphs::ENTER, "open")]));
        f.render_widget(Paragraph::new(lines), inner);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyModifiers;

    use super::*;

    fn opened(d: &mut PlacementPicker, code: KeyCode) -> Option<Placement> {
        match d.handle_key(&KeyEvent::new(code, KeyModifiers::NONE)) {
            DialogOutcome::Run(AppCommand::OpenShell { placement, .. }) => Some(placement),
            _ => None,
        }
    }

    #[test]
    fn enter_repeats_the_choice_and_keys_pick_another() {
        let mut d = PlacementPicker::new(AgentId::default(), BELOW);
        assert_eq!(opened(&mut d, KeyCode::Enter), Some(BELOW));
        assert_eq!(opened(&mut d, KeyCode::Char('v')), Some(RIGHT));
        assert_eq!(opened(&mut d, KeyCode::Char('3')), Some(Placement::Layered));
        assert_eq!(opened(&mut d, KeyCode::Up), None);
        assert_eq!(opened(&mut d, KeyCode::Enter), Some(RIGHT));
    }
}
