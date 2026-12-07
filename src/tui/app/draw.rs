//! Drawing the screen.

use std::io::Write;
use std::time::Instant;

use anyhow::Result;
use ratatui::crossterm::cursor::{Hide, MoveTo, Show};
use ratatui::crossterm::queue;
use ratatui::crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate};
use ratatui::{DefaultTerminal, Frame};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};

use super::{App, FlashTone};
use crate::notify::Notifier;
use crate::style::glyphs;
use crate::terminal::TerminalView;
use crate::tui::Mode;
use crate::tui::sidebar::{SidebarFocus, SidebarView, StatusBadge};

impl<N: Notifier> App<N> {
    /// Draws one frame, with the cursor hidden until the frame is complete.
    ///
    /// The cursor is not left to `Frame::set_cursor_position`: ratatui keeps it
    /// visible while writing cells and shows it before moving it back, so it
    /// flickers wherever the last changed cell is (usually a sidebar spinner).
    pub fn render(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        queue!(terminal.backend_mut(), BeginSynchronizedUpdate, Hide)?;
        let mut cursor = None;
        terminal.draw(|f| {
            self.draw(f);
            cursor = self.agent_cursor();
        })?;
        let out = terminal.backend_mut();
        if let Some(at) = cursor {
            queue!(out, MoveTo(at.x, at.y), Show)?;
        }
        queue!(out, EndSynchronizedUpdate)?;
        out.flush()?;
        Ok(())
    }

    /// Where the active agent's own cursor is on screen, while keys go to it.
    fn agent_cursor(&self) -> Option<Position> {
        let agent = self.active_agent().filter(|a| a.is_running() && matches!(self.mode, Mode::Normal))?;
        let screen = agent.screen();
        if screen.scrollback() > 0 || screen.screen().hide_cursor() {
            return None;
        }
        let area = self.layout.pane;
        let (row, col) = screen.screen().cursor_position();
        Some(Position::new(area.x + col, area.y + row)).filter(|&at| area.contains(at))
    }

    fn draw(&mut self, f: &mut Frame) {
        let now = Instant::now();
        let t = &self.theme;
        f.render_widget(Block::new().style(Style::new().bg(t.bg()).fg(t.fg())), f.area());

        if let Some(area) = self.layout.sidebar {
            let rows = self.rows();
            let focus = if matches!(self.mode, Mode::Browse) { SidebarFocus::Browsing } else { SidebarFocus::Passive };
            SidebarView::new(&rows, &self.repos, &self.agents, t)
                .selection(self.cursor.as_ref(), self.active)
                .focus(focus)
                .clock(now, self.started)
                .draw(f, area);
        }
        self.draw_header(f, now);
        self.draw_pane(f);
        self.draw_footer(f);
        if let Mode::Dialog(dialog) = &mut self.mode {
            dialog.draw(f, &self.theme);
        }
    }

    fn draw_header(&self, f: &mut Frame, now: Instant) {
        let t = &self.theme;
        let area = self.layout.header;
        let line = match self.active_agent() {
            Some(agent) => {
                let badge = StatusBadge::new(agent, t, now, self.started);
                Line::from(vec![
                    Span::styled(format!(" {} ", agent.name()), t.bold(t.fg())),
                    Span::styled(format!("{} {} ", glyphs::SEP, agent.kind().title()), t.dimmed()),
                    Span::styled(format!("{} {} ", glyphs::SEP, self.place_label(agent.cwd())), t.s(t.branch())),
                    Span::styled(format!("{} ", glyphs::SEP), t.dimmed()),
                    Span::styled(format!("{} {} {}", badge.glyph(), badge.label(), badge.age()), t.s(badge.color())),
                ])
            }
            None => Line::from(Span::styled(" no agent selected", t.dimmed())),
        };
        f.render_widget(Paragraph::new(line).style(Style::new().bg(t.bg_raised())), area);
    }

