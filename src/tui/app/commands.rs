//! What confirmed dialogs and commands do.

use std::path::{Path, PathBuf};
use std::time::Instant;

use super::App;
use crate::agents::{AgentId, AgentKind};
use crate::fleet::{Agent, Conversation, NewAgent, handoff};
use crate::git::{BranchCleanup, Force, GitPlan, Repo, is_within, same_path};
use crate::ipc::HandoffRequest;
use crate::notify::Notifier;
use crate::shells::{PaneId, Placement, Shell, ShellId};
use crate::status::AgentStatus;
use crate::style::Palette;
use crate::tui::dialogs::{Choice, Confirm, Dialog, KindPicker, Tone};
use crate::tui::sidebar::TreeRow;
use crate::tui::{AppCommand, AppEvent, Mode};

impl<N: Notifier> App<N> {
    pub fn run_command(&mut self, command: AppCommand) {
        let now = Instant::now();
        match command {
            AppCommand::AddRepo(dir) => self.add_repo(&dir),
            AppCommand::ActivateAgent(id) => self.activate(id),
            AppCommand::ChooseAgentKind(cwd) => self.choose_agent_kind(cwd, Conversation::New),
            AppCommand::StartAgent { cwd, kind, conversation } => self.start_agent(cwd, kind, conversation, now),
            AppCommand::CreateWorktree { repo, plan, path, start } => self.create_worktree(&repo, &plan, path, start, now),
            AppCommand::MoveWorktree { repo, plan, from, to } => self.move_worktree(&repo, &plan, &from, to),
            AppCommand::RemoveWorktree { repo, plan, path } => self.remove_worktree(&repo, &plan, &path),
            AppCommand::RenameAgent { agent, name } => {
                if let Some(a) = self.agent_mut(agent) {
                    a.rename(name);
                }
                self.save_state();
            }
            AppCommand::StopAgent(id) => self.stop_agent(id),
            AppCommand::OpenShell { agent, placement } => self.open_shell(agent, placement),
            AppCommand::CloseShell { agent, shell } => self.close_shell(agent, shell),
            AppCommand::RemoveRepo(root) => self.remove_repo(&root),
            AppCommand::PreviewTheme(palette) => self.theme = self.theme.with_palette(palette),
            AppCommand::SetTheme(palette) => self.set_theme(palette),
            AppCommand::Quit => self.exit = super::Exit::Quit,
        }
    }

    /// Adds the repo `dir` belongs to (outside git, `dir` itself), then offers to start an agent where `dir`
    /// is (or shows the agent already there).
    fn add_repo(&mut self, dir: &Path) {
        let repo = match Repo::open(dir) {
            Ok(repo) => repo,
            Err(e) => return self.flash_error(format!("{e:#}")),
        };
        let root = repo.root().to_path_buf();
        match self.repos.iter_mut().find(|r| same_path(r.root(), &root)) {
            Some(existing) => *existing = repo,
            None => self.repos.push(repo),
        }
        self.state.add_repo(&root);
        self.state.touch_recent(dir);
        self.save_state();

        let Some(wt_path) = self.locate(dir).map(|(_, w)| w.path().to_path_buf()) else {
            return;
        };
        let is_git = self.repo(&root).is_some_and(Repo::is_git);
        self.cursor = Some(if is_git { TreeRow::Worktree { repo: root, path: wt_path.clone() } } else { TreeRow::Repo(root) });
        match self.agents.iter().find(|a| self.shares_worktree(a.cwd(), &wt_path)).map(Agent::id) {
            Some(id) => self.activate(id),
            None => {
                let place = self.place_label(&wt_path);
                self.mode = Mode::Dialog(Dialog::KindPicker(KindPicker::new(wt_path, place, 0, Conversation::New)));
            }
        }
    }

    /// Opens the agent picker for a folder.
    pub fn choose_agent_kind(&mut self, cwd: PathBuf, conversation: Conversation) {
        let place = self.place_label(&cwd);
        let neighbours = self.running_agents_with(&cwd);
        self.mode = Mode::Dialog(Dialog::KindPicker(KindPicker::new(cwd, place, neighbours, conversation)));
    }

