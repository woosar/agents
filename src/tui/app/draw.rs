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
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use super::{App, FlashTone};
use crate::fleet::Agent;
use crate::notify::Notifier;
use crate::shells::{Arrangement, PaneArea, PaneId, PaneView};
use crate::style::glyphs;
use crate::terminal::TerminalView;
use crate::tui::Mode;
use crate::tui::sidebar::{SidebarFocus, SidebarView, StatusBadge, UsageView};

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
            cursor = self.pane_cursor();
        })?;
        let out = terminal.backend_mut();
        if let Some(at) = cursor {
            queue!(out, MoveTo(at.x, at.y), Show)?;
        }
        queue!(out, EndSynchronizedUpdate)?;
        out.flush()?;
        Ok(())
    }

    /// Where the focused program's own cursor is on screen, while keys go to it.
    fn pane_cursor(&self) -> Option<Position> {
        let takes_keys = |a: &&Agent| a.is_running() || a.shells().focused().is_some();
        let agent = self.active_agent().filter(takes_keys).filter(|_| matches!(self.mode, Mode::Normal))?;
        let screen = agent.focused_screen();
        if screen.scrollback() > 0 || screen.screen().hide_cursor() {
            return None;
        }
        let area = self.focused_area()?;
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
        if let Some(area) = self.layout.usage {
            UsageView::new(&self.usage, t).draw(f, area, &chrono::Local::now());
        }
        self.draw_header(f, now);
        self.draw_panes(f);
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

    /// The active agent and the terminals next to it.
    fn draw_panes(&self, f: &mut Frame) {
        let Some(agent) = self.active_agent() else {
            return self.draw_welcome(f, self.layout.pane);
        };
        let arrangement = agent.shells().arrange(self.layout.pane);
        for pane in arrangement.visible(agent.shells().focus()) {
            self.draw_pane_title(f, agent, &arrangement, pane);
            self.draw_pane(f, agent, pane);
        }
    }

    /// The row above a pane: its name when split, a tab per pane when layered.
    /// Also draws the line to the pane on its left.
    fn draw_pane_title(&self, f: &mut Frame, agent: &Agent, arrangement: &Arrangement, pane: &PaneArea) {
        let Some(title) = pane.title() else {
            return;
        };
        let t = &self.theme;
        let named = match arrangement.view() {
            PaneView::Layered => arrangement.panes(),
            PaneView::Split => std::slice::from_ref(pane),
        };
        let tabs: Vec<Span> = named
            .iter()
            .map(|p| {
                let focused = p.id() == agent.shells().focus();
                let style = if focused { Style::new().bg(t.accent()).fg(t.bg()).add_modifier(Modifier::BOLD) } else { t.dimmed() };
                Span::styled(format!(" {} ", pane_name(agent, arrangement, p.id())), style)
            })
            .collect();
        f.render_widget(Paragraph::new(Line::from(tabs)).style(Style::new().bg(t.bg_raised())), title);
        if title.x > self.layout.pane.x {
            let line = Rect { x: title.x - 1, width: 1, height: title.height + pane.body().height, ..title };
            f.render_widget(Block::new().borders(Borders::LEFT).border_style(t.s(t.border())), line);
        }
    }

    fn draw_pane(&self, f: &mut Frame, agent: &Agent, pane: &PaneArea) {
        let t = &self.theme;
        let area = pane.body();
        let focused = pane.id() == agent.shells().focus();
        let screen = match pane.id() {
            PaneId::Agent => agent.screen(),
            PaneId::Shell(id) => match agent.shells().iter().find(|s| s.id() == id) {
                Some(shell) => shell.screen(),
                None => return,
            },
        };
        let copy = match &self.mode {
            Mode::Copy(copy) if focused => Some(*copy),
            Mode::Copy(_) | Mode::Normal | Mode::Prefix | Mode::Browse | Mode::Dialog(_) => None,
        };
        let view = TerminalView::new(screen, t.fg(), t.bg()).with_selection(copy.and_then(|c| c.selection()), t.sel());
        f.render_widget(view, area);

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

        if pane.id() == PaneId::Agent && !agent.is_running() {
            let text = if !focused {
                " not running ".to_string()
            } else if agent.has_started() {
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
            Line::from(vec![Span::styled("  ", t.text()), t.key(p.clone()), Span::styled(" then ", t.text()), t.key("o"), Span::styled("  open a folder, repo or worktree", t.text())]),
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
            Mode::Normal => ("", vec![(p.as_str(), "commands"), ("then t", "terminal"), ("then ?", "help")]),
            Mode::Prefix => (
                "PREFIX",
                vec![("j/k", "switch"), ("1-9", "jump"), ("a", "waiting"), ("t", "terminal"), ("0", "pane"), ("n", "agent"), ("R", "resume"), ("w", "worktree"), ("o", "open"), ("s", "browse"), ("[", "copy"), ("x", "stop"), ("?", "help")],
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

/// `claude` for the agent, `2 zsh` for its second terminal on screen.
fn pane_name(agent: &Agent, arrangement: &Arrangement, pane: PaneId) -> String {
    // The agent is pane 0, so a terminal's index is its number.
    let number = arrangement.panes().iter().position(|p| p.id() == pane).unwrap_or(0);
    let shell = agent.shells().iter().find(|s| PaneId::Shell(s.id()) == pane);
    shell.map_or_else(|| agent.name().to_string(), |s| format!("{number} {}", s.label()))
}
