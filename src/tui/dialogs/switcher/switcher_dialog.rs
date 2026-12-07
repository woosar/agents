use std::path::PathBuf;

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use super::filtered_tree::FilteredTree;
use super::switch_entry::{Depth, SwitchEntry};
use crate::agents::AgentId;
use crate::style::{Theme, glyphs};
use crate::tui::AppCommand;
use crate::tui::dialogs::popup::{centered, keep_visible};
use crate::tui::dialogs::{DialogOutcome, TextInput};
use crate::tui::sidebar::TreeRow;

const LIST_ROWS: usize = 14;

/// Which list the switcher shows.
#[derive(Debug, Clone, Default)]
enum View {
    /// The repo → worktree → agent tree, filtered by what is typed.
    #[default]
    Tree,
    /// The agents of one repo or worktree, to pick one or start another.
    Sessions(Sessions),
}

/// The agents of the repo or worktree Enter was pressed on.
#[derive(Debug, Clone, Default)]
struct Sessions {
    /// `api / retry`.
    place: String,
    /// How deep the row Enter was pressed on sits: a whole repo lists the
    /// worktree beside each agent.
    scope: Depth,
    /// Where "+ new agent" starts one; `None` hides that choice.
    new_in: Option<PathBuf>,
    /// Entry indices, most recently viewed first.
    agents: Vec<usize>,
    selected: usize,
    offset: usize,
}

impl Sessions {
    fn len(&self) -> usize {
        self.agents.len() + usize::from(self.new_in.is_some())
    }

    /// The agent entry at a list position; `None` for the "+ new agent" line.
    fn agent_at(&self, position: usize) -> Option<usize> {
        let skip = usize::from(self.new_in.is_some());
        position.checked_sub(skip).and_then(|i| self.agents.get(i).copied())
    }
}

/// Jumps between repos, worktrees and agents: type to filter the tree, arrows
/// to move, Enter to open.
#[derive(Debug, Clone, Default)]
pub struct SwitcherDialog {
    entries: Vec<SwitchEntry>,
    parents: Vec<Option<usize>>,
    /// `repo/worktree/agent` per entry: what the filter matches.
    searches: Vec<String>,
    /// Agent ids, most recently viewed first.
    recent: Vec<AgentId>,
    input: TextInput,
    filtered: FilteredTree,
    /// Position in `filtered.rows()`.
    selected: usize,
    offset: usize,
    view: View,
}

impl SwitcherDialog {
    /// `entries` in sidebar order; the selection starts on `current` when shown.
    pub fn new(entries: Vec<SwitchEntry>, recent: Vec<AgentId>, current: Option<&TreeRow>) -> Self {
        let parents = parents_of(&entries);
        let searches = entries
            .iter()
            .enumerate()
            .fold(Vec::with_capacity(entries.len()), |mut out: Vec<String>, (i, entry)| {
                let search = match parents[i] {
                    Some(p) => format!("{}/{}", out[p], entry.label()),
                    None => entry.label().to_string(),
                };
                out.push(search);
                out
            });
        let mut dialog = SwitcherDialog { entries, parents, searches, recent, ..SwitcherDialog::default() };
        dialog.refilter();
        let start = current.and_then(|c| dialog.filtered.rows().iter().position(|&i| dialog.entries[i].row() == c));
        dialog.selected = start.unwrap_or(0);
        keep_visible(&mut dialog.offset, dialog.selected, LIST_ROWS);
        dialog
    }

    fn refilter(&mut self) {
        self.filtered = FilteredTree::new(&self.searches, &self.parents, self.input.value());
        let best = self.filtered.best().and_then(|b| self.filtered.rows().iter().position(|&i| i == b));
        self.selected = best.unwrap_or(0);
        self.offset = 0;
        keep_visible(&mut self.offset, self.selected, LIST_ROWS);
    }

    fn selected_entry(&self) -> Option<usize> {
        self.filtered.rows().get(self.selected).copied()
    }

    /// `api / retry / claude` for an entry.
    fn place(&self, index: usize) -> String {
        match self.parents[index] {
            Some(p) => format!("{} / {}", self.place(p), self.entries[index].label()),
            None => self.entries[index].label().to_string(),
        }
    }

    pub fn paste(&mut self, text: &str) {
        if let View::Tree = self.view {
            self.input.paste(text);
            self.refilter();
        }
    }

    pub fn handle_key(&mut self, key: &KeyEvent) -> DialogOutcome {
        match std::mem::take(&mut self.view) {
            View::Tree => self.on_tree_key(key),
            View::Sessions(sessions) => self.on_sessions_key(sessions, key),
        }
    }

