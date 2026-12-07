use super::AgentStatus;

/// A status transition, reported so the caller can decide whether to alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusChange {
    from: AgentStatus,
    to: AgentStatus,
    prompted: Prompted,
}

/// Whether the user has given the agent anything to do yet. Before that, an agent
/// becoming idle is just its start-up finishing, which isn't worth an alert.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Prompted {
    #[default]
    NotYet,
    Yes,
}

impl StatusChange {
    pub fn new(from: AgentStatus, to: AgentStatus, prompted: Prompted) -> Self {
        StatusChange { from, to, prompted }
    }

    pub fn to(&self) -> AgentStatus {
        self.to
    }

    /// The agent started waiting on the user after working on something they asked.
    pub fn calls_for_alert(&self) -> bool {
        self.prompted == Prompted::Yes && self.to.wants_attention() && !self.from.wants_attention()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alerts_only_for_new_attention_after_a_prompt() {
        let alert = |from, to, p| StatusChange::new(from, to, p).calls_for_alert();
        assert!(alert(AgentStatus::Working, AgentStatus::NeedsInput, Prompted::Yes));
        assert!(alert(AgentStatus::Working, AgentStatus::Idle, Prompted::Yes));
        assert!(!alert(AgentStatus::Starting, AgentStatus::Idle, Prompted::NotYet));
        assert!(!alert(AgentStatus::NeedsInput, AgentStatus::Idle, Prompted::Yes));
        assert!(!alert(AgentStatus::Idle, AgentStatus::Working, Prompted::Yes));
    }
}
