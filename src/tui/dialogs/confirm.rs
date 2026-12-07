use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use super::DialogOutcome;
use super::popup::centered;
use crate::style::Theme;
use crate::tui::AppCommand;

/// How a choice is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Normal,
    Danger,
}

/// One answer of a [`Confirm`] dialog: a key, what it says and what it does.
#[derive(Debug, Clone)]
pub struct Choice {
    key: char,
    label: String,
    command: Option<AppCommand>,
    tone: Tone,
}

impl Choice {
    pub fn new(key: char, label: impl Into<String>, command: Option<AppCommand>, tone: Tone) -> Self {
        Choice { key, label: label.into(), command, tone }
    }
}

/// A question with keyed answers; esc always cancels.
#[derive(Debug, Clone)]
pub struct Confirm {
    title: String,
    message: Vec<String>,
    choices: Vec<Choice>,
}

impl Confirm {
    pub fn new(title: impl Into<String>, message: Vec<String>, choices: Vec<Choice>) -> Self {
        Confirm { title: title.into(), message, choices }
    }

    pub fn handle_key(&mut self, key: &KeyEvent) -> DialogOutcome {
        match key.code {
            KeyCode::Esc => DialogOutcome::Close,
            KeyCode::Char(c) => {
                let Some(choice) = self.choices.iter().find(|ch| ch.key.eq_ignore_ascii_case(&c)) else {
                    return DialogOutcome::Stay;
                };
                choice.command.clone().map_or(DialogOutcome::Close, DialogOutcome::Run)
            }
            _ => DialogOutcome::Stay,
        }
    }

    pub fn draw(&self, f: &mut Frame, t: &Theme) {
        let height = self.message.len() as u16 + 6;
        let area = centered(f.area(), 72, height);
        let edge = if self.choices.iter().any(|c| c.tone == Tone::Danger) { t.err() } else { t.accent() };
        let block = t.modal(self.title.as_str(), "esc cancel", edge);
        let inner = block.inner(area);
        f.render_widget(Clear, area);
        f.render_widget(block, area);
        let mut lines: Vec<Line> = vec![Line::raw("")];
        lines.extend(self.message.iter().map(|m| Line::from(Span::styled(m.clone(), t.text()))));
        lines.push(Line::raw(""));
        let mut keys = Vec::new();
        for (i, choice) in self.choices.iter().enumerate() {
            if i > 0 {
                keys.push(Span::raw("   "));
            }
            keys.push(match choice.tone {
                Tone::Normal => t.key(choice.key.to_string()),
                Tone::Danger => t.key_red(choice.key.to_string()),
            });
            keys.push(Span::styled(format!(" {}", choice.label), t.text()));
        }
        lines.push(Line::from(keys));
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
    }
}