    fn on_tree_key(&mut self, key: &KeyEvent) -> DialogOutcome {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let count = self.filtered.rows().len();
        match key.code {
            KeyCode::Esc => return DialogOutcome::Close,
            KeyCode::Enter => return self.open_selected(),
            KeyCode::Down if count > 0 => self.selected = (self.selected + 1) % count,
            KeyCode::Char('n') if ctrl && count > 0 => self.selected = (self.selected + 1) % count,
            KeyCode::Up if count > 0 => self.selected = (self.selected + count - 1) % count,
            KeyCode::Char('p') if ctrl && count > 0 => self.selected = (self.selected + count - 1) % count,
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = count.saturating_sub(1),
            KeyCode::Left => self.select_parent(),
            KeyCode::Right => self.select_first_child(),
            _ => {
                if self.input.handle(key) {
                    self.refilter();
                }
            }
        }
        keep_visible(&mut self.offset, self.selected, LIST_ROWS);
        DialogOutcome::Stay
    }

    /// Keys in the sessions list; Esc or ← goes back to the tree.
    fn on_sessions_key(&mut self, mut sessions: Sessions, key: &KeyEvent) -> DialogOutcome {
        let count = sessions.len();
        match key.code {
            KeyCode::Esc | KeyCode::Left => return DialogOutcome::Stay,
            KeyCode::Down | KeyCode::Char('j') if count > 0 => sessions.selected = (sessions.selected + 1) % count,
            KeyCode::Up | KeyCode::Char('k') if count > 0 => sessions.selected = (sessions.selected + count - 1) % count,
            KeyCode::Enter => {
                let agent = sessions.agent_at(sessions.selected).and_then(|i| self.entries[i].row().agent());
                let command = match (agent, &sessions.new_in) {
                    (Some(id), _) => Some(AppCommand::ActivateAgent(id)),
                    (None, Some(dir)) => Some(AppCommand::ChooseAgentKind(dir.clone())),
                    (None, None) => None,
                };
                if let Some(command) = command {
                    return DialogOutcome::Run(command);
                }
            }
            _ => {}
        }
        keep_visible(&mut sessions.offset, sessions.selected, LIST_ROWS);
        self.view = View::Sessions(sessions);
        DialogOutcome::Stay
    }

    fn select_parent(&mut self) {
        let parent = self.selected_entry().and_then(|i| self.parents[i]);
        if let Some(at) = parent.and_then(|p| self.filtered.rows().iter().position(|&i| i == p)) {
            self.selected = at;
        }
    }

    fn select_first_child(&mut self) {
        let Some(current) = self.selected_entry() else {
            return;
        };
        let next = self.filtered.rows().get(self.selected + 1).copied();
        if next.is_some_and(|n| self.parents[n] == Some(current)) {
            self.selected += 1;
        }
    }

    /// An agent opens directly; a repo or worktree lists its agents, or goes
    /// straight to starting one when it has none.
    fn open_selected(&mut self) -> DialogOutcome {
        let Some(index) = self.selected_entry() else {
            return DialogOutcome::Stay;
        };
        let entry = &self.entries[index];
        if let TreeRow::Agent(id) = entry.row() {
            return DialogOutcome::Run(AppCommand::ActivateAgent(*id));
        }
        let new_in = entry.start_in().cloned();
        let agents = self.agents_under(index);
        if agents.is_empty() {
            return new_in.map_or(DialogOutcome::Stay, |dir| DialogOutcome::Run(AppCommand::ChooseAgentKind(dir)));
        }
        let scope = entry.depth();
        self.view = View::Sessions(Sessions { place: self.place(index), scope, new_in, agents, selected: 0, offset: 0 });
        DialogOutcome::Stay
    }

    /// The agent entries below `index`, most recently viewed first, then in tree order.
    fn agents_under(&self, index: usize) -> Vec<usize> {
        let depth = self.entries[index].depth();
        let mut agents: Vec<usize> = (index + 1..self.entries.len())
            .take_while(|&i| self.entries[i].depth() > depth)
            .filter(|&i| self.entries[i].depth() == Depth::Agent)
            .collect();
        let recency = |i: &usize| match self.entries[*i].row() {
            TreeRow::Agent(id) => self.recent.iter().position(|r| r == id).unwrap_or(usize::MAX),
            TreeRow::Repo(_) | TreeRow::Worktree { .. } | TreeRow::Elsewhere => usize::MAX,
        };
        agents.sort_by_key(recency);
        agents
    }