    fn start_agent(&mut self, cwd: PathBuf, kind: AgentKind, conversation: Conversation, now: Instant) {
        let neighbours = self.running_agents_with(&cwd);
        let name = self.next_name(kind.label());
        let id = self.allocate_id();
        let new = NewAgent::new(id, kind, name, cwd).with_conversation(conversation);
        match Agent::launch(new, &self.launch, self.pane, &self.events, now) {
            Ok(agent) => {
                self.agents.push(agent);
                self.activate(id);
                self.mode = Mode::Normal;
                self.save_state();
                if neighbours > 0 {
                    self.flash("another agent works in this worktree: watch for conflicting edits");
                }
            }
            Err(e) => self.flash_error(format!("could not start {}: {e:#}", kind.label())),
        }
    }

    /// `base`, then `base 2`, `base 3`…
    fn next_name(&self, base: &str) -> String {
        let taken = |name: &str| self.agents.iter().any(|a| a.name() == name);
        if !taken(base) {
            return base.to_string();
        }
        (2..).map(|n| format!("{base} {n}")).find(|n| !taken(n)).expect("an unbounded range always yields a free name")
    }

    /// Asks the active agent to write a handoff note and run `agents handoff`,
    /// which starts its successor (see `hand_off`).
    pub fn request_handoff(&mut self) {
        let instructions = handoff::instructions(self.launch.exe());
        let Some(agent) = self.active.and_then(|id| self.agent_mut(id)) else {
            return self.flash("no agent selected");
        };
        if !agent.is_running() {
            return self.flash("this agent is not running");
        }
        agent.queue_prompt(instructions);
        let name = agent.name().to_string();
        let message = match agent.status() {
            AgentStatus::Idle => format!("asked {name} for a handoff note"),
            AgentStatus::Starting | AgentStatus::Working | AgentStatus::NeedsInput | AgentStatus::Error | AgentStatus::Exited => {
                format!("{name} gets the handoff request once it is idle")
            }
        };
        self.flash(message);
    }

    /// An agent delivered its handoff note: starts a fresh agent of the same kind
    /// in the same folder with the note as its first prompt. The old agent keeps
    /// running until the user stops it.
    pub fn hand_off(&mut self, from: AgentId, request: &HandoffRequest, now: Instant) {
        let Some(source) = self.agent(from) else {
            return;
        };
        let (kind, cwd, from_name) = (source.kind(), source.cwd().to_path_buf(), source.name().to_string());
        let name = match request.name().map(str::trim).filter(|n| !n.is_empty()) {
            Some(name) => self.next_name(name),
            None => self.next_name(name_stem(&from_name)),
        };
        let id = self.allocate_id();
        let new = NewAgent::new(id, kind, name.clone(), cwd).with_first_prompt(handoff::opening(&from_name, request.note()));
        match Agent::launch(new, &self.launch, self.pane, &self.events, now) {
            Ok(agent) => {
                self.agents.push(agent);
                if self.active == Some(from) {
                    self.activate(id);
                }
                self.save_state();
                self.flash(format!("{from_name} handed off to {name}; stop {from_name} with prefix x when you're done with it"));
            }
            Err(e) => self.flash_error(format!("could not start the successor of {from_name}: {e:#}")),
        }
    }

    fn create_worktree(&mut self, root: &Path, plan: &GitPlan, path: PathBuf, start: Option<AgentKind>, now: Instant) {
        if let Err(e) = plan.run() {
            return self.flash_error(format!("{e:#}"));
        }
        self.state.mark_created_worktree(&path);
        self.refresh_repos();
        self.cursor = Some(TreeRow::Worktree { repo: root.to_path_buf(), path: path.clone() });
        self.save_state();
        match start {
            Some(kind) => self.start_agent(path, kind, Conversation::New, now),
            None => self.flash(format!("created {}", path.display())),
        }
    }

    fn move_worktree(&mut self, root: &Path, plan: &GitPlan, from: &Path, to: PathBuf) {
        if let Err(e) = plan.run() {
            self.refresh_repos();
            return self.flash_error(format!("{e:#}"));
        }
        for agent in self.agents.iter_mut().filter(|a| is_within(a.cwd(), from)) {
            let rest = agent.cwd().strip_prefix(from).map(Path::to_path_buf).unwrap_or_default();
            agent.relocate(to.join(rest));
        }
        if self.state.is_created_worktree(from) {
            self.state.forget_worktree(from);
            self.state.mark_created_worktree(&to);
        }
        self.refresh_repos();
        self.cursor = Some(TreeRow::Worktree { repo: root.to_path_buf(), path: to });
        self.save_state();
        self.flash("renamed");
    }

