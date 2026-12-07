mod commands;
mod draw;
mod input;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::Result;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{Event, KeyEventKind};
use ratatui::layout::{Position, Rect};

use super::dialogs::SwitchEntry;
use super::sidebar::{StatusBadge, TreeRow, UsageView};
use super::{AppEvent, EventSender, Mode, PrefixKey};
use crate::agents::AgentId;
use crate::fleet::{Agent, LaunchContext};
use crate::git::{Repo, Worktree, is_within, same_path};
use crate::ipc::{AgentMessage, HookEvent};
use crate::notify::Notifier;
use crate::shells::{PaneId, Placement, ShellCommand, ShellId};
use crate::status::{HookSignal, StatusChange};
use crate::store::{Config, Paths, State};
use crate::style::Theme;
use crate::terminal::PaneSize;
use crate::usage::UsageMeter;

/// How often the loop wakes up without events (heuristics, spinner, flashes).
const TICK: Duration = Duration::from_millis(200);
/// How often worktree lists are re-read from git.
const REFRESH_EVERY: Duration = Duration::from_secs(30);
/// The longest a state change waits before it is written.
const SAVE_DELAY: Duration = Duration::from_secs(3);
/// Width of the sidebar, border included.
const SIDEBAR_WIDTH: u16 = 32;
/// The usage is only shown if it leaves the tree this many rows, border included.
const MIN_TREE_HEIGHT: u16 = 10;

/// Whether the terminal window has keyboard focus, from focus reporting.
/// `Unknown` until the terminal sends its first focus event: some never do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum WindowFocus {
    #[default]
    Unknown,
    Focused,
    Unfocused,
}

/// What the app starts from, read once at startup.
#[derive(Debug, Clone)]
pub struct Startup {
    paths: Paths,
    config: Config,
    state: State,
    theme: Theme,
    /// Where relative paths typed into the folder picker start from.
    base_dir: PathBuf,
    /// What new terminals run.
    shell: ShellCommand,
}

