//! Keys, pastes and the mouse.

use std::time::Instant;

use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use super::{App, SidebarVisibility};
use crate::fleet::{Agent, Conversation};
use crate::notify::Notifier;
use crate::shells::{PaneId, PaneView};
use crate::tui::copy_mode::{CopyAction, CopyMode};
use crate::tui::dialogs::{Choice, Confirm, Dialog, DialogOutcome, DirPicker, Help, PlacementPicker, RenameForm, SwitcherDialog, ThemePicker, Tone, WorktreeForm};
use crate::tui::sidebar::{SidebarView, TreeRow};
use crate::tui::{AppCommand, Mode};

impl<N: Notifier> App<N> {
    pub fn on_key(&mut self, key: &KeyEvent, now: Instant) {
        match std::mem::take(&mut self.mode) {
            Mode::Normal => self.on_normal_key(key, now),
            Mode::Prefix => self.on_prefix_key(key, now),
            Mode::Browse => self.on_browse_key(key),
            Mode::Copy(copy) => self.on_copy_key(copy, key),
            Mode::Dialog(mut dialog) => {
                let outcome = dialog.handle_key(key);
                self.mode = Mode::Dialog(dialog);
                self.on_dialog_outcome(outcome);
            }
        }
    }

    pub fn on_paste(&mut self, text: &str, now: Instant) {
        match &mut self.mode {
            Mode::Dialog(dialog) => dialog.paste(text),
            Mode::Normal => {
                let Some(agent) = self.active.and_then(|id| self.agent_mut(id)) else {
                    return;
                };
                if let Some(shell) = agent.shells_mut().focused_mut() {
                    shell.send_paste(text);
                } else if agent.is_running() {
                    agent.send_paste(text, now);
                }
            }
            Mode::Prefix | Mode::Browse | Mode::Copy(_) => {}
        }
    }

    fn on_dialog_outcome(&mut self, outcome: DialogOutcome) {
        match outcome {
            DialogOutcome::Stay => {}
            DialogOutcome::Close => self.mode = Mode::Normal,
            DialogOutcome::Run(command) => {
                self.mode = Mode::Normal;
                self.run_command(command);
            }
            DialogOutcome::RunAndStay(command) => self.run_command(command),
        }
    }

    fn on_normal_key(&mut self, key: &KeyEvent, now: Instant) {
        if self.prefix.matches(key) {
            self.mode = Mode::Prefix;
            return;
        }
        let Some(id) = self.active else {
            if key.code == KeyCode::Enter {
                self.new_agent(Conversation::New);
            }
            return;
        };
        let Some(agent) = self.agent(id) else {
            return;
        };
        let resumable = agent.shells().focused().is_none() && !agent.is_running();
        if resumable && key.code == KeyCode::Enter {
            self.resume(id, now);
        } else {
            self.send_key(key, now);
        }
    }

    /// Sends a key to the active agent's focused pane.
    fn send_key(&mut self, key: &KeyEvent, now: Instant) {
        let Some(agent) = self.active.and_then(|id| self.agent_mut(id)) else {
            return;
        };
        if let Some(shell) = agent.shells_mut().focused_mut() {
            shell.send_key(key);
        } else if agent.is_running() {
            agent.send_key(key, now);
        }
    }

