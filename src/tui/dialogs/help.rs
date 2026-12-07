use ratatui::Frame;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use super::DialogOutcome;
use super::popup::centered;
use crate::style::Theme;
use crate::tui::PrefixKey;

const KEYS: &[(&str, &str)] = &[
    ("j / k", "next / previous agent"),
    ("1 … 9", "jump to agent N"),
    ("a", "jump to the agent waiting longest"),
    ("s  tab", "browse the sidebar (repos, worktrees, agents)"),
    ("n", "new agent in the selected worktree"),
    ("R", "resume a past session in the selected worktree"),
    ("w", "new worktree in the selected repo"),
    ("o", "switch repo / worktree / agent (type to filter)"),
    ("O", "open a folder (ctrl-b there browses the drives)"),
    ("r", "rename agent or worktree"),
    ("x", "stop agent / remove worktree / remove repo"),
    ("h", "hand off: agent writes a note, a fresh agent continues"),
    ("[", "scroll back and copy (copy mode)"),
    ("z", "hide or show the sidebar"),
    ("t", "themes"),
    ("q", "quit"),
];

/// The key reference.
#[derive(Debug, Clone, Default)]
pub struct Help {
    prefix: String,
}

impl Help {
    pub fn new(prefix: PrefixKey) -> Self {
        Help { prefix: prefix.to_string() }
    }

    pub fn handle_key(&mut self) -> DialogOutcome {
        DialogOutcome::Close
    }

    pub fn draw(&self, f: &mut Frame, t: &Theme) {
        let area = centered(f.area(), 66, KEYS.len() as u16 + 9);
        let block = t.modal("Keys", "any key closes", t.accent());
        let inner = block.inner(area);
        f.render_widget(Clear, area);
        f.render_widget(block, area);
        let mut lines = vec![
            Line::raw(""),
            Line::from(vec![
                Span::styled("Every key goes to the agent. Press ", t.text()),
                t.key(self.prefix.clone()),
                Span::styled(" first, then:", t.text()),
            ]),
            Line::raw(""),
        ];
        lines.extend(KEYS.iter().map(|(k, what)| Line::from(vec![t.key_dim(format!("{k:^7}")), Span::styled(format!("  {what}"), t.text())])));
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(format!("{} twice sends it to the agent.", self.prefix), t.dimmed())));
        lines.push(Line::from(Span::styled("Mouse: wheel scrolls back, drag copies, click picks an agent.", t.dimmed())));
        f.render_widget(Paragraph::new(lines), inner);
    }
}