    fn draw_pane(&self, f: &mut Frame) {
        let t = &self.theme;
        let area = self.layout.pane;
        let Some(agent) = self.active_agent() else {
            self.draw_welcome(f, area);
            return;
        };
        let copy = match &self.mode {
            Mode::Copy(copy) => Some(*copy),
            Mode::Normal | Mode::Prefix | Mode::Browse | Mode::Dialog(_) => None,
        };
        let view = TerminalView::new(agent.screen(), t.fg(), t.bg()).with_selection(copy.and_then(|c| c.selection()), t.sel());
        f.render_widget(view, area);

        let screen = agent.screen();
        if let Some(copy) = copy {
            let (row, col) = copy.cursor();
            let at = Position::new(area.x + col, area.y + row);
            if area.contains(at) {
                let cell = &mut f.buffer_mut()[at];
                let style = cell.style().add_modifier(Modifier::REVERSED);
                cell.set_style(style);
            }
            if screen.scrollback() > 0 {
                let label = format!(" {} lines up ", screen.scrollback());
                let w = label.chars().count() as u16;
                let badge = Rect { x: area.right().saturating_sub(w), y: area.y, width: w.min(area.width), height: 1 };
                f.render_widget(Paragraph::new(label).style(Style::new().bg(t.accent()).fg(t.bg())), badge);
            }
        }

        if !agent.is_running() {
            let text = if agent.has_started() {
                format!(" {} — {} resume · {} x remove ", agent.status().label(), glyphs::ENTER, self.prefix)
            } else {
                format!(" saved from last run — {} resume · {} x remove ", glyphs::ENTER, self.prefix)
            };
            let w = (text.chars().count() as u16).min(area.width);
            let bar = Rect { x: area.x + (area.width - w) / 2, y: area.bottom().saturating_sub(2), width: w, height: 1 };
            f.render_widget(Paragraph::new(text).style(Style::new().bg(t.accent()).fg(t.bg()).add_modifier(Modifier::BOLD)), bar);
        }
    }

    fn draw_welcome(&self, f: &mut Frame, area: Rect) {
        let t = &self.theme;
        let p = self.prefix.to_string();
        let lines = vec![
            Line::raw(""),
            Line::from(Span::styled("  agents", t.bold(t.accent()))),
            Line::raw(""),
            Line::from(vec![Span::styled("  ", t.text()), t.key(p.clone()), Span::styled(" then ", t.text()), t.key("o"), Span::styled("  open a repo or worktree folder", t.text())]),
            Line::from(vec![Span::styled("  ", t.text()), t.key(p.clone()), Span::styled(" then ", t.text()), t.key("n"), Span::styled("  start Claude Code or Copilot in it", t.text())]),
            Line::from(vec![Span::styled("  ", t.text()), t.key(p.clone()), Span::styled(" then ", t.text()), t.key("w"), Span::styled("  create a worktree for parallel work", t.text())]),
            Line::from(vec![Span::styled("  ", t.text()), t.key(p), Span::styled(" then ", t.text()), t.key("?"), Span::styled("  all keys", t.text())]),
            Line::raw(""),
            Line::from(Span::styled("  Agents keep their own logins; this tool only starts them.", t.dimmed())),
        ];
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
    }

    fn draw_footer(&self, f: &mut Frame) {
        let t = &self.theme;
        let area = self.layout.footer;
        let p = self.prefix.to_string();
        let (chip, hints): (&str, Vec<(&str, &str)>) = match &self.mode {
            Mode::Normal => ("", vec![(p.as_str(), "commands"), ("then ?", "help")]),
            Mode::Prefix => (
                "PREFIX",
                vec![("j/k", "switch"), ("1-9", "jump"), ("a", "waiting"), ("n", "agent"), ("R", "resume"), ("w", "worktree"), ("o", "open"), ("s", "browse"), ("[", "copy"), ("x", "stop"), ("?", "help")],
            ),
            Mode::Browse => ("BROWSE", vec![("j/k", "move"), (glyphs::ENTER, "open/start"), ("n", "agent"), ("R", "resume"), ("w", "worktree"), ("r", "rename"), ("x", "remove"), ("esc", "back")]),
            Mode::Copy(_) => ("COPY", vec![("j/k", "move"), ("PgUp/PgDn", "scroll"), ("v", "select"), ("y", "copy"), ("esc", "back")]),
            Mode::Dialog(_) => ("", Vec::new()),
        };
        let mut spans = Vec::new();
        if !chip.is_empty() {
            spans.push(t.key(chip));
            spans.push(Span::raw(" "));
        }
        spans.extend(t.hints(&hints).spans);
        if let Some(flash) = &self.flash {
            let color = match flash.tone {
                FlashTone::Info => t.ok(),
                FlashTone::Error => t.err(),
            };
            spans.push(Span::raw("   "));
            spans.push(Span::styled(flash.text.clone(), t.s(color)));
        }
        f.render_widget(Paragraph::new(Line::from(spans)).style(Style::new().bg(t.bg())), area);
    }
}
