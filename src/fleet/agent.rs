use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::Result;
use ratatui::crossterm::event::KeyEvent;
use ratatui::layout::Rect;

use super::{Conversation, Generation, LaunchContext, NewAgent, ProcessEvents, SessionPlan};
use crate::agents::{AgentId, AgentKind, SessionId};
use crate::shells::{PaneId, Shell, ShellDeck};
use crate::status::{AgentStatus, HookSignal, StatusChange, StatusSource, StatusTracker};
use crate::store::SavedAgent;
use crate::terminal::{PaneSize, PasteMode, PtySession, TerminalScreen, encode_paste};

/// How long an agent must have been idle before a queued prompt is typed in, so
/// its input box is settled after start-up or the end of a turn.
const PROMPT_SETTLE: Duration = Duration::from_millis(800);
/// A CLI that still hasn't asked for bracketed paste after this long idle gets
/// the prompt as one line: pasted plainly, each line break would be Enter.
const PLAIN_PASTE_AFTER: Duration = Duration::from_secs(10);
/// The pause between pasting a prompt and pressing Enter, so the CLI has taken
/// the whole paste before it is submitted.
const SUBMIT_DELAY: Duration = Duration::from_millis(300);

/// One hosted agent: its identity, its terminal, its process and the terminals
/// the user opened next to it.
#[derive(Debug)]
pub struct Agent {
    id: AgentId,
    kind: AgentKind,
    name: String,
    cwd: PathBuf,
    session: Option<SessionId>,
    tracker: StatusTracker,
    screen: TerminalScreen,
    generation: Generation,
    process: AgentProcess,
    prompt: Option<PendingPrompt>,
    shells: ShellDeck,
}

/// A prompt the TUI types into the agent by itself (a handoff), in two steps.
#[derive(Debug, Clone)]
enum PendingPrompt {
    /// Waits until the agent is idle and ready for input.
    Waiting(String),
    /// Pasted; Enter follows after `SUBMIT_DELAY`.
    Pasted(Instant),
}

/// Whether an agent's process runs. The PTY only exists while it does.
#[derive(Debug)]
enum AgentProcess {
    Running(PtySession),
    Exited(Option<u32>),
    /// Restored from the last run; never started in this one.
    NotStarted,
}

impl Agent {
    /// Starts a new agent, with a new conversation or the CLI's list of past ones.
    pub fn launch(new: NewAgent, context: &LaunchContext, size: PaneSize, events: &impl ProcessEvents, now: Instant) -> Result<Self> {
        let mut agent = Agent {
            id: new.id(),
            kind: new.kind(),
            name: new.name().to_string(),
            cwd: new.cwd().to_path_buf(),
            session: None,
            tracker: StatusTracker::new(now),
            screen: TerminalScreen::new(size),
            generation: Generation::default(),
            process: AgentProcess::NotStarted,
            prompt: None,
            shells: ShellDeck::default(),
        };
        let plan = match new.conversation() {
            Conversation::New => agent.fresh_plan(),
            Conversation::PickPast => SessionPlan::Pick,
        };
        agent.start(&plan, context, size, events, now)?;
        agent.prompt = new.first_prompt().map(|p| PendingPrompt::Waiting(p.to_string()));
        Ok(agent)
    }

    /// A new conversation: Claude gets an id chosen here, Copilot reports its own.
    fn fresh_plan(&mut self) -> SessionPlan {
        match self.kind {
            AgentKind::Claude => {
                let id = SessionId::generate();
                self.session = Some(id.clone());
                SessionPlan::Assign(id)
            }
            AgentKind::Copilot => {
                self.session = None;
                SessionPlan::Fresh
            }
        }
    }

    /// An agent remembered from the last run, shown as not running until resumed.
    pub fn restored(id: AgentId, saved: &SavedAgent, size: PaneSize, now: Instant) -> Self {
        Agent {
            id,
            kind: saved.kind(),
            name: saved.name().to_string(),
            cwd: saved.cwd().to_path_buf(),
            session: saved.session().cloned(),
            tracker: StatusTracker::exited(now),
            screen: TerminalScreen::new(size),
            generation: Generation::default(),
            process: AgentProcess::NotStarted,
            prompt: None,
            shells: ShellDeck::default(),
        }
    }

