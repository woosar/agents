use std::time::Instant;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::{StatusBadge, TreeRow};
use crate::agents::AgentId;
use crate::fleet::Agent;
use crate::git::{Repo, same_path};
use crate::style::{Theme, glyphs};

/// Whether the user is moving through the sidebar right now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SidebarFocus {
    #[default]
    Passive,
    Browsing,
}

/// Draws the repo → worktree → agent tree.
#[derive(Debug, Clone, Copy)]
pub struct SidebarView<'a> {
    rows: &'a [TreeRow],
    repos: &'a [Repo],
    agents: &'a [Agent],
    cursor: Option<&'a TreeRow>,
    active: Option<AgentId>,
    focus: SidebarFocus,
    theme: &'a Theme,
    now: Instant,
    started: Instant,
}

impl<'a> SidebarView<'a> {
    /// The tree to draw; selection, focus and clock are set with the builder methods.
    pub fn new(rows: &'a [TreeRow], repos: &'a [Repo], agents: &'a [Agent], theme: &'a Theme) -> Self {
        let now = Instant::now();
        SidebarView { rows, repos, agents, cursor: None, active: None, focus: SidebarFocus::Passive, theme, now, started: now }
    }

    /// The highlighted row and the agent shown in the pane.
    #[must_use]
    pub fn selection(mut self, cursor: Option<&'a TreeRow>, active: Option<AgentId>) -> Self {
        self.cursor = cursor;
        self.active = active;
        self
    }

    #[must_use]
    pub fn focus(mut self, focus: SidebarFocus) -> Self {
        self.focus = focus;
        self
    }

    /// The frame's time and the app's start, for ages and the spinner.
    #[must_use]
    pub fn clock(mut self, now: Instant, started: Instant) -> Self {
        self.now = now;
        self.started = started;
        self
    }

    /// The first visible row, keeping the cursor on screen.
    pub fn scroll_offset(rows: &[TreeRow], cursor: Option<&TreeRow>, height: usize) -> usize {
        let index = cursor.and_then(|c| rows.iter().position(|r| r == c)).unwrap_or(0);
        (index + 1).saturating_sub(height)
    }

    /// The area inside the sidebar's border, where rows are drawn.
    pub fn inner(theme: &Theme, area: Rect) -> Rect {
        theme.pane("", "", false).inner(area)
    }

    pub fn draw(&self, f: &mut Frame, area: Rect) {
        let t = self.theme;
        let browsing = self.focus == SidebarFocus::Browsing;
        let waiting = self.agents.iter().filter(|a| a.status().wants_attention()).count();
        let hint = if waiting > 0 { format!("{waiting} waiting") } else { String::new() };
        let block = t.pane("agents", &hint, browsing);
        let inner = block.inner(area);
        f.render_widget(block, area);
        let w = inner.width as usize;
        let h = inner.height as usize;
        let order = TreeRow::agent_order(self.rows);
        let offset = Self::scroll_offset(self.rows, self.cursor, h);
        let lines: Vec<Line> = self
            .rows
            .iter()
            .skip(offset)
            .take(h)
            .map(|row| {
                let selected = browsing && self.cursor == Some(row);
                let spans = match row {
                    TreeRow::Repo(root) => self.repo_spans(root),
                    TreeRow::Worktree { repo, path } => self.worktree_spans(repo, path, w),
                    TreeRow::Agent(id) => self.agent_spans(*id, &order, w),
                    TreeRow::Elsewhere => vec![Span::styled("elsewhere", t.bold(t.dim()))],
                };
                t.row(spans, w, selected)
            })
            .collect();
        if lines.is_empty() {
            let empty = vec![
                Line::from(Span::styled("nothing open yet", t.dimmed())),
                Line::raw(""),
                Line::from(Span::styled("prefix O: open a folder", t.dimmed())),
            ];
            f.render_widget(Paragraph::new(empty), inner);
        } else {
            f.render_widget(Paragraph::new(lines), inner);
        }
    }

    fn repo_spans(&self, root: &std::path::Path) -> Vec<Span<'a>> {
        let name = self.repos.iter().find(|r| same_path(r.root(), root)).map_or("?", Repo::name);
        vec![Span::styled(name.to_string(), self.theme.bold(self.theme.fg()))]
    }

    fn worktree_spans(&self, repo: &std::path::Path, path: &std::path::Path, width: usize) -> Vec<Span<'a>> {
        let t = self.theme;
        let Some(wt) = self.repos.iter().find(|r| same_path(r.root(), repo)).and_then(|r| r.worktree(path)) else {
            return vec![Span::styled("?", t.dimmed())];
        };
        let busy = self.agents.iter().any(|a| crate::git::is_within(a.cwd(), path));
        let name_style = if busy { t.s(t.branch()) } else { t.dimmed() };
        let (name, note) = (wt.display_name(), wt.display_note());
        let mut spans = vec![Span::styled(format!(" {name}"), name_style)];
        let used = 1 + name.width();
        if !note.is_empty() && used + note.width() + 2 <= width {
            spans.push(Span::styled(format!("  {note}"), t.dimmed()));
        }
        spans
    }

    fn agent_spans(&self, id: AgentId, order: &[AgentId], width: usize) -> Vec<Span<'a>> {
        let t = self.theme;
        let Some(agent) = self.agents.iter().find(|a| a.id() == id) else {
            return Vec::new();
        };
        let badge = StatusBadge::new(agent, t, self.now, self.started);
        let number = order.iter().position(|&o| o == id).filter(|&i| i < 9).map_or("  ".to_string(), |i| format!("{} ", i + 1));
        let active = self.active == Some(id);
        let mut name_style = if active { t.bold(t.fg()) } else { t.text() };
        if agent.status().wants_attention() {
            name_style = name_style.fg(badge.color()).add_modifier(Modifier::BOLD);
        }
        let marker = if active { glyphs::POINTER } else { " " };
        let left = format!("  {marker}{number}");
        let right = if agent.status().wants_attention() { badge.age().to_string() } else { String::new() };
        let room = width.saturating_sub(left.width() + 2 + right.width() + 1);
        let name: String = truncate(agent.name(), room);
        let pad = width.saturating_sub(left.width() + 2 + name.width() + right.width());
        vec![
            Span::styled(left, t.s(t.accent())),
            Span::styled(format!("{} ", badge.glyph()), t.s(badge.color())),
            Span::styled(name, name_style),
            Span::raw(" ".repeat(pad)),
            Span::styled(right, t.s(badge.color())),
        ]
    }
}

fn truncate(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    let mut out = String::new();
    for c in text.chars() {
        if out.width() + 2 > width {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}