impl Startup {
    pub fn new(paths: Paths, config: Config, state: State, theme: Theme, base_dir: PathBuf, shell: ShellCommand) -> Self {
        Startup { paths, config, state, theme, base_dir, shell }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum SidebarVisibility {
    #[default]
    Shown,
    Hidden,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Exit {
    #[default]
    Running,
    Quit,
}

/// Whether the state file is behind what the app knows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Persisted {
    #[default]
    Saved,
    Pending,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum FlashTone {
    #[default]
    Info,
    Error,
}

/// A short message in the footer.
#[derive(Debug, Clone)]
struct Flash {
    text: String,
    tone: FlashTone,
    until: Instant,
}

/// Where things are drawn, computed from the terminal size before each frame.
#[derive(Debug, Clone, Copy, Default)]
struct AppLayout {
    sidebar: Option<Rect>,
    /// Below the sidebar's tree, once usage is known.
    usage: Option<Rect>,
    header: Rect,
    /// Shared by the active agent and its terminals.
    pane: Rect,
    footer: Rect,
}

/// The TUI: repos, agents, what is selected and what keys do.
pub struct App<N: Notifier> {
    paths: Paths,
    config: Config,
    state: State,
    theme: Theme,
    base_dir: PathBuf,
    shell: ShellCommand,
    next_shell: ShellId,
    /// Where the last terminal went, offered for the next one.
    placement: Placement,
    prefix: PrefixKey,
    launch: LaunchContext,
    events: EventSender,
    notifier: N,
    usage: UsageMeter,
    repos: Vec<Repo>,
    agents: Vec<Agent>,
    next_id: AgentId,
    active: Option<AgentId>,
    /// Agents in the order they were last shown, most recent first.
    recent_agents: Vec<AgentId>,
    cursor: Option<TreeRow>,
    mode: Mode,
    focus: WindowFocus,
    sidebar: SidebarVisibility,
    /// The size of an agent without terminals.
    pane: PaneSize,
    layout: AppLayout,
    flash: Option<Flash>,
    started: Instant,
    last_refresh: Instant,
    persisted: Persisted,
    last_save: Instant,
    exit: Exit,
}

impl<N: Notifier> App<N> {
    pub fn new(startup: Startup, launch: LaunchContext, events: EventSender, notifier: N) -> Self {
        let now = Instant::now();
        let Startup { paths, config, state, theme, base_dir, shell } = startup;
        let usage = UsageMeter::restored(state.usage());
        let mut app = App {
            paths,
            config,
            state,
            theme,
            base_dir,
            shell,
            next_shell: ShellId::default(),
            placement: Placement::default(),
            prefix: PrefixKey::default(),
            launch,
            events,
            notifier,
            usage,
            repos: Vec::new(),
            agents: Vec::new(),
            next_id: AgentId::default(),
            active: None,
            recent_agents: Vec::new(),
            cursor: None,
            mode: Mode::Normal,
            focus: WindowFocus::Unknown,
            sidebar: SidebarVisibility::Shown,
            pane: PaneSize::default(),
            layout: AppLayout::default(),
            flash: None,
            started: now,
            last_refresh: now,
            persisted: Persisted::Saved,
            last_save: now,
            exit: Exit::Running,
        };
        match app.config.prefix().parse() {
            Ok(prefix) => app.prefix = prefix,
            Err(e) => app.flash_error(format!("{e}; using ctrl-space")),
        }
        app.open_saved_repos();
        app.restore_saved_agents(now);
        app
    }

    fn open_saved_repos(&mut self) {
        let roots = self.state.repos().to_vec();
        for root in roots {
            match Repo::open(&root) {
                Ok(repo) => self.repos.push(repo),
                Err(e) => self.flash_error(format!("{e:#}")),
            }
        }
        self.cursor = TreeRow::build(&self.repos, &self.agents).into_iter().next();
    }

    /// Agents from the last run come back as not running, until the user resumes
    /// them one by one.
    fn restore_saved_agents(&mut self, now: Instant) {
        let saved = self.state.agents().to_vec();
        for s in &saved {
            let id = self.allocate_id();
            self.agents.push(Agent::restored(id, s, self.pane, now));
        }
        if let Some(first) = self.agents.first().map(Agent::id) {
            self.activate(first);
        }
    }

    /// Runs until the user quits. Agents stop when the app ends.
    pub fn run(&mut self, terminal: &mut DefaultTerminal, events: &Receiver<AppEvent>) -> Result<()> {
        while self.exit == Exit::Running {
            let size = terminal.size()?;
            self.update_layout(Rect::new(0, 0, size.width, size.height));
            self.render(terminal)?;
            match events.recv_timeout(TICK) {
                Ok(event) => {
                    self.handle(event);
                    for event in events.try_iter().take(2000) {
                        self.handle(event);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.tick(Instant::now());
        }
        self.save_state();
        Ok(())
    }

    fn handle(&mut self, event: AppEvent) {
        let now = Instant::now();
        match event {
            AppEvent::Input(Event::Key(key)) if key.kind != KeyEventKind::Release => self.on_key(&key, now),
            AppEvent::Input(Event::Paste(text)) => self.on_paste(&text, now),
            AppEvent::Input(Event::Mouse(mouse)) => self.on_mouse(&mouse),
            AppEvent::Input(Event::FocusGained) => {
                self.note_focus(WindowFocus::Focused);
                self.refresh_repos();
            }
            AppEvent::Input(Event::FocusLost) => self.note_focus(WindowFocus::Unfocused),
            AppEvent::Input(Event::Key(_) | Event::Resize(..)) => {}
            AppEvent::Output(id, generation, bytes) => {
                if let Some(agent) = self.agent_mut(id) {
                    agent.on_output(generation, &bytes, now);
                }
            }
            AppEvent::Exited(id, generation, code) => {
                let change = self.agent_mut(id).and_then(|a| a.on_exit(generation, code, now));
                self.on_change(id, change);
            }
            AppEvent::ShellOutput(id, shell, bytes) => {
                if let Some(shell) = self.agent_mut(id).and_then(|a| a.shells_mut().shell_mut(shell)) {
                    shell.on_output(&bytes);
                }
            }
            AppEvent::ShellExited(id, shell, code) => self.on_shell_exit(id, shell, code),
            AppEvent::Agent(id, AgentMessage::Hook(hook)) => self.on_hook(id, &hook, now),
            AppEvent::Agent(id, AgentMessage::Handoff(request)) => self.hand_off(id, &request, now),
            AppEvent::Agent(id, AgentMessage::Usage(report)) => {
                self.usage.record(id, report);
                self.persisted = Persisted::Pending;
            }
        }
    }

    fn on_hook(&mut self, id: AgentId, hook: &HookEvent, now: Instant) {
        let Some(agent) = self.agent_mut(id).filter(|a| a.kind() == hook.kind()) else {
            return;
        };
        let signal = HookSignal::parse(hook.kind(), hook.event(), hook.payload());
        let change = agent.on_hook(&signal, now);
        if signal.session().is_some() {
            self.persisted = Persisted::Pending;
        }
        self.on_change(id, change);
    }

    fn tick(&mut self, now: Instant) {
        let changes: Vec<(AgentId, Option<StatusChange>)> = self.agents.iter_mut().map(|a| (a.id(), a.tick(now))).collect();
        for (id, change) in changes {
            self.on_change(id, change);
        }
        if self.flash.as_ref().is_some_and(|f| f.until <= now) {
            self.flash = None;
        }
        if now.duration_since(self.last_refresh) >= REFRESH_EVERY {
            self.refresh_repos();
        }
        if self.persisted == Persisted::Pending && now.duration_since(self.last_save) >= SAVE_DELAY {
            self.save_state();
        }
    }

    fn note_focus(&mut self, focus: WindowFocus) {
        if self.focus == WindowFocus::Unknown {
            tracing::info!("the terminal reports focus changes");
        }
        self.focus = focus;
    }

    /// Alerts when an agent starts waiting while the window isn't focused. Until
    /// the terminal reports focus, alerts for any agent not on screen instead.
    fn on_change(&mut self, id: AgentId, change: Option<StatusChange>) {
        let Some(change) = change.filter(StatusChange::calls_for_alert) else {
            return;
        };
        let unseen = match self.focus {
            WindowFocus::Focused => false,
            WindowFocus::Unfocused => true,
            WindowFocus::Unknown => self.active != Some(id),
        };
        if !unseen {
            return;
        }
        let Some(agent) = self.agent(id) else {
            return;
        };
        let what = match change.to() {
            crate::status::AgentStatus::NeedsInput => "needs you",
            crate::status::AgentStatus::Error => "hit an error",
            _ => "is done",
        };
        let title = format!("{} {what}", agent.name());
        let body = self.place_label(agent.cwd());
        self.notifier.notify(&title, &body);
    }

    fn update_layout(&mut self, area: Rect) {
        let footer = Rect { y: area.bottom().saturating_sub(1), height: area.height.min(1), ..area };
        let body = Rect { height: area.height.saturating_sub(1), ..area };
        let show_sidebar = self.sidebar == SidebarVisibility::Shown && body.width >= SIDEBAR_WIDTH + 40;
        let (sidebar, right) = if show_sidebar {
            let sidebar = Rect { width: SIDEBAR_WIDTH, ..body };
            let right = Rect { x: body.x + SIDEBAR_WIDTH, width: body.width - SIDEBAR_WIDTH, ..body };
            (Some(sidebar), right)
        } else {
            (None, body)
        };
        let usage_height = UsageView::new(&self.usage, &self.theme).height();
        let (sidebar, usage) = match sidebar {
            Some(s) if usage_height > 0 && s.height >= usage_height + MIN_TREE_HEIGHT => {
                let tree = Rect { height: s.height - usage_height, ..s };
                (Some(tree), Some(Rect { y: tree.bottom(), height: usage_height, ..s }))
            }
            Some(_) | None => (sidebar, None),
        };
        let header = Rect { height: right.height.min(1), ..right };
        let pane = Rect { y: right.y + header.height, height: right.height.saturating_sub(header.height), ..right };
        self.layout = AppLayout { sidebar, usage, header, pane, footer };
        self.pane = PaneSize::new(pane.height, pane.width);
        for agent in &mut self.agents {
            agent.fit(pane);
        }
    }

    // ---- lookups ------------------------------------------------------------

    fn agent(&self, id: AgentId) -> Option<&Agent> {
        self.agents.iter().find(|a| a.id() == id)
    }

    fn agent_mut(&mut self, id: AgentId) -> Option<&mut Agent> {
        self.agents.iter_mut().find(|a| a.id() == id)
    }

    fn active_agent(&self) -> Option<&Agent> {
        self.active.and_then(|id| self.agent(id))
    }

    /// Where the active agent's focused pane is drawn.
    fn focused_area(&self) -> Option<Rect> {
        let shells = self.active_agent()?.shells();
        shells.arrange(self.layout.pane).pane(shells.focus()).map(|p| p.body())
    }

    /// The visible pane of the active agent at a screen position.
    fn pane_at(&self, at: Position) -> Option<PaneId> {
        let shells = self.active_agent()?.shells();
        let arrangement = shells.arrange(self.layout.pane);
        let covers = |area: Rect| area.contains(at);
        arrangement.visible(shells.focus()).find(|p| covers(p.body()) || p.title().is_some_and(covers)).map(|p| p.id())
    }

    fn allocate_id(&mut self) -> AgentId {
        self.next_id = self.next_id.next();
        self.next_id
    }

    fn rows(&self) -> Vec<TreeRow> {
        TreeRow::build(&self.repos, &self.agents)
    }

    fn repo(&self, root: &Path) -> Option<&Repo> {
        self.repos.iter().find(|r| same_path(r.root(), root))
    }

    /// The listed repo and worktree a directory lies in.
    fn locate(&self, dir: &Path) -> Option<(&Repo, &Worktree)> {
        Repo::locate(&self.repos, dir)
    }

    /// `api / retry` for a directory, `notes` in a plain folder, or the path when it isn't in a listed repo.
    fn place_label(&self, dir: &Path) -> String {
        match self.locate(dir) {
            Some((repo, wt)) if wt.is_folder() => repo.name().to_string(),
            Some((repo, wt)) if wt.is_main() => format!("{} / {}", repo.name(), wt.branch().unwrap_or("main")),
            Some((repo, wt)) => format!("{} / {}", repo.name(), wt.folder_name()),
            None => dir.display().to_string(),
        }
    }

    /// The sidebar tree as rows for the quick switcher.
    fn switch_entries(&self) -> Vec<SwitchEntry> {
        let now = Instant::now();
        self.rows()
            .into_iter()
            .filter_map(|row| {
                let entry = match &row {
                    TreeRow::Repo(root) => {
                        let repo = self.repo(root)?;
                        let entry = SwitchEntry::new(row.clone(), repo.name());
                        match repo.worktrees().first() {
                            Some(main) => entry.with_start_in(main.path().to_path_buf()),
                            None => entry,
                        }
                    }
                    TreeRow::Worktree { repo, path } => {
                        let wt = self.repo(repo)?.worktree(path)?;
                        SwitchEntry::new(row.clone(), wt.display_name()).with_note(wt.display_note()).with_start_in(path.clone())
                    }
                    TreeRow::Agent(id) => {
                        let agent = self.agent(*id)?;
                        SwitchEntry::new(row.clone(), agent.name()).with_badge(StatusBadge::new(agent, &self.theme, now, self.started))
                    }
                    TreeRow::Elsewhere => SwitchEntry::new(row.clone(), "elsewhere"),
                };
                Some(entry)
            })
            .collect()
    }

    /// The worktree the cursor points at: a worktree row itself, a repo's main
    /// checkout, or an agent's worktree (its directory when not in a repo).
    fn cursor_worktree(&self) -> Option<PathBuf> {
        match self.cursor.as_ref()? {
            TreeRow::Repo(root) => Some(self.repo(root)?.worktrees().first()?.path().to_path_buf()),
            TreeRow::Worktree { path, .. } => Some(path.clone()),
            TreeRow::Agent(id) => {
                let agent = self.agent(*id)?;
                Some(self.locate(agent.cwd()).map_or_else(|| agent.cwd().to_path_buf(), |(_, w)| w.path().to_path_buf()))
            }
            TreeRow::Elsewhere => None,
        }
    }

    /// The repo the cursor points into.
    fn cursor_repo(&self) -> Option<&Repo> {
        match self.cursor.as_ref()? {
            TreeRow::Repo(root) | TreeRow::Worktree { repo: root, .. } => self.repo(root),
            TreeRow::Agent(id) => self.locate(self.agent(*id)?.cwd()).map(|(r, _)| r),
            TreeRow::Elsewhere => None,
        }
    }

    fn agents_in(&self, dir: &Path) -> usize {
        self.agents.iter().filter(|a| is_within(a.cwd(), dir)).count()
    }

    /// Running agents that share `dir`'s worktree or folder.
    fn running_agents_with(&self, dir: &Path) -> usize {
        self.agents.iter().filter(|a| a.is_running() && self.shares_worktree(a.cwd(), dir)).count()
    }

    /// Whether two directories belong to the same worktree or plain folder. A repo
    /// inside a listed folder is not part of that folder.
    fn shares_worktree(&self, a: &Path, b: &Path) -> bool {
        match (self.locate(a), self.locate(b)) {
            (Some((_, a)), Some((_, b))) => same_path(a.path(), b.path()),
            (None, None) => same_path(a, b),
            (Some(_), None) | (None, Some(_)) => false,
        }
    }

    /// The agents listed under a repo or plain folder.
    fn agents_of_repo(&self, root: &Path) -> Vec<&Agent> {
        self.agents.iter().filter(|a| self.locate(a.cwd()).is_some_and(|(r, _)| same_path(r.root(), root))).collect()
    }

    /// Agents in `dir` whose process or terminals still run there.
    fn busy_agents_in(&self, dir: &Path) -> usize {
        self.agents.iter().filter(|a| a.is_busy() && is_within(a.cwd(), dir)).count()
    }

    // ---- state ------------------------------------------------------------

    fn activate(&mut self, id: AgentId) {
        self.active = Some(id);
        self.recent_agents.retain(|&r| r != id);
        self.recent_agents.insert(0, id);
        self.cursor = Some(TreeRow::Agent(id));
    }

    fn refresh_repos(&mut self) {
        self.last_refresh = Instant::now();
        for repo in &mut self.repos {
            if let Err(e) = repo.refresh() {
                tracing::warn!("refreshing {}: {e:#}", repo.root().display());
            }
        }
    }

    fn save_state(&mut self) {
        self.state.set_agents(self.agents.iter().map(Agent::saved).collect());
        self.state.set_usage(self.usage.saved());
        if let Err(e) = self.state.save(&self.paths.state_file()) {
            tracing::error!("saving state: {e:#}");
        }
        self.persisted = Persisted::Saved;
        self.last_save = Instant::now();
    }

    fn flash(&mut self, text: impl Into<String>) {
        self.flash = Some(Flash { text: text.into(), tone: FlashTone::Info, until: Instant::now() + Duration::from_secs(4) });
    }

    fn flash_error(&mut self, text: impl Into<String>) {
        let text = text.into();
        tracing::warn!("{text}");
        self.flash = Some(Flash { text, tone: FlashTone::Error, until: Instant::now() + Duration::from_secs(8) });
    }
}
