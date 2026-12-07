use std::sync::mpsc::Sender;

use ratatui::crossterm::event::Event;

use crate::agents::AgentId;
use crate::fleet::{Generation, ProcessEvents};
use crate::ipc::AgentMessage;
use crate::shells::ShellId;

/// Everything the event loop reacts to, from the input thread, PTY threads and
/// the IPC listener.
#[derive(Debug, Clone)]
pub enum AppEvent {
    Input(Event),
    Output(AgentId, Generation, Vec<u8>),
    Exited(AgentId, Generation, Option<u32>),
    /// Output of a terminal open next to an agent.
    ShellOutput(AgentId, ShellId, Vec<u8>),
    ShellExited(AgentId, ShellId, Option<u32>),
    /// A hook, status line or `agents handoff` reporting from inside an agent's process tree.
    Agent(AgentId, AgentMessage),
}

/// The sending end of the event loop's channel, handed to every producer.
#[derive(Debug, Clone)]
pub struct EventSender {
    tx: Sender<AppEvent>,
}

impl EventSender {
    pub fn new(tx: Sender<AppEvent>) -> Self {
        EventSender { tx }
    }

    /// Sends an event; a closed channel means the app is shutting down, so the
    /// event is dropped.
    pub fn send(&self, event: AppEvent) {
        let _ = self.tx.send(event);
    }
}

impl ProcessEvents for EventSender {
    fn output(&self, agent: AgentId, generation: Generation, bytes: Vec<u8>) {
        self.send(AppEvent::Output(agent, generation, bytes));
    }

    fn exited(&self, agent: AgentId, generation: Generation, code: Option<u32>) {
        self.send(AppEvent::Exited(agent, generation, code));
    }
}