    fn remove_worktree(&mut self, root: &Path, plan: &GitPlan, path: &Path) {
        let result = plan.run();
        self.state.forget_worktree(path);
        self.refresh_repos();
        self.cursor = Some(TreeRow::Repo(root.to_path_buf()));
        self.save_state();
        match result {
            Ok(()) => self.flash(format!("removed {}", path.display())),
            Err(e) => self.flash_error(format!("{e:#}")),
        }
    }

    /// Kills the agent, drops its entry and offers to clean up a worktree this
    /// tool created for it.
    fn stop_agent(&mut self, id: AgentId) {
        let order = TreeRow::agent_order(&self.rows());
        let Some(index) = self.agents.iter().position(|a| a.id() == id) else {
            return;
        };
        let mut agent = self.agents.remove(index);
        self.recent_agents.retain(|&r| r != id);
        agent.stop();
        let cwd = agent.cwd().to_path_buf();
        drop(agent);
        if self.active == Some(id) {
            let at = order.iter().position(|&o| o == id).unwrap_or(0);
            let next = order.iter().filter(|&&o| o != id).nth(at.saturating_sub(1)).copied();
            self.active = None;
            match next {
                Some(next) => self.activate(next),
                None => self.cursor = self.rows().into_iter().next(),
            }
        }
        self.save_state();
        self.offer_cleanup(&cwd);
    }

    /// Smart default for a worktree this tool created, once its last agent is
    /// gone: clean and nothing unmerged → removed silently; otherwise ask.
    fn offer_cleanup(&mut self, cwd: &Path) {
        let Some((repo, wt)) = self.locate(cwd) else {
            return;
        };
        if wt.is_main() || !self.state.is_created_worktree(wt.path()) || self.agents_in(wt.path()) > 0 {
            return;
        }
        let (repo, wt) = (repo.clone(), wt.clone());
        let clean = repo.is_clean(wt.path(), self.config.copy_files()).unwrap_or(false);
        let ahead = repo.commits_ahead(wt.path()).unwrap_or(1);
        if clean && ahead == 0 {
            // Forced: the config files copied in are untracked, and git refuses
            // to remove a worktree with untracked files otherwise.
            let plan = GitPlan::remove(repo.root(), &repo.container(), wt.path(), wt.branch(), BranchCleanup::DeleteMerged, Force::Yes);
            self.remove_worktree(repo.root(), &plan, wt.path());
            return;
        }
        let mut message = Vec::new();
        if !clean {
            message.push("It has uncommitted changes.".to_string());
        }
        if ahead > 0 {
            let s = if ahead == 1 { "" } else { "s" };
            message.push(format!("Its branch has {ahead} commit{s} not on {}.", repo.main_branch().unwrap_or("the main branch")));
        }
        let confirm = self.removal_confirm(&repo, wt.path(), wt.branch(), message, "keep it");
        self.mode = Mode::Dialog(Dialog::Confirm(confirm));
    }

    /// Asks before removing a worktree chosen in the sidebar.
    pub fn ask_remove_worktree(&mut self, root: &Path, path: &Path) {
        let Some(repo) = self.repo(root).cloned() else {
            return;
        };
        let Some(wt) = repo.worktree(path).cloned() else {
            return;
        };
        if wt.is_main() {
            return self.flash("the main checkout can't be removed; remove the repo from the list instead");
        }
        if self.agents_in(path) > 0 {
            return self.flash("stop or remove the agents in this worktree first");
        }
        let clean = repo.is_clean(path, self.config.copy_files()).unwrap_or(false);
        let message = if clean { vec!["Its folder is deleted; commits stay in the repo.".into()] } else { vec!["It has uncommitted changes, which will be lost.".into()] };
        let confirm = self.removal_confirm(&repo, path, wt.branch(), message, "cancel");
        self.mode = Mode::Dialog(Dialog::Confirm(confirm));
    }