    pub fn draw(&mut self, f: &mut Frame, t: &Theme) {
        let area = centered(f.area(), 72, LIST_ROWS as u16 + 6);
        let (title, hint) = match &self.view {
            View::Tree => ("Switch to".to_string(), "esc close"),
            View::Sessions(s) => (format!("Agents in {}", s.place), "esc back"),
        };
        let block = t.modal(title, hint, t.accent());
        let inner = block.inner(area);
        f.render_widget(Clear, area);
        f.render_widget(block, area);
        let lines = match &self.view {
            View::Tree => self.tree_lines(t, inner.width as usize),
            View::Sessions(s) => self.sessions_lines(s, t, inner.width as usize),
        };
        f.render_widget(Paragraph::new(lines), inner);
    }

    fn tree_lines(&self, t: &Theme, w: usize) -> Vec<Line<'static>> {
        let mut input_line = vec![Span::styled("filter  ", t.dimmed())];
        input_line.extend(self.input.line(t.text(), true).spans.into_iter().map(|s| s.patch_style(Style::new().bg(t.sel()))));
        let mut lines = vec![Line::from(input_line), Line::raw("")];
        let rows = self.filtered.rows();
        if self.entries.is_empty() {
            lines.push(Line::from(Span::styled("nothing open yet: prefix O opens a folder", t.dimmed())));
        } else if rows.is_empty() {
            lines.push(Line::from(Span::styled("nothing matches", t.dimmed())));
        }
        let end = (self.offset + LIST_ROWS).min(rows.len());
        for (position, &index) in rows.iter().enumerate().take(end).skip(self.offset) {
            let picked = position == self.selected;
            lines.push(t.row(self.entry_spans(index, picked, t), w, picked));
        }
        while lines.len() < LIST_ROWS + 2 {
            lines.push(Line::raw(""));
        }
        lines.push(t.hints(&[("↑/↓", "move"), ("←/→", "parent / child"), (glyphs::ENTER, "open"), ("type", "filter")]));
        lines
    }

    fn entry_spans(&self, index: usize, picked: bool, t: &Theme) -> Vec<Span<'static>> {
        let entry = &self.entries[index];
        let context_only = !self.filtered.is_match(index);
        let pointer = if picked { glyphs::POINTER } else { " " };
        let mut spans = vec![Span::styled(format!("{pointer} "), t.s(t.accent()))];
        let label_style = |normal: Style| if context_only { t.dimmed() } else { normal };
        match entry.row() {
            TreeRow::Repo(_) => spans.push(Span::styled(entry.label().to_string(), label_style(t.bold(t.fg())))),
            TreeRow::Elsewhere => spans.push(Span::styled(entry.label().to_string(), t.bold(t.dim()))),
            TreeRow::Worktree { .. } => spans.push(Span::styled(format!("  {}", entry.label()), label_style(t.s(t.branch())))),
            TreeRow::Agent(_) => {
                let (glyph, color) = entry.badge().map_or((" ", t.dim()), |b| (b.glyph(), b.color()));
                spans.push(Span::raw("    "));
                spans.push(Span::styled(format!("{glyph} "), t.s(color)));
                spans.push(Span::styled(entry.label().to_string(), label_style(if picked { t.bold(t.fg()) } else { t.text() })));
            }
        }
        let note = match entry.badge() {
            Some(badge) => badge.label(),
            None => entry.note(),
        };
        if !note.is_empty() {
            spans.push(Span::styled(format!("  {note}"), t.dimmed()));
        }
        spans
    }

    fn sessions_lines(&self, sessions: &Sessions, t: &Theme, w: usize) -> Vec<Line<'static>> {
        let mut lines = vec![Line::raw("")];
        let end = (sessions.offset + LIST_ROWS).min(sessions.len());
        for position in sessions.offset..end {
            let picked = position == sessions.selected;
            let pointer = if picked { glyphs::POINTER } else { " " };
            let mut spans = vec![Span::styled(format!("{pointer} "), t.s(t.accent()))];
            match sessions.agent_at(position) {
                None => spans.push(Span::styled("+ new agent", if picked { t.bold(t.accent()) } else { t.s(t.accent()) })),
                Some(index) => spans.extend(self.session_spans(index, sessions.scope, picked, t)),
            }
            lines.push(t.row(spans, w, picked));
        }
        while lines.len() < LIST_ROWS + 3 {
            lines.push(Line::raw(""));
        }
        lines.push(t.hints(&[("↑/↓", "pick"), (glyphs::ENTER, "open"), ("esc", "back")]));
        lines
    }

    /// An agent in the sessions list: status, name, its worktree when the list
    /// spans a whole repo, and its status in words.
    fn session_spans(&self, index: usize, scope: Depth, picked: bool, t: &Theme) -> Vec<Span<'static>> {
        let entry = &self.entries[index];
        let (glyph, color, status) = entry.badge().map_or((" ", t.dim(), ""), |b| (b.glyph(), b.color(), b.label()));
        let mut spans = vec![
            Span::styled(format!("{glyph} "), t.s(color)),
            Span::styled(entry.label().to_string(), if picked { t.bold(t.fg()) } else { t.text() }),
        ];
        let worktree = self.parents[index].filter(|&p| self.entries[p].depth() == Depth::Worktree);
        if let Some(p) = worktree.filter(|_| scope == Depth::Group) {
            spans.push(Span::styled(format!("  {}", self.entries[p].label()), t.s(t.branch())));
        }
        if !status.is_empty() {
            spans.push(Span::styled(format!("  {status}"), t.dimmed()));
        }
        spans
    }
}

