/// What an agent is doing, as far as hooks or output heuristics can tell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AgentStatus {
    /// Launched, not ready yet.
    #[default]
    Starting,
    /// Thinking, running tools, printing.
    Working,
    /// Blocked on the user: a permission prompt or a question.
    NeedsInput,
    /// Finished its turn; waiting for the next prompt.
    Idle,
    /// The turn ended on an error.
    Error,
    /// The process is gone.
    Exited,
}

impl AgentStatus {
    /// Whether the user should look at this agent.
    pub fn wants_attention(self) -> bool {
        match self {
            AgentStatus::NeedsInput | AgentStatus::Idle | AgentStatus::Error => true,
            AgentStatus::Starting | AgentStatus::Working | AgentStatus::Exited => false,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AgentStatus::Starting => "starting",
            AgentStatus::Working => "working",
            AgentStatus::NeedsInput => "needs you",
            AgentStatus::Idle => "done",
            AgentStatus::Error => "error",
            AgentStatus::Exited => "exited",
        }
    }
}