    /// The removal choices. Forced, because the user has just been told what
    /// will be lost (and copied config files would block it otherwise).
    fn removal_confirm(&self, repo: &Repo, path: &Path, branch: Option<&str>, message: Vec<String>, keep_label: &str) -> Confirm {
        let folder = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let remove = |cleanup| AppCommand::RemoveWorktree {
            repo: repo.root().to_path_buf(),
            plan: GitPlan::remove(repo.root(), &repo.container(), path, branch, cleanup, Force::Yes),
            path: path.to_path_buf(),
        };
        let mut choices = vec![
            Choice::new('k', keep_label, None, Tone::Normal),
            Choice::new('r', "remove worktree, keep branch", Some(remove(BranchCleanup::Keep)), Tone::Danger),
        ];
        if branch.is_some() {
            choices.push(Choice::new('d', "remove worktree and branch", Some(remove(BranchCleanup::DeleteForce)), Tone::Danger));
        }
        Confirm::new(format!("Remove worktree {folder}?"), message, choices)
    }

    /// Opens a terminal in the agent's folder, next to its focused pane, and
    /// focuses it.
    fn open_shell(&mut self, id: AgentId, placement: Placement) {
        self.placement = placement;
        self.next_shell = self.next_shell.next();
        let (shell_id, area, command) = (self.next_shell, self.layout.pane, self.shell.clone());
        let (out, exit) = (self.events.clone(), self.events.clone());
        let Some(agent) = self.agent_mut(id) else {
            return;
        };
        let Some(slot) = agent.shells().slot(shell_id, placement, area) else {
            return self.flash("no room to split this pane; try the other direction or layered");
        };
        let opened = Shell::open(
            shell_id,
            &command,
            agent.cwd(),
            slot.size(),
            move |bytes| out.send(AppEvent::ShellOutput(id, shell_id, bytes)),
            move |code| exit.send(AppEvent::ShellExited(id, shell_id, code)),
        );
        match opened {
            Ok(shell) => agent.shells_mut().add(shell, slot),
            Err(e) => self.flash_error(format!("could not open a terminal ({}): {e:#}", command.label())),
        }
    }

    fn close_shell(&mut self, id: AgentId, shell: ShellId) {
        if let Some(agent) = self.agent_mut(id) {
            drop(agent.shells_mut().remove(shell));
        }
    }

    /// The shell ended by itself (`exit`): its pane closes.
    pub fn on_shell_exit(&mut self, id: AgentId, shell: ShellId, code: Option<u32>) {
        let Some(agent) = self.agent_mut(id) else {
            return;
        };
        let was_focused = agent.shells().focus() == PaneId::Shell(shell);
        if agent.shells_mut().remove(shell).is_none() {
            return;
        }
        // Copy mode worked on the screen that is gone now.
        if was_focused && self.active == Some(id) && matches!(self.mode, Mode::Copy(_)) {
            self.mode = Mode::Normal;
        }
        if let Some(code) = code.filter(|&c| c != 0) {
            self.flash(format!("terminal closed with exit code {code}"));
        }
    }

    fn remove_repo(&mut self, root: &Path) {
        let gone: Vec<AgentId> = self.agents_of_repo(root).into_iter().map(Agent::id).collect();
        self.agents.retain(|a| !gone.contains(&a.id()));
        let agents = &self.agents;
        self.recent_agents.retain(|&r| agents.iter().any(|a| a.id() == r));
        if self.active.is_some_and(|id| self.agent(id).is_none()) {
            self.active = None;
        }
        self.repos.retain(|r| !same_path(r.root(), root));
        self.state.remove_repo(root);
        self.cursor = self.rows().into_iter().next();
        self.save_state();
    }

    fn set_theme(&mut self, palette: &'static Palette) {
        self.theme = self.theme.with_palette(palette);
        self.state.set_theme(palette.id());
        self.save_state();
    }

    pub fn resume(&mut self, id: AgentId, now: Instant) {
        let (launch, events) = (self.launch.clone(), self.events.clone());
        let Some(agent) = self.agent_mut(id) else {
            return;
        };
        if let Err(e) = agent.resume(&launch, &events, now) {
            let name = agent.name().to_string();
            self.flash_error(format!("could not resume {name}: {e:#}"));
        }
    }
}

/// A name without its trailing counter: `claude 3` → `claude`.
fn name_stem(name: &str) -> &str {
    match name.rsplit_once(' ') {
        Some((stem, n)) if !stem.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => stem,
        Some(_) | None => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_stem_drops_only_a_trailing_counter() {
        assert_eq!(name_stem("claude 3"), "claude");
        assert_eq!(name_stem("claude"), "claude");
        assert_eq!(name_stem("fix bug"), "fix bug");
        assert_eq!(name_stem("retry 2fa"), "retry 2fa");
        assert_eq!(name_stem(" 2"), " 2");
    }
}