/// Each entry's parent: the nearest earlier entry that sits less deep.
fn parents_of(entries: &[SwitchEntry]) -> Vec<Option<usize>> {
    let mut stack: Vec<usize> = Vec::new();
    entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            while stack.last().is_some_and(|&top| entries[top].depth() >= entry.depth()) {
                stack.pop();
            }
            let parent = stack.last().copied();
            stack.push(i);
            parent
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    /// api(main → a1, a2; retry → nothing), web(main)
    fn dialog(recent: Vec<AgentId>) -> SwitcherDialog {
        let wt = |repo: &str, path: &str| TreeRow::Worktree { repo: repo.into(), path: path.into() };
        let entries = vec![
            SwitchEntry::new(TreeRow::Repo("api".into()), "api").with_start_in("api".into()),
            SwitchEntry::new(wt("api", "api"), "main").with_start_in("api".into()),
            SwitchEntry::new(TreeRow::Agent(AgentId::new(1)), "claude"),
            SwitchEntry::new(TreeRow::Agent(AgentId::new(2)), "codex"),
            SwitchEntry::new(wt("api", "retry"), "retry").with_start_in("retry".into()),
            SwitchEntry::new(TreeRow::Repo("web".into()), "web").with_start_in("web".into()),
        ];
        SwitcherDialog::new(entries, recent, None)
    }

    fn selected_row(d: &SwitcherDialog) -> TreeRow {
        d.entries[d.selected_entry().unwrap()].row().clone()
    }

    #[test]
    fn arrows_wrap_and_walk_the_tree() {
        let mut d = dialog(Vec::new());
        d.handle_key(&key(KeyCode::Up));
        assert_eq!(selected_row(&d), TreeRow::Repo("web".into()));
        d.handle_key(&key(KeyCode::Down));
        assert_eq!(selected_row(&d), TreeRow::Repo("api".into()));
        d.handle_key(&key(KeyCode::Right));
        d.handle_key(&key(KeyCode::Right));
        assert_eq!(selected_row(&d), TreeRow::Agent(AgentId::new(1)));
        d.handle_key(&key(KeyCode::Left));
        assert!(matches!(selected_row(&d), TreeRow::Worktree { .. }));
    }

    #[test]
    fn typing_filters_and_enter_on_an_agent_switches_to_it() {
        let mut d = dialog(Vec::new());
        for c in "codex".chars() {
            d.handle_key(&key(KeyCode::Char(c)));
        }
        assert_eq!(d.filtered.rows(), [0, 1, 3]);
        assert!(matches!(d.handle_key(&key(KeyCode::Enter)), DialogOutcome::Run(AppCommand::ActivateAgent(id)) if id == AgentId::new(2)));
    }

    #[test]
    fn enter_on_a_worktree_lists_its_agents_most_recent_first() {
        let open = || {
            let mut d = dialog(vec![AgentId::new(2)]);
            d.handle_key(&key(KeyCode::Down));
            assert!(matches!(d.handle_key(&key(KeyCode::Enter)), DialogOutcome::Stay));
            d
        };
        let mut d = open();
        let View::Sessions(s) = &d.view else { panic!("expected the sessions list") };
        assert_eq!(s.agents, [3, 2]);
        assert!(matches!(d.handle_key(&key(KeyCode::Enter)), DialogOutcome::Run(AppCommand::ChooseAgentKind(_))));
        let mut d = open();
        d.handle_key(&key(KeyCode::Down));
        assert!(matches!(d.handle_key(&key(KeyCode::Enter)), DialogOutcome::Run(AppCommand::ActivateAgent(id)) if id == AgentId::new(2)));
        let mut d = open();
        d.handle_key(&key(KeyCode::Esc));
        assert!(matches!(d.view, View::Tree));
    }

    #[test]
    fn enter_on_an_empty_worktree_starts_an_agent_there() {
        let mut d = dialog(Vec::new());
        d.handle_key(&key(KeyCode::End));
        d.handle_key(&key(KeyCode::Up));
        assert!(matches!(d.handle_key(&key(KeyCode::Enter)), DialogOutcome::Run(AppCommand::ChooseAgentKind(dir)) if dir == std::path::Path::new("retry")));
    }
}