    /// Starts the agent again: exactly its conversation when the CLI saved it,
    /// otherwise a new one (a CLI saves nothing until a prompt was sent). Never
    /// the CLI's "latest" conversation, which could be another agent's.
    ///
    /// A Claude agent without an id was opened to pick a past conversation and
    /// never reported which, so it gets the list again. Copilot agents can lack
    /// an id for other reasons and start anew.
    pub fn resume(&mut self, context: &LaunchContext, events: &impl ProcessEvents, now: Instant) -> Result<()> {
        let plan = match self.session.clone().filter(|id| context.has_conversation(self.kind, id)) {
            Some(id) => SessionPlan::Resume(id),
            None if self.kind == AgentKind::Claude && self.session.is_none() => SessionPlan::Pick,
            None => self.fresh_plan(),
        };
        let size = self.screen.size();
        self.screen = TerminalScreen::new(size);
        self.start(&plan, context, size, events, now)
    }

    fn start(&mut self, plan: &SessionPlan, context: &LaunchContext, size: PaneSize, events: &impl ProcessEvents, now: Instant) -> Result<()> {
        self.generation = self.generation.next();
        let (id, generation) = (self.id, self.generation);
        let command = context.command(self.kind, id, &self.cwd, plan, &self.name);
        let (out, exit) = (events.clone(), events.clone());
        let session = PtySession::spawn(
            command,
            size,
            move |bytes| out.output(id, generation, bytes),
            move |code| exit.exited(id, generation, code),
        )?;
        self.process = AgentProcess::Running(session);
        self.prompt = None;
        self.tracker.restart(now);
        Ok(())
    }

    pub fn id(&self) -> AgentId {
        self.id
    }

