use std::path::PathBuf;

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use super::DialogOutcome;
use super::popup::centered;
use crate::agents::AgentKind;
use crate::fleet::Conversation;
use crate::style::{Theme, glyphs};
use crate::tui::AppCommand;

/// Chooses which agent CLI to start in a worktree, and whether it begins a new
/// conversation or lists the past ones.
#[derive(Debug, Clone, Default)]
pub struct KindPicker {
    cwd: PathBuf,
    place: String,
    selected: usize,
    /// How many agents already run there; more than zero earns a warning.
    neighbours: usize,
    conversation: Conversation,
}

impl KindPicker {
    pub fn new(cwd: PathBuf, place: String, neighbours: usize, conversation: Conversation) -> Self {
        KindPicker { cwd, place, selected: 0, neighbours, conversation }
    }

    pub fn handle_key(&mut self, key: &KeyEvent) -> DialogOutcome {
        let count = AgentKind::ALL.len();
        let start = |kind| DialogOutcome::Run(AppCommand::StartAgent { cwd: self.cwd.clone(), kind, conversation: self.conversation });
        match key.code {
            KeyCode::Esc => DialogOutcome::Close,
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                self.selected = (self.selected + 1) % count;
                DialogOutcome::Stay
            }
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => {
                self.selected = (self.selected + count - 1) % count;
                DialogOutcome::Stay
            }
            KeyCode::Char('r') => {
                self.conversation = match self.conversation {
                    Conversation::New => Conversation::PickPast,
                    Conversation::PickPast => Conversation::New,
                };
                DialogOutcome::Stay
            }
            KeyCode::Char(c @ '1'..='9') => {
                let index = usize::from(c as u8 - b'1');
                AgentKind::ALL.get(index).map_or(DialogOutcome::Stay, |&kind| start(kind))
            }
            KeyCode::Enter => start(AgentKind::ALL[self.selected]),
            _ => DialogOutcome::Stay,
        }
    }

    pub fn draw(&self, f: &mut Frame, t: &Theme) {
        let area = centered(f.area(), 60, 10);
        let (title, action, toggle) = match self.conversation {
            Conversation::New => ("Start an agent in", "start", "past sessions"),
            Conversation::PickPast => ("Resume a session in", "list sessions", "new session"),
        };
        let block = t.modal(format!("{title} {}", self.place), "esc cancel", t.accent());
        let inner = block.inner(area);
        f.render_widget(Clear, area);
        f.render_widget(block, area);
        let w = inner.width as usize;
        let mut lines = vec![Line::raw("")];
        for (i, kind) in AgentKind::ALL.iter().enumerate() {
            let picked = i == self.selected;
            let pointer = if picked { glyphs::POINTER } else { " " };
            let spans = vec![
                Span::styled(format!("{pointer} {} ", i + 1), t.s(t.accent())),
                Span::styled(kind.title(), if picked { t.bold(t.fg()) } else { t.text() }),
                Span::styled(format!("  {}", kind.label()), t.dimmed()),
            ];
            lines.push(t.row(spans, w, picked));
        }
        lines.push(Line::raw(""));
        if self.neighbours > 0 {
            let s = if self.neighbours == 1 { "" } else { "s" };
            lines.push(Line::from(Span::styled(
                format!("{} {} agent{s} already work here and may edit the same files", glyphs::BANG, self.neighbours),
                t.s(t.accent()),
            )));
        } else {
            lines.push(Line::raw(""));
        }
        lines.push(t.hints(&[("j/k", "choose"), (glyphs::ENTER, action), ("r", toggle)]));
        f.render_widget(Paragraph::new(lines), inner);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyModifiers;

    use super::*;

    #[test]
    fn r_switches_between_a_new_and_a_past_conversation() {
        let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        let mut d = KindPicker::default();
        d.handle_key(&key('r'));
        assert!(matches!(d.handle_key(&key('2')), DialogOutcome::Run(AppCommand::StartAgent { kind: AgentKind::Copilot, conversation: Conversation::PickPast, .. })));
        d.handle_key(&key('r'));
        assert!(matches!(d.handle_key(&key('1')), DialogOutcome::Run(AppCommand::StartAgent { kind: AgentKind::Claude, conversation: Conversation::New, .. })));
    }
}