    fn on_prefix_key(&mut self, key: &KeyEvent, now: Instant) {
        if self.prefix.matches(key) {
            return self.send_key(key, now);
        }
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.step_agent(1),
            KeyCode::Char('k') | KeyCode::Up => self.step_agent(-1),
            KeyCode::Char(c @ '1'..='9') => self.jump_to(usize::from(c as u8 - b'1')),
            KeyCode::Char('0') => self.focus_next_pane(),
            KeyCode::Char('l') => self.toggle_layered(),
            KeyCode::Char('t') => self.new_shell(),
            KeyCode::Char('a') => self.jump_to_waiting(),
            KeyCode::Char('s') | KeyCode::Tab => self.mode = Mode::Browse,
            KeyCode::Char('n') => self.new_agent(Conversation::New),
            KeyCode::Char('R') => self.new_agent(Conversation::PickPast),
            KeyCode::Char('w') => self.new_worktree(),
            KeyCode::Char('o') => self.open_switcher(),
            KeyCode::Char('O') => self.open_dir_picker(),
            KeyCode::Char('r') => self.rename_selected(),
            KeyCode::Char('x') => self.close_or_remove(),
            KeyCode::Char('h') => self.request_handoff(),
            KeyCode::Char('[') => self.enter_copy_mode(),
            KeyCode::Char('z') => {
                self.sidebar = match self.sidebar {
                    SidebarVisibility::Shown => SidebarVisibility::Hidden,
                    SidebarVisibility::Hidden => SidebarVisibility::Shown,
                };
            }
            KeyCode::Char('T') => self.mode = Mode::Dialog(Dialog::Theme(ThemePicker::new(self.theme.palette()))),
            KeyCode::Char('?') => self.mode = Mode::Dialog(Dialog::Help(Help::new(self.prefix))),
            KeyCode::Char('q') => self.ask_quit(),
            _ => {}
        }
    }

    fn on_browse_key(&mut self, key: &KeyEvent) {
        self.mode = Mode::Browse;
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Normal,
            _ if self.prefix.matches(key) => self.mode = Mode::Normal,
            KeyCode::Char('j') | KeyCode::Down => self.step_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => self.step_cursor(-1),
            KeyCode::Char('g') | KeyCode::Home => self.cursor = self.rows().into_iter().next(),
            KeyCode::Char('G') | KeyCode::End => self.cursor = self.rows().into_iter().last(),
            KeyCode::Enter => match self.cursor.clone() {
                Some(TreeRow::Agent(id)) => {
                    self.activate(id);
                    self.mode = Mode::Normal;
                }
                Some(TreeRow::Worktree { .. } | TreeRow::Repo(_)) => self.new_agent(Conversation::New),
                Some(TreeRow::Elsewhere) | None => {}
            },
            KeyCode::Char('n') => self.new_agent(Conversation::New),
            KeyCode::Char('R') => self.new_agent(Conversation::PickPast),
            KeyCode::Char('w') => self.new_worktree(),
            KeyCode::Char('O') => self.open_dir_picker(),
            KeyCode::Char('r') => self.rename_selected(),
            KeyCode::Char('x') => self.remove_selected(),
            _ => {}
        }
    }

    fn on_copy_key(&mut self, mut copy: CopyMode, key: &KeyEvent) {
        let Some(agent) = self.active.and_then(|id| self.agent_mut(id)) else {
            return;
        };
        let screen = agent.focused_screen_mut();
        let size = screen.size();
        match copy.handle_key(key, screen, size) {
            CopyAction::Stay => self.mode = Mode::Copy(copy),
            CopyAction::Exit => screen.scroll_to_live(),
            CopyAction::Copy(text) => {
                screen.scroll_to_live();
                self.copy_to_clipboard(&text);
            }
        }
    }

    pub fn on_mouse(&mut self, mouse: &MouseEvent) {
        let at = Position::new(mouse.column, mouse.row);
        let pane = self.layout.pane;
        match mouse.kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown if pane.contains(at) => {
                let delta = if mouse.kind == MouseEventKind::ScrollUp { 3 } else { -3 };
                self.focus_pane_at(at);
                self.scroll_active(delta);
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if pane.contains(at) && self.active.is_some() && matches!(self.mode, Mode::Normal | Mode::Copy(_)) {
                    self.focus_pane_at(at);
                    if let Some(area) = self.focused_area().filter(|a| a.contains(at)) {
                        self.mode = Mode::Copy(CopyMode::selecting_from(cell_in(area, at)));
                    }
                } else if let Some(sidebar) = self.layout.sidebar.filter(|s| s.contains(at)) {
                    self.click_sidebar(sidebar, at);
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                let area = self.focused_area().unwrap_or(pane);
                if let Mode::Copy(copy) = &mut self.mode {
                    copy.drag_to(cell_in(area, at));
                }
            }
            MouseEventKind::Up(MouseButton::Left) => self.finish_mouse_selection(),
            _ => {}
        }
    }

    fn scroll_active(&mut self, delta: isize) {
        let Some(agent) = self.active.and_then(|id| self.agent_mut(id)) else {
            return;
        };
        let screen = agent.focused_screen_mut();
        screen.scroll_by(delta);
        let (live, size) = (screen.scrollback() == 0, screen.size());
        match &self.mode {
            Mode::Normal if !live => self.mode = Mode::Copy(CopyMode::new(size)),
            Mode::Copy(copy) if live && copy.selection().is_none() => self.mode = Mode::Normal,
            _ => {}
        }
    }

    fn finish_mouse_selection(&mut self) {
        let Mode::Copy(copy) = &self.mode else {
            return;
        };
        let copy = *copy;
        let Some(agent) = self.active_agent() else {
            return;
        };
        let screen = agent.focused_screen();
        let text = copy.selected_text(screen);
        let (live, size) = (screen.scrollback() == 0, screen.size());
        if let Some(text) = text {
            self.copy_to_clipboard(&text);
        }
        self.mode = if live { Mode::Normal } else { Mode::Copy(CopyMode::new(size)) };
    }

    fn click_sidebar(&mut self, sidebar: Rect, at: Position) {
        let inner = SidebarView::inner(&self.theme, sidebar);
        if !inner.contains(at) {
            return;
        }
        let rows = self.rows();
        let offset = SidebarView::scroll_offset(&rows, self.cursor.as_ref(), inner.height as usize);
        let Some(row) = rows.into_iter().nth(offset + usize::from(at.y - inner.y)) else {
            return;
        };
        match row {
            TreeRow::Agent(id) => {
                self.activate(id);
                self.mode = Mode::Normal;
            }
            TreeRow::Repo(_) | TreeRow::Worktree { .. } => {
                self.cursor = Some(row);
                self.mode = Mode::Browse;
            }
            TreeRow::Elsewhere => {}
        }
    }

    fn copy_to_clipboard(&mut self, text: &str) {
        match arboard::Clipboard::new().and_then(|mut c| c.set_text(text.to_string())) {
            Ok(()) => self.flash(format!("copied {} characters", text.chars().count())),
            Err(e) => self.flash_error(format!("clipboard: {e}")),
        }
    }

    fn enter_copy_mode(&mut self) {
        if let Some(agent) = self.active_agent() {
            self.mode = Mode::Copy(CopyMode::new(agent.focused_screen().size()));
        }
    }

    // ---- panes ----------------------------------------------------------------

    /// Asks where to put a terminal, then opens it next to the focused pane.
    fn new_shell(&mut self) {
        let Some(agent) = self.active_agent() else {
            return self.flash("start or select an agent first; terminals open next to it");
        };
        self.mode = Mode::Dialog(Dialog::Placement(PlacementPicker::new(agent.id(), self.placement)));
    }

    fn focus_next_pane(&mut self) {
        match self.active_agent().map(|a| a.shells()).filter(|s| !s.is_empty()).map(|s| s.next_pane()) {
            Some(pane) => self.focus_pane(pane),
            None => self.flash("no terminal open here (prefix t opens one)"),
        }
    }

    /// Switches between all panes together and one at a time.
    fn toggle_layered(&mut self) {
        let area = self.layout.pane;
        let Some(agent) = self.active.and_then(|id| self.agent_mut(id)).filter(|a| !a.shells().is_empty()) else {
            return self.flash("no terminal open here (prefix t opens one)");
        };
        agent.shells_mut().toggle_view();
        let message = match (agent.shells().view(), agent.shells().arrange(area).view()) {
            (PaneView::Layered, _) => "layered",
            (PaneView::Split, PaneView::Split) => "split",
            (PaneView::Split, PaneView::Layered) => "the window is too small to show all panes",
        };
        self.flash(message);
    }

    /// Gives a pane of the active agent the keys. Copy mode ends: it belongs to
    /// the pane that had them.
    fn focus_pane(&mut self, pane: PaneId) {
        let Some(agent) = self.active.and_then(|id| self.agent_mut(id)).filter(|a| a.shells().focus() != pane) else {
            return;
        };
        agent.focused_screen_mut().scroll_to_live();
        agent.shells_mut().focus_on(pane);
        if matches!(self.mode, Mode::Copy(_)) {
            self.mode = Mode::Normal;
        }
    }

    /// Focuses the pane under the mouse, unless the keys are in use elsewhere.
    fn focus_pane_at(&mut self, at: Position) {
        if !matches!(self.mode, Mode::Normal | Mode::Copy(_)) {
            return;
        }
        if let Some(pane) = self.pane_at(at) {
            self.focus_pane(pane);
        }
    }

    /// Closes the focused terminal, or removes what the sidebar has selected.
    fn close_or_remove(&mut self) {
        let Some((agent, shell)) = self.active_agent().and_then(|a| Some((a, a.shells().focused()?))) else {
            return self.remove_selected();
        };
        let close = AppCommand::CloseShell { agent: agent.id(), shell: shell.id() };
        let confirm = Confirm::new(
            "Close this terminal?",
            vec![format!("{} and whatever runs in it will stop.", shell.label())],
            vec![Choice::new('y', "close", Some(close), Tone::Danger), Choice::new('n', "keep", None, Tone::Normal)],
        );
        self.mode = Mode::Dialog(Dialog::Confirm(confirm));
    }

    // ---- navigation -----------------------------------------------------------

    fn step_agent(&mut self, delta: isize) {
        let order = TreeRow::agent_order(&self.rows());
        if order.is_empty() {
            return;
        }
        let at = self.active.and_then(|id| order.iter().position(|&o| o == id)).unwrap_or(0);
        let next = (at as isize + delta).rem_euclid(order.len() as isize) as usize;
        self.activate(order[next]);
    }

    fn jump_to(&mut self, index: usize) {
        if let Some(&id) = TreeRow::agent_order(&self.rows()).get(index) {
            self.activate(id);
        }
    }

    /// The agent that has waited for the user the longest.
    fn jump_to_waiting(&mut self) {
        let waiting = self.agents.iter().filter(|a| a.status().wants_attention()).min_by_key(|a| a.status_since()).map(|a| a.id());
        match waiting {
            Some(id) => {
                self.activate(id);
                // The answer is for the agent, not for a terminal next to it.
                self.focus_pane(PaneId::Agent);
            }
            None => self.flash("no agent is waiting"),
        }
    }

    fn step_cursor(&mut self, delta: isize) {
        let rows: Vec<TreeRow> = self.rows().into_iter().filter(|r| *r != TreeRow::Elsewhere).collect();
        if rows.is_empty() {
            return;
        }
        let at = self.cursor.as_ref().and_then(|c| rows.iter().position(|r| r == c)).unwrap_or(0);
        let next = (at as isize + delta).clamp(0, rows.len() as isize - 1) as usize;
        self.cursor = rows.into_iter().nth(next);
    }

    // ---- actions on the selection ---------------------------------------------

    /// Opens the agent picker for the selected worktree, or the folder picker
    /// when nothing is selected yet.
    fn new_agent(&mut self, conversation: Conversation) {
        let Some(path) = self.cursor_worktree() else {
            return self.open_dir_picker();
        };
        self.choose_agent_kind(path, conversation);
    }

    fn open_dir_picker(&mut self) {
        self.mode = Mode::Dialog(Dialog::DirPicker(DirPicker::new(self.state.recent_dirs(), self.base_dir.clone())));
    }

    /// The quick switcher, starting on the agent shown in the pane.
    fn open_switcher(&mut self) {
        let current = self.active.map(TreeRow::Agent).or_else(|| self.cursor.clone());
        let dialog = SwitcherDialog::new(self.switch_entries(), self.recent_agents.clone(), current.as_ref());
        self.mode = Mode::Dialog(Dialog::Switcher(Box::new(dialog)));
    }

    fn new_worktree(&mut self) {
        let Some(repo) = self.cursor_repo().cloned() else {
            self.flash("open a repo first (prefix O)");
            return;
        };
        if !repo.is_git() {
            return self.flash(format!("{} is not a git repo, so it has no worktrees", repo.name()));
        }
        match repo.branch_candidates() {
            Ok(candidates) => {
                let form = WorktreeForm::new(repo, candidates, self.config.copy_files().to_vec());
                self.mode = Mode::Dialog(Dialog::WorktreeForm(Box::new(form)));
            }
            Err(e) => self.flash_error(format!("{e:#}")),
        }
    }

    fn rename_selected(&mut self) {
        match self.cursor.clone() {
            Some(TreeRow::Agent(id)) => {
                if let Some(agent) = self.agent(id) {
                    self.mode = Mode::Dialog(Dialog::Rename(RenameForm::agent(id, agent.name())));
                }
            }
            Some(TreeRow::Worktree { repo, path }) => {
                let Some(repo) = self.repo(&repo).cloned() else {
                    return;
                };
                let Some(wt) = repo.worktree(&path).cloned() else {
                    return;
                };
                if wt.is_main() {
                    self.flash("the main checkout keeps its folder; rename linked worktrees");
                } else if self.busy_agents_in(&path) > 0 {
                    self.flash("stop the agents and close the terminals in this worktree first");
                } else {
                    self.mode = Mode::Dialog(Dialog::Rename(RenameForm::worktree(repo, &path, wt.branch().map(str::to_string))));
                }
            }
            Some(TreeRow::Repo(_)) => self.flash("repos and folders keep their name on disk"),
            Some(TreeRow::Elsewhere) | None => {}
        }
    }

    fn remove_selected(&mut self) {
        match self.cursor.clone() {
            Some(TreeRow::Agent(id)) => {
                let Some(agent) = self.agent(id) else {
                    return;
                };
                if agent.is_busy() {
                    let mut message = vec![format!("{} in {}", agent.kind().title(), self.place_label(agent.cwd())), "Its conversation can be resumed from the agent CLI later.".into()];
                    if !agent.shells().is_empty() {
                        message.push(format!("{} next to it will close.", terminals(agent.shells().len())));
                    }
                    let confirm = Confirm::new(
                        format!("Stop {}?", agent.name()),
                        message,
                        vec![Choice::new('y', "stop", Some(AppCommand::StopAgent(id)), Tone::Danger), Choice::new('n', "keep", None, Tone::Normal)],
                    );
                    self.mode = Mode::Dialog(Dialog::Confirm(confirm));
                } else {
                    self.run_command(AppCommand::StopAgent(id));
                }
            }
            Some(TreeRow::Worktree { repo, path }) => self.ask_remove_worktree(&repo, &path),
            Some(TreeRow::Repo(root)) => {
                if self.agents_of_repo(&root).into_iter().any(Agent::is_busy) {
                    self.flash("stop the agents in it and close their terminals first");
                    return;
                }
                let name = self.repo(&root).map_or_else(String::new, |r| r.name().to_string());
                let confirm = Confirm::new(
                    format!("Remove {name} from the list?"),
                    vec!["Nothing on disk changes; open it again any time.".into()],
                    vec![Choice::new('y', "remove", Some(AppCommand::RemoveRepo(root)), Tone::Normal), Choice::new('n', "keep", None, Tone::Normal)],
                );
                self.mode = Mode::Dialog(Dialog::Confirm(confirm));
            }
            Some(TreeRow::Elsewhere) | None => {}
        }
    }

    fn ask_quit(&mut self) {
        let running = self.agents.iter().filter(|a| a.is_running()).count();
        let open: usize = self.agents.iter().map(|a| a.shells().len()).sum();
        if running == 0 && open == 0 {
            self.run_command(AppCommand::Quit);
            return;
        }
        let mut message = Vec::new();
        if running > 0 {
            let s = if running == 1 { "" } else { "s" };
            message.push(format!("{running} running agent{s} will stop."));
            message.push("They stay in the sidebar and can be resumed next time.".into());
        }
        if open > 0 {
            message.push(format!("{} will close.", terminals(open)));
        }
        let confirm = Confirm::new(
            "Quit?",
            message,
            vec![Choice::new('y', "quit", Some(AppCommand::Quit), Tone::Danger), Choice::new('n', "stay", None, Tone::Normal)],
        );
        self.mode = Mode::Dialog(Dialog::Confirm(confirm));
    }
}

/// `1 terminal`, `2 terminals`.
fn terminals(count: usize) -> String {
    format!("{count} terminal{}", if count == 1 { "" } else { "s" })
}

/// The terminal cell under a screen position, clamped into the pane.
fn cell_in(pane: Rect, at: Position) -> (u16, u16) {
    let row = at.y.clamp(pane.y, pane.bottom().saturating_sub(1).max(pane.y)) - pane.y;
    let col = at.x.clamp(pane.x, pane.right().saturating_sub(1).max(pane.x)) - pane.x;
    (row, col)
}