    pub fn kind(&self) -> AgentKind {
        self.kind
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn rename(&mut self, name: String) {
        self.name = name;
    }

    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    /// Follows its worktree after the worktree was moved (only while not running).
    pub fn relocate(&mut self, cwd: PathBuf) {
        self.cwd = cwd;
    }

    pub fn status(&self) -> AgentStatus {
        self.tracker.status()
    }

    pub fn status_since(&self) -> Instant {
        self.tracker.since()
    }

    pub fn is_running(&self) -> bool {
        matches!(self.process, AgentProcess::Running(_))
    }

    /// The exit code, when the process ended in this run.
    pub fn exit_code(&self) -> Option<u32> {
        match self.process {
            AgentProcess::Exited(code) => code,
            AgentProcess::Running(_) | AgentProcess::NotStarted => None,
        }
    }

    pub fn has_started(&self) -> bool {
        !matches!(self.process, AgentProcess::NotStarted)
    }

    pub fn screen(&self) -> &TerminalScreen {
        &self.screen
    }

    /// The terminals open next to this agent.
    pub fn shells(&self) -> &ShellDeck {
        &self.shells
    }

    pub fn shells_mut(&mut self) -> &mut ShellDeck {
        &mut self.shells
    }

    /// Whether its process or a terminal next to it still runs.
    pub fn is_busy(&self) -> bool {
        self.is_running() || !self.shells.is_empty()
    }

    /// The screen of the focused pane: the agent's own or a terminal's.
    pub fn focused_screen(&self) -> &TerminalScreen {
        self.shells.focused().map_or(&self.screen, Shell::screen)
    }

    pub fn focused_screen_mut(&mut self) -> &mut TerminalScreen {
        match self.shells.focused_mut() {
            Some(shell) => shell.screen_mut(),
            None => &mut self.screen,
        }
    }

    /// What to remember for restoring this agent next time.
    pub fn saved(&self) -> SavedAgent {
        SavedAgent::new(self.kind, self.name.clone(), self.cwd.clone(), self.session.clone())
    }

    /// Output of the process from `generation`; feeds the screen and answers queries.
    pub fn on_output(&mut self, generation: Generation, bytes: &[u8], now: Instant) {
        if generation != self.generation {
            return;
        }
        let replies = self.screen.process(bytes);
        self.tracker.on_output(now);
        if !replies.is_empty() {
            self.write(&replies);
        }
    }

    pub fn on_exit(&mut self, generation: Generation, code: Option<u32>, now: Instant) -> Option<StatusChange> {
        if generation != self.generation || !self.is_running() {
            return None;
        }
        self.process = AgentProcess::Exited(code);
        self.prompt = None;
        self.tracker.on_exit(now)
    }

    pub fn on_hook(&mut self, signal: &HookSignal, now: Instant) -> Option<StatusChange> {
        if !self.is_running() {
            return None;
        }
        if let Some(session) = signal.session() {
            self.session = Some(session.clone());
        }
        if self.tracker.source() == StatusSource::Heuristic {
            tracing::info!("hooks active for agent {} ({})", self.id, self.kind);
        }
        self.tracker.on_hook(signal.status(), now)
    }

    pub fn tick(&mut self, now: Instant) -> Option<StatusChange> {
        let change = self.tracker.tick(now);
        self.advance_prompt(now);
        change
    }

    /// Types `text` in and submits it as soon as the agent is idle and ready:
    /// right away when it is, otherwise after its current turn.
    pub fn queue_prompt(&mut self, text: String) {
        self.prompt = Some(PendingPrompt::Waiting(text));
    }

    fn advance_prompt(&mut self, now: Instant) {
        self.prompt = match self.prompt.take() {
            Some(PendingPrompt::Waiting(text)) => match self.prompt_paste_mode(now) {
                Some(mode) => {
                    let text = match mode {
                        PasteMode::Bracketed => text,
                        PasteMode::Plain => text.split_whitespace().collect::<Vec<_>>().join(" "),
                    };
                    self.send(&encode_paste(&text, mode), now);
                    Some(PendingPrompt::Pasted(now))
                }
                None => Some(PendingPrompt::Waiting(text)),
            },
            Some(PendingPrompt::Pasted(at)) if now.duration_since(at) >= SUBMIT_DELAY => {
                self.send(b"\r", now);
                None
            }
            pending @ (Some(PendingPrompt::Pasted(_)) | None) => pending,
        };
    }

    /// How a queued prompt can be pasted now, or `None` while the agent isn't
    /// ready for it.
    fn prompt_paste_mode(&self, now: Instant) -> Option<PasteMode> {
        let idle_for = now.duration_since(self.tracker.since());
        if !self.is_running() || self.status() != AgentStatus::Idle || idle_for < PROMPT_SETTLE {
            return None;
        }
        if self.screen.screen().bracketed_paste() {
            Some(PasteMode::Bracketed)
        } else if idle_for >= PLAIN_PASTE_AFTER {
            Some(PasteMode::Plain)
        } else {
            None
        }
    }

    /// Sends a key press; returns `false` for keys a terminal can't express.
    pub fn send_key(&mut self, key: &KeyEvent, now: Instant) -> bool {
        let Some(bytes) = self.screen.encode_key(key) else {
            return false;
        };
        self.send(&bytes, now);
        true
    }

    pub fn send_paste(&mut self, text: &str, now: Instant) {
        let bytes = self.screen.encode_paste(text);
        self.send(&bytes, now);
    }

    fn send(&mut self, bytes: &[u8], now: Instant) {
        self.screen.scroll_to_live();
        self.tracker.on_input(now);
        self.write(bytes);
    }

    fn write(&mut self, bytes: &[u8]) {
        if let AgentProcess::Running(session) = &mut self.process
            && let Err(e) = session.write(bytes)
        {
            tracing::warn!("writing to agent {}: {e}", self.id);
        }
    }

    /// Sizes the agent and its terminals for sharing `area`.
    pub fn fit(&mut self, area: Rect) {
        let arrangement = self.shells.arrange(area);
        if let Some(pane) = arrangement.pane(PaneId::Agent) {
            self.resize(pane.size());
        }
        self.shells.fit(&arrangement);
    }

    fn resize(&mut self, size: PaneSize) {
        if size == self.screen.size() {
            return;
        }
        self.screen.resize(size);
        if let AgentProcess::Running(session) = &self.process
            && let Err(e) = session.resize(size)
        {
            tracing::warn!("resizing agent {}: {e:#}", self.id);
        }
    }

    /// Kills the process and closes its terminals; the agent stays as exited.
    pub fn stop(&mut self) {
        if let AgentProcess::Running(session) = &mut self.process {
            session.kill();
        }
        self.shells.close_all();
    }
}
