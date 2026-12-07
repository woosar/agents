use std::path::{Path, PathBuf};

use super::Conversation;
use crate::agents::{AgentId, AgentKind};

/// What identifies an agent about to be launched: who it is and where it runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewAgent {
    id: AgentId,
    kind: AgentKind,
    name: String,
    cwd: PathBuf,
    conversation: Conversation,
    first_prompt: Option<String>,
}

impl NewAgent {
    pub fn new(id: AgentId, kind: AgentKind, name: String, cwd: PathBuf) -> Self {
        NewAgent { id, kind, name, cwd, conversation: Conversation::New, first_prompt: None }
    }

    #[must_use]
    pub fn with_conversation(self, conversation: Conversation) -> Self {
        NewAgent { conversation, ..self }
    }

    /// Sends `prompt` once the new agent is ready for input.
    #[must_use]
    pub fn with_first_prompt(self, prompt: String) -> Self {
        NewAgent { first_prompt: Some(prompt), ..self }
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

    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    pub fn conversation(&self) -> Conversation {
        self.conversation
    }

    pub fn first_prompt(&self) -> Option<&str> {
        self.first_prompt.as_deref()
    }
}
