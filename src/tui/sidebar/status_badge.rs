use std::time::{Duration, Instant};

use ratatui::style::Color;

use crate::fleet::Agent;
use crate::status::AgentStatus;
use crate::style::{Theme, glyphs};

/// How an agent's status is drawn: a glyph, its color, a label and for how long.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusBadge {
    glyph: &'static str,
    color: Color,
    label: String,
    age: String,
}

impl StatusBadge {
    pub fn new(agent: &Agent, theme: &Theme, now: Instant, started: Instant) -> Self {
        let age = short_duration(now.duration_since(agent.status_since()));
        let spinner = glyphs::SPINNER[(now.duration_since(started).as_millis() / 150) as usize % glyphs::SPINNER.len()];
        let (glyph, color, label) = match agent.status() {
            AgentStatus::Starting => (glyphs::ELLIPSIS, theme.dim(), "starting".to_string()),
            AgentStatus::Working => (spinner, theme.branch(), "working".to_string()),
            AgentStatus::NeedsInput => (glyphs::BANG, theme.accent(), "needs you".to_string()),
            AgentStatus::Idle => (glyphs::CHECK, theme.ok(), "done".to_string()),
            AgentStatus::Error => (glyphs::CROSS, theme.err(), "error".to_string()),
            AgentStatus::Exited if !agent.has_started() => (glyphs::HOLLOW, theme.dim(), "saved".to_string()),
            AgentStatus::Exited => match agent.exit_code() {
                Some(code) if code != 0 => (glyphs::HOLLOW, theme.err(), format!("exited {code}")),
                Some(_) | None => (glyphs::HOLLOW, theme.dim(), "exited".to_string()),
            },
        };
        StatusBadge { glyph, color, label, age }
    }

    pub fn glyph(&self) -> &'static str {
        self.glyph
    }

    pub fn color(&self) -> Color {
        self.color
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn age(&self) -> &str {
        &self.age
    }
}

/// `12s`, `3m`, `2h`, `4d`.
fn short_duration(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m", s / 60),
        3600..86400 => format!("{}h", s / 3600),
        _ => format!("{}d", s / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_short() {
        assert_eq!(short_duration(Duration::from_secs(5)), "5s");
        assert_eq!(short_duration(Duration::from_secs(185)), "3m");
        assert_eq!(short_duration(Duration::from_secs(7300)), "2h");
        assert_eq!(short_duration(Duration::from_secs(200_000)), "2d");
    }
}
